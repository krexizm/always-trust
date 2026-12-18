# AlwaysTrust (Equicord port) — Phoenix/Sunbird reverse-engineering notes

Build-specific findings. **Every RVA/address/offset below is evidence for the installed build only and must not be shipped as a constant.** Shipped code must derive targets at runtime, validate them, and degrade per feature (AGENTS.md §2.5).

Observed: December 2026 (local machine, Windows x86-64).

---

## 1. Fingerprint and environment

| Component | Observed value |
|---|---|
| OS / ABI | Windows x86-64 (Win64 calling convention) |
| Phoenix executable | `%LOCALAPPDATA%\DiscordPhoenix\app\Discord.exe` |
| Phoenix FileVersion / ProductVersion | `2.0.101321` / `2.0.101321` |
| Phoenix size | `502,441,400` bytes |
| Phoenix SHA-256 | `FAC6BD3E5632A0A7F4CD810A9B1DB23590EDA81123A78BDD0446C4794746D1BC` |
| PE TimeDateStamp | `2342648332` (`0x8ba1fa0c`) |
| PE image base / SizeOfImage | `0x140000000` / `0x1df38000` |
| Runtime module base (this process) | `0x7ff746da0000` (`phoenix.native.base`; Sunbird `parts.base` from `locators.json` was `0x7ff746da1000`, i.e. +0x1000) |
| Runtime image end (`locators.json`) | `0x7ff764cd7bd4` |
| Running PIDs (observed) | `90752`, `92656` (`Discord.exe`) |
| Sunbird version | `2026.12.17.1810-f215d3acb` |
| Sunbird source used | `%LOCALAPPDATA%\Temp\opencode\sunbird-main-src\sunbird-tools-sunbird-f215d3a` (Cargo workspace version `0.8.5`, commit `f215d3acb…`) |
| `phoenix.dll` (Sunbird runtime DLL, not Phoenix client) | `37,497,344` bytes, FileVersion `0.8.5.0`, SHA-256 `EA72C3AB3B0DE4D472CF3046A6BFD95D0700EE20EB3E5F0D81837051C66FEA54` |
| Sunbird data dir | `%LOCALAPPDATA%\DiscordPhoenix\sunbird` |
| DevTools shell | `http://127.0.0.1:4242`, version endpoint reported `2026.12.17.1810-f215d3acb`; token read from `debug-shell-token` only in temp helper and sent as `X-Sunbird-Token`, never printed/logged |

**Sunbird runtime is already running with many bundled plugins** (`/status` lists e.g. `clear-urls`, `fix-embeds`, `global-badges`, `image-zoom`, `message-logger`, `no-ads`, etc.; `plugins.json` on disk is stale/partial — trust the live shell). `/health` reported all listed Sunbird runtime patches healthy and `modal_rendered=true`.

### Critical source caveat

`%LOCALAPPDATA%\Temp\opencode\phoenix-src\project-phoenix-main` is **RoxasYTB/project-phoenix**, an open-source third-party GPUI reimplementation (`version = 0.1.0-beta.3.3`), **not** the source of the installed official Discord client.

- Installed `Discord.exe` is the official native Rust Phoenix client: its Rust debug paths name `libdiscord`, `discord-desktop-*`, `discord_desktop_*`, `libdiscord_*`, `mana_gpui`, etc., remapped as `external/+desktop_crates+ld_desktop_src/misc/incubator/libdiscord/...` and `external/+desktop_crates+ld_desktop_crates__...`.
- The open-source project is useful only as a **UX/intent reference**: it has analogous strings (`Leaving Discord`, `Enter server name`, `Delete Server`) and a simple `trusted(app,text,url)` function, but its symbols, modules, structs, and offsets must not be used for this binary.
- No `isTrustedDomain`, `trusted_domains`, `pathname:`, or `bitbucket.org` JS-style tokens exist in `Discord.exe`; the native equivalents are described below.

### Evidence / method

1. Static PE + Rust metadata extraction from `Discord.exe` (temp helper `phx_scan.py`, `rust_meta.py`): parsed `.pdata` RUNTIME_FUNCTION entries for function bounds, decoded RIP-relative references with Capstone, extracted 308,495 stored `&str` slots and 117,146 panic `Location` records (matches Sunbird `phoenix_sigs::Index::strs/locations` layout).
2. Source-path and caller tracing; cross-checked with Sunbird `crates/sigs` locator idioms and prior-art native plugin patterns (`spotifyControls/native/src/lib.rs`, `spotifyControls/src/lib.rs`).
3. **Live DevTools confirmation** via temp `devtools.py` (`POST /eval` only; no mutating endpoints except no state changes; no native hooks installed):
   - `phoenix.native.base` = `0x7ff746da0000`
   - `phoenix.native.fn(...)` bounds exactly matched static `.pdata` for all candidate functions below.
   - `phoenix.native.strings(...)` and `phoenix.native.refs(...)` confirmed string→function and location-slot→function loads (see per-feature evidence).
   - `phoenix.native.dis(...)` matched static prologues.
4. No DevTools `phoenix.native.hook` probes were installed: they patch live Discord code and could crash or alter behavior; static disassembly + live `fn`/`strings`/`refs`/`dis` was sufficient for this target report. No link was opened and no guild was deleted or modified.

Temp artifacts (outside workspace, allowed): `%LOCALAPPDATA%\Temp\opencode\always-trust-re\` (`phx_scan.py`, `rust_meta.py`, `xref_extra.py`, `devtools.py`, disassembly dumps, `rust_meta_cache.pkl`).

---

## 2. Address map (build-specific evidence only)

All RVAs are relative to `Discord.exe` image base (`module_base + RVA` at runtime). Live bounds from `phoenix.native.fn("+RVA")` matched `.pdata` bounds.

| RVA..end | Size | Role (inferred/confirmed) | Source / anchor evidence |
|---|---|---|---|
| `0xaec3480..0xaec3a9c` | `0x61c` | **B:** suspicious-download URL classifier; returns 24-byte niche `Option` | Panic Location `...\libdiscord\crates\markup\src\suspicious_download.rs:207:34` at slot `0x15419ce8`; loaded at `0xaec36db`, `0xaec3890`; live `strings("suspicious-download-close")` → builder; live `refs("+0x15419ce8")` → this function |
| `0x6cea021..0x6cea66e` | `0x64d` | **B:** `SuspiciousDownloadDialog` view builder (`suspicious-download-close` / `suspicious-download-continue` buttons) | Loads `SUSPICIOUS_DOWNLOAD_WARNING_*` and IDs at `0x6cea2d7..0x6cea4c0`; live `strings("SUSPICIOUS_DOWNLOAD_WARNING_BODY")` → `+0x6cea254` in `+0x6cea021` |
| `0x68c86b9..0x68c86f1` | `0x38` | **B:** closure wrapping dialog builder into modal element | Calls `0x6cea021`; no direct callers (indirect/vtable registration) |
| `0x72d9420..0x72d945c` | `0x3c` | **B:** suspicious-download modal opener shim → `0x72d9ede` | Called from `0x72dae1a` when classifier returns `Some` |
| `0x72dae1a..0x72db1db` | `0x3c1` | **B:** link-open path that branches on classifier (`Some` → warning, `None` → open) | Calls classifier at `0x72db168`; calls `0x72d9420` (warning) or `0x7e1d0b3` (open) |
| `0x72db7c0..0x72dba03` | `0x243` | **B:** helper returning bool `is_suspicious` | Calls classifier at `0x72db991`, returns `setne sil` |
| `0x9f63732..0x9f639e2` | `0x2b0` | **B:** link/attachment processor that rejects suspicious URL early | Calls classifier at `0x9f63765`; `Some` → `None` |
| `0xf125452..0xf12604d` | `0xbfb` | **A:** `chat::links::open_checked` core decision (URL checks → outcome) | Calls classifier at `0xf1258e6`; calls trust predicates at `0xf125582` / `0xf125a6e`; panic Locations in `...\libdiscord\crates\ops-chat\src\masked_links.rs` slots `0x16662fb0` (line 536) and `0x16663500` (line 478) |
| `0xf1327bd..0xf1327ef` | `0x32` | **A:** wrapper around `open_checked` (passes extra stack args/callback) | Direct callers `0x6da6e96` and `0x72d9ede` |
| `0xf125396..0xf12542d` | `0x97` | **A:** loads and parses local pref `libdiscord.masked_link.trusted` into a 48-byte trusted-domains/protocols value | Loads stored `&str` slot `0x16662db8` at `0xf1253b6`; calls `0xbaa4d90` + `0xf29e850` |
| `0xf132af3..0xf132b59` | `0x66` | **A:** trust predicate (protocol/general); calls `0xf125396`, parses URL via `0xf2af080`, membership via `0xe1e0206`; returns `bool` in `AL` | Callers: `0xf125452` at `0xf125582`, `0xf1327ef` at `0xf132801` |
| `0xf132833..0xf1328fc` | `0xc9` | **A:** web/domain trust predicate (`isTrustedDomain` native analogue); loads pref + allowlist/domain logic via `0xf2ae960`; returns `bool` in `AL` | Callers: `0xf125452` at `0xf125a6e`, `0xf132779` at `0xf13278b`; calls `0xf125396` at `0xf1328a2` |
| `0xf2ae960..0xf2ae9e7` | `0x87` | **A:** host allowlist/trusted-domain compare adapter (`0xf2aeee0` URL/host parse, `0xf2aeaf0` suffix/allowlist check) | Called by `0xf132833`; uses literals around `discord.com`/`discordapp.com` etc. |
| `0x7e814ed..0x7e83cb7` | `0x27ca` | **A:** masked-link warning UI builder (legacy/v2 path) | Loads `MASKED_LINK_ALERT_V2_HEADER/WARNING_WEBSITE/...` at `0x7e81f84/0x7e82ca4/0x7e8203e/0x7e82f10` |
| `0xd152db6..0xd153289` | `0x4d3` | **A:** `features_ui/masked_link.rs` UI component/view | Panic Locations in `...\discord-desktop-base\src\features_ui\masked_link.rs` |
| `0xd155986..0xd156363` | `0x9dd` | **A:** `features_ui/masked_link.rs` warning/dialog view | Loads `MASKED_LINK_ALERT_V2_TRUST_*` and `masked-link-callout` at `0xd155fff` |
| `0x2866afc..0x286bd37` | `0x523b` | **C:** Server Settings Delete page (`gs-delete-server` button, owner gating) | Panic Location `delete_guild.rs:39` slot `0x1192e520`; loads `Delete Server`/`DELETE_SERVER`/`gs-delete-server` at `0x2868bfe..0x2868ca8` |
| `0x2989eba..0x298a785` | `0x8cb` | **C:** `DeleteGuildModal` modal renderer (title/body/type-name field/MFA/cancel+confirm buttons) | Loads `DELETE_SERVER_TITLE` (`0x2989f7c`), `DELETE_SERVER_BODY` (`0x298a051`), `DELETE_SERVER_ENTER_NAME` (`0x298a16b`/`0x298a1a3`), `delete-guild-cancel`/`delete-guild-confirm` (`0x298a596`/`0x298a68e`); Locations lines 138/146 |
| `0x256b0f0..0x256b209` | `0x119` | **C:** modal/closure wrapper that calls `0x2989eba` | Function pointer stored at `.rdata` slot `0x118f0650`; also has a direct jmp at `0x25a63c0` |
| `0x2830922..0x2830d26` | `0x404` | **C:** `DeleteGuildModal::submit::{{closure}}` — validates typed server name then dispatches admin delete request | Loads `"You didn't enter the server name correctly"` at `0x2830c40` and `DELETE_SERVER_INCORRECT_NAME` at `0x2830c78`; panic Locations `delete_guild.rs:109/114/123`; type string `...delete_guild::DeleteGuildModal::submit::{{closure}}` at `0x1190fae0` |
| `0x2886ee0..0x288716c` | `0x28c` | **C:** **gs-delete-server button onClick handler / pre-modal opener** (guild id in RCX; see §8) | Locations `delete_guild.rs:55/56`; direct callee of click shim `0x27f3ec0` at `0x27f3f25`; loads `...delete_guild::DeleteGuildModal` at `0x2887124`; calls `0x251c509`, `0x26c65ee` |
| `0x27e71a0..0x27e73a0` | `0x200` | **C:** DeleteGuildModal state/method helper | Location `delete_guild.rs:112`; calls `0xa438fb8`/`0x36e8480` |
| `0x2673c40..0x26741a9` | `0x569` | **C:** another `delete_guild.rs` closure/helper (no direct callers; indirect) | Location `delete_guild.rs:114:37` slot `0x118db7c8` |
| `0x27cc690..0x27cc739` | `0xa9` | **C:** closure dispatcher calling submit closure `0x2830922` | Call at `0x27cc701`; builds closure env with `0x9b656e0` |
| `0x257a130..0x257a16a` | `0x3a` | **C:** small submit-closure wrapper calling `0x2830922` | Call at `0x257a156`; `cmp byte [r9],1` gate |

### Important stored strings / keys / IDs (RVAs, build-specific)

| RVA | Content / key | Used by |
|---|---|---|
| `0x16662db8` (`&str` slot: ptr `0x16662d98`, len 30) | `"libdiscord.masked_link.trusted"` (5 identical slots exist; this one is the trust-pref slot) | `0xf125396` at `0xf1253b6`; also analytics fns `0xf122ed4`, `0xf122f17` (via other slots) |
| `0x14cdb319` etc. | analytics/local-pref key `libdiscord.masked_link.trusted` | Multiple views/analytics |
| `0x14cde039..0x14cde14f` | `MASKED_LINK_ALERT_V2_HEADER`, `..._WARNING_WEBSITE`, `..._WARNING_PROTOCOL`, `Go Back/GO_BACK`, `Visit Site/..._CONFIRM_WEBSITE`, `Open Link/..._CONFIRM_PROTOCOL` | warning modal builder |
| `0x14d0380f..0x14d0387f` | `masked-link-callout`, `Trust **{domain}** links from now on`, `MASKED_LINK_ALERT_V2_TRUST_WEBSITE`, `Trust **{protocol}** links from now on`, `..._TRUST_PROTOCOL` | `features_ui/masked_link.rs` view |
| `0x1430b0c8` / `0x1430b0e4` / `0x1430b173` / `0x1430b245` | title text `"Potential Dangerous Download"` (literal in builder) / `SUSPICIOUS_DOWNLOAD_WARNING_TITLE` / body text (`len 0xd2`, `"Woah there! ..."`) / `SUSPICIOUS_DOWNLOAD_WARNING_BODY` | `0x6cea021` dialog builder |
| `0x1430b265`, `0x1430b287`, `0x1430b2b4`, `0x1430b2d8` | `SUSPICIOUS_DOWNLOAD_WARNING_CANCEL` + ID `suspicious-download-close`; `SUSPICIOUS_DOWNLOAD_WARNING_DOWNLOAD` + ID `suspicious-download-continue` | `0x6cea021` |
| `0x1428e82c`, `0x144a7db9` | type name `SuspiciousDownloadDialog` | dialog registration/type names |
| `0x1541bf83..` | merged host-path/extension literal: `/downloads`, `/releases`, `/download`, `archive/refs/`, `/i/raw/i/`, `/user-attachments`, then `7z ade adp apk appimage application appx appxbundle asx bas bat cab cer chm cmd cnt cp…` (continues beyond shown context) | classifier `0xaec3480` |
| `0x15419ce8` | panic Location `...\libdiscord\crates\markup\src\suspicious_download.rs` (line 207 col 34) | classifier `0xaec3480` |
| `0x1193d388`, `0x1193d399`, `0x1193d301`, `0x1193d314`, `0x1193d35d` | `Enter server name` / `DELETE_SERVER_ENTER_NAME`, `Delete '{name}'` / `DELETE_SERVER_TITLE`, `Are you sure you want to delete **{name}**? This action cannot be undone.` / `DELETE_SERVER_BODY` | `0x2989eba` |
| `0x1193d3d0`, `0x1193d3e3` | IDs `delete-guild-cancel`, `delete-guild-confirm` | `0x2989eba` |
| `0x11926d80`, `0x11926daa` | `"You didn't enter the server name correctly"` / `DELETE_SERVER_INCORRECT_NAME` | `0x2830922` |
| `0x1192bd00`, `0x1192bd0d`, `0x1192bd1a` | `Delete Server` / `DELETE_SERVER` / button ID `gs-delete-server` | `0x2866afc` |
| `0x1192e4b0` etc. | `Delete`, `Cancel`, MFA labels in delete modal | `0x2989eba` |
| `0x11964b3e` etc. + `0x1536d003` etc. | source paths `...\libdiscord\crates\client\src\ops\guild_admin.rs`, `...\libdiscord\crates\http\src\routes\guild_admin.rs` (route patterns use length-prefixed placeholders, e.g. `/guilds/` + `0xc0` snowflake placeholder) | native admin delete path / HTTP route layer |
| `0x14d7cbc3`, `0x14d7cd17`, `0x14d7df17`, `0x14d7e18f` | action-registry docs for `chat::OpenMaskedLink`, `chat::OpenAttachmentLink`, `chat::OpenCheckedLink`, `chat::OpenMessageLink` | confirms semantics described below |

---

## 3. Feature A — untrusted domain / masked-link warning ("Leaving Discord")

### What exists in native Phoenix

There is no JS `isTrustedDomain(domain)` symbol. The native client implements the same web behavior split across:

- **`open_checked`** (`0xf125452..0xf12604d`, inferred name from action-registry description for `chat::OpenCheckedLink`: “Opens a link through the 'Leaving Discord' check (`chat::links::open_checked`, web `MaskedLinkUtils.handleClick`)”). It validates the URL, runs blocked-protocol/blocked-domain checks, runs the suspicious-download classifier, then decides whether the link is trusted or must ask.
- **Web/domain trust predicate** `0xf132833(ctx: rcx, url_ptr: rdx, url_len: r8) -> bool (al)`:
  - loads/parses local pref key `libdiscord.masked_link.trusted` through `0xf125396` (which reads the key via `0xbaa4d90` and parses with `0xf29e850` into a 48-byte trusted-domains/protocols structure),
  - reads the client's own allowlist/config from the store (`0xd79f750`, fields around `+0x148/+0x150/+0x158`),
  - parses the host and tests trusted domains/suffixes through `0xf2ae960` → `0xf2aeee0` + `0xf2aeaf0` (handles `discord.com`/`discordapp.com`-style hosts, allowlist, exact/case-insensitive comparison, and a fallback via `0x9e7eb2e`).
  - Called from `open_checked` at `0xf125a6e` and from helper `0xf132779`.
- **Protocol/general trust predicate** `0xf132af3(ctx: rcx, url_ptr: rdx, url_len: r8) -> bool (al)`:
  - same pref loader `0xf125396` (call at `0xf132b15`), URL parse `0xf2af080`, membership test `0xe1e0206`,
  - called from `open_checked` at `0xf125582` and helper `0xf1327ef` (`0xf132801`).
  - In `open_checked`, its result is held in `r12b` and used mainly for non-http(s) protocol links (`f2aea50` tests `http:`/`https:`) and when the caller-supplied “trusted” flag path is active. **For the Equicord `domain` setting, `0xf132833` is the primary target; do not hook `0xf132af3` unless you also want to bypass application/custom-protocol warnings.**

### Call chain (inferred statically; not executed live)

```
message / embed / safety-notice link click
  -> chat::OpenMaskedLink / OpenMessageLink / OpenCheckedLink action handlers
     (action registry docs at 0x14d7cbc3 / 0x14d7df17 / 0x14d7e18f)
  -> wrapper 0xf1327bd  (callers: fn 0x6da6e96 @0x6da6fe2; fn 0x72d9ede @0x72da176)
     -> open_checked 0xf125452
        1. 0xf2ae060(...) reject blocked protocols (data:, javascript:, vbscript:)
        2. 0xaec3480(url) suspicious-download classifier (feature B)
        3. 0xb72f710(ctx,url) blocked-domain check
        4. 0xf132af3(ctx,url) protocol/general trust  -> r12b
           + trusted flag / f2aea50(is_http_or_https) logic
        5. web URL + normal path -> 0xf132833(ctx,url) domain trust
        6. trusted  -> return outcome tag 0x4a (payload = URL + flag)
           untrusted-> return outcome tag 0x4b (payload = URL + protocol flag)
  -> caller dispatch:
     0x6da6e96: tag 0x4a -> 0xd4ad1c0(url) (open URL directly); tags >=0x4b -> no browser action
     0x72d9ede: jump table on tag (0x49..), builds/shows warning or handles errors
     warning UI renderers: 0x7e814ed (MASKED_LINK_ALERT_V2 path), 0xd152db6 / 0xd155986
       (features_ui/masked_link.rs; `Trust **{domain}** links from now on`)
```

Observed outcome tags in `open_checked`: `0x4a` direct-open path, `0x4b` warning/confirm payload, `0x4c` malformed URL, `0x4d` suspicious download, `0x4e` blocked domain; an additional branch (debug-assert text “a link's warning has no host to open on” at `0x143128e8`) handles remaining cases. Exact Rust enum names are stripped; do not depend on numeric tags in shipped code except as validation evidence.

### Safer hook point (recommended)

- Hook **`0xf132833`** with a detour that returns `true` in `AL` without doing anything else:
  ```rust
  unsafe extern "C" fn domain_trusted(_ctx: usize, _url_ptr: *const u8, _url_len: usize) -> bool { true }
  ```
  - Win64 ABI: `RCX` context/store handle, `RDX` URL bytes pointer, `R8` URL length; return `bool` in `AL`. **No sret, no two-register return, no Rust unwind.** Call original? Not needed; never call original.
  - Preserves execution order in `open_checked`: suspicious-download check and blocked-domain/protocol checks still run first; only the “ask first” decision turns into direct-open for web URLs.
  - Side effect on `0xf132779` helper (inferred analytics/impression gate): it returns early when trusted; that is consistent with suppressing the warning.
- Do **not** hook `0xe1e0206` (generic membership helper called by ~30 unrelated functions). Do not hook `0xf125396` (pref reader) or `0xf2ae960` (domain allowlist used only here currently, but `0xf132833` is narrower and simpler).
- If the plugin later exposes a separate “trust custom protocols” setting, hook `0xf132af3` similarly (`-> true`). Keep it opt-in and disabled for Equicord `domain` parity.

### Runtime derivation plan (no hardcoded RVAs)

Use Sunbird `Index` (`phoenix_sigs::index::Index::from_parts`):

1. **Classifier anchor (shared with feature B):** `S = index.source("markup/src/suspicious_download.rs")`; require exactly one function (currently `0xaec3480`). `Index::source` normalizes `/` vs `\` in Location paths.
2. **`open_checked`:** candidate functions from `index.source("ops-chat/src/masked_links.rs")` (currently includes `0xf125452`; also small functions `0xf13274d`, `0xf132c9f`) plus callers of `S` (`index.call_sites(S.start)` → containing functions). Pick the unique function in that file that both belongs to `masked_links.rs` and directly calls `S`; cross-check size in a broad band (currently `0xbfb`) and that it calls at least ~8 other functions. If uniqueness fails, skip domain feature (log anchor miss).
3. **Trusted-pref loader:** iterate `index.strs()` for stored `&str` text exactly `"libdiscord.masked_link.trusted"` (currently 5 slots). For each slot, `index.loaders(slot.slot..slot.slot+1)` → currently `0xf125396` plus analytics functions. Choose the function `L` whose caller set includes two functions that both are callees of `open_checked` and return `bool`; currently only `0xf125396` qualifies. **Pitfall:** `index.literal(b"libdiscord.masked_link.trusted")` is not sufficient by itself because `0xf125396` loads the stored `&str` slot address (`0x16662db8`), not the literal bytes; live `phoenix.native.strings` showed only other functions for direct literal loads.
4. **Predicates:** inspect `L`'s direct callers (`call_sites` → containing funcs). Currently exactly two: `0xf132833` (`0xc9` bytes) and `0xf132af3` (`0x66` bytes). Both are called directly from `open_checked`:
   - larger function (calls `0xf2ae960`-shaped callee and a store getter; currently `0xf132833`) = **domain trust predicate**.
   - smaller function (calls URL-parse + membership helper; currently `0xf132af3`) = **protocol trust predicate**.
   Validate both: executable, end with `ret`, contain a `call L`, are direct callees of `open_checked`. If only one matches, hook that one if it is the domain predicate; otherwise degrade.
5. **Confidence checks before hooking:** require `S` unique, `open_checked` unique, `L` unique, and domain predicate unique + within sane size bounds (`0x60..0x180`); log fingerprint + derived RVAs + anchors. Never proceed on ambiguous multi-match.

### Fallback strategies

- If `open_checked` derivation fails: still try slot→loader→caller derivation; hook only the larger predicate if its call graph matches (callers include a function that calls `S`).
- If `index.strs()` layout changes: scan non-executable sections for `(ptr,len)` pointing to `"libdiscord.masked_link.trusted"` and reload `Index::loaders`; if still missing, look for `"Trust **{domain}** links from now on"` (or ID `masked-link-callout`) refs to find the `features_ui/masked_link.rs` UI only for diagnostics, not hooking.
- If hooking fails (`Api::hook` non-zero, already hooked, short prologue): follow relays as in `spotifyControls` `hook_after_relays`; else disable `domain` feature only, keep `file`/delete working.
- On no observed calls after first link interaction (timeout counter), log and degrade; don't retry patching in a loop.

### Risk / uncertainty

- Static→live verification confirmed function bounds and prologue, not runtime behavior of the detour (no live hook installed).
- `0xf132833` was inferred as domain check from call graph and local-pref use; no symbol names survive stripping. A future build could inline/rename it; structural derivation handles most changes but needs real-code validation.
- Direct-open still runs `open_checked`'s blocked-protocol and blocked-domain checks; if the user expects literally every URL (including blocked domains) to open, this hook alone will not do that (Equicord's `isTrustedDomain` likewise sits after blocked-domain checks).

---

## 4. Feature B — "Potentially Dangerous Download" / suspicious file warning

### What exists in native Phoenix

The native analogue of Equicord's `bitbucket.org`/`pathname:` web patch is a Rust classifier in **`libdiscord/crates/markup/src/suspicious_download.rs`**:

- **Function** `0xaec3480..0xaec3a9c` (size `0x61c`), inputs/outputs observed:
  - Win64 signature (inferred from callers): `extern "C" fn(sret: *mut u8 /*RCX*/, url_ptr: *const u8 /*RDX*/, url_len: usize /*R8*/) -> *mut u8 /*RAX = sret*/`.
  - Output is a 24-byte Rust niche-encoded `Option<T>` (likely `Option<String>` or similar 24-byte payload; callers only test qword at offset 0 against `-1` and drop through `0x5980`). None is encoded by qword0 = `-1`.
  - Host logic (inline 64-bit XOR comparisons):
    - `len == 13` and bytes equal `bitbucket.org` → path branch at `0xaec3679`, checks `/downloads` etc.
    - `len == 10` and bytes equal `gitlab.com` → same branch.
    - `len == 10` and bytes equal `github.com` → branch at `0xaec382d`, checks `/releases` etc.
    - Path/suffix checks: `/downloads`, `/releases`, `/download`, `archive/refs/`, `/i/raw/i/`, `/user-attachments`; then extension check using merged literal at `0x1541bf83+` (`7z ade adp apk appimage application appx appxbundle asx bas bat cab cer chm cmd cnt cp…`), calling `0x9cadd00`, `0xd8505d3`, `0xaefb020`, `0xaefb4e0`.
  - Panic location: slot `0x15419ce8` → `...\libdiscord\crates\markup\src\suspicious_download.rs:207:34`; loaded at `0xaec36db`, `0xaec3890` (slice bounds check on URL byte index).
- **Callers of classifier** (all would be neutralized by returning `None`):
  - `0xf125452` at `0xf1258e6` (`open_checked`; `Some` → outcome tag `0x4d`)
  - `0x72dae1a` at `0x72db168`; `Some` → `0x72d9420` warning opener, `None` → `0x7e1d0b3` open
  - `0x72db7c0` at `0x72db991`; returns bool `is_suspicious`
  - `0x9f63732` at `0x9f63765`; `Some` → returns `None` early
  - `0xf1262a9` at `0xf1262d3`; small helper returning bool via `setne al`
  - `0xfc615df` at `0xfc64c45` (large 0x9e6a-byte function; likely attachment/link render path)
- **Warning dialog** (only appears when classifier returns `Some`):
  - Modal view builder `0x6cea021..0x6cea66e`; type `SuspiciousDownloadDialog` (`0x1428e82c` / `0x144a7db9`).
  - Title literal `"Potential Dangerous Download"` (len 0x1c) at `0x1430b0c8`; localized `SUSPICIOUS_DOWNLOAD_WARNING_TITLE` at `0x1430b0e4`; localized display string `"Potentially Dangerous Download"` at `0x12548430`.
  - Body `SUSPICIOUS_DOWNLOAD_WARNING_BODY` at `0x1430b245`, text at `0x1430b173` (`"Woah there! While programs downloaded from the internet may be beneficial, this type of file can damage your device or steal your personal data. Make sure to only run executables from developers that you trust!"`, len 0xd2).
  - Buttons/IDs: `suspicious-download-close` (`0x1430b287`, label `SUSPICIOUS_DOWNLOAD_WARNING_CANCEL` = `"Close"`), `suspicious-download-continue` (`0x1430b2d8`, label `SUSPICIOUS_DOWNLOAD_WARNING_DOWNLOAD` = `"Continue to download"`).
  - Wrapper closure `0x68c86b9` builds the element and modal wrapper; opener `0x72d9420` forwards to `0x72d9ede`.
- Action-registry note at `0x14d7cc4b`: `chat::OpenAttachmentLink` refreshes the URL, then opens browser with “no Leaving Discord check, or the suspicious-download warning for a file type that can run code.”

### Safer hook point (recommended)

- Hook **`0xaec3480`** at entry and return `None` directly. This is the exact native counterpart of Equicord prepending `return null;` in the suspicious-download predicate:
  ```rust
  // Win64: RCX = sret, RDX = url ptr, R8 = url len; RAX = sret
  unsafe extern "C" fn no_suspicious_download(sret: *mut u8, _url: *const u8, _len: usize) -> *mut u8 {
      core::ptr::write_bytes(sret, 0, 24);
      *(sret as *mut i64) = -1; // niche None sentinel observed by every caller
      sret
  }
  ```
  - No original call needed; no droppable locals/two-register return. Must preserve `RAX = sret`. Setting the remaining 16 bytes to zero is defensive; only qword0 = `-1` is read before drop.
  - Because every caller checks the same `Option`-like first qword, this suppresses warning across masked links, attachment/link buttons, embed/media menus, and the bool helper.
- Do not hook dialog builder `0x6cea021` (it only runs after the warning was already selected; hooking it would be too late/complex and may hide only some paths). Do not hook callers individually (six sites, update-fragile).
- Note: `open_checked`'s suspicious-download check sits **before** the domain-trust check, so hooking domain trust alone does not suppress this warning; feature B needs its own hook.

### Runtime derivation plan

1. **Primary (panic Location):**
   ```rust
   let mut funcs = index.source("markup/src/suspicious_download.rs");
   // require exactly one function; currently +0xaec3480..+0xaec3a9c
   ```
   `Index::source` collects `loads_of(location.file.slot..+1)` for every Location in that file and maps load sites to enclosing functions. Current build has one Location (line 207:34, slot `0x15419ce8`), both loads in `0xaec3480`.
2. **Cross-checks (mandatory before hooking):**
   - function size in broad range (`0x400..0x900`; currently `0x61c`);
   - function contains the inline host constant for `bitbucket` (`movabs rax, 0x656b637562746962` / bytes `48 b8 62 69 74 62 75 63 6b 65`) and `github.com`/`gitlab.com` XOR constants, or references the merged extension literal `/user-attachments...`;
   - at least one direct `call` site from `0xf125452`-shaped caller or 3+ callers total (currently 6);
   - prologue shape: pushes `rbp,r15,r14,r12,rsi,rdi,rbx`, `sub rsp,0x160`, and returns `rax = rsi` (sret) at end.
3. If `index.source` yields >1 function or 0: fall back to `index.locations()` filtered on path suffix `suspicious_download.rs`, load location slots via `index.loaders(loc.file.slot..loc.file.slot+1)`, require unique function; then validate with cross-checks above.

### Fallback strategies

- If source lookup fails, scan code for RIP-relative references to a `Location` slot whose file path ends with `suspicious_download.rs` (equivalent to `location_at`); or scan for the inline `bitbucket` immediate pattern and verify surrounding structure; or locate the dialog opener (`Index::literal(b"suspicious-download-close")` → view builder `0x6cea021`), walk wrapper `0x68c86b9`/opener `0x72d9420` callers backward, but that is noisy — prefer disabling `file` feature only and logging fingerprints/anchors missed.
- If `Api::hook(0xaec3480)` fails: follow relays; if still refused, disable `file` feature only. Do not fall back to patching six call sites.

### Risk / uncertainty

- `Option<T>` payload type is inferred (24-byte niche; likely `String`/owned value); the `-1` sentinel at qword0 is **directly observed** in all six callers, which is the contract the detour relies on. If a future build changes the representation, validation should reject (e.g., check callers compare `qword [sret]` to `-1` around call sites) or keep the native original behavior when uncertain.
- `0x9f63732` will take its non-suspicious processing path for URLs that previously returned early; static read shows local parsing/formatting only, no known write/destructive operation, but behavior after hooking was not dynamically exercised.
- Not dynamically tested (did not click a real suspicious `.exe` link).

---

## 5. Feature C — guild deletion flow (`noDeleteSafety` / `confirmModal`)

### Native flow observed

1. **No native “Delete Server” server-context-menu row was found.** `"Delete Server"` string refs are only in the Server Settings delete page (`0x2866afc`) and `DeleteGuildModal` (`0x2989eba`). A separate **Leave Server** flow exists (strings `Leave Server`, `Leave '{name}'`, `LEAVE_SERVER_BODY`, `LEAVE_SERVER` around `0x12634d5c`/`0x14232a02`); it is not part of AlwaysTrust’s delete behavior and was not traced further.
2. **Server Settings → Delete page** (`0x2866afc..0x286bd37`, source `...\discord-desktop-guild-settings\src\nav\settings\guild\delete_guild.rs`, panic Location line 39):
   - owner-only gate (`owns_server` pattern), renders `Delete Server` title/button with IDs `Delete Server` / `DELETE_SERVER` / `gs-delete-server` around `0x2868bfe..0x2868ca8`.
   - click opens the `DeleteGuildModal` modal (modal builder registered via `.rdata` slot `0x118f0650` → function `0x256b0f0` → `0x2989eba`).
3. **`DeleteGuildModal` renderer** `0x2989eba..0x298a785`:
   - strings: title `Delete '{name}'` / `DELETE_SERVER_TITLE`; body `Are you sure you want to delete **{name}**? This action cannot be undone.`; type-name label `Enter server name` / `DELETE_SERVER_ENTER_NAME`; IDs `delete-guild-cancel`, `delete-guild-confirm`; MFA code/backup fields and labels when server asks MFA.
   - hidden/disabled sections depend on `writes_allowed`/protected-actions flag; rendering alone does not delete.
4. **Submit closure `DeleteGuildModal::submit::{{closure}}`** `0x2830922..0x2830d26` (source same file, panic Locations lines 109/114/123; type string at `0x1190fae0`):
   - Signature/ABI observed: two pointer args (`RCX` = modal state, `RDX` = closure env/call context; no sret, returns void). It is called through wrappers `0x257a130` and `0x27cc690` (call sites `0x257a156`, `0x27cc701`).
   - `cmp byte [rcx+0x79], 0; jne return` → pending guard.
   - Reads current guild name via `0x28720b5` → `0x956f8c0` → `0x29734ad`.
   - If modal state byte `[rcx+0x78] != 0` (writes/protected-actions gate; matches modal renderer behavior): extracts typed text from field at `rcx+0x60` via `0x2eed70`, then compares against current guild name via `call 0xc6f8ed0` at `0x28309f2`; `test al,al; je 0x2830c40` at `0x28309f8/0x28309fa`.
   - On mismatch: writes `"You didn't enter the server name correctly"` (`DELETE_SERVER_INCORRECT_NAME` at `0x11926daa`) into state error at `[rcx+0x48]` and returns. **This is the client-side type-name safety step.**
   - On match: sets `[rcx+0x79]=1`, constructs/dispatches the admin delete action (`0x2468dda`, `0x9e45280`, `0x99ce2e0` etc.; libdiscord `guild_admin` client/ops/HTTP route modules exist), then handles MFA-required / rejected / completion callbacks and clears pending.
   - Build-specific state offsets observed from this disassembly (do **not** ship as constants without runtime validation): `+0x48` error string, `+0x60` typed-name input state, `+0x78` name-check/protected gate, `+0x79` pending. Candidate locations for guild id (`+0x20` or `+0x40`/closure env `r14`) were seen in calls (`0x26c53dd` with `rcx=state+0x20`, `r12=[state+0x40]`) but are **not confirmed**.
5. **Server/API side:** client-side name check is only a UI safety gate. Actual deletion still goes through the client’s authenticated admin action (`libdiscord::ops::guild_admin`, HTTP routes module `...\libdiscord\crates\http\src\routes\guild_admin.rs`; source strings `0x11964b3e` / `0x1536d003`). Ownership/MFA enforced by Discord.
6. **REST endpoint for plugin:** Discord API’s documented Delete Guild endpoint is `DELETE /guilds/{guild_id}` (owner only; may require MFA header for MFA-enabled accounts). The binary’s HTTP route layer uses length-prefixed route patterns (`/guilds/` + `0xc0` snowflake placeholder entries around `0x153778e8` etc.), so the exact compiled path string is not directly visible; verify on a throwaway owned guild before shipping. Sunbird WIT `discord-write.send` accepts arbitrary relative paths and method `delete`.

### Sunbird public API capabilities relevant to C (installed rev f215d3a)

- **Guild context-menu rows:** `ui.add-menu-action(tag, MenuTarget::Guild, action)` is exposed by WASM (WIT `add-menu-action` with `menu-target::guild`; desktop only). Callbacks:
  - `menu_action_visible(tag, target, id) -> bool` (`menu-action-visible`)
  - `menu_action(tag, child, target, id)` (`on-menu-action`; `id` = guild snowflake; observed `Target::Guild(u64)`, `id_arg=1` in Sunbird `menu::target_menus`).
  - Action shape: `MenuAction { row: Choice { label, icon: Option<Icon>, danger }, priority, conditional, children }`.
  - Sunbird’s installed locators report `menu::target_menus` **guild: Ok** (`build`, `rows`, `id_arg=1`), so guild target menus are supported on this build.
  - This adds a row under Discord’s native rows in the server context menu; it does not replace or intercept Discord’s Server Settings delete flow.
- **Custom dialogs (WASM, native GPUI look):**
  - `ui.open-dialog(dialog: {title, subtitle: Option<String>, size}, root: Node, footer: Option<Node>) -> Mounted`.
  - `root` / footer are node trees (`Component::Column/Row`, `Button { label, icon, style: ButtonStyle::{Primary, Secondary, Danger, ...}, ... }`, text, etc.); button tags dispatch `UiEvent::Press` to `ui_handler.on_event`; closing dispatches `UiEvent::Dismissed`.
  - WIT button styles include `danger` (good for Delete); dialog sizes `small | medium | large`.
  - Simpler alternative: `ui.choose(title: Option<String>, message: Option<String>, options: Vec<Choice>) -> Option<u32>` (works in JS console and WASM) for a lightweight “Delete server?” / “It's permanent, if that wasn't obvious.” / Delete / Cancel choice. `open-dialog` gives better control and native footer styling.
- **REST write:** `discord_write::send(Write { method: WriteMethod::Delete, path: "/guilds/{id}", body: None })` (WIT `discord-write.send`; method enum `post|put|patch|delete`; JSON body optional). Requires `discord_write` grant.
- **`discord_write::command` is unusable on this build:** WIT comment on `discord-write.command`: “Always an error: Discord 2.0.101321 removed the client’s named commands. Kept so plugins built with it still load.” Sunbird’s `/commands` debug endpoint is not a plugin API. There is no public-API command path to trigger native `DeleteGuild`.
- **No custom HTTP headers** in `discord-write.send` (method/path/body only); cannot pass an MFA authorization header. Native delete modal supports MFA codes; direct REST delete from WASM does not.
- **Native hook conflicts:** Sunbird’s runtime hooks many functions (modal layer, context menus, message-row, etc.) but its source/locator registries contain **no** hooks for `masked_link` trust predicates, `suspicious_download` classifier, or `delete_guild` modal/submit. `Api::hook` should be free on these targets; no live hook attempt was made to confirm status 0.

### Recommended smallest viable architecture

**A + B (native hooks + thin WASM wrapper):**
- One native DLL loads at `sunbird_native_init`, builds `Index`, resolves:
  - `domain` predicate via pref-slot → loader → callers (larger predicate),
  - `file` classifier via `index.source("markup/src/suspicious_download.rs")` unique + cross-checks.
- Hook `domain` predicate (`-> true` in `AL`) when `domain` setting enabled; hook classifier (write None qword0 = `-1`, return sret) when `file` enabled. Never call originals. Degrade per-feature if derivation/hook fails.
- WASM wrapper: settings (`domain`, `file`, `noDeleteSafety`, `confirmModal`), calls native exports to enable/disable hooks (or native reads settings toggle state from WASM via `native::call` polling), logs fingerprint + self-check. Native DLL alone cannot render Sunbird settings UI.
- No native UI required for A/B; UI is entirely Discord-native and stays untouched when hook returns trusted/non-suspicious.

**C (recommended: pure WASM, no native hook):**
1. Register a guild-target menu action `Delete Server` (Trash icon, `danger: true`), conditional visibility restricted to guild owner (resolve ownership from loaded guild store/current user; hide on non-owned guilds).
2. On press:
   - if `confirmModal` is **on**: `ui.open_dialog(Dialog { title: "Delete server?", subtitle: Some("It's permanent, if that wasn't obvious."), size: Small/Medium }, body, footer)` with footer `Cancel` (`ButtonStyle::Secondary`) and `Delete` (`ButtonStyle::Danger`); wait for `Press` on Delete or `Dismissed`.
   - if `confirmModal` is **off**: skip the dialog and delete immediately.
3. Call `discord_write::send(Delete, format!("/guilds/{id}"), None)`; show toast on error (parse status/body for MFA-required/403 and surface a clear message).
4. Pros: no native hook/offset risk, no type-to-confirm step, uses documented Sunbird APIs, survives Phoenix updates. Cons: adds a parallel context-menu row instead of modifying the native Server Settings `DeleteGuildModal`; MFA-enabled owners may be rejected by REST without MFA header.
5. If exact native-modal parity is required later, add the optional native hook variant below rather than complicating the WASM action.

**C optional native-hook variant (only if native Server Settings flow must be altered):**
- Derive submit closure via `index.literal(b"DELETE_SERVER_INCORRECT_NAME")` → unique function (currently `0x2830922`; cross-check `index.source("...delete_guild.rs")`, size `0x404`, and helper call `0xc6f8ed0` near error-string load). Do not hardcode.
- **Interception variant:** detour `0x2830922` at entry (Win64 args `RCX=modal state`, `RDX=closure env`; void return). Suppress original on first submit, extract guild id from validated modal state (not yet confirmed — requires runtime probe/validation, e.g. temporary gated hook on a throwaway owned server), push `DELETE_GUILD\t<id>` into native→WASM polling queue, return. WASM shows `open_dialog`, then on Delete performs REST delete (same dialog/WASM path as above). If Cancel, nothing happens; native modal remains open.
  - Must verify guild-id field layout before shipping; do not guess `+0x20`/`+0x40`. Add self-check that logs state bytes/structure only once and disables interception if invalid.
- **Bypass-only variant (no custom confirm modal):** hook/force the name-check result at the single call site `0x28309f2`→`0x28309f8` (e.g., detour `0xc6f8ed0` gated on `_ReturnAddress() == runtime(0x28309f8)`, or runtime-derived equivalent branch patch); then native submit proceeds with empty name and retains native MFA flow. This does **not** add Equicord’s confirm modal by itself; pair with native modal as confirmation or with the context-menu dialog. Derive site by locating `call` to the compare helper immediately before the `DELETE_SERVER_INCORRECT_NAME` error-branch reference inside submit; verify return address/site uniqueness at runtime.
- Do not attempt to call internal admin action (`0x2468dda`/`0x9e45280`) from the DLL; requires complex structs/MFA state and is more fragile than REST or native flow.

### Runtime derivation summary for C

| Target | Derivation (preferred) | Cross-check |
|---|---|---|
| Modal renderer | `index.literal(b"DELETE_SERVER_ENTER_NAME")` → unique function `0x2989eba` | loads `DELETE_SERVER_TITLE`/`DELETE_SERVER_BODY`, IDs `delete-guild-cancel`/`delete-guild-confirm`; size band ~0x700–0x1100 |
| Submit closure | `index.literal(b"DELETE_SERVER_INCORRECT_NAME")` → unique function `0x2830922` | `index.source("discord-desktop-guild-settings/src/nav/settings/guild/delete_guild.rs")` includes it; loads error text at `0x11926d80`; compares via `0xc6f8ed0`; size band ~0x300–0x600 |
| Delete settings page | `index.literal(b"gs-delete-server")` / `Index::source(...delete_guild.rs)` + string `Delete Server` | loads `DELETE_SERVER`/`gs-delete-server`; owner gate; size large |
| Name-check helper/call site | locate `call rel32` immediately before `test al,al; je` within submit closure that branches to error-string block (`DELETE_SERVER_INCORRECT_NAME` load) | verify unique call site/return address; never hook generic string compare without return-address gate |

(For literal derivations, live `phoenix.native.strings("DELETE_SERVER_INCORRECT_NAME")` returned one load at `+0x2830c78` in `+0x2830922`; `strings("DELETE_SERVER_ENTER_NAME")` returned one load at `+0x298a1a3` in `+0x2989eba`; `strings("DELETE_SERVER_TITLE")` returned load at `+0x2989f7c` in `+0x2989eba`.)

### Risk / uncertainty for C

- Never deleted or interacted with a real guild during RE. REST endpoint/path response, MFA behavior, cache refresh after delete, and native modal close behavior are unverified live.
- Guild-owner detection in WASM must be correct; if uncertain, show the menu row only when ownership is confirmed, or limit to Server Settings hook variant.
- `0x2830922` submit closure uses client-side name gate `[state+0x78]`; if protected-actions/writes are disabled, native flow skips name check (and server rejects). Our REST approach bypasses this native gate but should still require explicit user confirmation dialog on destructive action (when `confirmModal` on).
- Sunbird `discord_write::send` has no MFA header support; decide product behavior for MFA-enabled owners (show error / instruct using native modal / keep native flow via bypass-only variant).
- Context-menu `add-menu-action` is desktop-only and adds a row under native rows; there is no public API to edit/disable Discord’s own Server Settings delete button.
- Modal/submit state offsets are build-specific; none should be hardcoded in shipped code. **Update (see §8):** guild id is obtained reliably without modal-state offsets by intercepting the pre-modal onClick handler `0x2886ee0` (guild id in RCX), or the submit name-check `je` at submit+0xd8 can be NOPed to keep native MFA/delete; see §8 for revised architecture.

---

## 6. Sunbird integration / prior-art idioms

- **Native plugin shape:** see `spotifyControls/native/src/lib.rs` — `Api` v1 `#[repr(C)]` size 112 with compile-time `size_of`/`offset_of!` asserts, `Index::from_parts(&image, Isa::HOST, parts)`, locate everything before installing hooks, fingerprint via `FileVersion` + Sunbird version + image base/end + FNV-1a code hash, log to `<data>/storage/<plugin>.log`, `hook_after_relays` resolves entry jumps (`E9 rel32`, `FF 25 disp32`, `48 B8 … FF E0`) before calling `Api::hook` because ShadowHook/Sunbird relays are jumps.
- **Bridge pattern:** `spotifyControls/src/lib.rs` loads native via `native::load(url, sha256)` in `init`, logs version/platform, then `defer(0,0)` and loops `sleep(50).await` calling `native::call(lib, "…_poll", &[])`; parses newline commands. This is the right pattern for A/B settings toggles and for C native→WASM delete requests if the native-hook variant is chosen. Use plain text commands on the bridge and avoid blocking the native UI thread on guest calls.
- **WASM UI/API pattern:** `plugins/example/src/lib.rs` shows `ui.open_dialog` with `Dialog`, `DialogSize`, footer `Component::Row` + `Button { style: ButtonStyle::Primary/Secondary/Danger }`, events via `(Hook, UiEvent::Press | UiEvent::Dismissed)`. `plugins/copy-user-urls/src/lib.rs` and `plugins/pin-dms/src/lib.rs` show `add_menu_action`, `MenuAction { row: choice(label, danger), priority, conditional, children }`, `menu_action_visible`/`menu_action` callbacks, and handlers receiving `(tag, child, target, id)`.
- **Guild target menu support confirmed** via Sunbird `menu::target_menus` locator result for installed build: guild entry parsed (`id_arg: 1`, build/rows/item functions located). Context-menu hooking itself is already done by Sunbird; adding a guild row does not require a plugin native hook.
- **Sunbird already hooks?** Source grep of `crates/runtime-desktop` / `crates/sigs` and live `/health` + `locators.json` keys show no Sunbird hook/locator for `masked_link`, `suspicious_download`, or `delete_guild`. Existing Sunbird hooks (modal `Workspace::render_overlays`, context menus, message row, etc.) do not claim the proposed target functions. Live `Api::hook` status was not probed (avoided modifying live code); relay-following fallback remains mandatory.

---

## 7. Unverified items / next verification steps

1. **Dynamic hook smoke tests** (on a branch/build, with crash-safe restart): hook domain predicate + classifier via a test build; trigger a masked link warning and a suspicious `.exe` link; verify `/events` hit counters, no warning, expected browser-open/refresh behavior, and Phoenix processes stay alive. Until then, A/B hook effects are static/call-graph-confirmed only.
2. **C REST path/MFA:** verify `DELETE /guilds/{id}` on a disposable owned guild with a test account; inspect `/http` traffic and response; confirm whether MFA-required owners get 401/403 and decide fallback. Confirm `discord_write::send` accepts `/guilds/{id}` on this build.
3. **C native-modal guild-id extraction:** if the native-hook variant is pursued, instrument `0x2830922` on a throwaway owned guild to map modal state/closure env fields; confirm the `+0x48/+0x60/+0x78/+0x79` offsets on current build and derive the guild-id path; otherwise ship pure-WASM context-menu action.
4. **Update resilience:** implement A/B derivation as specified and test against at least one older/newer client by logging which anchors matched/failed; add exact validation checks (function size bands, call-site/load relationships, terminal bool/sret shape) and fail gracefully per feature.
5. **Confirm no anti-cheat/integrity check** rejects detours on these functions on future client channels; current binary has no obvious self-integrity guard around them, not verified.

---

## 8. Follow-up RE — feature C 1:1 path (modal-open handler, native action, name-check bypass)

Build-specific evidence only; same installed build (`Discord.exe 2.0.101321`, SHA-256 `FAC6BD3E…6D1BC`, Sunbird `2026.12.17.1810-f215d3acb`, PIDs 90752/92656). Read-only static analysis + non-mutating DevTools `/eval` (`phoenix.native.fn/strings`); no live hooks installed, no dialogs opened, no guild touched.

### 8.1 Exact click → modal-open path (Q1)

**Short answer:** the `gs-delete-server` button's `on_click` closure calls **`0x2886ee0`** with the **guild id as the first argument in `RCX`** (captured as qword at closure payload `+0x20`). `0x2886ee0` is the pre-modal Delete button handler; the typed-name modal renderer (`0x2989eba`) runs later only when the modal is drawn.

1. **Delete page** `0x2866afc..0x286bd37` (derived by `Index::literal(b"gs-delete-server")`; live `strings("gs-delete-server")` = load `0x2868ca8` in `0x2866afc`):
   - page context (`arg2 rdx`; later page store pointer `[rbp+0xda0]`) carries a qword at **`+0x1648`**. Entry `0x2866b50` instruction `mov rsi,[rdx+0x1648]` and later `mov rax,[r12+0x1648]; mov [rbp+0xd58],rax` copy it into the page frame; the same value is used as the key for `0xc5f2df0(store+0x10, key)` (guild-record map lookup at the owner check around `0x2868bxx`) and into the click closure. This is the **guild id** (8-byte scalar/Snowflake key, not a pointer).
   - The Delete Server button is built by calling outlined helper **`0x2766512..0x2766649`** at `0x2868cc1` (only call site of that helper). At call site, `[rsp+0x38]` points to a **0x28-byte closure payload** at page frame `[rbp+0x200]`:
     - `+0x00..0x20`: 0x20-byte context/handle clone produced by small leaf helper `0x1c73e5(dest, src=[rbp+0xd18])` (source is page store `+0x1628`; likely entity/UI context, not guild id).
     - `+0x20..0x28`: **qword guild id** copied from `[rbp+0xd58]` (`0x2868c58..0x2868c7c`).
   - Button helper `0x2766512` copies that 0x28-byte payload to a heap allocation and stores `{data_ptr @ button+0x58, vtable_ptr @ button+0x60 = 0x11912f78}`.
2. **Closure vtable** `.rdata` `0x11912f78` (Rust `Rc<dyn Fn>`-style vtable; 7 qwords):
   - `drop = 0x14000079b0` (small thunk -> `0x79b0`), `size = 0x28`, `align = 8`, `call_once = 0x2820150`, `call_mut = call = 0x27f3ec0`, `extra = 0x29b5de0`.
   - `0x2820150..0x282017e` (call_once shim) invokes `0x27f3ec0` then drops the payload.
3. **Closure call shim** `0x27f3ec0..0x27f3f47` (single call site of `0x2886ee0` at `0x27f3f25`):
   - `rbx = [rcx+0x20]` -> **guild id**.
   - clones closure's first 0x20 bytes via `0x1c73e5`; derives a UI/context handle via `0xa10a219` + `0x1c1360`.
   - calls **`0x2886ee0`** with Win64 args:
     - `RCX = guild id` (captured qword)
     - `RDX = &cloned closure 0x20-byte context`
     - `R8 = original click arg1 (rsi)`
     - `R9 = derived context handle (r14)`
     - `[rsp+0x20] = original click arg2 (rdi)`
   - no return value used; closure returns after `0x2886ee0`.
   - Note: helper `0x2766512` has only one caller (the Delete page) and vtable `0x11912f78` is referenced only by `0x2766512`; this closure type is unique to this button on this build.
4. **Pre-modal handler** `0x2886ee0..0x288716c` (**the handler to intercept**, source `...\nav\settings\guild\delete_guild.rs`, panic Locations line 55/56 slots `0x1192e538`/`0x1192e550`):
   - saves `RCX` (guild id) at `[rbp+0x18]`, `RDX` at `[rbp+0x60]`, `R8` in `rsi`; clones context from `R9` (`0xa0cfbc0`).
   - looks up guild by id: `0xc5f2df0(rcx=store+0x10, rdx=RCX=guild_id)` (open-addressed hash-map get; key is the 8-byte scalar) -> wraps result via `0x1c6e7d`.
   - borrows host state (`0xb721310`), reads enum `[state+0x3750] == 2` and bool `[state+0x3969]` into local byte `[rbp+0x6c]`; releases borrow.
   - builds a 0x38-byte state struct at `[rbp+0x20]`: cloned guild handle (24 bytes), `+0x18 = rsi`, **`+0x20 = &[rbp+0x18]` (pointer to guild id)**, `+0x28 = &bool flag`, `+0x30 = [rbp+0x60]`.
   - calls **`0x251c509(&out16, arg5=[rbp+0xd0], &state)`** (unique call site; a host/workspace modal-registration helper; not named in stripped binary); then looks up via `0x9b5a4a0(arg5+0x28, ids...)`; on success calls **`0x26c65ee(rcx=[rbp+0x60] ctx, rdx=arg5)`** (unique call site; internally uses type-name string `discord_desktop_workspace::workspace::Workspace` and `0x9b8cef0`; inferred workspace modal-open/show dispatch).
   - failure/panic blocks at `0x288710d..` load `Rc<RefCell<...delete_guild::DeleteGuildModal...>>` type names (`0x1190b618`, `0x1190bb60`) -> confirms this handler operates on the `DeleteGuildModal` state before rendering.
   - It is also registered into the guild-settings handler registry by `0x282457b..0x2824960` (`lea` to `0x2886ee0` at `0x2824626`), but has no other direct callers.
5. **Renderer path (later, not the opener):** generic modal render dispatch uses `.rdata` entry at `0x118f0648` (thunk `0x25a63c0` = `jmp 0x256b0f0`) / `0x118f0650` = `0x256b0f0..0x256b209`, which calls modal builder **`0x2989eba..0x298a785`** (`DELETE_SERVER_TITLE/BODY/ENTER_NAME`, type-name input, MFA fields, cancel/confirm). This only builds the view; it does not carry the click/open path.

### 8.2 Can we intercept before the modal and get guild id reliably? (Q2)

**Yes — hook `0x2886ee0` at entry and do not call the original.** Evidence:
- It is the earliest delete-button-specific function after the click closure, invoked directly by the only `gs-delete-server` button closure; no modal state exists yet. Suppressing it prevents `0x251c509`/`0x26c65ee` from running, so `DeleteGuildModal` is never created/shown (typed-name step eliminated).
- Entry prologue is clean and hookable: `push rbp; push r15; push r14; push rsi; push rdi; push rbx; sub rsp,0xf8` (no entry relay). No Sunbird hook/locator is known to claim it.
- Detour ABI (Win64): `extern "C" fn(guild_id: u64, a2: usize, a3: usize, a4: usize, a5: usize)` returning `()`; only `RCX` (guild id) is needed. Do not dereference `guild_id`; validate it as a nonzero plausible Snowflake (`id != 0`, `id >> 22 != 0`, optionally check membership in WASM's guild store before showing a dialog).
- If `Api::hook` refuses, follow entry relays via `hook_after_relays`; if still unavailable, degrade feature C to pure-WASM context-menu action or native bypass (§8.4) without breaking A/B.

**Runtime derivation anchors for `0x2886ee0`:**
1. **Preferred:** intersect `Index::source("discord-desktop-guild-settings/src/nav/settings/guild/delete_guild.rs")` with `Index::literal(b"delete_guild::DeleteGuildModal")`.
   - Live `strings("delete_guild::DeleteGuildModal")` returned `+0x1190bb96` with loads in `0x2886ee0` (`+0x2887124`) and helper `0x28121f0` (`+0x28122a0`, `+0x28122fe`); `0x28121f0` is not one of the panic-Location loaders of `delete_guild.rs` (the source-file loader set is `{0x2866afc, 0x2886ee0, 0x2830922, 0x27e71a0, 0x2673c40, 0x2989eba}`), so the intersection yields exactly `0x2886ee0`. (The other literal hit `+0x118deab6` has many type/downcast loaders including `0x26b4732`; filter by source set.)
   - Cross-checks: size band ~`0x200..0x400` (currently `0x28c`); its only direct caller is a small closure shim that reads `[closure+0x20]` and calls it; it calls a hash-map get and two unique helpers (`0x251c509`, `0x26c65ee`); contains two panic locations in `delete_guild.rs`.
2. **Independent fallback chain from page button:** `P = index.literal(b"gs-delete-server").one()` (currently `0x2866afc`) → unique call to outlined button helper (currently `0x2766512`, verify only caller) → helper's final RIP-relative load of closure vtable (currently `0x11912f78`) → read qword at vtable offset `+0x20` (call slot) = call shim (currently `0x27f3ec0`) → unique direct call inside shim = handler (currently `0x2886ee0`). Validate handler is in `delete_guild.rs` source set.
3. **Secondary cross-check:** unique `lea` of `0x2886ee0` inside handler registration `Index::source("delete_guild.rs")` function `0x282457b` (not needed if literal/source intersection succeeds).
4. Do not locate by page-context offset `+0x1648`; that offset is build-specific and only explains where the guild id came from. Derive the handler and receive guild id in register.

**Validation / self-test:**
- Confirm derived handler is unique, executable, has expected prologue/call shape, is in `delete_guild.rs` source functions, and caller is a small closure shim; log derived RVA.
- On first hook hit, record hit count and validated guild id; if hook never fires when user clicks Delete Server (e.g., due changed opener chain) mark feature unavailable and leave original behavior; do not loop-patch.
- If potential false positives for hook, verify `guild_id` is nonzero Snowflake and, on WASM side, matches a guild in current store before delete action.

### 8.3 Native admin delete action after the name check; native vs REST (Q3)

Inside submit closure `0x2830922..0x2830d26` after successful name compare (`0x28309f8` fallthrough):
- sets `[state+0x79]=1` pending; clones state field at `+0x20` via `0x1c73e5`; calls `0x26c53dd` (entity/workspace tracing helper on `state+0x20` with closure context `r14`).
- obtains action host/context via `0x26b4732(closure_env)` / `0xa0cfbc5`; calls **`0x2468dda`** to build an 0x80-byte async request/future value (`0x2468dda` uses `0xa0e28a8`, `0x297705e`, `0x829db04`, `0x829ce89`; `0x829ce89` uses `0x9b8ab20` spawn helper and `0x827ff27` with static `0x14d55cb8`). The request includes cloned modal state (0x80 bytes from `[rbp+0x3c8]` + 0x20 from `[rbp+0x8f0]`) and closure callback identity fields from `[rbx+8/+0xc/+0x10/+0x18]`.
- wraps into a 0x380-byte task via **`0x9b8ab20`** at `0x2830b60` (GPUI app spawn helper; its error string is `"Can't spawn on main thread after on_app_quit"`, target `"gpui::app"`, Location slot line 114), copies to heap, calls **`0x9e45280`** at `0x2830bf9` (launches task via `0x9a30a60`/`0x9a31500`; static `0x152d7c40`), then **`0x99ce2e0`** at `0x2830c1e` (dispatch/detach via `0x9b8cbf0` / `0x9663890` / `0x98124c0`, Location line 123). Pending flag is cleared in cleanup.
- The operation is libdiscord's guild-admin delete path (source-path evidence in binary: `...\libdiscord\crates\client\src\ops\guild_admin.rs`, `...\crates\ops-guild-settings\src\guild_admin.rs`, `...\crates\http\src\routes\guild_admin.rs`). Result processing is the separate async handler/state machine around **`0x27e71a0..0x27e73a0`** (reference `delete_guild.rs:112`; jump table on reply tag `[rdx+0x38]`, calls `0x36e8480` / `0x5780` with a 0x70-byte reply struct and updates modal state).
- MFA: no surviving `AdminMfa*` symbol names in strings, but the native modal renderer (`0x2989eba`) has MFA code/backup field branches and labels (`gs2.delete_mfa_*` equivalents); the native action reply handler drives `mfa_required`/rejected state so the modal can prompt for a code and resubmit. This is tied to native modal state + action protocol.
- **Can a plugin invoke the native delete action directly?** Not cleanly. The action is not exported as a simple `(guild_id)` function: it needs the async future/request builder (`0x2468dda`), GPUI app spawn/context handles (`0x9b8ab20` etc.), and live modal state/closure env (`r13`/`rbx`) whose `arg2/arg5` values are transient UI handles from the click. Reimplementing that state machine/structs in a plugin is high-risk/fragile. Don't.
- **Native vs REST:**
  - Native: handles pending state, MFA-required/rejected prompt inline, success closes the modal/settings and updates client state via its action result; server also sends `GUILD_DELETE` through gateway as usual.
  - REST via `discord_write::send(Delete, "/guilds/{id}")`: authenticated as user; on 2xx Discord sends gateway `GUILD_DELETE` to this session, which the client handles for guild removal/UI refresh (standard gateway path; exact settings-page close behavior unverified). No MFA header support in WIT (`write { method, path, body }` only), so MFA-enabled owners will fail; no native pending-state/result UI, so WASM must handle response/toast and rate limits. Does not require modal state or typed name.
  - Recommendation: if custom 1:1 dialog is required, use opener interception + WASM dialog + REST, and document MFA limitation; if MFA/native result handling is required, use native bypass (below) rather than reconstructing native action.

### 8.4 Minimal bypass of the typed-name check while keeping native MFA/delete (Q4)

Exact check in submit closure `0x2830922` (offsets relative to closure start, discovered by scanning):
- `+0xd0`: `E8 D9 84 EC 09` = `call 0xc6f8ed0` (generic exact string comparison helper: calls `0x9cadd00` on both `&str` args then byte compare; returns bool in `AL`).
- `+0xd5`: `90` (`nop`) ; `+0xd6`: `84 C0` (`test al, al`) ; `+0xd8`: **`0F 84 40 02 00 00` = `je 0x2830c40`** (error block).
- Error block `0x2830c40`: loads `"You didn't enter the server name correctly"` (`0x11926d80`) and key `DELETE_SERVER_INCORRECT_NAME` (`0x11926daa`), sets `[state+0x48]` error string, returns without dispatch. No other validation of the typed name exists.

**Option B1 (minimal, preferred if keeping native flow): runtime NOP of the `je`:**
- Derive submit closure via `Index::literal(b"DELETE_SERVER_INCORRECT_NAME").one()` (currently `0x2830922`; also in `Index::source(...delete_guild.rs)`).
- Scan the function bytes for unique pattern `E8 rel32 90 84 C0 0F 84 rel32`; verify `call target = 0xc6f8ed0`-shaped compare helper and `je target` block begins with `lea reg,[rip+...]` that resolves to the error text/key (`"You didn't enter the server name correctly"` / `DELETE_SERVER_INCORRECT_NAME`). Require exactly one match.
- Temporarily make the code page writable (`VirtualProtect`), overwrite the 6-byte `je` with `0x90` × 6, `FlushInstructionCache`; restore original 6 bytes on disable/unload. No hardcoded RVA/offset; site is derived from the literal→function→pattern scan.
- Effect: name mismatch result is ignored and execution falls through to the native action dispatch; the native modal, MFA branch, action, pending state, and cache/UI handling remain intact. **Limitation:** the native DeleteGuildModal still opens and still displays the "Enter server name" field/label (though typing is unnecessary), and its confirmation text is Discord's `Delete '{name}'` copy, not Equicord's custom `Delete server?` / `It's permanent...`. It is not full 1:1 UI parity, but is the smallest change that removes the safety enforcement while preserving native MFA/delete.
- Risk: raw code patch inside `.text`; no integrity check observed around this code, but must restore bytes and validate pattern uniquely; if code pages cannot be made writable or scan is ambiguous, do nothing (keep original behavior).

**Option B2 (no code patch): hook compare helper gated at call site:**
- Hook `0xc6f8ed0`; detour captures caller return address (needs reliable stack/naked thunk or backtrace) and returns `true` only when return address == submit closure call return site (currently `0x28309f7`, i.e., `submit.start + 0xd5`), otherwise tail-jumps to original. Return type bool in AL; args are Rust `&str` pairs in RCX/RDX/R8/R9, no sret. Higher blast radius because helper is shared; must be exact and unhook cleanly. Less preferred than localized branch NOP.

**Renderer bypass / modal-open choice:**
- If `0x2886ee0` is hooked (suppressed), the modal renderer is never reached; no need to touch `0x2989eba`/`0x256b0f0`. Do not patch renderer alone: modal state/action would still exist and the typed-name gate would still run on submit.
- `0x2886ee0`'s `R8/R9/[rsp+0x20]` UI context handles are transient to the click; you cannot cleanly defer and re-call `0x2886ee0` after an async WASM dialog to get native MFA. So there is a real fork:
  - **Architecture A (1:1 Equicord UX, recommended for `noDeleteSafety` + `confirmModal`):** hook `0x2886ee0` entry → validate guild id (RCX) → enqueue `DELETE_GUILD\t<id>` via native→WASM polling bridge → return without original (no typed-name modal). WASM: if `confirmModal` on, `ui.open_dialog` with title `Delete server?`, subtitle/body `It's permanent, if that wasn't obvious.`, footer Cancel (secondary) + Delete (`ButtonStyle::Danger`); on Delete (or immediately if `confirmModal` off) send `DELETE /guilds/{id}` via `discord_write::send`. Cancel = no action. Confidence: high for interception/guild-id capture; medium for REST/MFA behavior (unverified live).
  - **Architecture B (native action/MFA preserved, not exact custom dialog):** leave `0x2886ee0` alone; patch the submit JE (B1) so native modal's Delete button works without typing; native action handles MFA/cache/UI. Confidence high on patch mechanics; accepted tradeoff is native modal wording + visible unused name field.
  - **Hybrid (optional):** use A for `confirmModal` mode; if REST returns MFA-required error, surface explicit error/fallback advice (or offer setting to use B for MFA-enabled accounts). Avoid trying to call native action from plugin/REST custom headers unavailable.

**Remaining unverified / risks:**
- Nothing was deleted and neither hook/patch was applied live; REST path `/guilds/{id}` DELETE and MFA error handling remain to be verified on a disposable owned guild.
- Internal names of `0x251c509`/`0x26c65ee` are inferred from call graph only (stripped binary); the critical fact—0x2886ee0 is the sole direct onClick handler called from the gs-delete-server button closure with guild id in RCX—is directly evidenced by pointer/vtable/closure dataflow above.
- `0x2886ee0` may also be reachable through the `0x282457b` handler registry in some path not traced; hooking at its entry still covers every invocation of that function.
- Raw 6-byte branch patch (B1) assumes 0x2886ee0 not used when feature enabled; combining A and B requires choose one path or gate B behind a setting. Ensure plugin unload restores patched bytes and unhooks.
- Dynamic behavior of guild removal/settings close after REST delete vs native action is not live-tested; gateway `GUILD_DELETE` handling is expected to refresh cache/UI but verify.
