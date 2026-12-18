# AGENTS.md — Sunbird Plugins (Discord Phoenix)

Universal field guide for building, shipping and reverse-engineering plugins
for **Sunbird**, the client mod for Discord Phoenix (Discord's native Rust
client). Works for WASM plugins, JS plugins, and native DLL/shared-library
hooks on any developer machine.

Verify version-sensitive facts against the Sunbird revision pinned in the
project's `Cargo.toml` and against the installed Phoenix binary; Discord
updates break offsets, function layouts and sometimes APIs. Never copy
build-specific addresses from old notes.

---

## 1. How Sunbird works

Sunbird loads inside Discord Phoenix through its launcher (`sunbird` /
`sunbird.exe` / `phoenix.dll` / `libphoenix.so` / `libphoenix.dylib`). Phoenix
is not Electron: its UI is GPUI (Rust), its data layer is `discord-desktop-*` /
`libdiscord`, and plugins run in a sandboxed WASM/JS host.

Three plugin shapes, in order of preference:

| Shape | When to use | Installed as |
|---|---|---|
| **WASM plugin** (Rust, `sunbird-sdk`) | Default. Gateway, REST, UI pages/modals/actions, accessories, settings, storage. | `plugins/<name>.wasm` |
| **JS plugin** (QuickJS) | Tiny tweaks, probes, prototypes. Same `phoenix.*` API surface as WASM. | `plugins/<name>.js` |
| **Native library** (Rust `cdylib`) | Only when WASM/JS cannot do it (patching Phoenix functions, raw GPUI element injection, reading/writing process memory). Loaded by a WASM wrapper with the `native` grant. | `native/<sha256>.dll` (or platform equivalent), pre-approved in `native.json` |

Rule: do not write a native hook for something WASM can do. Native hooks are
high-maintenance and break on every Discord update.

---

## 2. Locate the environment (do this first)

Sunbird keeps everything in a writable data directory. Discover paths rather
than hardcoding them; typical locations:

| Thing | Windows | Linux | macOS |
|---|---|---|---|
| Launcher | `<LOCALAPPDATA>\Sunbird\sunbird.exe` (or installed program dir) | `sunbird` on PATH / installed location | `Sunbird.app` / `sunbird` |
| Phoenix binary (RE target) | `<LOCALAPPDATA>\DiscordPhoenix\app\DiscordDevelopment.exe` (or `Discord.exe` for stable) | installed discord-phoenix binary | `Discord` inside app bundle |
| Data dir | `<LOCALAPPDATA>\DiscordPhoenix\sunbird` | `~/.local/share/...` or app data dir | `~/Library/Application Support/...` |
| Plugins | `<data>\plugins\<name>.wasm` / `.js` | same | same |
| Native libraries | `<data>\native\<sha>.<ext>` | same | same |
| Native allow-list | `<data>\native.json` | same | same |
| Logs | `<data>\storage\` | same | same |
| Discord cache | `...\DiscordPhoenix\store\<userid>\cache.sqlite` | equivalent | equivalent |

How to discover reliably:
- Run Sunbird once, then look for the `sunbird` directory next to the
  `DiscordPhoenix` data directory or under the app-data root.
- `native.json` and the `plugins/` / `native/` layout are authoritative; open
  them before writing install scripts.
- The Discord cache SQLite (`cache.sqlite`) has `(k, v)` tables: `messages`,
  `users`, `channels`, `guild_emojis`, etc. Message keys are padded like
  `<zero-padded channel id>:<zero-padded message id>`, values are JSON.

### Toolchains

- **Rust stable** (edition 2024 supported) with both host MSVC/GNU target and
  `wasm32-unknown-unknown`.
- **WASM plugin build needs a wasm32 sysroot** because builds use
  `--sysroot=<path-to-wasm32-sysroot>` (precompiled `std`/`core` for
  `wasm32-unknown-unknown` matching the toolchain). Get or build one and point
  `build.rustflags` at it:
  ```
  --config "build.rustflags=['--sysroot=<WASM32_SYSROOT>']"
  ```
- **wasm-tools** on PATH (for `component new` / `validate`):
  install with `cargo install wasm-tools` or pin a release binary.
- **IDA Pro (or another disassembler) + MCP/CLI bridge** for reversing;
  optional but the fastest way to understand Phoenix functions.
- Discover the exact Rust toolchain path on the machine (`where cargo` /
  `which cargo`) and use it consistently in scripts.

### Run/restart loop

```powershell
# Windows (PowerShell); adapt for bash on Linux/macOS
Get-Process -Name "DiscordDevelopment","Discord Phoenix Crash Handler" -ErrorAction SilentlyContinue |
  ForEach-Object { Stop-Process -Id $_.Id -Force }
Start-Sleep -Seconds 4
Start-Process "<path-to-sunbird-launcher>"
```

- Never launch the Phoenix executable directly: it needs Sunbird's loader to be
  injected; launch through Sunbird's launcher.
- Verify the Phoenix process(es) stayed alive after the feature triggers (a
  crash means the plugin was unloaded or Discord restarted).
- Deep links navigate channels/messages:
  `discord://-/channels/@me/<channel>/<message>`.
- Wait for Phoenix to load (10–25 s typical) before interacting.
- **GPUI stops rendering while the Discord window is background/covered.**
  If a render hook "never fires", bring the window to the foreground (or use
  the OS API to focus it) inside the same script before waiting/observing.
  Shell commands that return focus elsewhere will stop renders again.

---

## 2.5 Auto-adaptation contract (every client, every update)

Every plugin an agent builds must keep working across Discord Phoenix / Sunbird
updates and across client channels (stable, PTB, canary, development) and
platforms, without a human editing offsets. Treat this as a hard requirement,
not an optimization.

**Never ship constants that can be derived at runtime.** Function RVAs, struct
offsets, field layouts, vtable slots, UI colors and enum values are all
build-specific. Ship derivation code instead:

1. **Fingerprint the client at load.** Record `FileVersion`, Sunbird version
   (`host::sunbird-version` / `query`), image base, image size, module paths and
   a hash of the executable (or of the relevant code pages). Log it. Use it to
   key cached derivations and to report "unsupported build" cleanly.
2. **Locate by structure/signature, not address.** Use `phoenix-sigs` locators,
   `Index::literal` / `source` / `text` anchors, xrefs, and small instruction
   pattern matches (e.g. "a function whose first calls are X then Y", "loads
   template Z then formats a snowflake"). Cross-check at least two independent
   anchors before trusting a function; require uniqueness (`one(...)`) and fall
   back to a second strategy (different anchor, caller chain, neighboring
   function) when the first fails.
3. **Validate every derived offset/value at runtime.** Before using a
   discovered offset, read a known sentinel (e.g. read both expected fields
   from a freshly built object, compare a pointer with the object's address,
   check a vtable pointer lies inside the module's executable range). A wrong
   guess must be detected and rejected, not dereferenced.
4. **Chain strategies and degrade gracefully.** Order: `phoenix-sigs` locator →
   own signature/string scan → caller/callee tracing from known stable anchors →
   behavioral probe. If all fail, disable only the affected feature, log the
   client fingerprint plus which anchors missed, and leave the rest of the
   plugin working. Never crash, never disable the whole plugin because one
   sub-feature cannot be located.
5. **Hook by trampoline semantics, not assumption.** Use `Api::hook`; on
   failure (-1, already hooked or short prologue) automatically: follow entry
   jumps/relays to the active target, or pick the next unclaimed function in the
   chain (caller, wrapper, cached-view closure) that produces/inspects the same
   value. Verify a hook actually fires (call counter + timeout) and mark the
   feature unavailable if not.
6. **Re-scan, don't trust caches across builds.** Cache derived locators keyed
   by the client fingerprint; invalidate automatically when the fingerprint
   changes. Never reuse a saved offset from another Phoenix/Sunbird version.
   On plugin reload, re-run discovery; on `sunbird_native_early`/`init` always
   re-validate.
7. **Self-test after every update.** Add a cheap startup self-check: build a
   probe object and assert its layout matches what the code expects; invoke
   pure helper functions with sample inputs; verify a synthetic render/wrap
   round-trip if possible. Log pass/fail per feature with the fingerprint.
8. **Capability-detect optional APIs.** Check `Api.version`, optional fields
   (`backdrop`), `query(...)` capability strings, WIT import availability, and
   `Option` builders (`div_push_any`, `str_into_any`, `redraw`) before using
   them. Implement the fallback path (e.g. text-only when images cannot be
   built, skip click handling when listeners are unavailable).
9. **Platform branches are compile-time or early runtime checks.** Use
   `cfg!(target_os = ...)` / `isa` from the index (`Isa::HOST`) for calling
   conventions, entry-point registrations (`DllMain` vs constructor), and
   platform-specific locators; share all parsing/rendering logic.
10. **No per-version hardcoded tables in user-facing code.** If a build truly
    needs a manual offset table, put it in a clearly marked compatibility
    module with version keys and a "unknown build" fallback, and still attempt
    automatic discovery first.

**Update playbook (run when Sunbird/Discord updates):**

```
1. Record fingerprint (Discord version, Sunbird version, image hash, platform).
2. Re-run discovery: phoenix-sigs locators + own anchors; capture which
   anchors matched/failed and what the new unique locations are.
3. Compare derived function shapes/offsets with the previous fingerprint in
   NOTES.md; update structural assumptions only if the layout really changed.
4. Rebuild, validate, install, restart; check self-test log lines.
5. Exercise every feature once (happy path + one failure path); confirm
   process stayed alive and fallbacks did not trigger unless expected.
6. Update NOTES.md with the new fingerprint and observations. Keep old notes
   only as history; never copy offsets forward.
```

**Client/channel differences to assume:**
- Stable/PTB/canary/development of Phoenix have different function sizes,
  inlining boundaries, offsets and sometimes module names; never specialize on
  one executable name.
- Desktop platforms differ in ABI (Win64 `RCX` sret vs arm64 `x8`), address
  mapping and available locators; Windows x64 and Linux x64 are closest, macOS
  arm64/x64 and Linux arm64 need their locator paths and `sret` thunks.
- Mobile Sunbird (Android/iOS) has a different runtime (`runtime-mobile`) and
  UI-op bridge; desktop native-hook plugins are desktop-only (`platform` in the
  plugin macro) unless explicitly ported.

---

## 2.6 Sunbird DevTools / debug shell (`127.0.0.1:4242`)

Sunbird ships a localhost-only HTTP debug shell with a browser dashboard
("Sunbird DevTools": **Console**, **Network**, **Events**, **Elements**). Use
it for live introspection, probing Phoenix at runtime, hot-reloading plugins and
verifying hooks — it is the fastest feedback loop for plugin development and
updates.

**Starting it**
- Desktop: open Settings → Sunbird → open the console/DevTools, press
  `Ctrl+Shift+X` (`Cmd+Shift+X` on macOS) while Phoenix is focused, or use the
  tray menu's "Open DevTools". The tray/console opens
  `http://127.0.0.1:4242/ui?token=...` in the browser.
- Or launch with env `SUNBIRD_DEVTOOLS=1` (what `scripts/dev.ps1 -Desktop`
  does) to start the shell at launch.
- Android: enable debug in the Sunbird settings, then
  `adb forward tcp:4242 tcp:4242`; iOS/mobile use the same shell on the device.
- The shell logs `debug shell listening on http://127.0.0.1:4242`.

**Auth**
- Desktop requires a random per-start token, written to
  `<sunbird data dir>/debug-shell-token` (e.g. `%LOCALAPPDATA%\DiscordPhoenix\sunbird\debug-shell-token`).
- Pass it as `?token=` query, the `X-Sunbird-Token` request header, or let
  `/ui?token=` set the `sunbird_token` HttpOnly cookie.
- The shell accepts only loopback requests and same-origin browser calls.
  Treat the token as a secret: it can reach `/eval` and act as the account.
  Never log or paste it.

**Dashboard tabs and their HTTP endpoints**

| Tab | Endpoint | What it gives |
|---|---|---|
| **Console** | `GET /logs` | Runtime/plugin log ring buffer, plain text lines `time [level] text` (plugins logged as `[name] ...`). |
| | `POST /eval` | Body = JavaScript run in the plugin runtime (QuickJS) with the full `phoenix` global and Discord session. Dashboard wraps `await` expressions and logs the result. |
| | `POST /complete` | Body = dotted path (e.g. `phoenix.discord`), returns JSON array of property names/prototypes for autocomplete. |
| | `POST /plugins/reload-all` | Reloads every plugin. |
| **Network** | `GET /http` | JSON list of Discord API requests (`id, method, path, status, ms, size, time`) from the runtime's in-memory traffic log; never holds auth headers. |
| | `GET /http/<id>` | Request detail: request/response headers (authorization, cookie, set-cookie masked as `[redacted]`), bodies (or "not kept"), timings. |
| **Events** | `GET /events?match=&limit=` | Ring buffer of traces: `gateway` events (name/size/ids, never contents), `http` requests, and `native` hook hits (`hook` name, `at` as RVA like `+0x7711630`, `args` rcx/rdx/r8/r9, pointed bytes, `caller`, `thread`). Default limit 50; dashboard polls `limit=256`. `match` filters. |
| **Elements** | `GET /themes/elements` | JSON `{supported, recording, lit, elements:[{path:[id,...], count}]}` — the ID paths of containers Discord laid out while recording. |
| | `POST /themes/elements` | Body JSON `{"record": true|false, "reset": true|false}` starts/stops recording or forgets paths. |
| | `POST /themes/elements/light` | Body JSON `{"path": [...]}` highlights that element red in Discord (theme rule); `{"path": null}` clears. Only when element rules are supported on the build. |
| **Plugins / misc** | `GET /status`, `GET /plugins`, `GET|PUT|DELETE /plugins/<name>` | Plugin state; `PUT /plugins/<name>` with the `.wasm`/`.js` bytes (content type `application/wasm` or `text/javascript`) hot-reloads a plugin in place — great for iterating without restarting Discord. |
| | `POST /plugins/<name>/{reload,enable,disable,setting,press}`, `POST /catalog/refresh`, `POST /catalog/install`, `POST /update/{check,apply}` | Plugin/catalog/update controls. |
| | `GET /health`, `POST /commands`, `GET /ui`, `POST /ui/devtools`, `POST /ui/{choose,sheet}`, `GET|POST /themes/{tokens,reload,quick-css}`, `POST /clear` | Desktop platform endpoints: hook/window health, libdiscord command runner (JSON `{"type": name, ...}`), theme tokens/quick CSS, native dialogs; `/clear` empties events + traffic logs. |

**Console utilities (`phoenix.native` debug surface)**
On desktop the console (and any plugin granted `native`) exposes process
introspection through `phoenix.native`:
`strings`, `refs`, `fn`, `dis`, `scan`, `read`, `readU64`, `readStr`,
`hook(addr, limit)`, `unhook(id)`, `hooks()`.
Addresses are RVAs like `+0x7711630` (matching `sigscan`). Native hooks created
through the console log every call's `rcx/rdx/r8/r9`, pointed bytes and caller
into **Events** — use this to discover and validate function candidates before
writing a native detour, and to confirm your own hooks fire after an update.
The JS console also sees `phoenix` stores, `phoenix.discord`, `phoenix.ui`,
plugins and runtime globals.

**Practical workflow**
- Reproduce a feature, run `POST /clear`, trigger it, then `GET /events` to see
  gateway/http/native traces in order.
- Read logs with `GET /logs` (or the Console tab) instead of tailing files when
  probing plugin behaviour.
- Use `POST /eval` to test REST paths, inspect cached objects, or call
  `phoenix.ui`/`phoenix.native` helpers live before putting code in a plugin.
- Use **Network** to find the exact request path/headers/body Discord uses for
  a feature; "Copy as phoenix request" gives `phoenix.discord.request(...)`
  (replaying non-GET requests acts as the real account — be careful).
- Use **Elements** recording to find stable element IDs/containers when
  targeting native UI styling or verifying where plugin mounts/buttons land;
  click to highlight red in Discord. Limits: only GPUI containers that carry an
  explicit `ElementId` show up — custom-painted widgets (e.g. expression-based
  reaction bars) do not. View each tab's actual endpoints in the table above
  rather than assuming a DOM-style inspector.
- Hot-reload via `PUT /plugins/<name>` during iteration, then restart cleanly
  for final verification.
- `/commands` runs a libdiscord command as JSON (`{"type": name, ...args}`) and
  returns JSON, useful for discovering store/action entry points.

---

## 3. WASM plugin (default)

### Cargo.toml template

```toml
[package]
name = "my-plugin"
version = "1.0.0"
edition = "2024"
publish = false

[workspace]

[lib]
crate-type = ["cdylib"]

[dependencies]
sunbird-sdk = { git = "https://github.com/sunbird-tools/sunbird", rev = "<pinned-rev>" }

[profile.release]
codegen-units = 1
lto = true
opt-level = "z"
strip = true
```

Pin `rev` to the Sunbird version you target and keep it in sync with the
README/setup instructions. Read the WIT interfaces for that rev
(`wit/*.wit`) or the generated bindings — they are the source of truth for
names and types.

### Plugin skeleton

```rust
use sunbird::plugin::{
    host::{defer, sleep},
    json::Value,
    log::{Level, write},
};

struct MyPlugin;

#[sunbird_sdk::plugin(
    grants: [gateway],            // see table below
    description: "...",
    version: "0.1.0",
    author: "<author>"
)]
impl Plugin for MyPlugin {
    async fn init() -> Result<(), String> {
        // Setup. defer(tag, id) schedules async background work after init returns.
        defer(0, 0);
        Ok(())
    }

    async fn deferred(_tag: u32, _id: u64) {
        // Runs after init returns. An infinite loop is fine: the host spawns
        // it as a task (see built-in long-running plugins).
        loop {
            sleep(150).await; // host::sleep(ms: u32), max 1 hour
            // work
        }
    }
}
```

The `#[sunbird_sdk::plugin]` macro generates the WIT world, host bindings,
manifest and exports. `settings: Options` + `#[derive(sunbird_sdk::Settings)]`
adds settings UI/storage.

### Grants

Grants map to WIT world imports. Use underscore names in the macro:

| Grant | Capability |
|---|---|
| `gateway` | Gateway events and stores |
| `rewrite` | Observe/rewrite gateway frames (includes gateway) |
| `discord_read` | `discord::get` (REST as the signed-in user) |
| `discord_write` | REST writes + client commands (includes discord_read) |
| `http` | `http::fetch` to arbitrary hosts |
| `messages` | Message/composer text access |
| `native` | Load/call a native library |
| `gateway_send` | Intercept outgoing frames |

JS permissions (`// @permissions ...`) are named `gateway`, `rewrite`,
`discord` (read+write), `discord-read`, `discord-write`, `http`, `messages`,
`hooks`, `native`, `gateway-send`.

### API idioms (names from the SDK rev; confirm against your rev's WIT)

```rust
use sunbird::plugin::{
    discord,
    discord_write::{Write, WriteMethod, send as write_send, command},
    host::{defer, sleep, current_user},
    json::Value,
    log::{Level, write},
    native,
    storage,
    stores::{Cell, sql},
    ui,          // pages, modals, actions, accessories, open_page, toast, Node/Image...
    types::{Icon, Place},
    gateway, rewrite, http, messages, tweaks,
};
```

```rust
// REST GET (as the signed-in user, through the client session)
let response = discord::get(format!("/channels/{channel}/messages/{message}/reactions/{emoji}?limit=100")).await
    .map_err(|e| format!("{e:?}"))?;
if (200..300).contains(&response.status) {
    let body = response.body; // String; response.status is u16
}

// REST write
write_send(Write {
    method: WriteMethod::Put,   // Post | Put | Patch | Delete
    path: "/channels/.../reactions/.../@me".to_owned(),
    body: None,                 // Option<String>, JSON for post/patch
}).await?;

// Client command (Desktop only; availability varies)
let json: String = command("list_guilds".to_owned(), "{}".to_owned()).await?;

// Host-parsed JSON without serde
let value = Value::parse(&body).ok_or("bad json")?;
let items = value.items();                                  // Vec<Value>
let text = value.get("id").and_then(|v| v.text());          // Option<String>
let num = value.get("count").and_then(|v| v.unsigned());   // Option<u64> (also .integer() i64, .number() f64)
let flag = value.get("me").and_then(|v| v.boolean());
// Discord ids arrive as JSON strings; unsigned()/integer() accept string-encoded integers.

// Native library calls
let library: u32 = native::load(url, sha256).await?;
let reply: Result<Option<Vec<u8>>, String> = native::call(library, "export_name", &bytes);
```

- `host::sleep(ms).await` for delays; `host::defer(tag, id)` to schedule work.
- Built-in plugin sources under `plugins/*/src/lib.rs` in the Sunbird repo are
  the best living examples (REST writes, long-lived deferred loops, gateway
  hooks, settings, UI).
- Plugin UI (`sunbird::plugin::ui`) supports pages, modals, dialogs, toasts,
  menu actions, message decorations/accessories, server tooltips, etc. Message
  decorations render text + SVG icons (icons with `uri` only in member/header/
  channel decorations) — not arbitrary inline images.

### Build, validate, install

```powershell
cargo build --release --target wasm32-unknown-unknown `
  --config "build.rustflags=['--sysroot=<WASM32_SYSROOT>']"

wasm-tools component new target\wasm32-unknown-unknown\release\<crate_lib_name>.wasm -o dist\<name>.wasm
wasm-tools validate --features component-model dist\<name>.wasm
Copy-Item dist\<name>.wasm "<sunbird-data>\plugins\<name>.wasm" -Force
# restart via Sunbird launcher
```

- `-` in the crate `[lib] name` becomes `_` in the built `.wasm` file name.
- Publishing to a fork/wrapper URL: host the `.wasm` at a raw HTTPS URL and give
  users the URL. For native, host the library file at a raw HTTPS URL and pin
  its SHA-256 in the wrapper.
- Local native testing: copy the library to `<data>\native\<sha>.<ext>` and add
  its hash to `<data>\native.json` under the plugin name:
  `{ "<plugin>": { "libraries": ["<sha>"], "running": ["<sha>"] } }`.
  Do not overwrite other plugins' entries; preserve JSON formatting if practical.

### JS plugins (quick facts)

- File: `<data>\plugins\<name>.js`; header:
  ```js
  // @name My Plugin
  // @version 1.0.0
  // @permissions gateway discord
  ```
- `phoenix.discord.get(url)` returns a fetch-like response (`res.json()`,
  `res.text()` — not `.body`).
- `phoenix.discord.command` may not exist in a given version; check before use.
- Modifying local message caches (`addLocal` / `updateLocal`) or enqueueing
  synthetic gateway events does not reliably force Phoenix's message widgets to
  re-render.
- Raw desktop view-tree helpers (`phoenix.ui.mount/patchProps/find/node/...`)
  are no-ops on desktop shims in tested versions; do not design around them.
- The `hooks` permission exposes `bridge` and raw view-tree methods; check the
  version's `.d.ts` for what is actually implemented.

---

## 4. Native library plugin

Loaded by a WASM wrapper via `native::load(url, sha256)` and `native::call`.
The wrapper needs the `native` grant (plus other grants it uses).

### Cargo.toml (native)

```toml
[package]
name = "my-plugin-native"
version = "0.1.0"
edition = "2024"
publish = false

[workspace]

[lib]
crate-type = ["cdylib"]

[dependencies]
phoenix-hook = { git = "https://github.com/sunbird-tools/sunbird", rev = "<pinned-rev>" }
phoenix-sigs = { git = "https://github.com/sunbird-tools/sunbird", rev = "<pinned-rev>" }
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[patch."https://github.com/sunbird-tools/sunhook"]
sunhook-sys = { path = "sunhook-sys-stub" }

[profile.release]
codegen-units = 1
lto = true
opt-level = "z"
strip = true
panic = "unwind"
```

- `sunhook-sys-stub` is a small local crate that stubs Sunhook so the plugin
  DLL links without duplicating Sunbird's hook engine. Result:
  **`phoenix_hook::image::Image::hook_entry` fails in plugin libraries**
  ("shadowhook failed to initialize: sunhook is stubbed in <plugin>"). Use
  Sunbird's `Api::hook` instead.
- Cross-platform: the same `Api` struct is passed on all desktop platforms
  (u32 version + usize context + function pointers), but calling conventions
  differ (Win64 vs SysV x86-64 vs arm64, sret in RAX/x8 on arm64). Check the
  platform and the locators' target assumptions before assuming Windows ABI.
  `Api` layout asserts are mandatory.

### Api (version 1, 112 bytes on 64-bit)

```rust
#[repr(C)]
pub struct Api {
    pub version: u32,
    pub context: usize,
    pub log: unsafe extern "C" fn(context: usize, level: u32, text: *const u8, len: usize),
    pub hook: unsafe extern "C" fn(context: usize, target: *mut c_void, detour: *mut c_void, original: *mut *mut c_void) -> i32,
    pub unhook: unsafe extern "C" fn(context: usize, target: *mut c_void) -> i32,
    pub query: unsafe extern "C" fn(context: usize, what: *const u8, len: usize, reply: Reply, slot: *mut c_void) -> i32,
    pub observe_draw: unsafe extern "C" fn(context: usize, callback: Option<DrawCallback>) -> i32,
    pub redraw: unsafe extern "C" fn(context: usize),
    pub index: unsafe extern "C" fn(context: usize) -> *const c_void,
    pub cached: unsafe extern "C" fn(context: usize, name: *const u8, len: usize, reply: Reply, slot: *mut c_void) -> i32,
    pub cache: unsafe extern "C" fn(context: usize, name: *const u8, len: usize, value: *const u8, value_len: usize) -> i32,
    pub keep_frames: unsafe extern "C" fn(context: usize, on: i32) -> i32,
    pub present_again: unsafe extern "C" fn(context: usize, pace_with_display: i32),
    pub backdrop: unsafe extern "C" fn(context: usize, drawing: i32, reason: *const u8, len: usize) -> i32,
}
// pub type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);
```

Check the exact field order against `crates/runtime/src/native.rs` for the
pinned rev with compile-time `size_of`/`offset_of!` assertions (the `backdrop`
field was appended last and may be absent in older hosts; query it before use).

Exports:
- `int sunbird_native_init(const Api*)` — called when the plugin loads.
- `int sunbird_native_early(const Api*)` — optional; next start, from the
  loader before Discord code runs (for gateway/early hooks).
- `void sunbird_native_unload(void)` — optional; Sunbird removes all
  `Api::hook` hooks itself on unload.
- **Custom exports for WASM `native::call`**:
  `void export_name(const uint8_t *arg, size_t len, void (*reply)(void *slot, const uint8_t *bytes, size_t len), void *slot)`
  Call `reply(slot, ptr, len)` with the reply bytes. JS:
  `phoenix.native.call(library, "export_name", argString)` is synchronous on
  the calling thread.

`Api::hook` rules:
- Returns 0 on success; writes the original entry (`original`) before patching.
- **Unique mode: a second hook on the same function is refused (status -1).**
  Sunbird's runtime already hooks some functions (`MessageRow::render`,
  gateway internals, etc.). If a hook returns -1, inspect the function entry:
  if it is a jump/relay (`E9 rel32`, `FF 25 disp32`, `48 B8 imm64 FF E0`),
  follow it and hook the target instead — or choose a different cut point.
- Hooks are per-library and removed on unload/reload. Unhook explicitly only
  if you must (`Api::unhook`).
- `Api::redraw(context)` asks windows for another frame; rate-limit calls made
  from render hooks (~150 ms) to avoid loops.

### Hook ABI hazards (critical)

- Windows x64: integer args in RCX, RDX, R8, R9 then stack; return in RAX.
  Struct/sret returns take a hidden pointer in RCX. Linux/macOS/arm64 differ.
- **Fat pointers and 16-byte returns use two registers (e.g. RAX:RDX on Win64).**
  A Rust detour declared `-> usize` that logs or allocates *after* calling the
  original will clobber RDX and crash the process (CFG fail-fast
  `0xc0000409`). Rules:
  - Do all parsing/logging **before** the original call.
  - Put work in a helper so every droppable local dies before the call.
  - Call the original as the final expression and do nothing after it.
  - If you need to rewrite args, copy them into a local buffer before the call.
- Verify process stability after each hook (Phoenix process count unchanged, no
  crash handler popup). Revert immediately on crash and bisect with logging
  before calls only.
- A hook that never fires may mean: wrong function, function not on the active
  path, cached view, or Discord in background. Confirm with a backtrace from a
  known nearby hook and bring the window foreground.

### Finding code: phoenix-sigs index + locators

```rust
let parts = unsafe { (api.index)(api.context) };
let parts: &'static Parts = unsafe { &*parts.cast::<Parts>() };
let mut images = unsafe { Image::loaded() };
// select the image whose minimum segment base equals parts.base
let index = unsafe { Index::from_parts(&image, Isa::HOST, parts) }?;
let module_base = parts.base - 0x1000; // in tested builds parts.base = module base + 0x1000
```

`Index` (lazy, built from the executable's panic-location data and code):
- `index.locations()` + `index.str_of(loc.file)` → source file paths compiled in.
- `index.source(".../chat/accessories/reactions.rs")` → functions whose panic
  location is in that file. **Only a filename suffix is matched** (e.g.
  `"reactions.rs"` merges every crate's `reactions.rs`); pass a distinctive
  suffix or filter results.
- `index.literal(b"needle")` / `index.text(needle)` → functions referencing a
  string/template.
- `Func::{start, end, size, calls, callers, steps}`.

Locators (`phoenix_sigs::locate::*`):
- They do static binary analysis and scan code bytes. **Install every locator
  BEFORE installing any hook**; patched prologues make locators fail (e.g.
  "Div size not found").
- Normalize returned addresses defensively; some are runtime addresses, some
  are image-relative (`0x140000000 + RVA` on PE):

```rust
fn rt(addr: usize) -> usize {
    let base = MODULE_BASE.load(Ordering::Relaxed);
    if base != 0 && (0x140000000..0x150000000).contains(&addr) {
        base + (addr - 0x140000000)
    } else { addr }
}
```

Useful locators (fields depend on pinned rev; inspect
`crates/sigs/src/locate/*.rs`):
- `locate::gpui::gpui(&index)` → `Gpui` builders: `caller_loc`, `div_new`,
  `div_flex`, `div_flex_col`, `div_style_mut`, `div_child_div`,
  `div_child_button`, `div_into_any`, `div_push_any: Option`, `str_into_any:
  Option`, `text_block`, button/switch builders, `alloc_or_oom`.
- `locate::gpui_layout::gpui_layouts(&index, &gpui)` → `GpuiLayout` with
  `StyleOffsets` (field offsets inside `StyleRefinement`) and `DivLayout {
  size, children, interactivity, interactivity_size }`. Pass
  `interactivity_size` (not `interactivity`) to `img_builders`.
- `locate::image::img_builders(&index, layout.div.interactivity_size)` →
  `ImgBuilders { new, into_any, size, style_box, takes_cx }`.
- `locate::modal::dismiss(&index, &layout.div)` → `Dismiss {
  mouse_down_listeners, listener_push, hitbox_is_hovered, propagate_event }`.
- `locate::message::message_row(&index)` → `MessageRow { func, id, rc, value,
  message_id, any_element, redraw }`.
- `locate::gpui::app_borrow(&index)` → `AppBorrow` offsets (`app_this`,
  `app_ptr`, ...).
- `locate::views::views(&index)` → all named cached GPUI view render closures
  (`ViewEntry { name, entity, render }`).
- Others in `locate.rs` registry: gateway, gateway send, composer, message
  body/context menu, reactions (quick reaction take, reaction polls, burst
  entry), profile roles, settings, scroll/wheel, etc.

Runtime probing:
- Log to `<data>/storage/<plugin>.log` (append + flush).
- `RtlCaptureStackBackTrace` (or platform equivalent) for caller chains;
  convert to disassembler VAs.
- **Never raw-dereference unknown pointers**; use `ReadProcessMemory` (Windows)
  / safe OS reads and bound lengths. Catch panics around diagnostic code.
- Bound logs (first N calls) and gate with a thread-local in-hook flag.
- `Native::query` strings can report Sunbird capabilities (e.g. `"draw-hooked"`,
  `"backdrop"`, home directory); check before relying on optional fields.

### Building GPUI UI from a native library

Only attempt after simpler API options fail. All layouts come from locators.

- `AnyElement` is a small fixed struct (4 words in tested builds: arena, data,
  vtable, null); `Div` is larger (allocate at least `layout.div.size`, usually
  0x100 bytes). Confirm sizes from `layout`.
- Div children: `SmallVec<[AnyElement; 2]>` at `div + layout.div.children`
  (capacity word at children+64; ≤2 inline, else heap pointer + length pair).
- Building:
  - `div_new(&mut div, gpui.caller_loc)` → empty Div.
  - `div_flex(&mut out, &mut div)` / `div_flex_col(&mut out, &mut div)` chain.
  - `div_style_mut(&mut div) -> *mut StyleRefinement`; write fields at
    `layout.style` offsets.
  - `div_child_div(&mut out, &mut parent, &mut child)` appends a Div.
  - `div_push_any(parent + children_off as *mut c_void, &mut any)` pushes an
    AnyElement into children.
  - `div_into_any(&mut any, &mut div)` finalizes a Div.
  - `str_into_any(&mut any, &mut SharedString)`; `SharedString` layout is
    `#[repr(C)] { tag: u8 (0x18 static / 0x19 Arc), pad[7], ptr: *const u8, len: usize }`.
    Owned string: `alloc_or_oom(8, align8(16 + len))`, write `[1usize, 1usize]`
    then UTF-8 bytes; tag 0x19, ptr = allocation. Static strings can be
    interned or use tag 0x18.
  - `img_new(&mut img_buf, ptr, len, app)` (if `takes_cx`; needs a live App
    pointer), style `size` + `corner_radii` + `flex_shrink` through the boxed
    style at `img + style_box`, then `img_into_any(&mut any, &mut img)`.
    Allocate at least `img.size` bytes (0x800 is safe if locator size < 0x800).
- Style encodings (GPUI lengths):
  - `gpui_px(px) = (px.to_bits() as u64) << 32`
  - `gpui_rems(rem) = (rem.to_bits() as u64) << 32 | 1`
  - fraction(1.0) (`w_full`) `= (1.0f32.to_bits() as u64) << 32 | 2`
  - `padding` order `[top, right, bottom, left]`; `gap` `[x, y]`; `size`
    `[width, height]`; `corner_radii` `[tl, tr, br, bl]` (all same value for a
    pill/avatar).
  - `Background::Solid(hsla)`: u64 tag `0` at `style.background`, `[f32;4]`
    hsla at +8, six zero u64 at +0x18 (requires `background + 0x48 <= bytes`).
  - enums are bytes: `align_items` center = 4, `justify_content`
    space-between = 6, `flex_wrap` wrap = 1, `mouse_cursor` pointing = 5.
  - text: set `font_size`, `line_height`, `text_color` on a Div and push a
    SharedString AnyElement child; optional `font_weight` as f32.
- Wrapping a render result `AnyElement` (e.g. a message row):
  read the original AnyElement bytes, build a flex column Div, push original,
  push your custom row, finalize with `div_into_any`, copy back to the render
  slot. Mirror Sunbird's own wrapping conventions for indentation/spacing.
- App pointer for images: `img()` with `takes_cx` needs a live `&mut App`.
  Locator-provided render args may not decode; scan the render detour's
  arguments for a candidate pointer (or a Context pointer whose first qword is
  the App) and validate with `AppBorrow`:
  `cell = *(usize*)(app + app_this); valid iff cell != 0 && cell != usize::MAX && cell.wrapping_add(app_ptr) == app`.
  Cache the first valid App. Text building does not need the App.
- Mouse listeners (clickable native elements):
  - get `Interactivity` boxed pointer at `*(usize*)(div + layout.div.interactivity)`
  - listener Vec at `interactivity + dismiss.mouse_down_listeners`
  - push with `dismiss.listener_push(listener_vec_ptr, data_ptr, &RcFnVtbl)`
  - `RcFnVtbl` = 7 pointers `{ drop_in_place, size, align, call_once, call_mut,
    call, extra }`; for a zero-sized closure use a no-op drop, size 0, align 1,
    all call slots = callback, pass target index encoded as `(idx+1) as *mut u8`,
    keep the actual targets in a global table.
  - callback ABI observed for mouse-down listeners:
    `extern "C" fn(data: *const u8, event: *mut u8, phase: u8, hitbox: *const c_void, window: *const c_void, app: *mut u8)`;
    bubble phase = 0; optionally check `dismiss.hitbox_is_hovered(hitbox, window)`.
    The callback receives `window` and `app`, useful for actions that need them.
- Images from HTTPS URLs are fetched by GPUI's own image pipeline; Discord CDN
  avatar URLs and emoji URLs work in `img()`.

### Native ↔ WASM communication (polling bridge)

`Api` v1 has no host-to-plugin callback. Pattern that works:
1. WASM `init`: `native::load`, save the library id, `defer(0, 0)`.
2. WASM `deferred`: loop `{ sleep(150).await; let lines = native::call(lib, "poll", &[])?; ... }`.
3. DLL `poll` export returns newline-separated plain-text commands, e.g.
   `F\t<id>\t<path>` (REST GET fetch) and `A\t<METHOD>\t<path>` (REST write).
   Avoid heavy formats (JSON/XML) on this bridge; plain text is simpler.
4. WASM executes each command via `discord::get` / `discord_write::send`, then
   calls DLL `deliver` with `"<id>\n<body>"` or `"<id>\nERR <status>"`.
5. DLL parses the body with `serde_json`, caches results, schedules
   `Api::redraw` (rate-limited) when data changes.
6. Handle HTTP 429 by parsing `retry_after` (seconds) and sleeping before one
   retry; treat 403/404 as terminal and avoid request loops.

---

## 5. Reverse-engineering Phoenix

Goal of reversing is not a one-off offset: every finding must end up as a
runtime derivation (signature/structural anchor, validation, fallback) per
§2.5 so the plugin survives the next client update.

### Method

1. Reproduce the target state (channel/message open, foreground, exact build).
2. Locate entry points via strings/source paths:
   - Strings/panic locations name source files, e.g.
     `discord-desktop-expressions/src/chat/accessories/reactions.rs`.
   - `phoenix-sigs` `index.source(...)` / `literal(...)` gives candidates.
   - In a disassembler, xrefs to those strings or vtables lead to methods.
3. Trace call chains with xrefs/backtraces; note argument roles from register
   use at call sites (sret pointer first, etc.).
4. Confirm dynamically with a non-invasive hook that logs arguments/data (all
   logging before the original call).
5. Only then build the real transform/wrapper, preserving return registers.

### Mapping between disassembler and runtime

- PE: `IDA_VA = 0x140000000 + RVA`; runtime = `module_base + RVA`;
  `module_base = parts.base - 0x1000` (verify on your build; ASLR may change
  the base each run).
- ELF/Mach-O: use the image base reported by the image loader (`Image::loaded()`
  segments min address) and `parts.base` the same way.
- When you call `Api::hook`, pass the **runtime** address; when comparing
  backtraces/offsets in the disassembler, convert back.
- If using IDA via MCP: call `analyze_function`, then `force_recompile`, then
  `decompile` (offset/max_lines; decompile output size is capped per call).
  `xrefs_to`/`callees` take `{ addrs: [...] }`. Some functions shown as `unk_`
  are actually short methods — disassemble them.
- Build-specific addresses/offsets observed on one build (re-derive for every
  other build; never assume):
  - Reaction accessory builder in
    `discord-desktop-expressions/src/chat/accessories/reactions.rs`: large
    function (`~0x4200` bytes), called per rendered message, args include an
    accessory state and props struct, returns a fat pointer (data + vtable) to
    an opaque reactions element.
  - Reaction entries are 128-byte records in a vector on the props struct
    (pointer/len fields near `+0xd8/+0xe0` in one build): emoji variant at +0,
    custom emoji id at +8, emoji/name `Arc<str>` pointer at +0x38 and length at
    +0x40 (bytes at ptr+16), counts around +0x68/+0x6c, me/burst bytes near
    +124. Message id was at a fixed offset of the accessory state in one build.
  - Channel id offset inside props is **not** stable (observed different values
    across runs/build variants); read channel from the message object instead.
  - Message row render closures return a single opaque custom element, not a
    traversable Div tree; Sunbird's runtime may already hook that render.
- These are patterns, not constants. Locate fresh addresses with `index`,
  strings + xrefs, and locators.

### Known dead ends (tested on one build; re-test before assuming elsewhere)

- Public plugin API exposes no way to inject arbitrary inline GPUI images into
  chat reaction pills; message accessories/decorations are text + SVG only.
- Raw view-tree JS APIs are no-ops on desktop shims in tested versions.
- Many component-style reactions UI types in `features_ui` are unused by the
  chat accessory path; hooking them never fires.
- Mutating local message/reaction cache through plugin APIs does not reliably
  trigger message widget re-render.
- GPUI in background renders nothing (hooks appear dead).
- Hooking a function already claimed by Sunbird's own hook fails (-1); follow
  the relay stub to the active detour if you must intercept it, or hook an
  unhooked neighbor/caller.

---

## 6. Testing, publishing, cleanup

**Before claiming done**
- [ ] Native builds (host target) and WASM builds; `wasm-tools validate
      --features component-model` passes.
- [ ] SHA-256 of the native library matches the value in the WASM wrapper,
      `native.json` entry and `native/<sha>` cache file name.
- [ ] Restart via Sunbird launcher; Phoenix processes remain alive after
      triggering the feature (no CFG crash / crash-handler restart).
- [ ] Trigger with window foreground; verify plugin logs show expected hooks
      and data.
- [ ] UI changes: take a real screenshot with Discord foreground and inspect it.
- [ ] Interactive behavior verified where possible (clicks, REST calls, profile
      opens, etc.).
- [ ] Update-resilience self-check ran and passed (fingerprint logged, every
      feature located at runtime or degraded with a clear log reason; no
      build-specific constants used unvalidated).
- [ ] Diagnostic logging/hooks removed from shipped build; no leftover probe
      scripts in plugin directories; git status clean.
- [ ] Publish to the fork / host: raw HTTPS URL for `.wasm` (and `.dll`),
      verify HTTP 200 and hash.

**Uninstall / cleanup**
- Close Phoenix via the crash-handler-safe route (stop processes, wait, restart
  through Sunbird launcher).
- Remove only this plugin's file(s) from `plugins/`, this plugin's entry from
  `native.json` (preserve other entries), and its log(s). Leave other plugins'
  native libraries alone.

**Crash triage**
- Immediate `0xc0000409`/access violation after a hook = ABI corruption:
  two-register return clobbered, wrong arg count/order, wrong sret handling,
  stack imbalance, or hooking mid-instruction. Revert, add pre-call-only
  logging, verify register/arg mapping against disassembly, retry.
- Missing hook = verify address mapping (IDA vs runtime), whether the function
  is on the live path, whether a cached view/bypass is used, and foreground
  window state.

---

## 7. Project layout convention

```
<plugin>/
  AGENTS.md            # this guide (or a symlink/copy at repo root)
  README.md
  deploy.ps1 / build.sh
  plugin/              # WASM wrapper (Cargo.toml, src/lib.rs) when native is used
  native/              # native library (Cargo.toml, src/lib.rs, sunhook-sys-stub)
  src/                 # single-crate WASM plugin when no native part
  dist/                # built .wasm / .dll artifacts
  NOTES.md             # raw RE findings for the build you reversed (not stable)
  BLOCKER.md           # platform limits with evidence
```

Keep reusable knowledge in this style of guide; keep build-specific addresses
and session findings in per-project `NOTES.md`, clearly marked with the
Sunbird/Phoenix versions they were observed on.
