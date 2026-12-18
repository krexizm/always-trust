# AlwaysTrust → Sunbird (Discord Phoenix): API, upstream semantics, feasibility and build research

**Scope:** scout/research only. No source files of the project or live Sunbird install were modified.

**Bottom line**

| Feature | Public WASM API only? | Verdict / native hook needed |
|---|---|---|
| `domain` — remove Discord's "Leaving Discord" untrusted-domain warning | **No** | A native library (WASM `native` grant + `sunbird_native_init` DLL) must hook Discord's masked-link trust predicate (or modal path). Sunbird's `ui.open_url` only opens links *the plugin itself* opens; it does not change clicks on Discord messages/embeds. |
| `file` — remove the "Potential(ly) Dangerous Download" warning | **No** | Native library must hook/suppress the suspicious-download decision (preferred, so the normal download/open path still runs) or the `SuspiciousDownloadDialog` trigger. The web patch anchor (`bitbucket.org`) does not exist in the Phoenix binary. |
| `noDeleteSafety` + `confirmModal` — delete a server without typing its name, with an optional "Delete server?" confirmation | **Not 1:1** | A WASM-only approximation is possible (add a guild context-menu row, confirm with `ui.choose`, call REST delete via `discord_write::send`), but it cannot alter Discord's built-in Server Settings → Delete Server page/modal or call the client's own `deleteGuild`. 1:1 behavior requires a native hook on the Delete Server click path; confirmation can be a Sunbird/WASM dialog over a native↔WASM polling bridge, or native can call Discord's own delete action. |

The three features are independent. In Phoenix's embedded docs, trusted links still run the download/suspicious-file check, so patching domain trust alone does not suppress the download warning.

---

## 1. Pinned Sunbird revision and verified source

| Item | Verified value |
|---|---|
| Installed version (`%LOCALAPPDATA%\Sunbird\version.txt`) | `2026.12.17.1810-f215d3acb` |
| Full commit SHA (GitHub API `repos/sunbird-tools/sunbird/commits/f215d3acb617`) | `f215d3acb6178fdba9d79081217a8113791be3b1` |
| Commit date / subject | 2026-12-17T18:10:06Z, `plugin-harness: start the fake's ids past 40 bits` |
| Installed `phoenix.dll` | FileVersion/ProductVersion `0.8.5.0`, 37,497,344 bytes, SHA-256 `EA72C3AB3B0DE4D472CF3046A6BFD95D0700EE20EB3E5F0D81837051C66FEA54` |
| Workspace version in source | `0.8.5` (`S/Cargo.toml:29`) |
| Matching source tree | `C:\Users\Krexizm\AppData\Local\Temp\opencode\sunbird-main-src\sunbird-tools-sunbird-f215d3a` |
| Matching cargo git checkout | `C:\Users\Krexizm\.cargo\git\checkouts\sunbird-c5bf52c35d06cdd4\f215d3a` — `git log -1` is `f215d3acb6178fdba9d79081217a8113791be3b1 2026-12-17T13:10:06-05:00` |
| Tree comparison | 835 files in the temp source vs 836 in the git checkout; SHA-256 identical for every common file; only extra file is `.cargo-ok` in the checkout. |
| Installed Discord Phoenix (`%LOCALAPPDATA%\DiscordPhoenix\app\Discord.exe`) | FileVersion/ProductVersion `2.0.101321`, 502,441,400 bytes |
| Pinned Discord build in source (`S/web/discord.json`) | Windows x86_64 `2.0.101321` (previous `2.0.100825`) |

Let `S = C:\Users\Krexizm\AppData\Local\Temp\opencode\sunbird-main-src\sunbird-tools-sunbird-f215d3a`. Paths below are relative to `S` unless marked otherwise.

---

## 2. Public WIT / SDK API inventory for `f215d3a`

### 2.1 Worlds and grants

`S/wit/worlds.wit:12-92`, `S/crates/sdk-macros/src/lib.rs:38-91,137-199`.

- `world base` imports `host`, `log`, `storage`, `settings`, `ui`, `tweaks`, `appearance`, `commands`, `regex`, `json`; exports `lifecycle` (`init`, `deferred`).
- A grant selects a `with-*` world; the macro builds the component's imports from `grants: [...]` and compiling a handler without its grant fails (`sdk-macros/src/lib.rs:989-1020`).
- Grant names in `#[sunbird_sdk::plugin(grants: [...])]`:

| Grant | Imported interface(s) | Notes |
|---|---|---|
| `gateway` | `gateway`, `stores` | Post-Discord gateway subscriptions and read-only cache SQL. |
| `rewrite` | includes `with-gateway`, plus `rewrite` | Pre-Discord event interception/drop/rewrite/enqueue. |
| `discord_read` | `discord`, `entities` | REST GET as the signed-in user, request/response observation. |
| `discord_write` | includes `with-discord-read`, plus `discord-write` | REST writes, request/response interception, account/voice helpers. |
| `http` | `http` | Arbitrary-host HTTP fetch; also required for opening non-Discord links via `ui.open_url`/`http.open_url`. |
| `messages` | `messages` | Message send hooks and emoji/sticker pick hooks. |
| `native` | `native` | Download/load a pinned native library and call its exports. User approval gate. |
| `gateway_send` | `gateway-send` | Intercept outgoing gateway frames by opcode (desktop only). |

Manifest fields accepted by the plugin macro (`sdk-macros/src/lib.rs:98-133,143-188`): `grants`, `description`, `version`, `author`, `platform` (string or list: `"desktop"` / OS names), `warning`, `enabled`, `unlisted`, `restart`, `min_sunbird`, `min_discord` (`YYYY-MM-DD`), `tags`, `settings` (a `#[derive(Settings)]` struct).

`platform: "desktop"` is appropriate for these three features; mobile Sunbird has no desktop Phoenix native hook path.

### 2.2 Host, lifecycle, logging, storage (`wit/worlds.wit:3-9`, `wit/types.wit:23-65`)

```wit
init: async func() -> result<_, string>;
deferred: async func(tag: u32, id: u64);
running-on: func() -> platform;         // android|ios|windows|linux|macos
sunbird-version: func() -> string;
current-user: func() -> option<u64>;
now: func() -> u64;
local-offset: func(at: u64) -> option<s32>;
sleep: async func(ms: u32);           // max 1 hour
defer: func(tag: u32, id: u64);
log::write: func(level: level, text: string);
storage::{get,set,delete,keys};         // JSON strings; host-owned plugin file
```

`defer` schedules `lifecycle.deferred(tag,id)` after the current call returns; `init` returning starts it. Standard long-running work is `init -> defer(0,0) -> loop { sleep(150).await; ... }` (see prior-art plugins).

### 2.3 Settings API (`wit/settings.wit:1-93`, `crates/sdk-macros/src/settings.rs:1-291`)

WIT surface:

```wit
record spec { key: string, title: string, description: option<string>, kind: kind }
variant kind {
 switch(switch-spec), text(string), multiline(string), secret(string),
 select(select), number(f64), button(option<icon>),
}
record switch-spec { default: bool, holds: option<hold> }
define: func(specs: list<spec>);
get: func(key: string) -> value;        // switch(bool)|text(string)|number(f64)|none
define-shortcuts: func(shortcuts: list<shortcut>);
request-restart: func();
cancel-restart: func();
// settings-handler: on-change(key, value), on-press(key)
```

`#[derive(sunbird_sdk::Settings)]` supports field types `bool` (switch), `String` (text/multiline/secret), `f64` (number), and a `#[derive(sunbird_sdk::Choice)]` enum (select). Field attributes: `#[setting(key, title, description, default, multiline, secret, tweak, hide)]`; all four AlwaysTrust settings map cleanly to `bool` switches. `setting_changed(OptionsKey, Options)` is generated; `Options::load()` reads current values from the host.

**Restart semantics (important for `restartNeeded`):**

- Manifest `restart: true` adds the plugin to `RESTART_PENDING` on every setting change, install/uninstall, or toggle (`crates/runtime/src/lib.rs:935-944`, `crates/runtime/src/wasm/mod.rs`).
- WIT `settings.request_restart()` / `cancel_restart()` let the plugin request/withdraw a restart for *specific* changes (`crates/runtime/src/wasm/imports.rs:544-560`, `crates/runtime/src/lib.rs:946-962`). The host offers "Restart Discord?" when the user leaves Sunbird settings (`crates/runtime/src/lib.rs:963-993`; called from `crates/runtime-desktop/src/settings.rs:984,995`).
- Therefore, to mirror upstream (`domain`, `file`, `noDeleteSafety` need restart; `confirmModal` is live), do **not** set manifest `restart: true` indiscriminately; either request restart in `setting_changed` only for the first three keys, or make the native hooks read the live setting values and avoid restarts entirely.

### 2.4 UI / dialog / modal / toast API (`wit/ui.wit`)

Available node components (`ui.wit:7-70,218-274`): `row`, `column`, `text`, `button` (styles `primary|secondary|ghost|pill|icon|danger`), `input` (single/multiline), `scroll`, `image`, `icon`, `toggle`, `divider`; plus native controls created with `node.create-select`, `create-segmented`, `create-progress`, `create-slider`, `create-range`, `create-radio`, `create-checkbox`, `create-badge`, `create-markup`, `create-hover-row`, `create-server-icon`. `node.update` changes a component in place; `insert(child,before)`/`remove(child)` mutate trees; `set-input` overrides text.

Top-level UI calls relevant here (`ui.wit:436-579`):

```wit
open-page: func(title: string, root: borrow<node>) -> result<mounted, ui-error>;
open-dialog: func(dialog: dialog, root: borrow<node>, footer: option<borrow<node>>) -> result<mounted, ui-error>;
open-floating-panel: func(title: string, panel: floating-panel, root: borrow<node>, header: option<borrow<node>>) -> result<mounted, ui-error>;
choose: async func(title: option<string>, message: option<string>, options: list<choice>) -> option<u32>;
toast: func(text: string);
notify: func(title: string, body: option<string>, sticky: bool);
copy: func(text: string);
open-url: func(url: string) -> result<_, ui-error>;
```

- `dialog { title, subtitle: option<string>, size: small|medium|large }` (`ui.wit:133-140`). Footer must be a node tree; **buttons in `footer` are lifted into the dialog footer in order**, send `press` to their tags, Enter triggers the primary one, and a `danger` style button is drawn as danger; the root tag receives `dismissed` on close (`crates/runtime-desktop/src/lib.rs:270-345,6262-6326`).
- `choose` takes a title/message and up to `list<choice{label,icon,danger}>`; returns the picked index (0-based) or `None` if dismissed. It is implemented as Sunbird's own native Mana choose dialog (`modal::ask(..., 600s)`); it cannot be called from a blocking hook (`crates/runtime/src/wasm/actions.rs:212-250`; `runtime-desktop/src/lib.rs:1863-1893`).
- `open_url` validates the plugin's permission: `url.starts_with("discord://")` or a web URL whose hosts are allowed; arbitrary hosts need the `http` grant (`crates/runtime/src/permissions.rs:515-520`, `crates/runtime/src/wasm/imports.rs:3102-3110`). It then calls the OS directly with no Leaving-Discord/download check (`crates/runtime-desktop/src/lib.rs:2409-2421`, `crates/ui-desktop/src/lib.rs:473-483`).
- UI event delivery is via `ui-handler.on-event(tag, event, place)` with events `press`, `input(string)`, `submit(string)`, `toggled(bool)`, `dismissed`, `opened(snowflake)` (`ui.wit:588-613`).
- Other plugin-owned UI: `add-message-action`, `add-menu-action(tag, target: user|channel|guild, menu-action)` (adds rows, does not remove/replace Discord rows), `decorate`, `mount` slots, `add-user-panel`, `notify-picture`. Desktop context-menu support is implemented by hooking Discord's menu builders in `crates/runtime-desktop/src/context_menu.rs:670-930`.

Exact dialog example is in prior-art `image-zoom`: `Node::create(tag,&Component::...)`, footer row of `Button`s with tags, `open_dialog(&Dialog{title,subtitle,size}, &root, Some(&footer))`; `ui_event` handles `Press` and `Dismissed` (`image-zoom/src/lib.rs:319-395`).

### 2.5 Gateway, rewrite, stores (`wit/gateway.wit`)

```wit
gateway.subscribe(tag, event: string, filter{channel,guild,author}) -> result<subscription, gateway-error>; // runs after Discord's handler
payload: event, id, channel, guild, author, content, message, channels, json;
stores.sql(query, args: list<string>) -> result<rows,string>;  // read-only SQL over cache, max 10,000 rows
stores.find-message(id) -> option<message>;

rewrite.intercept(tag, event, filter) -> result<subscription, gateway-error>; // runs before Discord's handler
rewrite.set-content(payload, text); rewrite.set-raw-json(payload, json);
rewrite.enqueue(event, json);    rewrite.enqueue-update(message);
rewrite-handler.on-event(tag, borrow<payload>) -> verdict { keep, drop };
```

`gateway-send` (`wit/gateway.wit:110-136`) intercepts outgoing frames by opcode; Identify(2)/Resume(6) are refused; desktop-only. `messages` grant hooks outgoing message text and emoji/sticker picks (`wit/messages.wit`). None of these alters Phoenix's native link-warning or delete-modal UI. A `rewrite` hook could theoretically clear the `should-show-link-not-discord-warning` message flag (`wit/entities.wit:18-37`, `message.set-flags`), but that flag is only one input in Discord's link check, not the domain-trust predicate, so it is not equivalent to `domain`.

### 2.6 Discord REST / interception / commands (`wit/discord.wit`)

- `discord.get(path) -> result<response{status,body}, request-error>`; `observe(tag, route)` yields response observations; `discord-handler.on-response`.
- `discord-write.send(write{method: post|put|patch|delete, path, body: option<string>}) -> result<response, request-error>`; path is relative to the API base and must start with `/` (`crates/runtime/src/wasm/imports.rs:1369-1399`).
- `discord-write.intercept-requests(tag, route)` / `intercept-responses(tag, route)` with `discord-write-handler.on-request(...) -> keep|drop|replace` and `on-response(...) -> option<response>`. Protected credential paths (`/auth/`, `/mfa/`, `/oauth2/`, etc.) are never shown to hooks (`crates/runtime/src/discord.rs:144-160`).
- **`discord-write.command(name,args)` is non-functional on this rev:** WIT doc says Discord 2.0.101321 removed named client commands; host always returns `Err(format!("Discord has no {name} command anymore"))` (`wit/discord.wit:111-113`, `crates/runtime/src/wasm/imports.rs:1464-1470`). Do not design the delete feature around `command(...)`.
- Other helpers: `mark-read`, `set-game-activity`, `set-account-switch`, `voice(toggle-mute|toggle-deafen|leave)`, `authorize`. These do not include guild deletion.

`discord-write.send` is the clean public way to perform REST deletes if a native hook hands the confirmed guild id to WASM (but see caveats below about client cache/UI and MFA/endpoint).

### 2.7 HTTP (`wit/http.wit`)

`http.fetch(request{method,url,headers,body})` follows no redirects and enforces host permissions; `http.open-url(url)` and `ui.open-url(url)` open the system browser. `http.require-grant` exists to retain the `http` import for link/image-only plugins. **Neither opens links on behalf of Discord's own click handlers.**

### 2.8 Native API (`wit/native.wit`, `crates/runtime/src/native.rs`, `crates/sdk-macros/src/lib.rs`)

WASM side:

```wit
load: async func(url: string, sha256: string) -> result<u32, string>;
call: func(library: u32, name: string, arg: list<u8>) -> result<option<list<u8>>, string>;
```

- `load` requires `https://`, a 64-hex `sha256`, and user consent (`native.json` allow-list / warning dialog); cached under `<sunbird data>/native/<sha256>.dll`; it rejects mismatches and calls `sunbird_native_init`.
- Native library ABI, `Api::ABI_VERSION = 1`, `#[repr(C)]` 112 bytes on 64-bit (`crates/runtime/src/native.rs:68-160`):

| Offset | Field | Purpose |
|---:|---|---|
| 0 | `version: u32` | ABI version (1) |
| 8 | `context: usize` | Opaque plugin-library context; pass back to API calls |
| 16 | `log(context, level, text, len)` | Logs as plugin (`0 error, 1 warn, 2 info, 3 debug`) |
| 24 | `hook(context, target, detour, original) -> i32` | Sunbird's ShadowHook inline hook; 0 success, -1 refused/failed; original entry written before patch; hooks removed on unload |
| 32 | `unhook(context, target) -> i32` | Remove one hook |
| 40 | `query(context, what, len, reply, slot) -> i32` | `home`, `backdrop`; desktop also `draw-hooked`, `frames` (`runtime-desktop/src/lib.rs:1446-1455`) |
| 48 | `observe_draw(context, Option<DrawCallback>) -> i32` | Before/after frame callback on the drawing thread |
| 56 | `redraw(context)` | Ask windows for a frame |
| 64 | `index(context) -> *const c_void` | Shared `phoenix_sigs::index::Parts` for `Index::from_parts` (built lazily, may take seconds; call from your own thread) |
| 72 | `cached(context, name, len, reply, slot) -> i32` | Read JSON locator cache keyed by host binary + library; addresses relocated on load |
| 80 | `cache(context, name, value, value_len) -> i32` | Write JSON locator cache |
| 88 | `keep_frames(context, on) -> i32` | Keep visible windows presenting |
| 96 | `present_again(context, pace_with_display)` | Present again without relayout |
| 104 | `backdrop(context, drawing, reason, len) -> i32` | Appended optional field; check `query("backdrop")` first |

Native exports: `int sunbird_native_init(const Api*)` (0 = ok), optional `int sunbird_native_early(const Api*)` (loader runs it on later starts before Discord code; first load asks restart), optional `void sunbird_native_unload(void)`, and `Call`-ABI exports for `native::call`:

```rust
type Call = unsafe extern "C" fn(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void);
type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);
```

Key constraints from `crates/runtime/src/native.rs` and project `AGENTS.md`:

- `Api::hook` uses ShadowHook in unique mode: a second hook on the same function is refused (`-1`). Sunbird's runtime already hooks some Discord functions; inspect for entry relays (`E9`, `FF 25`, `48 B8 ... FF E0`), follow them, or pick an unclaimed caller/neighbor.
- `Api::hook` takes **runtime** addresses; locators/IDA values are image-relative (PE: `IDA_VA = 0x140000000 + RVA`, runtime = module_base + RVA; `module_base = parts.base - 0x1000` in tested builds). Normalize defensively.
- Hook ABI hazards are real: Win64 argument order RCX/RDX/R8/R9, hidden sret pointer in RCX, 16-byte/fat-pointer returns in RAX:RDX. Do parsing/logging before calling the original; return the original's result last so RDX is preserved. Sunbird's `hook_sret` helpers exist at `crates/runtime-desktop/src/lib.rs:420-472` for its own hooks.
- Every hook is removed on plugin unload; library remains mapped. Re-running `init` on the same image happens on hot reload after `sunbird_native_unload`, so clear state carefully.
- `Api::index` avoids re-indexing Discord. `Api::cache/cached` exist so locators only need deriving once per build, but per project `AGENTS.md` §2.5 every derived offset must still be runtime-validated and invalidated on fingerprint change.
- Plugin settings do not automatically cross the native boundary: pass options to the DLL through a `native::call` export (e.g., `always_trust_set_options`) on init and every `setting_changed`, and poll native for pending events with a `defer` loop (same pattern as `spotifyControls`).

JS/QuickJS plugins with the `native` permission also get raw `phoenix.native` introspection in `crates/runtime-desktop/src/js/native.rs` (strings/scan/read/hook debugging); that is a debug/interim surface, not needed for a shipped WASM + native DLL plugin.

---

## 3. Feasibility per feature and relevant Sunbird/Phoenix internals

### 3.1 `domain`: untrusted-domain link warning

**Upstream behavior.** Patch the `MaskedLinkStore.isTrustedDomain(host)` function in Discord's web bundle to `return true` (`equicord-index.tsx:68-75`). This bypasses *only* the domain-trust check; the same `handleClick` path still runs download, blocked-domain, and protocol checks.

**Why WASM-only cannot do it.** Public WASM APIs can:
- subscribe to/rewrite gateway events (`rewrite`) and incoming messages,
- intercept Discord REST requests/responses,
- add plugin-owned UI/menu rows,
- open URLs only from plugin code (`ui.open_url`/`http.open_url`),
but there is no API to hook/replace Discord's message-link/embed click path or the `Leaving Discord` modal, and no DOM/JS in Phoenix. `ui.open_url` would only work if the plugin itself rendered/owned the click, which it does not for normal message links. Clearing `should-show-link-not-discord-warning` via `rewrite` affects only messages carrying that flag, not the general domain-trust decision; not a substitute.

**What Phoenix has (observed in installed `Discord.exe` 2.0.101321).** Read-only string/PE + Capstone scans (scripts kept under `%LOCALAPPDATA%\Temp\opencode\always-trust-research\` and parallel RE scratchpad `...\always-trust-re\`):
- Embedded Rust action docs at file offset `0x14d7d4bd` describe `chat::OpenMessageLink` (message link click / `getOnClick` + `handleClick`): trusted by `isLinkTrusted` when text==URL outside a DM with a non-friend; invites carry the message in their instance id. At `0x14d7d31d` (`chat::OpenCheckedLink`, web `MaskedLinkUtils.handleClick`): `trusted` is the link's own trust, "so only the download, blocked-domain and protocol checks run; else an external link asks first (embeds, link buttons, menus' media links)." `chat::OpenAttachmentLink` (`0x14d7ccbb`) explicitly refreshes the URL then opens the browser "with no Leaving Discord check, or the suspicious-download warning for a file type that can run code."
- UI/localization strings at file offset `0x14cdd418` / `0x14cdd640`: `Leaving Discord` (`MASKED_LINK_ALERT_V2_HEADER`), `This link is taking you to the following website` (`..._WARNING_WEBSITE`), `This link is trying to open **an application on your device**` (`..._WARNING_PROTOCOL`), `Go Back`, `Visit Site`, `Open Link`, button IDs `masked-link-confirm`, `masked-link-back`, `masked-link-callout`.
- Checkbox text at `0x14d03855`: `Trust **{domain}** links from now on` (`MASKED_LINK_ALERT_V2_TRUST_WEBSITE`) and `Trust **{protocol}** links from now on` (`..._TRUST_PROTOCOL`).
- Trust storage keys in the binary: `MaskedLinkStore`, `trustedDomains`, `trustedProtocols`, and tracing/log key `libdiscord.masked_link.trusted`.
- Candidate UI functions (build-specific, **not** stable offsets): `0x7fd8580..0x7fd9348` references the checkbox/button strings and `masked-link-*` IDs; `0x7e814ed..0x7e83cb7` is a ~10 KiB view builder reached from wrapper `0x7fc9280`; `0x7fa1413..0x7fa1834` is an overlay/root builder; `0x7f400f4..0x7f401df` handles the `masked-link-trust` action; `0x8004130..0x8004623` and `0x80048d0..0x8004c2f` read/write `trustedDomains`/`trustedProtocols` preferences; `0xddb632c..0xddb648f` references `libdiscord.masked_link.trusted`.
- The string `bitbucket.org` (upstream's patch anchor) has **0 occurrences** in `Discord.exe`, and `isTrustedDomain` is not a symbol in the stripped binary.

**Native layer required.** A native DLL should locate the shared domain-trust predicate (the `isTrustedDomain` equivalent used by both `OpenMessageLink` and `OpenCheckedLink`) and make it return `true` for `http`/`https` hosts when `domain=true`, leaving protocol, blocked-domain, and suspicious-download checks intact. If a stable predicate signature cannot be found, a fallback is to hook the modal-opening path and open the URL directly, but that would skip the protocol/blocked-domain checks and diverges from upstream; disable only the domain feature if no validated target is found. `trustedDomains`/`trustedProtocols` may help derive the predicate (callers of the trust-store read), but mutating preference lists is not a clean substitute for a predicate hook.

### 3.2 `file`: "Potential(ly) Dangerous Download" warning

**Upstream behavior.** Find the module containing `bitbucket.org` and inject `return null;` at the start of a helper matched by `function \i(\i){` 0..30 chars before `pathname:` (`equicord-index.tsx:76-83`). The helper classifies a URL/file as suspicious; returning `null` means "not suspicious", so Discord never shows the suspect-file warning and proceeds normally. Older versions patched the extension list (`"7z","ade","adp"` → `[]`) or matched `isSuspiciousDownload:`; current Equicord uses `bitbucket.org` as the stable module finder.

**Why WASM-only cannot do it.** No public hook reaches Phoenix's download-warning decision or dialog. `http`/`discord_write` only affect the plugin's own requests; `rewrite` only touches gateway JSON before Discord handles it, not file-download UI checks.

**What Phoenix has (observed on 2.0.101321).**
- Strings: `Potential Dangerous Download` / `SUSPICIOUS_DOWNLOAD_WARNING_TITLE` with an image URL `https://cdn.discordapp.com/assets/content/40db7db5...svg`; body `Woah there! While programs downloaded from the internet may be beneficial, this type of file can damage your device or steal your personal data. Make sure to only run executables from developers that you trust!` (`SUSPICIOUS_DOWNLOAD_WARNING_BODY`); buttons `Close` (`suspicious-download-close`) / `Continue to download` (`SUSPICIOUS_DOWNLOAD_WARNING_DOWNLOAD`, `suspicious-download-continue`). Another resource string spells `Potentially Dangerous Download`.
- UI class name in binary: `discord_desktop_chat::chat::dialogs::link_warnings::SuspiciousDownloadDialog` (near `BlockedDomainDialog`). Action ID `suspicious-download-modal`.
- Modal view builder at `0x6cea021..0x6cea66e` (parallel RE scratchpad `always-trust-re/suspicious_modal.asm`; I independently confirmed the string refs and wrapper). It is called by wrapper `0x68c86b9..0x68c86f1`, which is called from `0x6768185..0x6768242` and `0x676b130..0x676b1b4` (the link-opening/download warning flow).
- `0x6768185` calls `0x83537d0(...)` (a generic trait/vtable dispatch) and picks a path based on the boolean result; one path reaches `0x676add0` → `0x676b130`, the other calls `0x68c86b9` directly. The actual suspicion predicate lives behind that flow, not at `0x83537d0` itself.
- `Discord.exe` contains embedded source paths `.../libdiscord/crates/markup/src/suspicious_download.rs` and `.../libdiscord/crates/ops-chat/src/masked_links.rs`; these are good structural anchors.
- No `bitbucket.org` string exists in `Discord.exe`, so the upstream web regex cannot be copied.

**Native layer required.** Best target is the suspicious-file predicate/decision (return "not suspicious"/false) so the normal link/download continuation still executes when `file=true`. Naively returning early from the modal builder or hiding the dialog risks leaving the download/open action stuck waiting for "Continue to download"; if hooking the modal path, the detour must replicate the continue action (or hook the decision before it). Keep `domain` and `file` independent: the warning runs even for trusted links per `OpenCheckedLink` docs.

### 3.3 `noDeleteSafety` + `confirmModal`: server deletion flow

**Upstream behavior (summary).** Patch the Delete Server button click handler (module found by `.DELETE,onClick(){let`): before the original `let {name:…}=server.guild`, call `HandleGuildDeleteModal(server)`; do not return, let the original continue. `HandleGuildDeleteModal` either opens an `Alerts.show` confirmation ("Delete server?", "It's permanent, if that wasn't obvious.", red/danger `Delete`, `Cancel`; on confirm `GetPropsAndDeleteGuild(id)`) or, when `confirmModal=false`, calls `GetPropsAndDeleteGuild(id)` immediately. `GetPropsAndDeleteGuild` looks up `GuildStore.getGuild(id)` and calls Discord's internal `deleteGuild(id, guild.name)` (found via props `deleteGuild`, `sendTransferOwnershipPincode`). This bypasses Discord's type-the-server-name check while retaining the plugin's own optional confirmation. See §4 for exact injection semantics and history.

**Public WASM options and limits.**
- `add_menu_action(tag, MenuTarget::Guild, ...)` adds a row to the server context menu (desktop only) and receives `(target, guild id)` in `menu_action` (`wit/ui.wit:347-359,463,627-641`; prior-art `server-info/src/lib.rs:116-137`). It cannot remove or replace Discord's existing "Delete Server" server-settings page/button or "Leave Server" row.
- `ui.choose` (two choices) + `discord_write::send` (`DELETE` or `POST` to the guild endpoint) could implement a custom "Delete Server" menu row with our own confirmation, but that is not 1:1: it leaves Discord's built-in flow untouched and relies on a REST endpoint/method choice instead of Discord's `deleteGuild` client action (cache/analytics/error handling may differ).
- `discord_write::command` is unusable here (`Discord has no {name} command anymore`).

**What Phoenix has (observed on 2.0.101321).**
- Server settings page anchor string `gs-delete-server` in function `0x2866afc..0x286bd37`; sidebar item key `guild_delete_sidebar_item` (`Delete Server` / `DELETE_SERVER`).
- Delete modal builder `0x2989eba..0x298a785` (parallel RE scratchpad `always-trust-re/delete_modal.asm`; I confirmed string refs): localization keys/strings include `DELETE_SERVER_TITLE`, `DELETE_SERVER_BODY`, `DELETE_SERVER_ENTER_NAME`, `DELETE_SERVER_INCORRECT_NAME`, `DELETE_SERVER`, with visible texts `Delete '{name}'`, `Are you sure you want to delete **{name}**? This action cannot be undone.`, `Enter server name`, `You didn't enter the server name correctly`, `Cancel`, `Delete Server`; footer button IDs `delete-guild-cancel`, `delete-guild-confirm`. Wrapper `0x256b0f0..0x256b209` calls the modal builder. Disassembly also shows a conditional section before the typed-name field keyed off a property at `[r14+0x78]`/`[r14+0x79]` (likely extra account-verification/MFA UI; label not confirmed by strings) — preserve/fall back to Discord's own modal when extra verification is required, or deletion may fail for MFA-protected owners.
- The actual Delete Server click/open handler that invokes this modal is **not yet identified** in the current scratchpad (open question for the RE agent). The modal builder itself is the render function, not the click handler.

**Native layer required for 1:1.** Hook the Delete Server button click/open path (or submit path) so that when `noDeleteSafety=true`:
1. If `confirmModal=true`, show a "Delete server?" confirmation (Sunbird `ui.choose`/`open_dialog` via native→WASM polling bridge is the cleanest UI, or a native dialog); on confirm perform deletion; on cancel do nothing.
2. If `confirmModal=false`, delete immediately without a modal.
3. If `noDeleteSafety=false`, let Discord's original typed-name modal run unchanged.

Deletion action choices:
- Invoke Discord's own delete-guild function (handles the client cache/UI close/MFA expected behavior) — preferred if RE identifies a stable callable.
- Or call REST through `discord_write::send`: official public API is `DELETE /guilds/{guild.id}`; the separate project-phoenix reconstruction uses `POST /guilds/{guild}/delete` (`project-phoenix-main/crates/phoenix-api/src/rest/guild_server.rs:334`). Confirm which endpoint Phoenix 2.0.101321's client uses before implementing; a successful gateway `GUILD_DELETE` should update UI but MFA-required accounts need the original handling.
- Do not bypass MFA or silently delete without confirmation when `confirmModal=true`. Use only throwaway test servers for live validation.

**Native↔WASM bridge (proven pattern):** native DLL maintains a pending-delete queue `(guild_id, name)` recorded from the hook; WASM `deferred` loop polls `native::call(lib, "poll", ...)` every ~150 ms, opens `choose`, and either confirms (calls native `confirm_delete`/REST) or cancels. For `confirmModal=false`, native can perform deletion directly on the click. Because `Api` has no host-to-plugin callback, polling is the established pattern (`AGENTS.md` §4, `spotifyControls` native bridge).

### 3.4 Existing Sunbird hooks / built-in plugins / runtime desktop audit

Searched `S/crates/runtime-desktop/src`, `S/crates/sigs/src`, `S/plugins/*`, and `S/wit` for `always trust`, `trusted domain`, `isTrustedDomain`, `MaskedLinkStore`, `untrusted domain`, `potentially dangerous`, `dangerous download`, `suspicious file`, `delete safety`, `confirmModal`, `guild_delete`, `delete-guild`:
- **No built-in plugin or runtime-desktop feature currently hooks trusted-domain checks, link warnings, suspicious downloads, or the guild delete flow.** `alwaysTrust` is not in `S/plugins/`.
- Built-ins that touch guilds only consume gateway events (e.g. `new-guild-settings/src/lib.rs:437-443` subscribes `Hook::GuildCreate`/`GuildDelete`; `voice-indicator` subscribes `GuildLeave`). `dearrow`'s `trusted` is its own Crowd branding, unrelated.
- `crates/runtime-desktop/src/lib.rs:491-671` lists every runtime `feature(...)` hook: access gate, settings, modal overlay/dismiss, context menus, gateway, composer, reactions, voice, etc. None cover link warnings/downloads/guild delete.
- `crates/runtime-desktop/src/context_menu.rs` only injects plugin menu rows into Discord's user/channel/message/guild context menus (hooking `MessageContextMenu` and item list builders at `:670-930`); it does not remove or override Discord's built-in actions.
- `crates/runtime-desktop/src/modal.rs` hooks `Workspace::render_overlays` / `WindowRoot::render` (`:3071-3230`) and composes Discord's own `mana_html::hosted::modal::Modal` (renamed `leyline` in newer builds) for **Sunbird's** pages, dialogs, and `choose` (`:2507-2690`). This explains why `ui.open_dialog`/`ui.choose` render as native Discord-style modals, but it does not expose a way to intercept or replace Discord's own `LinkWarning`/`SuspiciousDownload`/`DeleteServer` modals.
- `crates/runtime/src/wasm/imports.rs` + `crates/runtime/src/wasm/pages.rs` implement the WASM-facing page/dialog/choose queues; `ui.choose` runs in a background thread (blocking-hook calls return `None`), and mounted handles unregister on drop.
- `crates/runtime-desktop/src/lib.rs:2409-2421` + `crates/ui-desktop/src/lib.rs:473-483`: Sunbird's own `open_url` goes straight to the OS browser (only `http`, `https`, `discord` allowed), no Discord warning.

### 3.5 Runtime hooking internals relevant to implementation

- **Desktop startup / hooks:** `crates/runtime-desktop/src/lib.rs:490-671` (`prepare`) runs from the loader/APC before Discord threads start and hooks many Discord functions; the gateway registry is swapped via `phoenix_runtime::hook` (`crates/runtime/src/lib.rs:1281`). Native plugin `Api::hook` installs additional inline hooks via ShadowHook. Runtime's modal/context-menu hooks may already claim functions nearby; check for relays and don't hook `render_overlays` (already claimed by `modal.rs`).
- **Locators:** `phoenix-sigs` scans the executable's panic-location/source strings and code structure (`crates/sigs/src/locate/*`, `Index::source("...")`, `Index::literal`, `Func::{start,end,size,calls,callers,steps}`, `locate::*`). Plugins locate through `Api::index` → `Index::from_parts(&image, Isa::HOST, parts)`; index construction can take seconds, so do it off the UI thread and cache/validate.
- **UI code map from binary strings:** Rust panic-location metadata preserves full source paths and doc snippets, e.g. `discord-desktop-chat::chat::dialogs::link_warnings::{BlockedDomainDialog, SuspiciousDownloadDialog}`, `discord-desktop-base::features_ui::masked_link::{UrlCallout, MaskedLinkBody}`, `libdiscord::crates/markup/src/suspicious_download.rs`, `libdiscord::crates/ops-chat/src/masked_links.rs`. Use these with `sigscan`/`Index::source`/`Index::text` to derive stable locators rather than hardcoded RVAs.
- **ABI / stability:** all addresses above are single-build observations on 2.0.101321. Never ship them. Per `AGENTS.md` §2.5: fingerprint client at load, locate with at least two anchors, validate derived values, degrade per-feature, re-derive after updates, self-test, log pass/fail.

---

## 4. Upstream Equicord `alwaysTrust` 1:1 behavior

Sources:
- Equicord current: `https://github.com/Equicord/Equicord/blob/main/src/plugins/alwaysTrust/index.tsx`, `.../README.md`
- Local copies: `%LOCALAPPDATA%\Temp\opencode\always-trust-research\equicord-index.tsx` (SHA-256 `39132788B02433A79B5C77BD944C437BD3A27F8C3CE48E0959E6A4F8006B16F4`), `equicord-README.md`
- Git history cloned to `%LOCALAPPDATA%\Temp\opencode\always-trust-research\equicord`

### 4.1 Settings (defaults and restart behavior)

| Key | Type | Default | `restartNeeded` | Description (upstream text) | Read when |
|---|---|---:|---:|---|---|
| `domain` | boolean | `true` | `true` | "Remove the untrusted domain popup when opening links" | Patch predicate at startup; false = untrusted-domain patch not applied. |
| `file` | boolean | `true` | `true` | "Remove the 'Potentially Dangerous Download' popup when opening links" | Patch predicate at startup. |
| `noDeleteSafety` | boolean | `true` | `true` | "Removes the enter server name requirement when deleting a server" | Patch predicate at startup. |
| `confirmModal` | boolean | `true` | absent/false | "Should a \"are you sure you want to delete\" modal be shown?" | Read live inside `HandleGuildDeleteModal` on each delete click. |

All four default to `true`. `isModified: true` in Equicord (fork-modified plugin); original authors `zt`, `Trwy`; standalone `NoDeleteSafety` author `Samwich`.

### 4.2 Exact patches and semantics

Current Equicord source lines 67-92:

```ts
patches: [
    {
        find: '="MaskedLinkStore",',
        replacement: { match: /(?<=isTrustedDomain\(\i\){)return \i\(\i\)/, replace: "return true" },
        predicate: () => settings.store.domain
    },
    {
        find: "bitbucket.org",
        replacement: { match: /function \i\(\i\){(?=.{0,30}pathname:\i)/, replace: "$&return null;" },
        predicate: () => settings.store.file
    },
    {
        find: ".DELETE,onClick(){let",
        replacement: { match: /let\{name:\i\}=(\i)\.guild/, replace: "$self.HandleGuildDeleteModal($1);$&" },
        predicate: () => settings.store.noDeleteSafety
    }
]
```

- **Domain patch:** finds the module containing `="MaskedLinkStore",`; regex lookbehind matches `isTrustedDomain(<ident>){return <expr>;` and replaces the return expression with `true` (keeping the function shape). Result: `isTrustedDomain(host)` always returns true for any host; other link checks (protocol, blocked domain, suspicious file/download) still run. It does not modify stored `trustedDomains`.
- **File patch:** finds the module containing `bitbucket.org`; appends `return null;` immediately after the opening of a unary helper whose first ≤30 characters lead to `pathname:<ident>` (the URL/suspicious-file classifier). `$&` re-emits the matched `function X(Y){`, then `return null;` makes the helper classify nothing as suspicious. Result: the "Potentially Dangerous Download" modal is not shown; the normal open/download proceeds. Earlier history: originally replaced the JSON extension array (`"7z","ade","adp"` → `[]`), then matched `isSuspiciousDownload:`, then `bitbucket.org`; the regex lookahead changed from 60 chars `.parse(` to 30 chars `pathname:` in `3f61fe72`.
- **Delete patch:** finds the module containing the substring `.DELETE,onClick(){let`; matches `let{name:<id>}=<serverExpr>.guild` and prepends `$self.HandleGuildDeleteModal(<serverExpr>);` before the original `$&`. It does **not** replace the original handler, does not `return`, and does not await the returned Promise.

### 4.3 What the delete confirmation modal looks like / does

`HandleGuildDeleteModal(server)` (`equicord-index.tsx:93-106`):

- If `confirmModal` is true: calls `Alerts.show({...})` and returns its Promise:
 - **title:** `Delete server?`
 - **body:** `<p>It's permanent, if that wasn't obvious.</p>`
 - **confirmColor:** `"danger"` (current Equicord; older fork used `Button.Colors.RED`)
 - **confirmText:** `Delete`
 - **cancelText:** `Cancel`
 - **onConfirm:** `GetPropsAndDeleteGuild(server.id)` → `GuildStore.getGuild(id)`; if found calls `DeleteGuild(id, guild.name)` where `DeleteGuild = findByPropsLazy("deleteGuild", "sendTransferOwnershipPincode").deleteGuild`.
- If `confirmModal` is false: directly returns `GetPropsAndDeleteGuild(server.id)` — no confirmation at all; deleting starts immediately after the click.
- Cancel/dismiss does nothing (no delete). The typed-server-name requirement is never shown because the plugin bypasses that modal with Discord's internal `deleteGuild(id, name)`.

### 4.4 Does `HandleGuildDeleteModal` replace or run before the original handler?

**It runs before the original handler and does not replace it.** The replacement is `"$self.HandleGuildDeleteModal($1);$&"`: the plugin call is prepended, then the original `let{name:…}=…guild; …` continues. There is no `return` in the current patch.

Git history shows this changed over time:
- `0d9457e1` (2024-07-18, standalone `equicordplugins/noDeleteSafety`): match `/let \i=(\i).toString\(\)/`, replace `"...;return;$&"` — explicitly returned **before** the original handler.
- `22316a96` / `870a9c94` matched `/let \i=(\i).guild.toString\(\)/`; `870a9c94` removed `return;`, yielding `"$self.HandleGuildDeleteModal($1);$&"`.
- `eeac01ab` changed match to `/let\{name:\i\}=\i\.guild/` but forgot the capture group, so `$1` was empty/undefined.
- `0f2662b5` (2025-10-12): restored `($1)` so the server object is passed.
- `4411fabd` (2025-09-10): merged standalone NoDeleteSafety into AlwaysTrust (added `noDeleteSafety`, `confirmModal`, migration `start()`; migration removed in `b26b2e1d`).

**User-visible expectation:** clicking Server Settings → Delete Server with `noDeleteSafety=true` runs Equicord's own prompt first; confirming it deletes the server via Discord's `deleteGuild` without ever asking the user to type the server name; cancelling leaves the server alone. **Caveat for a Phoenix port:** because the upstream injection does not suppress the original `onClick`, Discord's original handler also runs after the injected call (in the web client, likely opening/preparing its own modal state). That is a quirk of a regex insertion, not a behavior worth reproducing literally. In Phoenix, hook/intercept the delete path so the plugin's confirmation *replaces* Discord's typed-name modal cleanly; do not blindly open a second modal and also let the original typed-name flow appear behind it.

Vencord upstream (not Equicord) has only `domain` and `file`; the delete feature comes from Equicord's merged NoDeleteSafety plugin. Current Equicord README is just: "Removes the annoying untrusted domain and suspicious file popup".

---

## 5. Local prior-art patterns worth reusing

Surveyed read-only under `C:\Users\Krexizm\Desktop\sunbird project\`:

| Project | Reusable pieces / paths |
|---|---|
| `spotifyControls` | Full WASM wrapper + native DLL bridge: `src/lib.rs` (grants `gateway, discord_read, http, native`, `native::load` with SHA-256, `defer` polling loop, settings derive, fallback), `native/Cargo.toml` (`phoenix-hook`/`phoenix-sigs` at rev `de415958…`, `sunhook-sys-stub` patch, cdylib, panic=unwind), `native/src/lib.rs` (`Api` `repr(C)` + size/offset asserts, native log to `<data>/storage/<plugin>-native.log`, pointer/range validation, hook install, `sunbird_native_init/unload`, call exports), `native/src/gpui.rs` (GPUI builders, modal/clickable locators, validation, relay-following fallback, window_validation redraw workaround), `native/CONTRACT.md`, `NOTES.md` (fingerprint, update playbook, hot-reload + clean-restart verification), `deploy.ps1` (builds native DLL, patches SHA into WASM source, builds/validates WASM, copies DLL to `native/<sha>.dll`, updates only its `native.json` entry), `docs/research.md`, `docs/verification-plan.md`, `tools/apply_native_patch.py`, `.github/workflows/test.yml`. **Note:** pinned to rev `de415958…`; update to `f215d3a…` and re-verify locators/API. |
| `whos-watching` | Pure WASM plugin with gateway subscriptions + `stores.sql` + `add_user_panel` + `decorate` + `open_page`, thread-local state pattern, `tools/selfcheck.rs` run with plain `rustc` (no SDK needed). Good template for WASM-side settings/state and self-check. |
| `server-info` | Working `add_menu_action(MENU_TAG, MenuTarget::Guild, ...)` + `menu_action_visible`/`menu_action` + `open_page` + `settings` derive with `#[derive(Choice)]`; example of tag handling and modal rebuild. Good template for a guild context-menu fallback/add-on. |
| `image-zoom` | Working `open_dialog` + footer buttons + `ui_event` tags + `choose(...)` + `MessageAction` + `http.fetch`; clean small reference for Sunbird modal/dialog API and node updates. |

Common build conventions across the four: standalone Cargo crate (`[workspace]`, `[lib] crate-type=["cdylib"]`), `edition = "2024"`, `sunbird-sdk = { git = "https://github.com/sunbird-tools/sunbird", rev = "…" }`, release profile `codegen-units=1, lto=true, opt-level="z", strip=true`; WASM built with `--target wasm32-unknown-unknown --config "build.rustflags=['--sysroot=...']"`, then `wasm-tools component new` + `wasm-tools validate --features component-model`.

Native deployment details from `spotifyControls/deploy.ps1`: copy DLL to `%LOCALAPPDATA%\DiscordPhoenix\sunbird\native\<sha256>.dll`, add/update `{"<plugin>": {"libraries":["<sha>"], "running":["<sha>"]}}` in `native.json` **preserving other plugins' entries**, embed the exact lowercase SHA-256 in WASM (`native::load(url, sha)`), copy `.wasm` to `...\sunbird\plugins\<name>.wasm`. Local dev hot reload uses Sunbird DevTools `PUT /plugins/<name>` with `.wasm`/`.dll` bytes; final verification must relaunch through `%LOCALAPPDATA%\Sunbird\sunbird.exe` (never launch Phoenix directly), ensure Discord process count stays stable/no crash handler, and check `/health`, `/logs`, `/events`, `/plugins`.

---

## 6. Verified build environment for this machine

| Tool | Verified path / version |
|---|---|
| `cargo` | `C:\Program Files\Rust stable MSVC 1.100\bin\cargo.exe` — `cargo 1.100.1 (3acc79c0c …)` |
| `rustc` | `C:\Program Files\Rust stable MSVC 1.100\bin\rustc.exe` — `rustc 1.100.1 (20ddd…-25)` |
| wasm32 sysroot | `C:\Users\Krexizm\AppData\Local\Temp\opencode\sysroot` (contains `lib/rustlib/wasm32-unknown-unknown/lib/...`) |
| `wasm-tools` | `C:\Users\Krexizm\AppData\Local\Temp\opencode\wasm-tools\wasm-tools-1.264.0-x86_64-windows\wasm-tools.exe` — `wasm-tools 1.264.0` |
| Python (research/RE helper) | 3.14.7 with `pefile 2024.8.26`, `capstone 5.0.7` |
| Installed Sunbird data | `%LOCALAPPDATA%\DiscordPhoenix\sunbird\` (`plugins/`, `native/`, `native.json`, `locators.json`, `storage/`; **do not read/log `debug-shell-token`**) |
| Launcher | `%LOCALAPPDATA%\Sunbird\sunbird.exe` (0.8.5.0) |

Standalone plugin `Cargo.toml` dependency pattern for this rev:

```toml
[package]
name = "always-trust"
version = "0.1.0"
edition = "2024"
publish = false

[workspace]

[lib]
crate-type = ["cdylib"]

[dependencies]
sunbird-sdk = { git = "https://github.com/sunbird-tools/sunbird", rev = "f215d3acb6178fdba9d79081217a8113791be3b1" }

[profile.release]
codegen-units = 1
lto = true
opt-level = "z"
strip = true
```

Native crate (`native/Cargo.toml`) pattern:

```toml
[dependencies]
phoenix-hook = { git = "https://github.com/sunbird-tools/sunbird", rev = "f215d3acb6178fdba9d79081217a8113791be3b1" }
phoenix-sigs = { git = "https://github.com/sunbird-tools/sunbird", rev = "f215d3acb6178fdba9d79081217a8113791be3b1" }

[patch."https://github.com/sunbird-tools/sunhook"]
sunhook-sys = { path = "sunhook-sys-stub" }

[profile.release]
codegen-units = 1
lto = true
opt-level = "z"
strip = true
panic = "unwind"
```

Build/validate commands (adapt crate/lib names):

```powershell
$env:PATH = "C:\Program Files\Rust stable MSVC 1.100\bin;$env:PATH"
$sysroot = "$env:LOCALAPPDATA\Temp\opencode\sysroot"
$wasmTools = "$env:LOCALAPPDATA\Temp\opencode\wasm-tools\wasm-tools-1.264.0-x86_64-windows\wasm-tools.exe"
cargo build --release --target wasm32-unknown-unknown --config "build.rustflags=['--sysroot=$sysroot']"
& $wasmTools component new target\wasm32-unknown-unknown\release\always_trust.wasm -o dist\always-trust.wasm
& $wasmTools validate --features component-model dist\always-trust.wasm
# native crate:
Push-Location native; cargo build --release --target x86_64-pc-windows-msvc; Pop-Location
```

No build was run during this scouting pass; these commands/versions come from prior-art scripts and tool `--version` output, not from compiling AlwaysTrust.

DevTools/debug shell (for implementation phase): localhost `http://127.0.0.1:4242`; endpoints `GET /logs`, `POST /eval`, `POST /complete`, `GET /http`, `GET /events?match=&limit=`, `POST /clear`, `GET /plugins`, `PUT /plugins/<name>`, `POST /plugins/<name>/{reload,enable,disable,setting,press}`, `GET /health`. Token lives in `<sunbird data>/debug-shell-token` (or `X-Sunbird-Token` header); never print/log it. `GET /events` can verify hooks fire after updates; `native` debug helpers in `/eval` can probe candidate functions (hook args/caller RVAs) before writing a detour.

---

## 7. Open questions / handoff for RE and implementation agents

1. **Domain predicate (highest priority):** Identify the stable Phoenix function equivalent to `MaskedLinkStore.isTrustedDomain` shared by `chat::OpenMessageLink` and `chat::OpenCheckedLink`. Use `libdiscord.masked_link.trusted`, `trustedDomains`/`trustedProtocols`, and callers of the trust-store read (`0x8004130..` etc. as leads only) to derive a locator. Validate with a debug hook: log host + boolean result, then test forcing it true. Keep protocol/blocked-domain/download checks unchanged. If only the modal path is locatable, document degraded behavior (bypassing modal) instead of silently skipping blocked/protocol checks.
2. **File predicate:** Find the suspicious-download classifier/warning decision (lead: `suspicious_download.rs` / `masked_links.rs` anchors, modal builder `0x6cea021`, wrappers `0x68c86b9`, callers `0x6768185`/`0x676b130`). Confirm whether forcing the decision to "not suspicious" preserves the normal open/download action without showing `SuspiciousDownloadDialog`. Do not just early-return the modal render unless the continuation is handled. Verify `bitbucket.org` is absent so no web regex reuse is possible.
3. **Delete Server click/open handler:** Identify the built-in Server Settings → Delete Server button/click handler (lead: `gs-delete-server` page `0x2866afc..0x286bd37`, `guild_delete_sidebar_item`, modal builder `0x2989eba`/wrapper `0x256b0f0`) and the actual delete action called on confirm. Decide whether to hook click (preferred: replace typed-name modal with our confirmation) or hook the modal builder. Confirm whether deletion uses `DELETE /guilds/{id}` (official API) or `POST /guilds/{id}/delete` (project-phoenix reconstruction), and whether `discord_write::send` is safe/equivalent or whether we must call Discord's native `deleteGuild` to update cache/UI and handle MFA.
4. **MFA / extra verification:** Disassembly of the delete modal has a conditional field/section (`[r14+0x78]`/`[r14+0x79]`, likely MFA). Ensure MFA-protected owners can still delete (invoke native delete action / fall back to Discord modal), and never bypass MFA or safety prompts silently.
5. **Settings live vs restart:** Upstream marks `domain`, `file`, `noDeleteSafety` `restartNeeded=true` and `confirmModal` live. Decide whether to propagate all booleans live to the native DLL via `native::call` (best UX, fewer restarts) or call `settings.request_restart` in `setting_changed` for the first three only. Do **not** use manifest `restart: true` if `confirmModal` must remain live.
6. **Native↔WASM flow:** Confirm the polling design (`deferred` 150 ms poll) and error/retry handling for pending delete requests and confirmation dialogs; ensure no modal appears behind/alongside Discord's original modal (upstream injection quirk should not be copied). For `confirmModal=false`, native can delete directly without round-trip.
7. **Update resilience:** Both target functions and all struct offsets must be derived through `phoenix-sigs`/own signatures with at least two independent anchors, runtime-validated, cached by fingerprint, and feature-disabled gracefully. Sunbird's own runtime already claims `Workspace::render_overlays` and several context-menu/gateway functions; verify `Api::hook` return status and follow relays if needed.
8. **Testing:** Use throwaway test server for deletion (test both Cancel and Confirm, `confirmModal` on/off; never a real server). Test `domain` with a harmless unknown-domain link in a DM/test channel and `file` with a harmless suspicious-extension URL; verify Discord remains alive, no crash-handler process, logs show self-test/fingerprint and both features independently; take foreground screenshot for UI confirmation. Note native code consent dialog may appear on first load; final verify via clean restart through `%LOCALAPPDATA%\Sunbird\sunbird.exe`.
9. **Optional WASM-only fallback:** Decide whether to ship a guild context-menu "Delete Server" row + `ui.choose` + REST delete as a fallback when native loading/consent/locators fail. It is useful UX but must be clearly labeled as not equivalent to Discord's built-in Delete Server flow.

---

## Appendix A — Evidence index (key files)

- WIT API: `S/wit/worlds.wit`, `settings.wit`, `ui.wit`, `gateway.wit`, `discord.wit`, `http.wit`, `messages.wit`, `native.wit`, `types.wit`, `entities.wit`.
- Runtime witnesses: `S/crates/runtime/src/native.rs` (Api/ABI/hook/index/cache/query), `S/crates/runtime/src/wasm/imports.rs` (settings/rest/UI/native host impl), `S/crates/runtime/src/wasm/actions.rs` (`choose`), `S/crates/runtime/src/wasm/pages.rs` (pages/dialogs), `S/crates/runtime/src/permissions.rs` (grants/link permission), `S/crates/runtime/src/discord.rs` (private paths), `S/crates/runtime/src/lib.rs` (restart requests).
- Desktop runtime: `S/crates/runtime-desktop/src/lib.rs` (prepare/features/open_url/choose), `modal.rs` (overlay hook, choose/dialog), `context_menu.rs` (menu row injection), `js/native.rs` (JS debug native surface), `crates/ui-desktop/src/lib.rs` (OS open_url).
- SDK/macros: `S/crates/sdk-macros/src/lib.rs`, `sdk-macros/src/settings.rs`, `S/crates/sdk/src/lib.rs`.
- Upstream: Equicord `src/plugins/alwaysTrust/index.tsx` + `README.md`; git commits `bedb7b21`, `131e91a3`, `55901ba3`, `3f61fe72`, `0d9457e1`, `22316a96`, `870a9c94`, `eeac01ab`, `4411fabd`, `b26b2e1d`, `0f2662b5`.
- Phoenix binary observations (2.0.101321): strings/offsets cited inline; scripts `%LOCALAPPDATA%\Temp\opencode\always-trust-research\{probe_strings,dump_runs,xrefs}.py`; parallel RE scratchpad `%LOCALAPPDATA%\Temp\opencode\always-trust-re\{delete_modal.asm,suspicious_modal.asm,phx_scan.py}`. Treat every RVA as a build-specific lead, not a shippable constant.
