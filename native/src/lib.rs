//! AlwaysTrust native library for Sunbird on Discord Phoenix (Windows x86-64).
//!
//! Hooks three client functions derived at runtime from the installed image:
//! the suspicious-download URL classifier (feature B / `file`), the masked-link
//! domain trust predicate (feature A / `domain`), and the pre-modal guild
//! Delete Server click handler (feature C / `noDeleteSafety`). Settings arrive
//! from the WASM wrapper through `always_trust_set_options`; the detours are
//! installed once and either bypass the original or call it, according to
//! atomic option flags.
//!
//! Feature C's handler validates the guild id in RCX and calls
//! `enqueue_command("DELETE_GUILD\\t<id>")`; the WASM side receives it from
//! `always_trust_poll` and runs the confirmation dialog and REST delete.

mod derive;

use std::{
   collections::VecDeque,
   ffi::c_void,
   fs,
   io::Write as _,
   mem::offset_of,
   path::PathBuf,
   ptr,
   sync::{
      Mutex,
      MutexGuard,
      OnceLock,
      PoisonError,
      atomic::{
         AtomicBool,
         AtomicU64,
         AtomicUsize,
         Ordering,
      },
   },
};

use derive::{
   ClassifierTarget,
   DomainTarget,
   GuildDeleteTarget,
   derive_classifier,
   derive_domain,
   derive_guild_delete_handler,
};
use phoenix_hook::image::Image;
use phoenix_sigs::index::{
   Index,
   Isa,
   Parts,
};

const ABI_VERSION: u32 = 1;
const LOG_NAME: &str = "always-trust-native.log";
const MAX_COMMANDS: usize = 64;
const DELETE_GUILD_PREFIX: &str = "DELETE_GUILD\t";

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Api {
   pub version:       u32,
   pub context:       usize,
   pub log:
      unsafe extern "C" fn(context: usize, level: u32, text: *const u8, len: usize),
   pub hook: unsafe extern "C" fn(
      context: usize,
      target: *mut c_void,
      detour: *mut c_void,
      original: *mut *mut c_void,
   ) -> i32,
   pub unhook:
      unsafe extern "C" fn(context: usize, target: *mut c_void) -> i32,
   pub query: unsafe extern "C" fn(
      context: usize,
      what: *const u8,
      len: usize,
      reply: Reply,
      slot: *mut c_void,
   ) -> i32,
   pub observe_draw:
      unsafe extern "C" fn(context: usize, callback: Option<DrawCallback>) -> i32,
   pub redraw:        unsafe extern "C" fn(context: usize),
   pub index:
      unsafe extern "C" fn(context: usize) -> *const c_void,
   pub cached: unsafe extern "C" fn(
      context: usize,
      name: *const u8,
      len: usize,
      reply: Reply,
      slot: *mut c_void,
   ) -> i32,
   pub cache: unsafe extern "C" fn(
      context: usize,
      name: *const u8,
      len: usize,
      value: *const u8,
      value_len: usize,
   ) -> i32,
   pub keep_frames:
      unsafe extern "C" fn(context: usize, on: i32) -> i32,
   pub present_again:
      unsafe extern "C" fn(context: usize, pace_with_display: i32),
   pub backdrop: unsafe extern "C" fn(
      context: usize,
      drawing: i32,
      reason: *const u8,
      len: usize,
   ) -> i32,
}

const _: () = {
   assert!(size_of::<Api>() == 112);
   assert!(offset_of!(Api, version) == 0);
   assert!(offset_of!(Api, context) == 8);
   assert!(offset_of!(Api, log) == 16);
   assert!(offset_of!(Api, hook) == 24);
   assert!(offset_of!(Api, unhook) == 32);
   assert!(offset_of!(Api, query) == 40);
   assert!(offset_of!(Api, observe_draw) == 48);
   assert!(offset_of!(Api, redraw) == 56);
   assert!(offset_of!(Api, index) == 64);
   assert!(offset_of!(Api, cached) == 72);
   assert!(offset_of!(Api, cache) == 80);
   assert!(offset_of!(Api, keep_frames) == 88);
   assert!(offset_of!(Api, present_again) == 96);
   assert!(offset_of!(Api, backdrop) == 104);
};

pub type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);
pub type DrawCallback = unsafe extern "C" fn(renderer: usize, entering: i32);

static API: Mutex<Option<Api>> = Mutex::new(None);
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);
static MODULE_BASE: AtomicUsize = AtomicUsize::new(0);

static ORIG_CLASSIFIER: AtomicUsize = AtomicUsize::new(0);
static ORIG_DOMAIN: AtomicUsize = AtomicUsize::new(0);
static ORIG_GUILD_DELETE: AtomicUsize = AtomicUsize::new(0);
static FILE_HOOKED: AtomicBool = AtomicBool::new(false);
static DOMAIN_HOOKED: AtomicBool = AtomicBool::new(false);
static GUILD_DELETE_HOOKED: AtomicBool = AtomicBool::new(false);

static OPT_DOMAIN: AtomicBool = AtomicBool::new(true);
static OPT_FILE: AtomicBool = AtomicBool::new(true);
static OPT_NO_DELETE_SAFETY: AtomicBool = AtomicBool::new(true);
static OPT_CONFIRM_MODAL: AtomicBool = AtomicBool::new(true);
static OPTIONS_SEEN: AtomicBool = AtomicBool::new(false);

static FILE_HITS: AtomicU64 = AtomicU64::new(0);
static DOMAIN_HITS: AtomicU64 = AtomicU64::new(0);
static GUILD_DELETE_HITS: AtomicU64 = AtomicU64::new(0);
static FILE_FIRED_ON: AtomicBool = AtomicBool::new(false);
static FILE_FIRED_OFF: AtomicBool = AtomicBool::new(false);
static DOMAIN_FIRED_ON: AtomicBool = AtomicBool::new(false);
static DOMAIN_FIRED_OFF: AtomicBool = AtomicBool::new(false);
static GUILD_DELETE_FIRED_ON: AtomicBool = AtomicBool::new(false);
static GUILD_DELETE_FIRED_OFF: AtomicBool = AtomicBool::new(false);
static GUILD_DELETE_ENQUEUED: AtomicBool = AtomicBool::new(false);
static GUILD_DELETE_REJECTED: AtomicBool = AtomicBool::new(false);

static COMMANDS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static STATUS: Mutex<String> = Mutex::new(String::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NativeOptions {
   domain:           bool,
   file:             bool,
   no_delete_safety: bool,
   confirm_modal:    bool,
}

impl Default for NativeOptions {
   fn default() -> Self {
      Self {
         domain:           true,
         file:             true,
         no_delete_safety: true,
         confirm_modal:    true,
      }
   }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
   mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn api() -> Option<Api> {
   *lock(&API)
}

// ---------------------------------------------------------------------------
// Logging (storage/always-trust-native.log + Sunbird [always-trust] log ring)
// ---------------------------------------------------------------------------

unsafe extern "C" fn query_reply(slot: *mut c_void, bytes: *const u8, len: usize) {
   if slot.is_null() || bytes.is_null() {
      return;
   }
   // SAFETY: `slot` points at the Option<Vec<u8>> passed by query_string.
   let out = unsafe { &mut *slot.cast::<Option<Vec<u8>>>() };
   // SAFETY: the host passes `len` readable bytes.
   *out = Some(unsafe { std::slice::from_raw_parts(bytes, len) }.to_vec());
}

fn query_string(api: &Api, what: &str) -> Option<String> {
   let mut answer = None::<Vec<u8>>;
   // SAFETY: `what` is readable and `answer` outlives the call.
   let status = unsafe {
      (api.query)(
         api.context,
         what.as_ptr(),
         what.len(),
         query_reply,
         (&raw mut answer).cast::<c_void>(),
      )
   };
   if status == 0
      && let Some(bytes) = answer
   {
      let text = String::from_utf8_lossy(&bytes).trim().to_owned();
      if !text.is_empty() {
         return Some(text);
      }
   }
   None
}

fn log_path() -> &'static PathBuf {
   LOG_PATH.get_or_init(|| {
      let home = api()
         .and_then(|api| query_string(&api, "home"))
         .map(PathBuf::from)
         .or_else(|| {
            std::env::var_os("LOCALAPPDATA").map(|local| {
               PathBuf::from(local)
                  .join("DiscordPhoenix")
                  .join("sunbird")
            })
         })
         .unwrap_or_else(std::env::temp_dir);
      let dir = home.join("storage");
      let _ = fs::create_dir_all(&dir);
      dir.join(LOG_NAME)
   })
}

fn write_line(level: u32, text: &str) {
   if let Ok(mut file) = fs::OpenOptions::new()
      .create(true)
      .append(true)
      .open(log_path())
   {
      let _ = writeln!(file, "{text}");
      let _ = file.flush();
   }
   if let Some(api) = api() {
      // SAFETY: text is readable for its length; Sunbird copies it before replying.
      unsafe { (api.log)(api.context, level, text.as_ptr(), text.len()) };
   }
}

fn note(text: &str) {
   write_line(2, text);
}

fn warn(text: &str) {
   write_line(1, text);
}

// ---------------------------------------------------------------------------
// Options wire: "domain,file,noDeleteSafety,confirmModal" with 0/1 flags
// ---------------------------------------------------------------------------

fn parse_options(bytes: &[u8]) -> Result<NativeOptions, String> {
   let text = std::str::from_utf8(bytes).map_err(|_| "options wire is not UTF-8".to_owned())?;
   let parts = text.trim().split(',').collect::<Vec<_>>();
   if parts.len() != 4 {
      return Err(format!(
         "options wire needs 4 comma-separated flags, got {}",
         parts.len()
      ));
   }
   let flag = |value: &str| match value.trim() {
      "1" => Ok(true),
      "0" => Ok(false),
      other => Err(format!("bad option flag {other:?}")),
   };
   Ok(NativeOptions {
      domain:           flag(parts[0])?,
      file:             flag(parts[1])?,
      no_delete_safety: flag(parts[2])?,
      confirm_modal:    flag(parts[3])?,
   })
}

fn format_options(options: NativeOptions) -> String {
   format!(
      "{},{},{},{}",
      u8::from(options.domain),
      u8::from(options.file),
      u8::from(options.no_delete_safety),
      u8::from(options.confirm_modal)
   )
}

fn current_options() -> NativeOptions {
   NativeOptions {
      domain:           OPT_DOMAIN.load(Ordering::Relaxed),
      file:             OPT_FILE.load(Ordering::Relaxed),
      no_delete_safety: OPT_NO_DELETE_SAFETY.load(Ordering::Relaxed),
      confirm_modal:    OPT_CONFIRM_MODAL.load(Ordering::Relaxed),
   }
}

fn store_options(options: NativeOptions) {
   OPT_DOMAIN.store(options.domain, Ordering::Relaxed);
   OPT_FILE.store(options.file, Ordering::Relaxed);
   OPT_NO_DELETE_SAFETY.store(options.no_delete_safety, Ordering::Relaxed);
   OPT_CONFIRM_MODAL.store(options.confirm_modal, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------
// Feature C extension point
// ---------------------------------------------------------------------------

/// Queues a plain-text command for the WASM wrapper. The protocol is one
/// command per line; the only command is `DELETE_GUILD\t<guild_id>`.
pub(crate) fn enqueue_command(line: String) {
   let mut queue = lock(&COMMANDS);
   if queue.len() < MAX_COMMANDS {
      queue.push_back(line);
   }
}

fn drain_commands() -> String {
   let mut queue = lock(&COMMANDS);
   queue.drain(..).collect::<Vec<_>>().join("\n")
}

/// Discord snowflakes have a nonzero timestamp component (`id >> 22`).
fn is_plausible_guild_id(guild_id: u64) -> bool {
   guild_id != 0 && (guild_id >> 22) != 0
}

fn format_delete_command(guild_id: u64) -> String {
   format!("{DELETE_GUILD_PREFIX}{guild_id}")
}

// ---------------------------------------------------------------------------
// Relays, memory safety and fingerprinting
// ---------------------------------------------------------------------------

#[repr(C)]
struct MemoryBasicInformation {
   base_address:       usize,
   allocation_base:    usize,
   allocation_protect: u32,
   region_size:        usize,
   state:              u32,
   protect:            u32,
   type_:              u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
   fn VirtualQuery(
      address: *const c_void,
      buffer: *mut MemoryBasicInformation,
      length: usize,
   ) -> usize;
   fn ReadProcessMemory(
      process: *mut c_void,
      base: *const c_void,
      buffer: *mut c_void,
      size: usize,
      read: *mut usize,
   ) -> i32;
}

fn safe_read(addr: usize, len: usize) -> Option<Vec<u8>> {
   if addr < 0x10000 || addr >= 0x0000_8000_0000_0000 || len == 0 || len > 0x1000 {
      return None;
   }
   let mut buf = vec![0u8; len];
   let mut got = 0usize;
   // SAFETY: ReadProcessMemory reports failure instead of faulting.
   let ok = unsafe {
      ReadProcessMemory(
         usize::MAX as *mut c_void,
         addr as *const c_void,
         buf.as_mut_ptr().cast(),
         len,
         &raw mut got,
      )
   };
   (ok != 0 && got == len).then_some(buf)
}

fn is_executable(addr: usize) -> bool {
   if addr < 0x10000 || addr >= 0x0000_8000_0000_0000 {
      return false;
   }
   let mut info = std::mem::MaybeUninit::<MemoryBasicInformation>::zeroed();
   // SAFETY: VirtualQuery writes at most size_of::<MemoryBasicInformation>().
   let got = unsafe {
      VirtualQuery(
         addr as *const c_void,
         info.as_mut_ptr(),
         size_of::<MemoryBasicInformation>(),
      )
   };
   if got < size_of::<MemoryBasicInformation>() {
      return false;
   }
   // SAFETY: VirtualQuery succeeded and initialized the structure.
   let info = unsafe { info.assume_init() };
   const MEM_COMMIT: u32 = 0x1000;
   const PAGE_GUARD: u32 = 0x100;
   const EXECUTE: u32 = 0x10 | 0x20 | 0x40 | 0x80;
   info.state == MEM_COMMIT
      && info.protect & PAGE_GUARD == 0
      && info.protect & EXECUTE != 0
}

/// Normalizes image-relative addresses returned as `0x140000000 + RVA`.
fn rt(addr: usize) -> usize {
   let base = MODULE_BASE.load(Ordering::Relaxed);
   if base != 0 && (0x140000000..0x150000000).contains(&addr) {
      base + (addr - 0x140000000)
   } else {
      addr
   }
}

fn rva(addr: usize) -> usize {
   let base = MODULE_BASE.load(Ordering::Relaxed);
   if base != 0 && addr >= base {
      addr - base
   } else {
      addr
   }
}

/// A relay jump at `ip`: `jmp rel32`, `jmp [rip+disp32]`, or
/// `mov rax, imm64; jmp rax`.
fn relay_target(ip: usize, code: &[u8]) -> Option<usize> {
   if code.len() >= 5 && code[0] == 0xE9 {
      let rel = i32::from_le_bytes(code[1..5].try_into().ok()?);
      return Some(ip.wrapping_add_signed(5isize + rel as isize));
   }
   if code.len() >= 6 && code[0] == 0xFF && code[1] == 0x25 {
      let disp = i32::from_le_bytes(code[2..6].try_into().ok()?);
      let slot = ip.wrapping_add_signed(6isize + disp as isize);
      let bytes = safe_read(slot, 8)?;
      return Some(u64::from_le_bytes(bytes[..8].try_into().ok()?) as usize);
   }
   if code.len() >= 12
      && code[0] == 0x48
      && code[1] == 0xB8
      && code[10] == 0xFF
      && code[11] == 0xE0
   {
      return Some(u64::from_le_bytes(code[2..10].try_into().ok()?) as usize);
   }
   None
}

/// Follows entry relays to the active function body before hooking: ShadowHook
/// stubs and Sunbird's call-site islands are jumps, not functions to attach to.
fn resolve_relays(start: usize) -> Result<(usize, Vec<usize>), String> {
   let mut target = rt(start);
   let mut visited = Vec::new();
   for _ in 0..8 {
      if target < 0x10000 || visited.contains(&target) || !is_executable(target) {
         return Err(format!(
            "target {:#x} rejected (trail {:x?})",
            rva(target),
            visited.iter().map(|&addr| rva(addr)).collect::<Vec<_>>()
         ));
      }
      let Some(code) = safe_read(target, 16) else {
         return Err(format!("target {:#x} unreadable", rva(target)));
      };
      visited.push(target);
      let Some(next) = relay_target(target, &code) else {
         return Ok((target, visited));
      };
      target = rt(next);
   }
   Err("relay chain too deep".to_owned())
}

/// Hooks `start` after resolving any entry relays. `original_slot` is passed
/// to ShadowHook so the trampoline is stored before the jump is patched.
fn hook_after_relays(
   api: &Api,
   start: usize,
   detour: *mut c_void,
   original_slot: *mut *mut c_void,
) -> Result<(usize, usize), String> {
   let (target, trail) = resolve_relays(start)?;
   // SAFETY: target is executable code, detour matches the target's ABI, and
   // original_slot is an aligned static slot valid while hooked.
   let status = unsafe {
      (api.hook)(
         api.context,
         target as *mut c_void,
         detour,
         original_slot,
      )
   };
   let orig = if status == 0 {
      // SAFETY: ShadowHook filled the aligned slot passed above.
      unsafe { *original_slot }.cast::<c_void>() as usize
   } else {
      0
   };
   if status == 0 && orig != 0 {
      return Ok((target, orig));
   }
   Err(format!(
      "hook refused status={status} at {:#x} (trail {:x?})",
      rva(target),
      trail.iter().map(|&addr| rva(addr)).collect::<Vec<_>>()
   ))
}

fn fnv1a64(mut hash: u64, bytes: &[u8]) -> u64 {
   for &byte in bytes {
      hash ^= u64::from(byte);
      hash = hash.wrapping_mul(0x0100_0000_01B3);
   }
   hash
}

fn code_fingerprint(image: &Image<'_>) -> (u64, usize) {
   const MAX_HASH_BYTES: usize = 8 * 1024 * 1024;
   let mut hash = 0xCBF2_9CE4_8422_2325u64;
   let mut hashed = 0usize;
   for segment in image.segments.iter().filter(|segment| segment.executable) {
      let left = MAX_HASH_BYTES - hashed;
      if left == 0 {
         break;
      }
      let bytes = &segment.bytes[..segment.bytes.len().min(left)];
      hash = fnv1a64(hash, bytes);
      hashed += bytes.len();
   }
   (hash, hashed)
}

mod version_info {
   use std::{
      ffi::c_void,
      os::windows::ffi::OsStrExt as _,
      path::Path,
      ptr,
   };

   const FIXED_SIGNATURE: u32 = 0xFEEF_04BD;

   #[link(name = "version")]
   unsafe extern "system" {
      fn GetFileVersionInfoSizeW(name: *const u16, handle: *mut u32) -> u32;
      fn GetFileVersionInfoW(name: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
   }

   fn word(bytes: &[u8], at: usize) -> Option<u16> {
      let bytes = bytes.get(at..at.checked_add(2)?)?;
      Some(u16::from_le_bytes([bytes[0], bytes[1]]))
   }

   fn dword(bytes: &[u8], at: usize) -> Option<u32> {
      let bytes = bytes.get(at..at.checked_add(4)?)?;
      Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
   }

   fn align(at: usize) -> usize {
      at.next_multiple_of(4)
   }

   struct Node<'a> {
      bytes:    &'a [u8],
      key:      &'a [u8],
      value_at: usize,
      value:    &'a [u8],
      children: &'a [u8],
   }

   impl<'a> Node<'a> {
      fn read(bytes: &'a [u8]) -> Option<Self> {
         let len = usize::from(word(bytes, 0)?);
         if len < 6 || len > bytes.len() {
            return None;
         }
         let value_len = usize::from(word(bytes, 2)?);
         let text = word(bytes, 4)? == 1;
         let bytes = &bytes[..len];
         let key_end = (6..len).step_by(2).find(|&at| word(bytes, at) == Some(0))?;
         let value_at = align(key_end + 2).min(len);
         let value_bytes = if text { value_len * 2 } else { value_len };
         let value_end = value_at.saturating_add(value_bytes).min(len);
         Some(Self {
            bytes,
            key: &bytes[6..key_end],
            value_at,
            value: &bytes[value_at..value_end],
            children: &bytes[align(value_end).min(len)..],
         })
      }

      fn is(&self, key: &str) -> bool {
         self.key.len() == key.len() * 2
            && self
               .key
               .as_chunks::<2>()
               .0
               .iter()
               .zip(key.bytes())
               .all(|(unit, byte)| unit[1] == 0 && unit[0].eq_ignore_ascii_case(&byte))
      }

      fn text(&self) -> String {
         let units = self.bytes[self.value_at..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&unit| u16::from_le_bytes(unit))
            .take_while(|&unit| unit != 0)
            .collect::<Vec<_>>();
         String::from_utf16_lossy(&units)
      }
   }

   fn children(mut bytes: &[u8]) -> impl Iterator<Item = Node<'_>> {
      std::iter::from_fn(move || {
         let node = Node::read(bytes)?;
         bytes = bytes.get(align(node.bytes.len())..).unwrap_or_default();
         Some(node)
      })
   }

   fn parse(block: &[u8]) -> Option<String> {
      let root = Node::read(block)?;
      if !root.is("VS_VERSION_INFO") {
         return None;
      }
      let strings = children(root.children)
         .filter(|node| node.is("StringFileInfo"))
         .flat_map(|node| children(node.children))
         .flat_map(|node| children(node.children))
         .collect::<Vec<_>>();
      for key in ["FileVersion", "ProductVersion"] {
         if let Some(text) = strings
            .iter()
            .filter(|node| node.is(key))
            .map(Node::text)
            .find(|text| !text.trim().is_empty())
         {
            return Some(text.trim().to_owned());
         }
      }
      if dword(root.value, 0)? != FIXED_SIGNATURE {
         return None;
      }
      let high = dword(root.value, 8)?;
      let low = dword(root.value, 12)?;
      Some(format!(
         "{}.{}.{}.{}",
         high >> 16,
         high & 0xFFFF,
         low >> 16,
         low & 0xFFFF
      ))
   }

   pub fn file_version(path: &str) -> Option<String> {
      let name = Path::new(path)
         .as_os_str()
         .encode_wide()
         .chain([0])
         .collect::<Vec<u16>>();
      // SAFETY: `name` is NUL-terminated; a null handle is allowed.
      let size = unsafe { GetFileVersionInfoSizeW(name.as_ptr(), ptr::null_mut()) };
      if size == 0 {
         return None;
      }
      let mut data = vec![0u8; usize::try_from(size).ok()?];
      // SAFETY: `data` holds `size` writable bytes.
      if unsafe { GetFileVersionInfoW(name.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
         return None;
      }
      parse(&data)
   }
}

fn host_version(api: &Api) -> String {
   for key in ["version", "sunbird-version", "sunbird_version"] {
      if let Some(text) = query_string(api, key) {
         return text;
      }
   }
   if let Some(local) = std::env::var_os("LOCALAPPDATA") {
      let launcher = PathBuf::from(local).join("Sunbird").join("sunbird.exe");
      if let Some(version) = version_info::file_version(&launcher.to_string_lossy()) {
         return version;
      }
   }
   "unknown".to_owned()
}

// ---------------------------------------------------------------------------
// Hook detours
// ---------------------------------------------------------------------------

type ClassifierFn = unsafe extern "C" fn(*mut u8, *const u8, usize) -> *mut u8;
type DomainFn = unsafe extern "C" fn(usize, *const u8, usize) -> bool;
type GuildDeleteFn = unsafe extern "C" fn(u64, usize, usize, usize, usize);

fn log_first_hit(feature: &str, enabled: bool, hits: u64) {
   let _ = std::panic::catch_unwind(|| {
      let mode = if enabled {
         "option=on bypass"
      } else {
         "option=off calling original"
      };
      note(&format!("{feature}: detour first hit ({mode}) hits={hits}"));
   });
}

unsafe extern "C" fn detour_classifier(
   sret: *mut u8,
   url: *const u8,
   len: usize,
) -> *mut u8 {
   FILE_HITS.fetch_add(1, Ordering::Relaxed);
   let enabled = OPT_FILE.load(Ordering::Relaxed);
   let fired = if enabled {
      FILE_FIRED_ON.swap(true, Ordering::Relaxed)
   } else {
      FILE_FIRED_OFF.swap(true, Ordering::Relaxed)
   };
   if !fired {
      log_first_hit("file", enabled, FILE_HITS.load(Ordering::Relaxed));
   }
   if enabled {
      if !sret.is_null() {
         // SAFETY: callers pass a 24-byte sret slot; None is qword0 = -1.
         unsafe {
            ptr::write_bytes(sret, 0, 24);
            ptr::write(sret.cast::<i64>(), -1i64);
         }
      }
      return sret;
   }
   let orig_addr = ORIG_CLASSIFIER.load(Ordering::Acquire);
   if orig_addr == 0 {
      if !sret.is_null() {
         unsafe {
            ptr::write_bytes(sret, 0, 24);
            ptr::write(sret.cast::<i64>(), -1i64);
         }
      }
      return sret;
   }
   let orig: ClassifierFn = unsafe { std::mem::transmute(orig_addr) };
   // SAFETY: original trampoline has the classifier's sret ABI; no droppable
   // locals are alive here, and the call is the final expression.
   unsafe { orig(sret, url, len) }
}

unsafe extern "C" fn detour_domain(ctx: usize, url: *const u8, len: usize) -> bool {
   DOMAIN_HITS.fetch_add(1, Ordering::Relaxed);
   let enabled = OPT_DOMAIN.load(Ordering::Relaxed);
   let fired = if enabled {
      DOMAIN_FIRED_ON.swap(true, Ordering::Relaxed)
   } else {
      DOMAIN_FIRED_OFF.swap(true, Ordering::Relaxed)
   };
   if !fired {
      log_first_hit("domain", enabled, DOMAIN_HITS.load(Ordering::Relaxed));
   }
   if enabled {
      return true;
   }
   let orig_addr = ORIG_DOMAIN.load(Ordering::Acquire);
   if orig_addr == 0 {
      return false;
   }
   let orig: DomainFn = unsafe { std::mem::transmute(orig_addr) };
   // SAFETY: original trampoline has the bool predicate's ABI; the call is the
   // final expression with no droppable locals alive.
   unsafe { orig(ctx, url, len) }
}

unsafe extern "C" fn detour_guild_delete(
   guild_id: u64,
   a2: usize,
   a3: usize,
   a4: usize,
   a5: usize,
) {
   GUILD_DELETE_HITS.fetch_add(1, Ordering::Relaxed);
   let enabled = OPT_NO_DELETE_SAFETY.load(Ordering::Relaxed);
   let fired = if enabled {
      GUILD_DELETE_FIRED_ON.swap(true, Ordering::Relaxed)
   } else {
      GUILD_DELETE_FIRED_OFF.swap(true, Ordering::Relaxed)
   };
   if !fired {
      log_first_hit(
         "guild_delete",
         enabled,
         GUILD_DELETE_HITS.load(Ordering::Relaxed),
      );
   }
   if enabled {
      if is_plausible_guild_id(guild_id) {
         enqueue_command(format_delete_command(guild_id));
         if !GUILD_DELETE_ENQUEUED.swap(true, Ordering::Relaxed) {
            let _ = std::panic::catch_unwind(|| {
               note(&format!(
                  "guild_delete: queued DELETE_GUILD guild_id={guild_id} hits={}",
                  GUILD_DELETE_HITS.load(Ordering::Relaxed)
               ));
            });
         }
      } else if !GUILD_DELETE_REJECTED.swap(true, Ordering::Relaxed) {
         let _ = std::panic::catch_unwind(|| {
            warn("guild_delete: rejected implausible guild id; not queued");
         });
      }
      // Suppress the native typed-name modal. The original handler is never
      // called while noDeleteSafety is on.
      return;
   }
   let orig_addr = ORIG_GUILD_DELETE.load(Ordering::Acquire);
   if orig_addr == 0 {
      return;
   }
   let orig: GuildDeleteFn = unsafe { std::mem::transmute(orig_addr) };
   // SAFETY: original trampoline has the handler's void Win64 ABI; the call is
   // the final expression with no droppable locals alive.
   unsafe { orig(guild_id, a2, a3, a4, a5) }
}

// ---------------------------------------------------------------------------
// Startup self-check
// ---------------------------------------------------------------------------

fn pure_selfcheck() -> Result<(), String> {
   let rel32 = [0xE9, 0x10, 0, 0, 0];
   if relay_target(0x1000, &rel32) != Some(0x1015) {
      return Err("relay jmp rel32 decode".to_owned());
   }
   let mut mov_jmp = [0u8; 12];
   mov_jmp[0] = 0x48;
   mov_jmp[1] = 0xB8;
   mov_jmp[2..10].copy_from_slice(&0x0000_7ff6_1234_5678u64.to_le_bytes());
   mov_jmp[10] = 0xFF;
   mov_jmp[11] = 0xE0;
   if relay_target(0x2000, &mov_jmp) != Some(0x0000_7ff6_1234_5678) {
      return Err("relay mov rax+jmp decode".to_owned());
   }
   if parse_options(b"1,1,1,1") != Ok(NativeOptions::default()) {
      return Err("options wire default".to_owned());
   }
   let sample = NativeOptions {
      domain:           false,
      file:             true,
      no_delete_safety: false,
      confirm_modal:    true,
   };
   if parse_options(format_options(sample).as_bytes()) != Ok(sample) {
      return Err("options wire round-trip".to_owned());
   }
   if parse_options(b"1,1,1").is_ok() || parse_options(b"1,1,1,2").is_ok() {
      return Err("options wire rejects malformed input".to_owned());
   }
   let mut none = [0xAAu8; 24];
   // SAFETY: `none` is a 24-byte writable buffer in this frame.
   unsafe {
      ptr::write_bytes(none.as_mut_ptr(), 0, 24);
      ptr::write(none.as_mut_ptr().cast::<i64>(), -1i64);
   }
   if none[..8] != [0xFF; 8] || none[8..].iter().any(|&byte| byte != 0) {
      return Err("None niche layout".to_owned());
   }
   if is_plausible_guild_id(0) || is_plausible_guild_id(1) || !is_plausible_guild_id(1u64 << 22) {
      return Err("guild id plausibility".to_owned());
   }
   if format_delete_command(42) != "DELETE_GUILD\t42" {
      return Err("DELETE_GUILD command format".to_owned());
   }
   Ok(())
}

// ---------------------------------------------------------------------------
// Installation
// ---------------------------------------------------------------------------

fn install(
   api: &Api,
   parts: &'static Parts,
   image: &Image<'_>,
   fingerprint: &str,
) -> Result<(), String> {
   let index = unsafe { Index::from_parts(image, Isa::HOST, parts) }?;
   note(fingerprint);

   // All locators run before any hook: patched prologues break scanners.
   let classifier: Option<ClassifierTarget> = match derive_classifier(&index) {
      Ok(target) => {
         note(&format!(
            "file: derived rva={:#x} size={:#x} anchor={} callers={} host_const={} literal={}",
            rva(target.start),
            target.size,
            target.anchor,
            target.callers,
            target.host_constant,
            target.extension_literal
         ));
         Some(target)
      },
      Err(err) => {
         note(&format!("file: derive MISS {err}"));
         None
      },
   };
   let domain: Option<DomainTarget> =
      match derive_domain(&index, classifier.as_ref().map(|target| target.start)) {
         Ok(target) => {
            note(&format!(
               "domain: derived open_checked_rva={:#x} open_anchor={} loader_rva={:#x} loader_anchor={} slot={:#x} slots={} loader_candidates={} domain_pred_rva={:#x} domain_size={:#x} domain_anchor={} protocol_pred_rva={:#x} protocol_size={:#x}",
               rva(target.open_checked),
               target.open_anchor,
               rva(target.loader),
               target.loader_anchor,
               rva(target.slot),
               target.slots,
               target.loader_candidates,
               rva(target.domain_pred),
               target.domain_size,
               target.domain_anchor,
               rva(target.protocol_pred),
               target.protocol_size
            ));
            Some(target)
         },
         Err(err) => {
            note(&format!("domain: derive MISS {err}"));
            None
         },
      };
   let guild_delete: Option<GuildDeleteTarget> = match derive_guild_delete_handler(&index) {
      Ok(target) => {
         note(&format!(
            "guild_delete: derived rva={:#x} size={:#x} shim_rva={:#x} anchor={}",
            rva(target.start),
            target.size,
            rva(target.shim),
            target.anchor
         ));
         Some(target)
      },
      Err(err) => {
         note(&format!("guild_delete: derive MISS {err}"));
         None
      },
   };

   let mut file_state = "MISS";
   let mut domain_state = "MISS";
   let mut guild_delete_state = "MISS";
   let mut file_rva = 0usize;
   let mut domain_rva = 0usize;
   let mut guild_delete_rva = 0usize;

   if let Some(target) = &classifier {
      file_rva = target.start;
      ORIG_CLASSIFIER.store(0, Ordering::Release);
      match hook_after_relays(
         api,
         target.start,
         detour_classifier as *const () as *mut c_void,
         ORIG_CLASSIFIER.as_ptr().cast::<*mut c_void>(),
      ) {
         Ok((hooked, orig)) => {
            FILE_HOOKED.store(true, Ordering::Relaxed);
            let state = if target.anchor.starts_with("fallback") {
               "WARN"
            } else {
               "PASS"
            };
            file_state = state;
            note(&format!(
               "file: status={state} anchor={} hook=installed target_rva={:#x} orig={:#x}",
               target.anchor,
               rva(hooked),
               rva(orig)
            ));
         },
         Err(err) => {
            file_state = "WARN";
            note(&format!(
               "file: status=WARN anchor={} hook=failed reason={err}",
               target.anchor
            ));
         },
      }
   } else {
      note("file: status=MISS hook=not-installed");
   }

   if let Some(target) = &domain {
      domain_rva = target.domain_pred;
      ORIG_DOMAIN.store(0, Ordering::Release);
      match hook_after_relays(
         api,
         target.domain_pred,
         detour_domain as *const () as *mut c_void,
         ORIG_DOMAIN.as_ptr().cast::<*mut c_void>(),
      ) {
         Ok((hooked, orig)) => {
            DOMAIN_HOOKED.store(true, Ordering::Relaxed);
            let state = if target.open_anchor.starts_with("fallback")
               || target.domain_anchor.starts_with("fallback")
            {
               "WARN"
            } else {
               "PASS"
            };
            domain_state = state;
            note(&format!(
               "domain: status={state} anchor={} open_checked_rva={:#x} loader_rva={:#x} domain_pred_rva={:#x} protocol_pred_rva={:#x} hook=installed target_rva={:#x} orig={:#x}",
               target.domain_anchor,
               rva(target.open_checked),
               rva(target.loader),
               rva(target.domain_pred),
               rva(target.protocol_pred),
               rva(hooked),
               rva(orig)
            ));
         },
         Err(err) => {
            domain_state = "WARN";
            note(&format!(
               "domain: status=WARN anchor={} hook=failed reason={err}",
               target.domain_anchor
            ));
         },
      }
   } else {
      note("domain: status=MISS hook=not-installed");
   }

   if let Some(target) = &guild_delete {
      guild_delete_rva = target.start;
      ORIG_GUILD_DELETE.store(0, Ordering::Release);
      match hook_after_relays(
         api,
         target.start,
         detour_guild_delete as *const () as *mut c_void,
         ORIG_GUILD_DELETE.as_ptr().cast::<*mut c_void>(),
      ) {
         Ok((hooked, orig)) => {
            GUILD_DELETE_HOOKED.store(true, Ordering::Relaxed);
            let state = if target.anchor.starts_with("fallback") {
               "WARN"
            } else {
               "PASS"
            };
            guild_delete_state = state;
            note(&format!(
               "guild_delete: status={state} anchor={} hook=installed target_rva={:#x} shim_rva={:#x} orig={:#x}",
               target.anchor,
               rva(hooked),
               rva(target.shim),
               rva(orig)
            ));
         },
         Err(err) => {
            guild_delete_state = "WARN";
            note(&format!(
               "guild_delete: status=WARN anchor={} hook=failed reason={err}",
               target.anchor
            ));
         },
      }
   } else {
      note("guild_delete: status=MISS hook=not-installed");
   }

   match pure_selfcheck() {
      Ok(()) => note("self-test: PASS relay_jumps=ok options_wire=ok none_layout=ok guild_id=ok command_wire=ok"),
      Err(err) => warn(&format!("self-test: FAIL {err}")),
   }

   *lock(&STATUS) = format!(
      "file={file_state} domain={domain_state} guild_delete={guild_delete_state} file_rva={:#x} domain_rva={:#x} guild_delete_rva={:#x}",
      rva(file_rva),
      rva(domain_rva),
      rva(guild_delete_rva)
   );
   Ok(())
}

fn find_image_for(parts_base: usize) -> Result<Image<'static>, String> {
   let images = unsafe { Image::loaded() };
   if images.is_empty() {
      return Err("no loaded image".to_owned());
   }
   let base_of = |image: &Image<'_>| {
      image
         .segments
         .iter()
         .map(|segment| segment.addr)
         .min()
         .unwrap_or(0)
   };
   let mut images = images;
   if let Some(at) = images.iter().position(|image| base_of(image) == parts_base) {
      return Ok(images.swap_remove(at));
   }
   let names = images
      .iter()
      .map(|image| format!("{}@{:#x}", image.file_name(), base_of(image)))
      .collect::<Vec<_>>()
      .join(", ");
   Err(format!(
      "no loaded image at index base {parts_base:#x} (loaded: {names})"
   ))
}

fn start() -> Result<(), String> {
   if STARTED.swap(true, Ordering::SeqCst) {
      return Ok(());
   }
   let Some(api) = api() else {
      STARTED.store(false, Ordering::SeqCst);
      return Err("no api".to_owned());
   };
   if api.version != ABI_VERSION {
      STARTED.store(false, Ordering::SeqCst);
      return Err(format!("bad api version {}", api.version));
   }
   // Clear the native log for this load; reloads call init again.
   let _ = fs::write(log_path(), "");

   FILE_HOOKED.store(false, Ordering::Relaxed);
   DOMAIN_HOOKED.store(false, Ordering::Relaxed);
   GUILD_DELETE_HOOKED.store(false, Ordering::Relaxed);
   ORIG_CLASSIFIER.store(0, Ordering::Release);
   ORIG_DOMAIN.store(0, Ordering::Release);
   ORIG_GUILD_DELETE.store(0, Ordering::Release);
   FILE_HITS.store(0, Ordering::Relaxed);
   DOMAIN_HITS.store(0, Ordering::Relaxed);
   GUILD_DELETE_HITS.store(0, Ordering::Relaxed);
   FILE_FIRED_ON.store(false, Ordering::Relaxed);
   FILE_FIRED_OFF.store(false, Ordering::Relaxed);
   DOMAIN_FIRED_ON.store(false, Ordering::Relaxed);
   DOMAIN_FIRED_OFF.store(false, Ordering::Relaxed);
   GUILD_DELETE_FIRED_ON.store(false, Ordering::Relaxed);
   GUILD_DELETE_FIRED_OFF.store(false, Ordering::Relaxed);
   GUILD_DELETE_ENQUEUED.store(false, Ordering::Relaxed);
   GUILD_DELETE_REJECTED.store(false, Ordering::Relaxed);
   lock(&COMMANDS).clear();
   *lock(&STATUS) = String::new();

   // SAFETY: Sunbird's index takes its context and keeps the parts alive.
   let parts_ptr = unsafe { (api.index)(api.context) };
   if parts_ptr.is_null() {
      STARTED.store(false, Ordering::SeqCst);
      return Err("index returned null".to_owned());
   }
   // SAFETY: Sunbird keeps the shared index alive for the process.
   let parts = unsafe { &*parts_ptr.cast::<Parts>() };
   let image = find_image_for(parts.base).map_err(|err| {
      STARTED.store(false, Ordering::SeqCst);
      err
   })?;
   let image_base = image
      .segments
      .iter()
      .map(|segment| segment.addr)
      .min()
      .unwrap_or(0);
   let image_end = image
      .segments
      .iter()
      .map(|segment| segment.addr.saturating_add(segment.bytes.len()))
      .max()
      .unwrap_or(image_base);
   let module_base = parts.base.wrapping_sub(0x1000);
   if module_base & 0xFFF != 0 {
      STARTED.store(false, Ordering::SeqCst);
      return Err(format!(
         "unexpected parts.base alignment {:#x}",
         parts.base
      ));
   }
   MODULE_BASE.store(module_base, Ordering::Relaxed);
   let image_path = image.path.clone();
   let image_name = image.file_name().to_owned();
   let version =
      version_info::file_version(&image_path).unwrap_or_else(|| "unknown".to_owned());
   let (code_hash, hashed_bytes) = code_fingerprint(&image);
   let fingerprint = format!(
      "fingerprint: api=v{} sunbird={} file={} path={} version={} image_base={:#x} image_end={:#x} image_size={:#x} parts_base={:#x} module_base={:#x} code_fnv1a64={code_hash:#018x} hashed_bytes={hashed_bytes:#x} platform={}",
      api.version,
      host_version(&api),
      image_name,
      image_path,
      version,
      image_base,
      image_end,
      image_end.saturating_sub(image_base),
      parts.base,
      module_base,
      std::env::consts::OS
   );

   match install(&api, parts, &image, &fingerprint) {
      Ok(()) => Ok(()),
      Err(err) => {
         STARTED.store(false, Ordering::SeqCst);
         Err(err)
      },
   }
}

fn with_api(api: *const Api, f: impl FnOnce() -> Result<(), String>) -> i32 {
   if !api.is_null() {
      // SAFETY: Sunbird passes a live Api for the call; it is copied.
      let copy = unsafe { *api };
      *lock(&API) = Some(copy);
   }
   match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
      Ok(Ok(())) => 0,
      Ok(Err(err)) => {
         note(&format!("error: {err}"));
         1
      },
      Err(_) => {
         warn("error: init panicked");
         1
      },
   }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sunbird_native_init(api: *const Api) -> i32 {
   if !api.is_null() {
      // SAFETY: Sunbird passes a live Api; it is copied.
      let copy = unsafe { *api };
      *lock(&API) = Some(copy);
      let _ = fs::write(log_path(), "");
   }
   with_api(api, start)
}

#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
   // Sunbird removes the hooks right after this returns. Keep ORIG slots
   // intact so an in-flight detour still calls the real function.
   STARTED.store(false, Ordering::SeqCst);
   let _ = std::panic::catch_unwind(|| {
      note("unloaded");
   });
}

// ---------------------------------------------------------------------------
// WASM bridge exports (Sunbird `Call` ABI)
// ---------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub unsafe extern "C" fn always_trust_set_options(
   arg: *const u8,
   len: usize,
   reply: Reply,
   slot: *mut c_void,
) {
   let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      if arg.is_null() || len == 0 || len > 256 {
         return Err("empty or oversized options wire".to_owned());
      }
      // SAFETY: the host passes `len` readable bytes at `arg`.
      let bytes = unsafe { std::slice::from_raw_parts(arg, len) };
      let parsed = parse_options(bytes)?;
      let previous = current_options();
      store_options(parsed);
      if previous != parsed || !OPTIONS_SEEN.swap(true, Ordering::Relaxed) {
         note(&format!(
            "options: domain={} file={} noDeleteSafety={} confirmModal={}",
            parsed.domain, parsed.file, parsed.no_delete_safety, parsed.confirm_modal
         ));
      }
      Ok(())
   }));
   let text = match outcome {
      Ok(Ok(())) => "ok".to_owned(),
      Ok(Err(err)) => {
         warn(&format!("options rejected: {err}"));
         format!("err: {err}")
      },
      Err(_) => "err: panic".to_owned(),
   };
   // SAFETY: forwards the host reply callback; text stays alive across it.
   unsafe { reply(slot, text.as_ptr(), text.len()) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn always_trust_poll(
   _arg: *const u8,
   _len: usize,
   reply: Reply,
   slot: *mut c_void,
) {
   let text = std::panic::catch_unwind(drain_commands).unwrap_or_default();
   // SAFETY: forwards the host reply callback; text stays alive across it.
   unsafe { reply(slot, text.as_ptr(), text.len()) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn always_trust_status(
   _arg: *const u8,
   _len: usize,
   reply: Reply,
   slot: *mut c_void,
) {
   let text = std::panic::catch_unwind(|| {
      let status = lock(&STATUS).clone();
      let options = format_options(current_options());
      format!(
         "{status} file_hook={} domain_hook={} guild_delete_hook={} file_hits={} domain_hits={} guild_delete_hits={} guild_delete_enqueued={} options={options}",
         u8::from(FILE_HOOKED.load(Ordering::Relaxed)),
         u8::from(DOMAIN_HOOKED.load(Ordering::Relaxed)),
         u8::from(GUILD_DELETE_HOOKED.load(Ordering::Relaxed)),
         FILE_HITS.load(Ordering::Relaxed),
         DOMAIN_HITS.load(Ordering::Relaxed),
         GUILD_DELETE_HITS.load(Ordering::Relaxed),
         u8::from(GUILD_DELETE_ENQUEUED.load(Ordering::Relaxed))
      )
   })
   .unwrap_or_default();
   // SAFETY: forwards the host reply callback; text stays alive across it.
   unsafe { reply(slot, text.as_ptr(), text.len()) };
}

#[cfg(test)]
mod tests {
   use super::*;
   use std::sync::atomic::AtomicUsize as TestAtomicUsize;

   #[test]
   fn pure_helpers_pass_selfcheck() {
      pure_selfcheck().unwrap();
   }

   #[test]
   fn follows_relay_jump_encodings() {
      let rel32 = [0xE9, 0x10, 0, 0, 0];
      assert_eq!(relay_target(0x1000, &rel32), Some(0x1015));

      let mut mov_jmp = [0u8; 12];
      mov_jmp[0] = 0x48;
      mov_jmp[1] = 0xB8;
      mov_jmp[2..10].copy_from_slice(&0x0000_7ff6_1234_5678u64.to_le_bytes());
      mov_jmp[10] = 0xFF;
      mov_jmp[11] = 0xE0;
      assert_eq!(
         relay_target(0x2000, &mov_jmp),
         Some(0x0000_7ff6_1234_5678)
      );

      static SLOT: TestAtomicUsize = TestAtomicUsize::new(0x0000_7ff9_8765_4321);
      let slot = (&raw const SLOT as usize) - 0x20;
      let ip = slot - 6;
      let disp = 0x20i32.to_le_bytes();
      let jmp_indirect = [0xFF, 0x25, disp[0], disp[1], disp[2], disp[3]];
      assert_eq!(
         relay_target(ip, &jmp_indirect),
         Some(SLOT.load(Ordering::Relaxed))
      );

      assert_eq!(relay_target(0x3000, &[0x90; 16]), None);
   }

   #[test]
   fn guild_delete_queue_protocol() {
      lock(&COMMANDS).clear();
      assert!(!is_plausible_guild_id(0));
      assert!(!is_plausible_guild_id(1));
      let id = 1_234_567_890_123_456_789u64;
      assert!(is_plausible_guild_id(id));
      assert_eq!(format_delete_command(id), format!("DELETE_GUILD\t{id}"));
      enqueue_command(format_delete_command(id));
      enqueue_command(format_delete_command(id + 1));
      let drained = drain_commands();
      assert_eq!(drained, format!("DELETE_GUILD\t{id}\nDELETE_GUILD\t{}", id + 1));
      assert!(drain_commands().is_empty());
   }

   #[test]
   fn options_defaults_and_roundtrip() {
      let defaults = NativeOptions::default();
      assert!(defaults.domain && defaults.file && defaults.no_delete_safety && defaults.confirm_modal);
      let c_off = NativeOptions {
         domain: false,
         file: false,
         no_delete_safety: true,
         confirm_modal: false,
      };
      assert_eq!(parse_options(format_options(c_off).as_bytes()), Ok(c_off));
      assert!(parse_options(b"0,0,1").is_err());
      assert!(parse_options(b"0,0,0,0").unwrap().no_delete_safety == false);
   }
}
