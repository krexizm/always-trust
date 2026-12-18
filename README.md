# AlwaysTrust — Sunbird plugin

Port of Equicord's `alwaysTrust` plugin to Sunbird for Discord Phoenix
(Windows x86-64).

Upstream: <https://github.com/Equicord/Equicord/blob/main/src/plugins/alwaysTrust/index.tsx>

## Install

Windows x86-64 only. Requires [Sunbird](https://sunbird.tools/). Pick one:

**A. Add this repo as a plugin repository (gets updates).**
In Discord, open **Settings → Sunbird**, add a plugin repository, and enter:

```
krexizm/always-trust
```

Sunbird reads the latest release's `external.json`, checks the download's
SHA-256, and updates the plugin from here when a new release comes out.

**B. Install from a link.**
In **Settings → Sunbird**, install a plugin from a URL and paste:

```
https://raw.githubusercontent.com/krexizm/always-trust/main/dist/always-trust.wasm
```

**C. Install from a file.**
Download `always-trust.wasm` from the
[latest release](https://github.com/krexizm/always-trust/releases/latest), then
in **Settings → Sunbird** install a plugin from a file and pick it.

Then turn **AlwaysTrust** on and allow the native library when prompted. For a
local install that also writes the `native.json` allowlist entry, use
`deploy.ps1` below.

## Status

All four upstream settings are implemented:

- **`domain`** — native hook on the masked-link domain trust predicate derived
  at runtime.
- **`file`** — native hook on the suspicious-download URL classifier derived
  at runtime.
- **`noDeleteSafety`** — native hook on the pre-modal Delete Server click
  handler (`delete_guild.rs`), derived at runtime. When on, the native
  type-server-name modal is suppressed and the guild id is queued to the WASM
  wrapper; when off, the hooked handler calls the original untouched.
- **`confirmModal`** — WASM wrapper (live setting): when on, shows a Sunbird
  dialog with Equicord's exact text and sends REST `DELETE /guilds/{id}` only
  on **Delete**; Cancel/dismiss does nothing. When off, deletes immediately on
  the command.

All native targets are derived from image metadata and validated at load time;
no RVAs, offsets or per-version tables are shipped. A failed anchor or hook
disables only that feature (`MISS`/`WARN` logged) and leaves the others working.

## Settings

Upstream keys, defaults and descriptions are kept. Sunbird requires a `title`
per setting (upstream has only `description`).

| Key | Title | Description (upstream) | Default | Restart needed |
|---|---|---|---|---|
| `domain` | Remove untrusted domain popup | Remove the untrusted domain popup when opening links | `true` | yes |
| `file` | Remove dangerous download popup | Remove the 'Potentially Dangerous Download' popup when opening links | `true` | yes |
| `noDeleteSafety` | Remove server deletion safety | Removes the enter server name requirement when deleting a server | `true` | yes |
| `confirmModal` | Delete server confirmation | Should a "are you sure you want to delete" modal be shown? | `true` | no |

Upstream's `restartNeeded: true` is modeled with
`sunbird::plugin::settings::request_restart()` in `setting_changed` for
`domain`, `file` and `noDeleteSafety`; `confirmModal` applies live. The
manifest-wide `restart: true` flag is not used.

Settings are pushed to the native library on init and every change as the wire
`domain,file,noDeleteSafety,confirmModal` (`0`/`1`). Native detours also read
these flags live, so toggles take effect immediately while the restart offer
stays for upstream parity.

## Grants

`platform: "windows-x86_64"`, `grants: [native, discord_write]` — imports
`sunbird:plugin/native`, `discord`, `discord-write`, `entities`, `ui`, `host`,
`log`, `settings`, `types`. `discord_write` is used for REST
`DELETE /guilds/{id}` and the `discord-write` grant includes `discord_read`.

## Architecture

```
src/lib.rs            WASM wrapper: settings, native load/options/poll, delete dialog,
                      REST delete, feature C command handling
src/pure.rs           pure policy: settings model, delete plan, options wire,
                      DELETE_GUILD command parsing/snowflake check
native/src/lib.rs     native library: Api v1, fingerprint, logging, detours,
                      exports, startup self-check, command queue
native/src/derive.rs  runtime target derivation + validation (no shipped RVAs)
native/sunhook-sys-stub/  link stub so the DLL uses Sunbird's Api.hook
tools/selfcheck.rs    pure policy self-check
```

### Native startup

`sunbird_native_init` stores Sunbird's `Api` (v1, 112 bytes with compile-time
size/offset assertions), sets up logging, then:

1. Fingerprints the client: `FileVersion`/`ProductVersion`, Sunbird version
   (`Api.query` `version`/`sunbird-version`, fallback launcher exe), image
   base/end/size, `parts.base` and `module_base = parts.base - 0x1000`,
   platform, and an FNV-1a 64-bit hash of up to 8 MiB of executable segments.
2. Selects the loaded image whose minimum segment address equals `parts.base`
   and builds `Index::from_parts(&image, Isa::HOST, parts)` from Sunbird's
   shared `Parts`.
3. Runs **all** derivations/validations before installing any hook.
4. Installs hooks (following entry relays before calling `Api.hook`).
5. Runs the pure startup self-check and logs per-feature status
   (`PASS`/`WARN`/`MISS`).

### Runtime derivation

- **`file` classifier**: `index.source("markup/src/suspicious_download.rs")`
  must yield one validated function (size `0x400..0x900`, push/sub-rsp
  prologue, `ret`, sret return in RAX, inline `bitbucket`/`github.c`/`gitlab.c`
  host constant or extension-list literal load, ≥3 callers or an
  `open_checked`-shaped caller `0x800..0x1400` with ≥8 callees).
  Fallbacks: panic locations ending `suspicious_download.rs` → loaders, then
  executable scan for `movabs rax, "bitbucket"`. Missing/ambiguous → `file`
  disabled.
- **`domain` trust predicate**: `open_checked` from
  `index.source("ops-chat/src/masked_links.rs")` calling the classifier
  (`0x800..0x1400`, ≥8 callees). The trusted-pref loader is the unique loader
  of a stored `&str` slot whose text is exactly
  `libdiscord.masked_link.trusted` with two bool-returning, `ret`-ending,
  `call`-containing direct callers (size `0x60..0x180`) that are direct callees
  of `open_checked`. The larger caller is the domain predicate and must also
  have the allowlist-adapter shape (direct callee in `0x60..0x1e0` calling both
  a `>=0x200` helper and a `0x100..0x200` helper); the protocol predicate is
  validated but never hooked. Fallback: recover `open_checked` as the unique
  common caller of the two shaped predicate callers of the loader. Missing or
  ambiguous → `domain` disabled.
- **Feature C guild-delete handler**:
  - Preferred: intersect
    `index.source("discord-desktop-guild-settings/src/nav/settings/guild/delete_guild.rs")`
    with `index.literal(b"delete_guild::DeleteGuildModal")`; require exactly one
    function. Validation: executable, size `0x200..0x400`, push/sub-rsp
    prologue, ends `ret`/`ud2` (noreturn panic tail), ≥4 known callees,
    exactly one direct caller whose size is `0x40..0x140` (the closure shim),
    and membership in the `delete_guild.rs` source set.
  - Fallback chain: `index.literal(b"gs-delete-server")` page builder → unique
    small callee (size `0x80..0x200`, sole caller is the page builder) →
    RIP-relative `.rdata` closure vtable whose payload size is `0x28`, align is
    `8`, and `call_mut`/`call` slots are equal → closure shim → unique
    `delete_guild.rs` callee passing handler validation.
  - Missing/ambiguous/hook refusal → `guild_delete` disabled (`MISS`/`WARN`),
    features A/B unaffected.

### Detours and ABI

- **`file`**: `unsafe extern "C" fn(sret: *mut u8, url: *const u8, len: usize) -> *mut u8`.
  On: writes 24 zero bytes at `sret`, sets qword 0 to `-1` (observed `Option`
  niche `None`), returns `sret` (RAX), no original call. Off: calls original as
  the final expression with no droppable locals alive.
- **`domain`**: `unsafe extern "C" fn(ctx: usize, url: *const u8, len: usize) -> bool`.
  On: returns `true` in AL, no original call. Off: calls original as the final
  expression. Protocol predicate never hooked.
- **`noDeleteSafety`**: `unsafe extern "C" fn(guild_id: u64, a2: usize, a3: usize, a4: usize, a5: usize)`
  (void; Win64 RCX=guild id). On: validates `guild_id != 0 && (guild_id >> 22) != 0`,
  enqueues `DELETE_GUILD\t<guild_id>`, returns without calling the original
  (the typed-name modal never opens). Implausible ids are rejected and logged,
  never queued. Off: calls the original as the final expression, leaving the
  native flow untouched.

All detours are installed once; atomic option flags switch between bypass and
pass-through without re-hooking. First hit per mode is logged once, every call
increments a counter, and `always_trust_status` reports hook/counter/option
state.

### Bridge exports (Sunbird `Call` ABI)

- `sunbird_native_init(const Api*) -> i32`, `sunbird_native_unload()`.
- `always_trust_set_options(arg, len, reply, slot)` — accepts
  `"d,f,n,c"` with `0`/`1`, stores atomics, logs changes, replies `ok` or
  `err: ...`.
- `always_trust_poll(arg, len, reply, slot)` — replies with queued commands,
  one per line. Currently `DELETE_GUILD\t<guild_id>`.
- `always_trust_status(arg, len, reply, slot)` — replies with feature statuses,
  hook flags, hit counters, enqueue flag and options.

### WASM feature C flow

`deferred` (tag 0) polls `always_trust_poll` every 150 ms. For each
`DELETE_GUILD\t<id>`:

1. `pure::parse_delete_guild_command` validates the decimal id and snowflake
   shape.
2. `Options::load()` is checked: if `noDeleteSafety` is off, the command is
   ignored with a warning (defense in depth; native does not enqueue then).
3. If `confirmModal` is on, `ui.open_dialog` opens a small Sunbird dialog with:
   - title `Delete server?`
   - body text `It's permanent, if that wasn't obvious.`
   - footer `Cancel` (`ButtonStyle::Secondary`) and `Delete`
     (`ButtonStyle::Danger`).
   Footer button tags receive `ui_handler::on_event` `Event::Press`; the root
   tag receives `Event::Dismissed`. Dropping the `Mounted` handle closes the
   dialog. Only `Delete` schedules `DELETE /guilds/{id}` (via `defer` tag
   `0x10`); `Cancel` and dismiss log and do nothing. `Delete` is `Danger` (not
   `Primary`), so Enter does not confirm it. A second command while a dialog is
   open is ignored.
4. If `confirmModal` is off, the command is scheduled for immediate deletion
   with no dialog.
5. `delete_guild` sends `discord_write::send(Write { method: Delete, path:
   "/guilds/{id}", body: None })` with an in-flight de-duplicator per guild id.
   Non-2xx responses and request errors are logged and shown with `ui.toast`
   (`Delete failed: HTTP <status>` / `Delete failed: request error`). Response
   bodies, guild names and user content are never logged; numeric guild id is
   logged locally.

`setting_changed` still requests a restart for `domain`, `file` and
`noDeleteSafety` and pushes live flags to native for all four settings.

### Logging

The native library appends to `<sunbird home>/storage/always-trust-native.log`
(home from `Api.query("home")`, fallback `%LOCALAPPDATA%\DiscordPhoenix\sunbird`)
and mirrors lines through `Api.log` so they appear in Sunbird's log ring as
`[always-trust] ...`. Lines include fingerprint, `file:`/`domain:`/`guild_delete:`
derived anchors/RVAs, `status=PASS/WARN/MISS`, hook install results, option
changes, detour first hits/counters, queue events, self-test and unload. The
WASM wrapper logs native load/poll/dialog/delete outcomes. No token, URL or
user content is logged.

## Build

Requires the pinned Sunbird SDK rev
`f215d3acb6178fdba9d79081217a8113791be3b1` (Sunbird
`2026.12.17.1810-f215d3acb`) for both crates, Rust with
`wasm32-unknown-unknown` and a matching wasm32 sysroot, `wasm-tools` 1.264.0,
and `rustc` for the self-check.

```powershell
.\build.ps1
```

`build.ps1` discovers the sysroot, `wasm-tools` and cargo, then:

1. If `native\Cargo.toml` exists, builds the DLL with
   `cargo build --release --target x86_64-pc-windows-msvc` (in `native/`),
   computes its SHA-256, patches `const NATIVE_DLL_SHA256` in `src/lib.rs`,
   and copies the DLL to `dist\always-trust-native.dll`.
2. Runs the WASM release build with the sysroot rustflags config.
3. Runs `wasm-tools component new` → `dist\always-trust.wasm` and
   `wasm-tools validate --features component-model`.
4. Runs `tools\selfcheck.rs` with plain `rustc`.

Native unit/offline derivation checks (does not touch live Discord; parses the
installed `Discord.exe` with `phoenix_sigs::file::BinaryFile` if present and
prints derived RVAs for A, B, C and the C fallback):

```powershell
cargo test --manifest-path native\Cargo.toml -- --nocapture
```

## Deploy (local testing)

```powershell
.\deploy.ps1 -DryRun   # build/validate/selfcheck, print install targets, touch nothing
.\deploy.ps1           # build and install WASM + native DLL + native.json entry
.\deploy.ps1 -Restart  # also restart Discord through the Sunbird launcher
```

`deploy.ps1` locates the data directory at
`%LOCALAPPDATA%\DiscordPhoenix\sunbird` (override with `-DataDir`). It calls
`build.ps1`, copies `dist\always-trust.wasm` to `plugins\always-trust.wasm`,
copies `dist\always-trust-native.dll` to `native\<sha256>.dll`, and updates
**only** the `always-trust` entry of `native.json` (`libraries` and `running`
set to the pinned hash), preserving all other plugins' entries and cached
libraries. A stale `always-trust` hash is removed only if no other entry still
lists it.

`native::load` requires an `https://` URL and checks the saved copy at
`<data>\native\<sha256>.dll` first. Local deploys work offline: the saved copy
matches the pinned SHA-256 and the `native.json` entry allows it, so no
download occurs. Release `v0.3.0` hosts the DLL at `NATIVE_DLL_URL` with the
exact pinned bytes; after changing the native library, republish the release
asset before updating the URL/hash or switching to a hosted release.

## Verification status

Live verification on Sunbird `2026.12.17.1810-f215d3acb` / Phoenix `2.0.101321`
(Windows x86-64) passed for install/SHA integrity, settings persistence,
`domain`/`file` toggles and UI behavior, and clean uninstall/reinstall. Evidence:
`docs/evidence/final-20261218-1638/REPORT.md` and
`docs/evidence/uninstall-20261218-1649/REPORT.md`. Feature C startup derivation
and hook installation passed, but its live dialog/delete flow remains
blocked/untested because no disposable guild was available.

## Known risks and limits

- Feature C (guild delete) has only static/offline verification and a passing
  startup hook install; live dialog interaction and REST delete must be
  exercised on a disposable owned guild (never a real one). Features A/B were
  live-verified.
- Feature C uses REST `DELETE /guilds/{id}` via `discord_write::send`, which has
  no custom MFA header support. Owners with MFA enabled may receive a non-2xx
  response (logged + toasted); the native modal/MFA flow is not reproduced.
  Unlike the native action, the settings page/cache refresh relies on the
  gateway `GUILD_DELETE` event.
- Feature C suppresses the native Delete Server modal but does not close the
  Server Settings page itself; the gateway update is expected to refresh the
  guild list/UI.
- The `file` detour relies on the observed 24-byte `Option` representation
  (`qword0 = -1`); a future representation change needs re-validation.
- The `noDeleteSafety` detour suppresses the original handler for valid ids
  and rejects implausible ids without queuing; it does not additionally check
  guild-store membership before showing the dialog.
- Derivation fails closed per feature (`MISS`) or uses fallbacks (`WARN`); no
  derived addresses are cached on disk across builds.
- The native library is Windows x86-64 only (`platform: "windows-x86_64"`).
  Linux, macOS and arm64 clients are not implemented or validated: this
  project has no non-Windows Phoenix binaries, ABI evidence or Rust toolchains
  to build and test against.

## License

GPL-3.0, matching Equicord. See `LICENSE`.
