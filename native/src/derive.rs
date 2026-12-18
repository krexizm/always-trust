//! Runtime derivation of AlwaysTrust's hook targets.
//!
//! Every address is derived from the loaded image's own metadata (panic
//! locations, stored `&str` slots, call graph and code shape). No RVA or field
//! offset from one build is shipped; a build that no longer matches fails its
//! validation, logs which anchor missed, and disables only that feature.

use std::collections::BTreeSet;

use phoenix_sigs::index::{
   Func,
   Index,
};

pub const CLASSIFIER_SOURCE_SUFFIX: &str = "markup/src/suspicious_download.rs";
pub const MASKED_LINKS_SOURCE_SUFFIX: &str = "ops-chat/src/masked_links.rs";
pub const TRUSTED_PREF_KEY: &str = "libdiscord.masked_link.trusted";
pub const GUILD_DELETE_SOURCE_SUFFIX: &str =
   "discord-desktop-guild-settings/src/nav/settings/guild/delete_guild.rs";
pub const GUILD_DELETE_LITERAL: &[u8] = b"delete_guild::DeleteGuildModal";
pub const GUILD_DELETE_PAGE_LITERAL: &[u8] = b"gs-delete-server";

const CLASSIFIER_MIN_SIZE: usize = 0x400;
const CLASSIFIER_MAX_SIZE: usize = 0x900;
const OPEN_CHECKED_MIN_SIZE: usize = 0x800;
const OPEN_CHECKED_MAX_SIZE: usize = 0x1400;
const PREDICATE_MIN_SIZE: usize = 0x60;
const PREDICATE_MAX_SIZE: usize = 0x180;
const GUILD_DELETE_MIN_SIZE: usize = 0x200;
const GUILD_DELETE_MAX_SIZE: usize = 0x400;
const GUILD_DELETE_SHIM_MIN_SIZE: usize = 0x40;
const GUILD_DELETE_SHIM_MAX_SIZE: usize = 0x140;
const GUILD_DELETE_BUTTON_MIN_SIZE: usize = 0x80;
const GUILD_DELETE_BUTTON_MAX_SIZE: usize = 0x200;

#[derive(Clone, Debug)]
pub struct ClassifierTarget {
   pub start:             usize,
   pub anchor:            &'static str,
   pub size:              usize,
   pub callers:           usize,
   pub host_constant:     bool,
   pub extension_literal: bool,
}

#[derive(Clone, Debug)]
pub struct DomainTarget {
   pub open_checked:      usize,
   pub open_anchor:       &'static str,
   pub loader:            usize,
   pub loader_anchor:     &'static str,
   pub slot:              usize,
   pub slots:             usize,
   pub loader_candidates: usize,
   pub domain_pred:       usize,
   pub domain_anchor:     &'static str,
   pub domain_size:       usize,
   pub protocol_pred:     usize,
   pub protocol_size:     usize,
}

#[derive(Clone, Debug)]
pub struct GuildDeleteTarget {
   pub start:  usize,
   pub anchor: &'static str,
   pub size:   usize,
   pub shim:   usize,
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
   if needle.is_empty() || needle.len() > haystack.len() {
      return None;
   }
   haystack.windows(needle.len()).position(|window| window == needle)
}

fn contains_seq(haystack: &[u8], needle: &[u8]) -> bool {
   find_bytes(haystack, needle).is_some()
}

fn ends_with_ret(ix: &Index<'_>, func: Func<'_>) -> bool {
   func.end > func.start
      && ix
         .image
         .read(func.end - 1, 1)
         .is_some_and(|bytes| bytes == [0xC3])
}

fn contains_call(_ix: &Index<'_>, func: Func<'_>, target: usize) -> bool {
   func.calls().contains(&target)
}

/// Direct callees that the index knows as functions, deduplicated.
fn callees_of(ix: &Index<'_>, start: usize) -> Vec<(usize, usize)> {
   let Ok(func) = ix.func(start) else {
      return Vec::new();
   };
   let mut calls = func.calls();
   calls.sort_unstable();
   calls.dedup();
   calls
      .into_iter()
      .filter_map(|callee| ix.function(callee).map(|f| (f.start, f.end)))
      .collect()
}

fn callers_of(ix: &Index<'_>, start: usize) -> Vec<(usize, usize)> {
   ix.funcs(ix.call_sites(start))
      .into_iter()
      .map(|func| (func.start, func.end))
      .collect()
}

fn is_open_checked_shape(ix: &Index<'_>, start: usize, end: usize) -> bool {
   let size = end.saturating_sub(start);
   if !(OPEN_CHECKED_MIN_SIZE..=OPEN_CHECKED_MAX_SIZE).contains(&size) {
      return false;
   }
   callees_of(ix, start).len() >= 8
}

fn has_standard_prologue(bytes: &[u8]) -> bool {
   let Some(&first) = bytes.first() else {
      return false;
   };
   let pushes = matches!(first, 0x50..=0x57 | 0x40 | 0x41);
   let head = &bytes[..bytes.len().min(48)];
   let sub_rsp = contains_seq(head, &[0x48, 0x81, 0xEC])
      || contains_seq(head, &[0x48, 0x83, 0xEC]);
   pushes && sub_rsp
}

fn has_sret_return(bytes: &[u8]) -> bool {
   let tail = &bytes[bytes.len().saturating_sub(64)..];
   // `mov rax, r64` (REX.W 89 /r with ModRM mod=11): the sret pointer returned
   // in RAX.
   tail.windows(3).any(|window| {
      window[0] == 0x48
         && window[1] == 0x89
         && window[2] >= 0xC0
         && window[2] <= 0xF8
         && window[2] & 0x07 == 0
   })
}

fn validate_classifier(
   ix: &Index<'_>,
   func: Func<'_>,
   anchor: &'static str,
) -> Result<ClassifierTarget, String> {
   if !ix.image.is_code(func.start) {
      return Err(format!("{:#x} is not executable code", func.start));
   }
   let size = func.size();
   if !(CLASSIFIER_MIN_SIZE..=CLASSIFIER_MAX_SIZE).contains(&size) {
      return Err(format!(
         "size {size:#x} outside {CLASSIFIER_MIN_SIZE:#x}..{CLASSIFIER_MAX_SIZE:#x}"
      ));
   }
   let bytes = ix
      .image
      .read(func.start, size)
      .ok_or_else(|| "classifier bytes unreadable".to_owned())?;
   if bytes.last() != Some(&0xC3) {
      return Err("does not end with ret".to_owned());
   }
   if !has_standard_prologue(bytes) {
      return Err("prologue lacks push/sub rsp shape".to_owned());
   }
   if !has_sret_return(bytes) {
      return Err("tail lacks sret return in rax".to_owned());
   }
   let host_constant = contains_seq(bytes, b"bitbucket")
      || contains_seq(bytes, b"github.c")
      || contains_seq(bytes, b"gitlab.c");
   let extension_literal = func.loads().into_iter().any(|target| {
      ix.image.read(target, 64).is_some_and(|data| {
         [b"/download".as_slice(), b"archive/refs/", b"/i/raw/i/", b"/user-attachments", b"7zade"]
            .iter()
            .any(|needle| contains_seq(data, needle))
      })
   });
   if !host_constant && !extension_literal {
      return Err("no inline host constant or extension literal load".to_owned());
   }
   let callers = callers_of(ix, func.start);
   let open_shaped = callers
      .iter()
      .any(|&(start, end)| is_open_checked_shape(ix, start, end));
   if callers.len() < 3 && !open_shaped {
      return Err(format!(
         "only {} callers and none open_checked-shaped",
         callers.len()
      ));
   }
   Ok(ClassifierTarget {
      start: func.start,
      anchor,
      size,
      callers: callers.len(),
      host_constant,
      extension_literal,
   })
}

/// Feature B classifier: `libdiscord/crates/markup/src/suspicious_download.rs`.
pub fn derive_classifier(ix: &Index<'_>) -> Result<ClassifierTarget, String> {
   let mut reasons = Vec::new();

   // Primary: unique function carrying the suspicious_download.rs panic location.
   let source = ix.source(CLASSIFIER_SOURCE_SUFFIX);
   let spans = source
      .into_iter()
      .map(|func| (func.start, func.end))
      .collect::<Vec<_>>();
   if spans.len() == 1 {
      match ix.func(spans[0].0) {
         Ok(func) => match validate_classifier(ix, func, "source:markup/src/suspicious_download.rs") {
            Ok(target) => return Ok(target),
            Err(err) => reasons.push(format!("source function invalid: {err}")),
         },
         Err(err) => reasons.push(format!("source function lookup failed: {err}")),
      }
   } else {
      reasons.push(format!(
         "source matched {} functions, expected 1",
         spans.len()
      ));
   }

   // Fallback 1: walk panic locations whose path ends in suspicious_download.rs.
   let mut located = BTreeSet::new();
   for location in ix.locations() {
      let path = ix.str_of(location.file);
      if path.replace('\\', "/").ends_with("suspicious_download.rs") {
         for (site, _) in ix.loads_of(location.file.slot..location.file.slot + 1) {
            if let Some(func) = ix.function(site) {
               located.insert(func.start);
            }
         }
      }
   }
   let mut valid = Vec::new();
   for start in &located {
      if let Ok(func) = ix.func(*start)
         && let Ok(target) =
            validate_classifier(ix, func, "fallback:locations(suspicious_download.rs)")
      {
         valid.push(target);
      }
   }
   match valid.len() {
      1 => return Ok(valid.remove(0)),
      0 => reasons.push(format!(
         "locations fallback had {} candidate(s), 0 validated",
         located.len()
      )),
      count => reasons.push(format!(
         "locations fallback ambiguous: {count} validated candidates"
      )),
   }

   // Fallback 2: inline `movabs rax, "bitbucket"` immediate scan.
   const BITBUCKET_IMM: [u8; 11] = [
      0x48, 0xB8, b'b', b'i', b't', b'b', b'u', b'c', b'k', b'e', b't',
   ];
   let mut scanned = BTreeSet::new();
   for segment in ix.image.segments.iter().filter(|segment| segment.executable) {
      let bytes = segment.bytes.as_ref();
      let mut at = 0usize;
      while let Some(found) = find_bytes(&bytes[at..], &BITBUCKET_IMM) {
         let addr = segment.addr + at + found;
         if let Some(func) = ix.function(addr) {
            scanned.insert(func.start);
         }
         at += found + 1;
      }
   }
   let mut valid = Vec::new();
   for start in &scanned {
      if let Ok(func) = ix.func(*start)
         && let Ok(target) = validate_classifier(ix, func, "fallback:inline(bitbucket_imm)")
      {
         valid.push(target);
      }
   }
   match valid.len() {
      1 => Ok(valid.remove(0)),
      0 => {
         reasons.push(format!(
            "inline bitbucket fallback had {} candidate(s), 0 validated",
            scanned.len()
         ));
         Err(format!("classifier anchor miss: {}", reasons.join("; ")))
      },
      count => {
         reasons.push(format!(
            "inline bitbucket fallback ambiguous: {count} validated candidates"
         ));
         Err(format!("classifier anchor miss: {}", reasons.join("; ")))
      },
   }
}

/// Whether `func` ends like a `fn(...) -> bool`: a ret and a byte/AL result
/// move or setcc in the last 64 bytes. The two trust predicates return a
/// helper's bool through `mov eax, ebx` (`89 d8`).
fn returns_bool_shape(ix: &Index<'_>, func: Func<'_>) -> bool {
   let Some(bytes) = ix.image.read(func.start, func.size()) else {
      return false;
   };
   if bytes.last() != Some(&0xC3) {
      return false;
   }
   let tail = &bytes[bytes.len().saturating_sub(64)..];
   let setcc_al = tail
      .windows(3)
      .any(|window| window[0] == 0x0F && (0x90..=0x9F).contains(&window[1]) && window[2] == 0xC0);
   let mov_eax_ebx = contains_seq(tail, &[0x89, 0xD8]);
   let mov_al_bl = contains_seq(tail, &[0x8A, 0xC3]) || contains_seq(tail, &[0x88, 0xD8]);
   let movzx_eax_al = contains_seq(tail, &[0x0F, 0xB6, 0xC0]);
   setcc_al || mov_eax_ebx || mov_al_bl || movzx_eax_al
}

fn shaped_predicate(ix: &Index<'_>, start: usize, loader: usize) -> bool {
   let Ok(func) = ix.func(start) else {
      return false;
   };
   let size = func.size();
   (PREDICATE_MIN_SIZE..=PREDICATE_MAX_SIZE).contains(&size)
      && ix.image.is_code(func.start)
      && ends_with_ret(ix, func)
      && contains_call(ix, func, loader)
      && returns_bool_shape(ix, func)
}

/// Domain predicate shape: while loading the trusted list it also calls a
/// host allowlist adapter that itself reaches both a host/URL parser-sized
/// helper and a larger suffix/list compare helper. The protocol predicate's
/// helpers do not have that two-tier shape.
fn has_allowlist_adapter_shape(ix: &Index<'_>, start: usize) -> bool {
   callees_of(ix, start).into_iter().any(|(adapter, end)| {
      let size = end.saturating_sub(adapter);
      if !(0x60..=0x1E0).contains(&size) {
         return false;
      }
      let subs = callees_of(ix, adapter);
      if subs.len() < 2 {
         return false;
      }
      let has_big = subs
         .iter()
         .any(|&(start, end)| end.saturating_sub(start) >= 0x200);
      let has_mid = subs.iter().any(|&(start, end)| {
         let size = end.saturating_sub(start);
         (0x100..0x200).contains(&size)
      });
      has_big && has_mid
   })
}

fn validate_predicate(
   ix: &Index<'_>,
   start: usize,
   loader: usize,
   open_checked: usize,
   require_allowlist: bool,
) -> Result<usize, String> {
   let func = ix
      .func(start)
      .map_err(|err| format!("predicate {start:#x} lookup: {err}"))?;
   let size = func.size();
   if !(PREDICATE_MIN_SIZE..=PREDICATE_MAX_SIZE).contains(&size) {
      return Err(format!(
         "predicate {start:#x} size {size:#x} outside {PREDICATE_MIN_SIZE:#x}..{PREDICATE_MAX_SIZE:#x}"
      ));
   }
   if !ix.image.is_code(func.start) {
      return Err(format!("predicate {start:#x} is not executable code"));
   }
   if !ends_with_ret(ix, func) {
      return Err(format!("predicate {start:#x} does not end with ret"));
   }
   if !contains_call(ix, func, loader) {
      return Err(format!("predicate {start:#x} does not call loader"));
   }
   let open_callees = callees_of(ix, open_checked);
   if !open_callees.iter().any(|&(callee, _)| callee == start) {
      return Err(format!(
         "predicate {start:#x} is not a direct callee of open_checked"
      ));
   }
   if !returns_bool_shape(ix, func) {
      return Err(format!("predicate {start:#x} lacks bool-return shape"));
   }
   if require_allowlist && !has_allowlist_adapter_shape(ix, start) {
      return Err(format!(
         "predicate {start:#x} lacks allowlist-adapter shape"
      ));
   }
   Ok(size)
}

/// Feature A domain trust predicate via the shared classifier, masked links
/// source, stored trusted-pref key, its loader, and the loader's two
/// bool-returning predicate callers.
pub fn derive_domain(
   ix: &Index<'_>,
   classifier: Option<usize>,
) -> Result<DomainTarget, String> {
   let mut reasons = Vec::new();

   // The masked_links.rs source functions, used for open_checked and as
   // evidence in the structural fallback.
   let source_spans = ix
      .source(MASKED_LINKS_SOURCE_SUFFIX)
      .into_iter()
      .map(|func| (func.start, func.end))
      .collect::<Vec<_>>();

   let mut open_source_candidates = Vec::new();
   for &(start, end) in &source_spans {
      let size = end.saturating_sub(start);
      if !(OPEN_CHECKED_MIN_SIZE..=OPEN_CHECKED_MAX_SIZE).contains(&size) {
         continue;
      }
      if callees_of(ix, start).len() < 8 {
         continue;
      }
      if let Some(classifier) = classifier {
         let Ok(func) = ix.func(start) else {
            continue;
         };
         if !contains_call(ix, func, classifier) {
            continue;
         }
      }
      open_source_candidates.push((start, end));
   }
   let mut open_checked: Option<(usize, &'static str)> = match open_source_candidates.as_slice() {
      [(start, _)] => Some((*start, "source:ops-chat/src/masked_links.rs+calls_classifier")),
      [] => {
         reasons.push("open_checked source anchor matched 0 functions".to_owned());
         None
      },
      many => {
         reasons.push(format!(
            "open_checked source anchor ambiguous: {} candidates",
            many.len()
         ));
         None
      },
   };

   // Stored &str slot(s) holding the trusted-list pref key exactly.
   let needle_len = TRUSTED_PREF_KEY.len();
   let slots = ix
      .strs()
      .iter()
      .copied()
      .filter(|slot| slot.len == needle_len && ix.str_of(*slot) == TRUSTED_PREF_KEY)
      .collect::<Vec<_>>();
   if slots.is_empty() {
      return Err(format!(
         "domain anchor miss: no stored &str slot for {TRUSTED_PREF_KEY:?}; {}",
         reasons.join("; ")
      ));
   }
   let mut loaders = BTreeSet::new();
   for slot in &slots {
      for func in ix.loaders(slot.slot..slot.slot + 1) {
         loaders.insert(func.start);
      }
   }
   if loaders.is_empty() {
      return Err(format!(
         "domain anchor miss: stored slots found but no loader for {TRUSTED_PREF_KEY:?}"
      ));
   }
   let loader_candidate_count = loaders.len();

   // Predicate helpers for each loader candidate.
   let shaped_for = |loader: usize, open: Option<usize>| -> Vec<(usize, usize)> {
      let mut shaped = Vec::new();
      for (start, end) in callers_of(ix, loader) {
         if !shaped_predicate(ix, start, loader) {
            continue;
         }
         if let Some(open) = open {
            let open_callees = callees_of(ix, open);
            if !open_callees.iter().any(|&(callee, _)| callee == start) {
               continue;
            }
         }
         shaped.push((start, end));
      }
      shaped.sort_unstable_by(|a, b| b.1.saturating_sub(b.0).cmp(&a.1.saturating_sub(a.0)));
      shaped
   };

   // When the masked_links source anchor missed, recover open_checked from the
   // shared caller of two shaped predicate callers of one loader, requiring
   // open_checked shape and classifier/source evidence.
   if open_checked.is_none() {
      let mut recovered = Vec::new();
      for &loader in &loaders {
         let shaped = shaped_for(loader, None);
         if shaped.len() < 2 {
            continue;
         }
         for i in 0..shaped.len() {
            for j in i + 1..shaped.len() {
               let left = callers_of(ix, shaped[i].0)
                  .into_iter()
                  .map(|span| span.0)
                  .collect::<BTreeSet<_>>();
               for (candidate, end) in callers_of(ix, shaped[j].0) {
                  if !left.contains(&candidate) {
                     continue;
                  }
                  if !is_open_checked_shape(ix, candidate, end) {
                     continue;
                  }
                  let calls_classifier = classifier.is_some_and(|classifier| {
                     ix.func(candidate)
                        .is_ok_and(|func| contains_call(ix, func, classifier))
                  });
                  let in_source = source_spans.iter().any(|&(start, _)| start == candidate);
                  if calls_classifier || (classifier.is_none() && in_source) {
                     recovered.push((loader, candidate));
                  }
               }
            }
         }
      }
      recovered.sort_unstable();
      recovered.dedup();
      match recovered.as_slice() {
         [(loader, candidate)] => {
            let _ = loader;
            open_checked = Some((
               *candidate,
               "fallback:loader->bool_callers->common_caller+calls_classifier",
            ));
            reasons.push(format!(
               "open_checked recovered structurally at {candidate:#x}"
            ));
         },
         [] => {
            reasons.push("open_checked structural fallback found no common caller".to_owned());
            return Err(format!("domain anchor miss: {}", reasons.join("; ")));
         },
         many => {
            reasons.push(format!(
               "open_checked structural fallback ambiguous: {} candidates",
               many.len()
            ));
            return Err(format!("domain anchor miss: {}", reasons.join("; ")));
         },
      }
   }

   let (open_start, open_anchor) = open_checked.unwrap_or((0, ""));
   let mut candidates = Vec::new();
   for &loader in &loaders {
      let shaped = shaped_for(loader, Some(open_start));
      if shaped.len() < 2 {
         continue;
      }
      let Ok(domain_func) = ix.func(shaped[0].0) else {
         continue;
      };
      let _ = domain_func;
      if !has_allowlist_adapter_shape(ix, shaped[0].0) {
         continue;
      }
      candidates.push((loader, shaped));
   }
   let (loader, shaped) = match candidates.len() {
      1 => candidates.remove(0),
      0 => {
         return Err(format!(
            "domain anchor miss: no unique loader with two bool predicates and allowlist-adapter shape \
             (loaders={loader_candidate_count}, {})",
            reasons.join("; ")
         ));
      },
      count => {
         return Err(format!(
            "domain anchor miss: {count} loader candidates matched (ambiguous)"
         ));
      },
   };
   if shaped.len() > 2 {
      reasons.push(format!(
         "loader has {} shaped direct callers; using largest two",
         shaped.len()
      ));
   }
   let domain_pred = shaped[0].0;
   let protocol_pred = shaped[1].0;
   let domain_size = validate_predicate(ix, domain_pred, loader, open_start, true)
      .map_err(|err| format!("domain predicate validation failed: {err}"))?;
   let protocol_size = validate_predicate(ix, protocol_pred, loader, open_start, false)
      .map_err(|err| format!("protocol predicate validation failed: {err}"))?;
   if domain_size == protocol_size {
      return Err("domain anchor miss: predicate sizes tie (ambiguous)".to_owned());
   }

   let used_slot = slots
      .iter()
      .find(|slot| {
         ix.loaders(slot.slot..slot.slot + 1)
            .into_iter()
            .any(|func| func.start == loader)
      })
      .map_or(slots[0].slot, |slot| slot.slot);
   Ok(DomainTarget {
      open_checked: open_start,
      open_anchor,
      loader,
      loader_anchor: "strs:libdiscord.masked_link.trusted",
      slot: used_slot,
      slots: slots.len(),
      loader_candidates: loader_candidate_count,
      domain_pred,
      domain_anchor: if open_anchor.starts_with("fallback") {
         "fallback:larger_bool_caller(allowlist_adapter)"
      } else {
         "larger_bool_caller_of_loader(allowlist_adapter)"
      },
      domain_size,
      protocol_pred,
      protocol_size,
   })
}

fn is_data_address(ix: &Index<'_>, addr: usize) -> bool {
   ix.image.segments.iter().any(|segment| {
      if segment.executable {
         return false;
      }
      let start = segment.addr;
      let end = start.saturating_add(segment.bytes.len());
      addr >= start && addr.saturating_add(0x38) <= end
   })
}

fn validate_guild_delete_handler(
   ix: &Index<'_>,
   func: Func<'_>,
   source_spans: &[(usize, usize)],
   anchor: &'static str,
) -> Result<GuildDeleteTarget, String> {
   if !ix.image.is_code(func.start) {
      return Err(format!("{:#x} is not executable code", func.start));
   }
   let size = func.size();
   if !(GUILD_DELETE_MIN_SIZE..=GUILD_DELETE_MAX_SIZE).contains(&size) {
      return Err(format!(
         "size {size:#x} outside {GUILD_DELETE_MIN_SIZE:#x}..{GUILD_DELETE_MAX_SIZE:#x}"
      ));
   }
   let Some(bytes) = ix.image.read(func.start, size) else {
      return Err("handler bytes unreadable".to_owned());
   };
   // The handler returns through its early-exit `ret` and ends in `ud2` after
   // its noreturn panic path; accept either terminal shape.
   let ends_ret = bytes.last() == Some(&0xC3);
   let ends_ud2 = bytes.ends_with(&[0x0F, 0x0B]);
   if !ends_ret && !ends_ud2 {
      return Err("does not end with ret or ud2".to_owned());
   }
   if !has_standard_prologue(bytes) {
      return Err("prologue lacks push/sub rsp shape".to_owned());
   }
   if callees_of(ix, func.start).len() < 4 {
      return Err("call shape has fewer than 4 known callees".to_owned());
   }
   let callers = callers_of(ix, func.start);
   let (shim, shim_end) = match callers.as_slice() {
      [only] => *only,
      [] => return Err("has no direct caller (expected closure shim)".to_owned()),
      many => {
         return Err(format!(
            "has {} direct callers (expected one closure shim)",
            many.len()
         ));
      },
   };
   let shim_size = shim_end.saturating_sub(shim);
   if !(GUILD_DELETE_SHIM_MIN_SIZE..=GUILD_DELETE_SHIM_MAX_SIZE).contains(&shim_size) {
      return Err(format!(
         "caller shim size {shim_size:#x} outside {GUILD_DELETE_SHIM_MIN_SIZE:#x}..{GUILD_DELETE_SHIM_MAX_SIZE:#x}"
      ));
   }
   if !source_spans.iter().any(|&(start, _)| start == func.start) {
      return Err("not a delete_guild.rs source function".to_owned());
   }
   Ok(GuildDeleteTarget {
      start: func.start,
      anchor,
      size,
      shim,
   })
}

/// Structural fallback: `gs-delete-server` page builder -> its unique small
/// button-outliner callee -> RIP-relative closure vtable (`size = 0x28`,
/// `align = 8`, call slots equal) -> closure call shim -> unique callee in
/// `delete_guild.rs` passing handler validation.
fn derive_guild_delete_fallback(
   ix: &Index<'_>,
   source_spans: &[(usize, usize)],
) -> Result<GuildDeleteTarget, String> {
   let page = ix
      .literal(GUILD_DELETE_PAGE_LITERAL)
      .one("gs-delete-server page")?;
   let mut found = std::collections::BTreeMap::<usize, GuildDeleteTarget>::new();
   let mut rejected = Vec::new();
   for (button, button_end) in callees_of(ix, page.start) {
      let button_size = button_end.saturating_sub(button);
      if !(GUILD_DELETE_BUTTON_MIN_SIZE..=GUILD_DELETE_BUTTON_MAX_SIZE).contains(&button_size) {
         continue;
      }
      let callers = callers_of(ix, button);
      if callers.len() != 1 || callers[0].0 != page.start {
         continue;
      }
      let Ok(button_func) = ix.func(button) else {
         continue;
      };
      for vtable in button_func.loads() {
         if !is_data_address(ix, vtable) {
            continue;
         }
         let Some(data) = ix.image.read(vtable, 0x38) else {
            continue;
         };
         let word = |at: usize| -> usize {
            data.get(at..at + 8)
               .and_then(|raw| <[u8; 8]>::try_from(raw).ok())
               .map_or(0, |raw| u64::from_le_bytes(raw) as usize)
         };
         // Rc<dyn Fn> vtable: drop, payload size 0x28, align 8, call_once,
         // call_mut, call, extra. The button's closure carries the guild id as
         // its last qword, so the payload is 0x28 bytes.
         if word(8) != 0x28 || word(16) != 8 {
            continue;
         }
         let call_mut = word(32);
         let call = word(40);
         if call_mut == 0 || call_mut != call {
            continue;
         }
         let Ok(shim) = ix.func(call_mut) else {
            continue;
         };
         let shim_size = shim.size();
         if !(GUILD_DELETE_SHIM_MIN_SIZE..=GUILD_DELETE_SHIM_MAX_SIZE).contains(&shim_size)
            || !ix.image.is_code(shim.start)
            || !ends_with_ret(ix, shim)
         {
            continue;
         }
         for (handler_start, _) in callees_of(ix, shim.start) {
            if !source_spans.iter().any(|&(start, _)| start == handler_start) {
               continue;
            }
            let Ok(handler) = ix.func(handler_start) else {
               continue;
            };
            match validate_guild_delete_handler(
               ix,
               handler,
               source_spans,
               "fallback:page->button_helper->closure_vtable->shim",
            ) {
               Ok(target) => {
                  found.insert(target.start, target);
               },
               Err(err) => rejected.push(format!("candidate {handler_start:#x}: {err}")),
            }
         }
      }
   }
   match found.len() {
      1 => found
         .into_values()
         .next()
         .ok_or_else(|| "page fallback found no handler".to_owned()),
      0 => {
         if rejected.is_empty() {
            Err("page fallback found no button closure vtable -> shim -> handler chain".to_owned())
         } else {
            Err(format!("page fallback rejected candidates: {}", rejected.join("; ")))
         }
      },
      count => Err(format!("page fallback ambiguous: {count} validated handlers")),
   }
}

/// Feature C pre-modal Delete Server handler: the unique `delete_guild.rs`
/// function loading `delete_guild::DeleteGuildModal`, with the page -> closure
/// vtable -> shim chain as fallback.
pub fn derive_guild_delete_handler(ix: &Index<'_>) -> Result<GuildDeleteTarget, String> {
   let mut reasons = Vec::new();
   let source_spans = ix
      .source(GUILD_DELETE_SOURCE_SUFFIX)
      .into_iter()
      .map(|func| (func.start, func.end))
      .collect::<Vec<_>>();
   if source_spans.is_empty() {
      reasons.push(format!("source {GUILD_DELETE_SOURCE_SUFFIX} matched 0 functions"));
   }
   let literal_spans = ix
      .literal(GUILD_DELETE_LITERAL)
      .into_iter()
      .map(|func| (func.start, func.end))
      .collect::<Vec<_>>();
   let intersection = source_spans
      .iter()
      .filter(|&&(start, _)| literal_spans.iter().any(|&(lit, _)| lit == start))
      .copied()
      .collect::<Vec<_>>();
   match intersection.as_slice() {
      [(start, _)] => match ix.func(*start) {
         Ok(func) => match validate_guild_delete_handler(
            ix,
            func,
            &source_spans,
            "source:delete_guild.rs+literal:delete_guild::DeleteGuildModal",
         ) {
            Ok(target) => return Ok(target),
            Err(err) => reasons.push(format!("literal+source function invalid: {err}")),
         },
         Err(err) => reasons.push(format!("literal+source lookup failed: {err}")),
      },
      [] => reasons.push(format!(
         "literal+source intersection matched 0 functions (source={}, literal={})",
         source_spans.len(),
         literal_spans.len()
      )),
      many => reasons.push(format!(
         "literal+source intersection ambiguous: {} functions",
         many.len()
      )),
   }
   derive_guild_delete_fallback(ix, &source_spans)
      .map_err(|err| format!("guild delete handler anchor miss: {}; fallback: {err}", reasons.join("; ")))
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn helper_patterns() {
      assert!(contains_seq(b"xxbitbucketorg", b"bitbucket"));
      assert!(ends_with_ret_bytes(&[0x90, 0xC3]));
      assert!(!ends_with_ret_bytes(&[0xC3, 0x90]));
   }

   fn ends_with_ret_bytes(bytes: &[u8]) -> bool {
      bytes.last() == Some(&0xC3)
   }

   #[test]
   fn derives_on_installed_build() {
      let exe = std::env::var_os("LOCALAPPDATA")
         .map(|local| {
            std::path::PathBuf::from(local)
               .join("DiscordPhoenix")
               .join("app")
               .join("Discord.exe")
         })
         .unwrap_or_default();
      if !exe.is_file() {
         eprintln!("skipped: installed Discord.exe not found at {}", exe.display());
         return;
      }
      let data = std::fs::read(&exe).expect("read Discord.exe");
      let parsed = phoenix_sigs::file::BinaryFile::parse(&exe.to_string_lossy(), &data)
         .expect("parse PE");
      let image = parsed.image();
      let base = image.pdata.map_or(0, |pdata| pdata.image_base);
      let index = Index::new(image, phoenix_sigs::index::Isa::HOST);
      let classifier = derive_classifier(&index).expect("derive classifier");
      eprintln!(
         "classifier rva={:#x} size={:#x} anchor={} callers={} host_const={} literal={}",
         classifier.start.wrapping_sub(base),
         classifier.size,
         classifier.anchor,
         classifier.callers,
         classifier.host_constant,
         classifier.extension_literal
      );
      let domain =
         derive_domain(&index, Some(classifier.start)).expect("derive domain predicate");
      eprintln!(
         "domain open_checked={:#x} ({}) loader={:#x} slot_rva={:#x} slots={} loaders={} domain_pred={:#x} size={:#x} protocol_pred={:#x} size={:#x}",
         domain.open_checked.wrapping_sub(base),
         domain.open_anchor,
         domain.loader.wrapping_sub(base),
         domain.slot.wrapping_sub(base),
         domain.slots,
         domain.loader_candidates,
         domain.domain_pred.wrapping_sub(base),
         domain.domain_size,
         domain.protocol_pred.wrapping_sub(base),
         domain.protocol_size
      );
      assert!(classifier.start != 0);
      assert!(classifier.host_constant);
      assert!(classifier.extension_literal);
      assert!(classifier.callers >= 3);
      assert!(domain.open_anchor.starts_with("source:"));
      assert!(domain.domain_size > domain.protocol_size);
      assert!(domain.loader_candidates >= 1);
      assert_eq!(domain.loader_anchor, "strs:libdiscord.masked_link.trusted");

      let guild_delete = derive_guild_delete_handler(&index).expect("derive guild delete handler");
      eprintln!(
         "guild_delete handler={:#x} size={:#x} shim={:#x} anchor={}",
         guild_delete.start.wrapping_sub(base),
         guild_delete.size,
         guild_delete.shim.wrapping_sub(base),
         guild_delete.anchor
      );
      assert!(guild_delete.start != 0);
      assert!(guild_delete.anchor.starts_with("source:"));
      assert!(guild_delete.shim != 0);

      let source_spans = index
         .source(GUILD_DELETE_SOURCE_SUFFIX)
         .into_iter()
         .map(|func| (func.start, func.end))
         .collect::<Vec<_>>();
      let fallback =
         derive_guild_delete_fallback(&index, &source_spans).expect("derive guild delete fallback");
      eprintln!(
         "guild_delete fallback handler={:#x} shim={:#x} anchor={}",
         fallback.start.wrapping_sub(base),
         fallback.shim.wrapping_sub(base),
         fallback.anchor
      );
      assert_eq!(fallback.start, guild_delete.start);
      assert_eq!(fallback.shim, guild_delete.shim);
   }
}
