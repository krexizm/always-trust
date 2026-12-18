# AlwaysTrust â€” Independent Verification Plan, Checklist and Report Template

Status: **phase 2 — native verification readiness (harness + plan only). No plugin behaviour is claimed verified here.**
Last updated: 2026-12-18 (UTC).

- Objective (from the brief): port Equicord's `alwaysTrust` plugin to Sunbird / Discord Phoenix with the four
  upstream settings and their visible effects, satisfying `AGENTS.md` Â§2.5 (auto-adaptation), Â§2.6 (DevTools
  debug shell) and Â§6 (testing, publishing, cleanup).
- Upstream reference: <https://raw.githubusercontent.com/Equicord/Equicord/main/src/plugins/alwaysTrust/index.tsx>
  (fetched 2026-12-18, 3631 bytes, sha256 `39132788b02433a79b5c77bd944c437bd3a27f8c3ce48e0959e6a4f8006b16f4`).
- Phase 2 scope: the implementation session is building `native/` (native DLL + WASM wrapper with the native grant) for features A/B and later C. Verification of behaviour stays pending until the native build is installed and exercised; phase 2 changes here are harness and plan updates only.
- Verifier write boundary: `docs/VERIFICATION.md`, `tools/verify/**`, `docs/evidence/**`. The verifier does not
  edit plugin source, Cargo files, `NOTES.md`, `README.md`, build/deploy scripts, or the live Sunbird data dir.
- Secrets rule: the debug-shell token is a per-start secret that can act as the account. It is read from
  `%LOCALAPPDATA%\DiscordPhoenix\sunbird\debug-shell-token`, sent only in the `X-Sunbird-Token` header, never
  printed, never put in a URL query, and never stored in evidence. Evidence refers to people by id only.

---

## 1. Current observed state (2026-12-18, read-only probes before the live phase)

These are baseline observations, not acceptance passes.

| Item | Observed |
|---|---|
| Sunbird version (`/status`) | `2026.12.17.1810-f215d3acb`; matches `Sunbird\version.txt` and the `sunbird-sdk` rev in `Cargo.toml` (`f215d3acb...`) |
| Discord binary | `Discord.exe` FileVersion / ProductVersion `2.0.101321` |
| Processes | 2 Ã— `Discord.exe`: main window process + one child helper; **no** crash-handler process |
| Debug shell | `http://127.0.0.1:4242` returns 403 without token; 200 with `X-Sunbird-Token` |
| Live plugin state | `always-trust` is **not installed**: absent from `/status`, no `<data>\plugins\always-trust.wasm`, no `always-trust` entry in `plugins.json` / `native.json` |
| Other plugins | 18 unrelated plugins enabled; `platform-spoof` disabled. Do not disturb their entries |
| Workspace code | `README.md` and `src/lib.rs` describe a phase 1 scaffold: four settings exist, `grants: []`, behaviour is a no-op until native patch points land |
| Dist artifact | `dist/always-trust.wasm`, 36003 bytes, sha256 `79c76b889ca067cfbfb09d07a3ef0f6459ac78e3375d9734b6ca949d0a53f8a4` |
| Component validation | `wasm-tools 1.264.0 validate --features component-model dist/always-trust.wasm` â†’ exit 0 (artifact may be rebuilt; re-run at verdict) |
| Pure policy self-check | `rustc --edition 2024 tools/selfcheck.rs -o <temp>\selfcheck.exe` then run â†’ `selfcheck ok` (models policy only; not runtime evidence) |
| wasm-tools location | Not on `PATH`; extracted under `%TEMP%\opencode\wasm-tools\wasm-tools-1.264.0-x86_64-windows\wasm-tools.exe` (`build.ps1` discovers it) |
| Debug-shell `/eval` quirks | No top-level `await` (HTTP 500). Async probes use an async IIFE plus a `globalThis` slot. `/eval` input is echoed into the Sunbird log ring |
| Owned guilds | Read-only `GET /users/@me/guilds`: 24 guilds total, **2 owned** by the account. No disposable test guild confirmed |
| Baseline evidence | `docs/evidence/phase1-baseline/` (environment, processes, plugin state, artifact hashes, health, filtered logs, events, manifest) |

**Phase 2 pending (snapshot `docs/evidence/phase2-pending-baseline/`, taken before native landed).** At that snapshot the
workspace still had no `native/`, no `dist/*.dll`, no `NATIVE_DLL_SHA256` in `src/lib.rs`, no `always-trust` entry in
`native.json`, and no `storage/always-trust*.log`; live Sunbird still had `always-trust` uninstalled. This is a
placeholder, not a pass: re-run `preflight` and `snapshot` once the implementation lands and record the new hashes. Re-check after `native/` first appeared (not yet built/pinned): `preflight` reported `native/source` present and FAIL for missing `NATIVE_DLL_SHA256` in `src/lib.rs`, missing `dist/*.dll`, and missing `native.json` entry — the native gates work as intended; status stays pending until build, pin, deploy and verification.
Expected native layout the harness checks (from `README.md`, `deploy.ps1`, `AGENTS.md`):

- source: `native/Cargo.toml` (host `cdylib`; `phoenix-hook` / `phoenix-sigs` pinned to the Sunbird rev; `sunhook-sys-stub`; `Api` layout asserts);
- build artifact: `dist/*.dll` (e.g. `dist/always-trust-native.dll`), installed as `<data>/native/<sha256>.dll`;
- wrapper pin: `src/lib.rs` constant `const NATIVE_DLL_SHA256: &str = "<64 hex>";` (case-insensitive parse; normalized lowercase);
- `native.json`: `{ "always-trust": { "libraries": ["<sha>"], "running": ["<sha>"] } }` with every other plugin entry untouched;
- logs: host ring lines prefixed `[always-trust]` and/or `<data>/storage/always-trust*.log` (tail-bounded in evidence).

If the implementation chooses different filenames, constant names or log paths, update this list and the harness
regex together — mismatches must show as FAIL, not be silently waived.
Immediate consequence (phase 1 scaffold): acceptance criteria **AC-B1 â€¦ AC-B4, AC-B5 â€¦ AC-B8, AC-G6 â€¦ AC-G8** cannot pass until
behaviour hooks exist and are installed. Any report claiming PASS for them on this scaffold is wrong.

---

## 2. Acceptance criteria

Derived from the upstream plugin source (three patches + `HandleGuildDeleteModal`) and `AGENTS.md` Â§6.
Status values for the report: **PASS** (evidence attached), **FAIL**, **BLOCKED** (cannot test yet; reason),
**N/A** (with proof the client has no such path), **NOT RUN**.

### 2.1 Settings parity (upstream object -> Sunbird settings)

| Key | Upstream default | Upstream description | Upstream `restartNeeded` | Acceptance |
|---|---|---|---|---|
| `domain` | `true` | "Remove the untrusted domain popup when opening links" | yes | AC-S1, AC-S2, AC-S3, AC-S4 |
| `file` | `true` | "Remove the 'Potentially Dangerous Download' popup when opening links" | yes | AC-S1, AC-S2, AC-S3, AC-S4 |
| `noDeleteSafety` | `true` | "Removes the enter server name requirement when deleting a server" | yes | AC-S1, AC-S2, AC-S3, AC-S4 |
| `confirmModal` | `true` | "Should a \"are you sure you want to delete\" modal be shown?" | no | AC-S1, AC-S2, AC-S3, AC-S4 |

- **AC-S1** After install/enable, `GET /status` lists `always-trust` with `settings` containing exactly the four
  keys above, all `type: switch`, all boolean `true` on a fresh install; `plugins.json` `settings["always-trust"]`
  persists changes.
- **AC-S2** Serialized keys are exactly `domain`, `file`, `noDeleteSafety`, `confirmModal` (camelCase in the
  persisted config; the Rust field `no_delete_safety` must not leak as `no_delete_safety`).
- **AC-S3** Restart semantics: changing `domain`, `file` or `noDeleteSafety` triggers the host restart request
  (`settings::request_restart()`), matching upstream `restartNeeded: true`; `confirmModal` applies live with no
  restart request. Evidence: code review of `setting_changed` + observed host behavior on toggle.
- **AC-S4** Upstream descriptions are preserved (Sunbird additionally requires a `title`; README documents this).
  Plugin description matches upstream: "Removes the annoying untrusted domain and suspicious file popup".

### 2.2 Visible behaviour

Upstream reference facts (from the fetched source):
- Patch 1 (`find: '="MaskedLinkStore",'`): `isTrustedDomain(...)` returns `true` when `domain` is on â†’
  untrusted-domain popup removed.
- Patch 2 (`find: "bitbucket.org"`): the pathname-check function returns `null` when `file` is on â†’
  "Potentially Dangerous Download" popup removed.
- Patch 3 (`find: ".DELETE,onClick(){let"`): before the guild-delete modal runs, calls
  `HandleGuildDeleteModal(server)` when `noDeleteSafety` is on. With `confirmModal` on it shows an alert:
  title **"Delete server?"**, body **"It's permanent, if that wasn't obvious."**, confirm **"Delete"** (danger
  color), cancel **"Cancel"**; confirm calls `DeleteGuild(server.id, server.name)` via the guild store (missing
  guild is ignored). With `confirmModal` off it deletes directly.

| ID | Setup | Trigger | Expected visible result | Control / evidence |
|---|---|---|---|---|
| AC-B1 | Plugin disabled **or** `domain=false` (restart applied) | Click a masked link to an untrusted external domain (see Â§3.1) | Phoenix shows its untrusted-domain / leave-link warning modal (URL callout + Back/Visit-style buttons + trust checkbox; record actual labels) and does **not** open the browser yet | Negative control for AC-B2; screenshot + `/logs` (plugin must not suppress) |
| AC-B2 | `domain=true` (default), restarted | Same click | Warning modal is absent; link is handed to the OS/browser directly (e.g. default browser opens `https://example.com`) | Screenshot right after click shows no modal; browser process launch noted; no trust entry added to local prefs |
| AC-B3 | `file=false` (restart applied) | Click a masked link whose path ends in a dangerous extension (e.g. `https://example.com/sample.exe`, Â§3.2) | Client shows its dangerous-download warning modal before proceeding; no automatic open/download until confirmed | Negative control for AC-B4; screenshot. If the installed build has no such modal on any reachable path, mark **N/A** only with evidence (see Â§7) |
| AC-B4 | `file=true` (default), restarted | Same click | No dangerous-download warning appears; the link proceeds as a normal open/download | Screenshot; with `domain=true` there must also be no domain modal (tests ordering) |
| AC-B5 | `noDeleteSafety=false` (restart applied) | Disposable guild: Server Settings â†’ Delete Server | Client requires typing the server name to enable deletion (baseline delete modal with name field and Delete button disabled until exact match) | Negative control for AC-B6; screenshot on disposable guild only |
| AC-B6 | `noDeleteSafety=true`, `confirmModal=true` | Disposable guild: Server Settings â†’ Delete Server â†’ click the delete control | Name-typing requirement bypassed; AlwaysTrust alert appears with title "Delete server?", body "It's permanent, if that wasn't obvious.", buttons "Delete" (danger) and "Cancel". **Cancel** closes it and the guild still exists (no delete request). **Delete** deletes the guild (disposable guild + explicit authorization only) | Screenshot of alert; for Cancel: guild still in read-only guild list + no `DELETE`/`POST /guilds/<id>/delete` in `/http` and no `GUILD_DELETE` event; for Delete: `GUILD_DELETE` event or guild absent from list |
| AC-B7 | `noDeleteSafety=true`, `confirmModal=false` | Disposable guild: same delete flow | No AlwaysTrust alert; deletion happens immediately (no name prompt, no modal). **Destructive â€” disposable guild + explicit user authorization only** | Screenshot (if quick), `/events?match=GUILD_DELETE`, `/http` delete request, guild absent from list |
| AC-B8 | `noDeleteSafety=true` | Non-owner or guild missing from store | No crash; no deletion attempted (upstream `GetPropsAndDeleteGuild` returns when guild is absent; owner-only path) | Code review + pure policy self-check (`delete_plan(guild_known=false) == Ignore`) |
| AC-B9 | Toggle independence | Each setting off/on in turn | Each toggle gates only its own behaviour; e.g. `domain=false, file=true` shows domain modal but suppresses file warning if reached; `noDeleteSafety=false, confirmModal=true` leaves Discord's own modal untouched | Matrix run on controls; logs |

### 2.3 AGENTS Â§6 + Â§2.5 gates

| ID | Gate | Evidence required |
|---|---|---|
| AC-G1 | WASM build from pinned `sunbird-sdk` rev; `wasm-tools component new` + `wasm-tools validate --features component-model` pass | `build.ps1` output/exits, artifact sha256, validate exit 0; tool versions (`rustc`, `wasm-tools`) |
| AC-G2 | Native build (if `native/` exists): host-target build succeeds; `Api` v1 layout asserts present (`size_of`/`offset_of!`); `NATIVE_DLL_SHA256` in `src/lib.rs` = sha256 of a `dist/*.dll` = content sha256 and filename of `<data>/native/<sha>.dll` = every hash in `native.json` `always-trust.libraries` and `.running`; `native.json` entry format `{ "always-trust": { "libraries": ["<sha>"], "running": ["<sha>"] } }`; other plugins entries byte-unchanged | `preflight` `native/*` lines; `snapshot` `plugin-state.json` (`data.native.wrapperPin`, `distDlls`, `nativeJson.files`, `hashProblems`, `otherEntriesDigest`); `Get-FileHash`; wrapper grep. No `native/` → N/A |
| AC-G3 | Install/restart through the Sunbird launcher (never launch Phoenix directly); hot reload via `PUT /plugins/<name>` or `deploy.ps1 -DryRun` first | Command transcript; token never shown; Sunbird version + process start ticks before/after |
| AC-G4 | Process stability after each trigger: Discord main PID alive with same start time, helper PID alive, crash-handler process absent, no `0xc0000409`/access violation in logs | `tools/verify/always-trust-verify.ps1 stability -BaselineFile docs/evidence/<run>/processes.json`; `/logs` error lines |
| AC-G5 | Foreground UI evidence: Discord window foreground at capture time (GPUI stops rendering when covered); real screenshot inspected, not just hash recorded | `capture-window.ps1` PNGs per trigger, saved under `docs/evidence/<run>/`; reviewer inspects image |
| AC-G6 | Interactive behaviour verified (clicks, cancel path, delete path, toggles) â€” not just screenshots of state | Evidence from Â§2.2 table (events, `/http`, guild list, logs) |
| AC-G7 | Update-resilience self-check ran and passed: `[always-trust]` host log and/or `storage/always-trust*.log` show client fingerprint (Discord FileVersion, Sunbird version, image base/size, executable/code-page hash), derived anchors/target RVAs per feature, startup self-test pass/fail per feature, and hook-fired counters confirmed after each trigger; failures degrade only the affected feature; native hooks observable in `GET /events?match=native` (hook name, `at` RVA, args rcx/rdx/r8/r9, caller, thread) | `tools/verify/always-trust-verify.ps1 logs` (host + native-file sources), `events -Match native -Limit 100` after `POST /clear`, code review, missing-anchor simulation or observed degradation |
| AC-G8 | No hardcoded offsets/addresses/version tables in shipped code; every derived offset validated at runtime; two independent anchors where required; caches keyed by fingerprint | Code-review checklist Â§5 with grep outputs; any compatibility table must be version-keyed with an "unknown build" fallback AND still try automatic discovery |
| AC-G9 | Diagnostic cleanup: no leftover diagnostic logging, console hooks, probe scripts in plugin dirs; shipped build logs only durable status/error lines | `tools/selfcheck.rs` and source review; `grep` for probe/log-once markers; directory listing |
| AC-G10 | No unrelated files or live-data entries modified: repo files outside allowed changes match the pre-trigger inventory; `plugins.json` / `native.json` keep other plugins' entries; other plugins still load without error | Diff of `artifacts.json` repo hashes vs `phase1-baseline`; `plugins.json`/`native.json` before/after comparison (only `always-trust` key may change); `/status` shows no new errors for other plugins |
| AC-G11 | Publish (only if artifacts are published): raw HTTPS URL returns 200 and body sha256 equals `dist` artifact (and DLL if native) | `Invoke-WebRequest` status + sha256 |
| AC-G12 | Clean uninstall: stop Phoenix via crash-handler-safe route, remove only `plugins/always-trust.wasm`, `native/<sha>.dll` for this plugin, this plugin's `native.json` entry, this plugin's `plugins.json` entry/settings and its logs; other entries untouched; restart through launcher and verify process stability | Before/after JSON key diff; directory listing; `stability` check |

---

## 3. Safe live triggers and evidence capture

All triggers below belong to the **live verification phase**. Per the phase 2 brief, the live verification phase **is authorized** to install/reload/restart the plugin (clean restart through the Sunbird launcher; hot reload via `PUT /plugins/always-trust -Apply`), run safe non-destructive triggers for feature A (`domain`) and feature B (`file`), send the benign test messages below in a private test channel/DM, and capture evidence. **Destructive guild deletion (AC-B6-confirm, AC-B7) remains BLOCKED**, and no real guild's delete flow may be opened (see §3.3). Uninstall, publish, and any destructive test still need explicit user authorization. This harness never sends messages, never changes settings, and never clicks anything.
Every trigger requires the Discord window in the foreground; `capture-window.ps1` brings it forward and waits
`-SettleMs` (default 700 ms) for GPUI to render.

### 3.1 Untrusted-domain popup (`domain`)

Payload: a benign masked link, e.g. Markdown `[example](https://example.com)`. A bare `https://example.com` may be
shown as-is and treated as trusted by the client; a masked link (label != URL) forces the untrusted-domain path.
`example.com` is IANA-reserved, has no tracking, and is harmless if the browser opens.

Preparation (live phase, once per test run):
1. Choose a private test channel or a DM where the account can post; send the message `[example](https://example.com)`.
   (Alternative: reuse any existing message containing a masked link to a harmless untrusted domain; avoid links
   to sites with tracking or auth in the URL.)
2. Bring Discord foreground, confirm no modal is open, clear logs: `POST /clear` (empties `/events` and `/http`).

Run with `domain=false` (negative control; restart after toggle):
3. Click the link. Expected: Phoenix warning modal appears with the URL (`https://example.com`) and Back/Visit
   buttons. **Do not tick "trust domain"/"trust this domain"** â€” that persists the domain into local prefs
   (`trusted_domains`) and would make later controls silently pass. Click Back/Cancel.
4. Capture: `screenshots/domain-off-modal.png`; confirm browser did not open.

Run with `domain=true` (default; restart after toggle):
5. Click the link. Expected: no modal; browser opens `https://example.com` (benign). Do not screenshot the browser
   (may contain personal tabs); record whether a browser process started / window appeared only as a note.
6. Capture: `screenshots/domain-on-direct.png` immediately after the click (Discord foreground, no modal).

Sanity after both: confirm `trusted_domains` (local prefs) has no new `example.com` entry. If the client stores
local prefs in `<DiscordPhoenix data>\...`, diff only that one key before/after; do not dump the whole file.

### 3.2 Dangerous-download popup (`file`)

Payload: a masked link ending in a dangerous extension on a benign host, e.g. `[sample](https://example.com/sample.exe)`.
`example.com` returns 404, so even if the warning is bypassed nothing harmful is downloaded.

1. Send `[sample](https://example.com/sample.exe)` in the same private test channel/DM (live phase only).
2. `POST /clear`; bring Discord foreground.
3. With `file=false` (restart applied): click the link. Expected: client's dangerous-download warning modal appears
   before any download/open. **Cancel it; do not confirm.** Capture `screenshots/file-off-modal.png`.
   - If no such modal appears in this client build, test the same click with the plugin fully uninstalled/disabled
     as an additional control. Only if the stock client still never shows a warning on any handled link, mark
     AC-B3/AC-B4 **N/A** with the probe evidence (what was clicked, what happened, any binary string/UI probe).
4. With `file=true` (restart applied): click the link. Expected: no warning modal; the link is handed to the
   browser/external open path. Capture `screenshots/file-on-no-modal.png`.
5. Do not download or execute any file; close any browser download bubble. If a local dummy is ever needed,
   serve a text file named `sample.exe` from a throwaway localhost HTTP server â€” never a real executable.

### 3.3 Server-delete safety and confirmation modal (`noDeleteSafety`, `confirmModal`)
**Phase 2 status: BLOCKED for all live delete-flow steps.** Feature C architecture is pending RE (the implementer
notes still explore the native hook / native-to-WASM bridge shape for the guild-delete modal). No disposable guild
has been confirmed, and the live phase is authorized only for safe non-destructive A/B triggers. Therefore:

- Do not open the Delete Server page or click any delete/confirm control on a **real guild** — even "cancel-only" is
  not authorized on a real guild while the hook path and confirm/cancel ordering are unverified.
- AC-B5, AC-B6 (alert, Cancel, confirm), AC-B7 and the live part of AC-B8 are **BLOCKED / NOT RUN** until feature C
  lands, a disposable guild id is provided, and the user explicitly authorizes the non-destructive C test (and
  separately the destructive delete on the disposable guild).
- Code review plus `tools/selfcheck.rs` (`delete_plan`, string constants) is partial evidence only, never a PASS for
  the live ACs.
- Once unblocked, the non-destructive steps below apply **only to the disposable guild**; destructive step 7 needs
  separate explicit authorization. If the implementation cannot show a safe cancel-only path, keep AC-B6 Cancel
  BLOCKED too.


**Hard rule: never open the delete flow for a real guild, even to "just look".** The plugin path can delete on a
single click when `confirmModal=false`, and even with `confirmModal=true` a stray click on the danger button is
permanent. Use a **disposable test guild owned by the account** (fresh empty server) whose id is recorded in the
run notes before testing.

Current account state (read-only probe, 2026-12-18): 24 guilds total, 2 owned. Neither owned guild
was confirmed disposable, and guild names are intentionally not recorded here. **Get the disposable guild id from
the user and record explicit authorization before any destructive step.** If none exists, create one only with the
user's approval (creating a guild is a Discord-state change outside verifier scope).

Non-destructive steps (disposable guild, `confirmModal=true`):
1. Confirm the disposable guild id is owner-owned via `tools/verify/always-trust-verify.ps1 probe -Name guilds-owned`
   (returns ids only) and record it.
2. `POST /clear`; open the disposable guild's Server Settings â†’ Delete Server page.
3. With `noDeleteSafety=false` (restart applied): baseline modal asks to type the exact server name; the delete
   button stays disabled until then. Capture `screenshots/delete-safety-off.png`. Do not type unless you intend to
   proceed to Discord's own delete; close the page instead.
4. With `noDeleteSafety=true` + `confirmModal=true` (restart applied for the first toggle; `confirmModal` is live):
   open the same page and click the delete action. Expected: the name-typing requirement is bypassed and the
   AlwaysTrust alert appears ("Delete server?", "It's permanent, if that wasn't obvious.", "Delete" / "Cancel").
   Capture `screenshots/delete-confirm-modal.png`.
5. Click **Cancel**. Verify: modal closes; guild still in the guild list (Â§ harness `probe -Name guilds-owned`);
   `/events?match=GUILD_DELETE` shows no event for the guild id; `/http` shows no delete call for the guild id.
   Capture `screenshots/delete-cancel-still-present.png` (guild list / settings page still present).
6. Optionally test `confirmModal=false` (live toggle) on the disposable guild: the delete click should delete
   immediately with no AlwaysTrust alert. **Only with explicit authorization and only if the disposable guild is
   truly expendable.**

Destructive step (only on the disposable guild, only with explicit user authorization recorded in the report):
7. With `confirmModal=true`: click **Delete**. Expected: guild is deleted (disappears from list; `GUILD_DELETE`
   event for the guild id; delete request visible in `/http`). Note: the account may have MFA for guild deletion;
   if the client prompts for MFA, that is expected account security â€” record what happened and do not bypass it.
   Capture `screenshots/delete-confirmed-removed.png` (guild list without the disposable guild).

Notes / risks:
- The upstream interception fires from the guild-delete modal path (`".DELETE,onClick(){let"`), i.e. it hooks the
  modal's delete control rather than the context menu entry. Whether Phoenix has the same path must be confirmed
  by the implementer; if the hook lands elsewhere (e.g. context menu "Delete Server"), adjust the trigger steps and
  record the actual navigation path in the report.
- If the plugin shows its own GPUI alert, it must be rendered in Phoenix's modal layer and dismissible by Escape /
  Cancel; verify both.
- Opening Server Settings on a real guild is read-only, but do not trigger delete there; prefer never to open the
  Delete Server page on a non-disposable guild while the plugin is enabled.

### 3.4 Settings toggles and restart behaviour

- Prefer toggling in Sunbird's plugin settings UI and screenshotting the restart prompt for `domain`, `file`,
  `noDeleteSafety`; confirm `confirmModal` does not prompt for restart.
- `POST /plugins/always-trust/setting` exists per `AGENTS.md` Â§2.6 but its body shape is not documented there;
  discover it from DevTools Network or use the settings UI. Record the exact request used.
- `plugins.json` `settings["always-trust"]` is the persistence check (hash/values before and after).
- If a toggle does not call `request_restart()`, AC-S3 fails even if behaviour seems to work after a manual restart.

### 3.5 Screenshot / trace checklist per run

| File | Shows |
|---|---|
| `screenshots/domain-off-modal.png` | Untrusted-domain modal visible with plugin `domain=false` (control) |
| `screenshots/domain-on-direct.png` | No modal after clicking the masked link with `domain=true` |
| `screenshots/file-off-modal.png` | Dangerous-download warning visible with `file=false` (control), or N/A evidence |
| `screenshots/file-on-no-modal.png` | No warning after clicking the dangerous link with `file=true` |
| `screenshots/delete-safety-off.png` | Delete modal requiring typed server name with `noDeleteSafety=false` |
| `screenshots/delete-confirm-modal.png` | AlwaysTrust "Delete server?" alert with Delete/Cancel |
| `screenshots/delete-cancel-still-present.png` | Cancel outcome: guild still present, no delete request/event |
| `screenshots/delete-confirmed-removed.png` | Optional destructive test outcome on disposable guild only |

Before each trigger: `POST /clear` (via token header). After each trigger: save filtered `/logs`, `/events`
(include `GUILD_DELETE`, `native` hits), `/http` summary (paths/status only; never headers), `stability` output,
and `snapshot -Label <run>-<step>`.

### 3.6 Native hook verification via /events and logs (features A/B)

Prerequisites: plugin installed and enabled, native DLL loaded (`preflight` `native/*` lines PASS), Discord window
foreground, debug-shell token current (it changes on every Sunbird restart).

1. Before each trigger: `POST /clear` (via `X-Sunbird-Token` header, never in a URL) to empty the event and traffic
   rings; run `always-trust-verify.ps1 logs -LogSource both` and note the current hook-fired counters / markers.
2. Trigger feature A or B (§3.1 / §3.2).
3. Native traces: `always-trust-verify.ps1 events -Match native -Limit 100` (wraps `GET /events?match=native&limit=100`).
   Each native trace carries the hook name/id, `at` as an RVA (`+0x...`), args `rcx/rdx/r8/r9`, pointed bytes,
   `caller`, and `thread`. Match the `at` RVAs and hook names against the derived locators/RVAs logged by
   `[always-trust]`. Other native plugins (`who-reacted`, `spotify-controls`) also produce native traces, so count
   only hooks whose name/RVA matches always-trust's logged targets. Record: hit observed (yes/no), call counter
   before → after, target RVA(s), thread, and whether the trace appeared only while the Discord window was foreground.
4. Logs: `always-trust-verify.ps1 logs -LogSource both` prints (a) host `/logs` lines matching
   `always-trust|always trust|always-trust-native` and (b) a bounded tail (max 120 lines, 400 chars/line, token
   redacted) of `<data>/storage/always-trust*.log`. Required markers for AC-G7:
   - fingerprint: Discord FileVersion, Sunbird version, image base/size, executable or code-page hash;
   - discovery: each feature's derived anchor/target RVA (or the explicit "anchor missed" reason);
   - validation: runtime sentinel/offset validation result before first hook use;
   - self-test: pass/fail per feature at startup;
   - hook-fired counters per feature, and changed counters after the trigger;
   - degradation: if one feature's anchors miss, a clear line naming that feature/anchor while the other feature
     still loads (never a silent no-op, never a whole-plugin abort).
5. If a hook never fires: confirm the Discord window was foreground, the click reached the intended path, whether
   `Api::hook` returned `-1` (already hooked / short prologue) and the plugin followed a relay/alternate cut point,
   and whether `/events` shows any native traces at all. Record FAIL/BLOCKED with the evidence; do not claim success
   from a screenshot alone.
6. Process stability right after the trigger: `stability -WaitSeconds 3 -BaselineFile <last snapshot>\processes.json`.
   Any crash-handler process, PID change, or start-time change is a FAIL (see §3.7 for expected restart baselines).
7. Save evidence: `snapshot -Label <run>-<step>` (includes `plugin-state.json` native section, host+file filtered
   logs, `/events?limit=25`; for native detail also save `events -Match native -Limit 100` output under
   `events/native-<step>.txt`) and the screenshot per §3.5.

### 3.7 Live-phase sequence: baseline, install/hot reload, clean restart, stability compare

This sequence is authorized in the live verification phase for safe A/B verification (install/reload/restart and
benign triggers). The harness itself does not stop/start processes or copy files into the data dir; `reload -Apply`
is the only live mutation it performs. Never touch the 18 other plugins or their native libraries.

1. **Pre-install baseline**: `snapshot -Label live-baseline` (plugin absent or old state; records repo hashes, other
   plugin digests, processes, artifacts). Run `preflight`.
2. **Build + validate (no live writes)**: `.\deploy.ps1 -DryRun` (or `build.ps1` + `target\selfcheck.exe`). Record
   wasm-tools/rustc versions, `dist\always-trust.wasm` and `dist\*.dll` sha256, `wasm-tools validate --features
   component-model` exit, and the wrapper `NATIVE_DLL_SHA256` constant. Confirm `dist` DLL sha == wrapper pin before
   any install.
3. **Install / hot reload**: either run `.\deploy.ps1` (copies `plugins\always-trust.wasm`, installs
   `native\<sha>.dll`, updates only the `always-trust` key in `native.json`) or — if the native DLL and `native.json`
   entry are already installed — hot reload the WASM with `always-trust-verify.ps1 reload -Apply` (sends
   `PUT /plugins/always-trust`, `Content-Type: application/wasm`, bytes from `dist\always-trust.wasm`). After reload:
   `preflight`, `stability -WaitSeconds 3 -BaselineFile docs\evidence\live-baseline\processes.json` (a hot reload
   must keep the same Discord PIDs/start ticks), `snapshot -Label live-loaded`.
4. **Clean restart via the Sunbird launcher** (required if native DLL/native.json changed or a restartNeeded setting
   was toggled; never launch the Phoenix exe directly):
   ```powershell
   Get-Process -Name "Discord","Discord Phoenix Crash Handler","Discord Development Helper (Crash Handler)","Discord Helper (Crash Handler)" -ErrorAction SilentlyContinue |
     ForEach-Object { Stop-Process -Id $_.Id -Force }
   Start-Sleep -Seconds 4
   Start-Process "$env:LOCALAPPDATA\Sunbird\sunbird.exe"
   # wait 10-25 s for Phoenix; the debug-shell token is regenerated per start
   ```
   Then run `preflight` and `snapshot -Label live-after-restart`; confirm plugin entry has no error, `native/*`
   checks pass, crash-handler process is absent, and logs show fingerprint + self-test. **Stability baselines are
   per process lifetime**: after a restart, compare later checks against `live-after-restart\processes.json`; using
   the pre-restart baseline would (correctly) report the expected restart as a problem.
5. **Feature A (`domain`)**: run §3.1 negative control (`domain=false`, restart applied, if not already the initial
   state) then `domain=true` (restart applied); after each: `events -Match native`, `logs -LogSource both`,
   `stability`, screenshot, `snapshot -Label live-domain-off` / `live-domain-on`. Note: toggling `domain` requires a
   restart (upstream restartNeeded), so re-capture the baseline snapshot after each restart.
6. **Feature B (`file`)**: same with §3.2 for `file=false` (restart) and `file=true` (restart); labels
   `live-file-off` / `live-file-on`. Save the dangerous-link click evidence and any "no such popup in this client"
   N/A proof.
7. **Feature C (`noDeleteSafety` / `confirmModal`)**: BLOCKED unless the disposable-guild + authorization conditions
   in §3.3 are met. Record BLOCKED with the reason, not PASS/N/A.
8. **Wrap-up checks**: `stability` against the last post-restart baseline (same PIDs, no crash handler); compare
   `artifacts.json` repo hashes against `live-baseline` (only expected `dist/**`, `src/**`, `native/**`, `Cargo.*`,
   `build.ps1`, `deploy.ps1`, `README.md`, `NOTES.md`, allowed docs/tools may differ); compare `plugin-state.json`
   `otherEntriesDigest` for `plugins.json` and `native.json` (must be unchanged) and confirm other plugins show no
   errors in `/status`; fill the report template §6. Uninstall/publish only with separate explicit authorization.
---

## 4. Harness usage (`tools/verify/`)

Scripts (Windows PowerShell 5.1 compatible; `pwsh` is not installed on this machine):

- `tools/verify/always-trust-verify.ps1` â€” main harness. Read-only unless `reload -Apply` is passed.
- `tools/verify/capture-window.ps1` â€” brings the Discord main window forward and captures its rectangle to PNG.

Safety properties implemented and covered by `selftest`:
- Token read from `<data>\debug-shell-token` (default `%LOCALAPPDATA%\DiscordPhoenix\sunbird`), sent only as
  `X-Sunbird-Token`; error text and log output pass through `Protect-Text` which replaces the token with
  `<redacted>` before printing. Token is never placed in a URL, filename, or evidence file.
- Host `/logs` output is always regex-filtered (default `always-trust|always trust|always-trust-native`) and
  truncated per line (max 400 chars), so unrelated plugin logs and other users' content are not dumped. Plugin log
  files matching `<data>\storage\always-trust*.log` (only this plugin's files) are read with a 256 KiB tail window
  and bounded to `-MaxLines` (default 120) lines; with no `-Match`, every line of that plugin-owned file is kept
  (tail only) and token-redacted. Never pass a catch-all `-Match` against host `/logs` when saving evidence.
- `selftest` is offline: it builds a fake repo (src/lib.rs pin, dist DLL, native/Cargo.toml) and fake data dir
  (native/<sha>.dll, native.json with another plugin, plugins.json, storage/always-trust.log) under
  `%LOCALAPPDATA%\Temp\opencode\always-trust-verify\selftest-<pid>`, asserts hash agreement/mismatch detection,
  other-plugin digest stability, log tail bounding and token redaction, then deletes the fake tree.
- Read-only `/eval` probes only (`capabilities`, `hooks`, `guilds-owned`, `native-base`); no eval input contains secrets or PII.
  Async probe uses `globalThis.__at_verify_probe` because `/eval` has no top-level `await`; it returns only counts
  and ids.
- `snapshot` copies only the `always-trust` status entry, only the `always-trust` keys from `plugins.json` /
  `native.json` (plus `otherEntriesDigest` hashes so other plugins' entries can be compared without copying them),
  sanitized environment data, process ids/start ticks, repo file hashes (excluding `target/` including `native/target/`),
  native DLL/wrapper-pin/log-file metadata, `/health`, filtered host + native log lines, events, and `manifest.json` with
  file hashes.
- `reload` is a dry-run unless `-Apply` is given; `-Apply` performs `PUT /plugins/always-trust`
  (`Content-Type: application/wasm`) then reports `/status` entry and process state.
- No command sends messages, toggles settings, clicks UI, stops processes, or writes into the Sunbird data dir
  (except `PUT /plugins/always-trust` under `-Apply`, which Sunbird handles as install/hot reload).

Commands:

```powershell
$V = "tools\verify\always-trust-verify.ps1"
powershell -NoProfile -ExecutionPolicy Bypass -File $V selftest
powershell -NoProfile -ExecutionPolicy Bypass -File $V preflight
powershell -NoProfile -ExecutionPolicy Bypass -File $V probe -Name capabilities
powershell -NoProfile -ExecutionPolicy Bypass -File $V probe -Name guilds-owned
powershell -NoProfile -ExecutionPolicy Bypass -File $V probe -Name native-base
powershell -NoProfile -ExecutionPolicy Bypass -File $V snapshot -Label phase2-pending-baseline
powershell -NoProfile -ExecutionPolicy Bypass -File $V logs -MaxLines 80                     # host + storage/always-trust*.log
powershell -NoProfile -ExecutionPolicy Bypass -File $V logs -LogSource files -MaxLines 60
powershell -NoProfile -ExecutionPolicy Bypass -File $V logs -Match "always-trust|self-test|fingerprint|degraded"
powershell -NoProfile -ExecutionPolicy Bypass -File $V events -Match native -Limit 100
powershell -NoProfile -ExecutionPolicy Bypass -File $V events -Match "GUILD_DELETE|native" -Limit 20
powershell -NoProfile -ExecutionPolicy Bypass -File $V stability -WaitSeconds 5 -BaselineFile "docs\evidence\phase1-baseline\processes.json"
powershell -NoProfile -ExecutionPolicy Bypass -File $V reload            # dry-run: prints target, bytes, sha256
powershell -NoProfile -ExecutionPolicy Bypass -File $V reload -Apply     # live phase only; hot reload
powershell -NoProfile -ExecutionPolicy Bypass -File $V help
powershell -NoProfile -ExecutionPolicy Bypass -File tools\verify\capture-window.ps1 -List
powershell -NoProfile -ExecutionPolicy Bypass -File tools\verify\capture-window.ps1 -OutFile "docs\evidence\<run>\screenshots\<name>.png"
```

Options: `-DataDir <sunbird data dir>`, `-BaseUrl http://127.0.0.1:4242`, `-EvidenceDir <dir>`, `-LogSource both|host|files`,
`-MaxLines N`, `-Limit N`. Exit code: 0 pass (warnings allowed), 1 fail/blocked request.

`preflight` checks: token file presence (without printing contents), `/status` (version vs `Cargo.toml` rev and
`Sunbird\version.txt`, Discord binary version, plugin presence/error/enabled/supported, the four setting keys +
boolean default), `/health` (patch count, critical count, window_seen, modal_rendered), `/eval` minimal probe,
Discord process count + main window PID, crash-handler absence, `cargo`/`rustc`/`python`, `wasm-tools` discovery
(PATH and `%TEMP%\opencode\wasm-tools`), `dist/always-trust.wasm` size/sha256, and native checks:
`native/Cargo.toml` presence, `NATIVE_DLL_SHA256` pin in `src/lib.rs`, `dist/*.dll` hashes, `native.json` always-trust entry,
`<data>/native/<sha>.dll` existence/content-hash/filename match, wrapper-pin and dist-DLL agreement, and presence of
`storage/always-trust*.log` plus host `[always-trust]` line count. Native checks are PASS/FAIL when native is expected
(e.g. native/Cargo.toml, pin, dist DLL, native.json entry) and INFO only while none of those exist.

Live restart (documented in AGENTS.md §2; the live verification phase is authorized to restart through the Sunbird launcher for A/B verification; the harness itself never stops or starts processes):

```powershell
Get-Process -Name "Discord","Discord Phoenix Crash Handler","Discord Development Helper (Crash Handler)","Discord Helper (Crash Handler)" -ErrorAction SilentlyContinue |
  ForEach-Object { Stop-Process -Id $_.Id -Force }
Start-Sleep -Seconds 4
Start-Process "$env:LOCALAPPDATA\Sunbird\sunbird.exe"
# wait 10-25 s for Phoenix; token is regenerated; run preflight, snapshot -Label live-after-restart, then compare later checks against that new processes.json (PIDs/start ticks change on restart)
```

Note: the debug-shell token is regenerated per Sunbird start; the harness reads it fresh on each run. `deploy.ps1 -DryRun` (build + validate + selfcheck, no live writes) is the preferred pre-install check. In the live verification phase, running `build.ps1`/`deploy.ps1` to build/install and restarting via the launcher is authorized for A/B verification; uninstall and publish still require explicit authorization.

---

## 5. Code-review checklist (hardcoded offsets, degradation, self-check, cleanup)

Run these against the shipped source/native crates (read-only; paste results into the report).

1. **No hardcoded addresses / offsets / version tables in shipped user-facing code**
   - `grep -RInE "0x[0-9a-fA-F]{4,}" src plugin native --include=*.rs --include=*.ts --include=*.js` (whichever
     dirs exist). Each hit must be justified (sizes, bit masks, styling constants) or be in a clearly marked
     compatibility module with version keys and an "unknown build" fallback.
   - `grep -RInE "2\.0\.[0-9]{5,}|DiscordDevelopment\.exe|FileVersion|build_id|version\s*=>" src plugin native`
     â€” no build-version dispatch tables; fingerprint logging is fine, branching on a hardcoded build id is not.
   - Verify the displayed/dynamic evidence: every locator is derived at runtime via `phoenix-sigs` locators,
     `Index::source/literal/text` anchors, xrefs or structural patterns; at least two independent anchors or a
     primary + fallback strategy; uniqueness enforced; derived offsets validated against sentinels before use.
   - Native crate (`native/`): `Api` v1 `#[repr(C)]` layout with compile-time `size_of`/`offset_of!` asserts; all
     locators resolved before installing any hook; no RVAs/offsets/version tables copied from `NOTES.md` into shipped
     code (only a clearly marked compatibility module with version keys + unknown-build fallback, and automatic
     discovery still runs first); every derived offset/field validated against a sentinel before use.
2. **Graceful degradation** â€” when one anchor/locator fails, only that feature is disabled; the plugin stays
   loaded and other features work; the log names the missed anchor plus the client fingerprint. Check that no
   `unwrap`/`expect`/panic path can bring down the plugin or game process on a locator miss; `Api::hook` failure
   (`-1`, already hooked, short prologue) follows relay/alternate cut points and verifies the hook fires with a
   call counter + timeout. Ideally simulate one failed anchor (env/setting if provided, or code review of the
   error path) and capture the degraded log line.
   - Native hook ABI (AGENTS §4): all parsing/logging/filtering happens **before** calling the original; the detour
     returns the original result as its final expression (no droppable locals or logging after the call; 16-byte/fat
     returns preserved); rewrite args in local buffers; `Api::hook` success with a call counter that increases (else
     follow relay/alternate cut point and mark the feature unavailable); process stable after every hook install.
3. **Startup self-check (AGENTS Â§2.5.7)** â€” log line(s) prefixed `[always-trust]` at `init`/`early` show:
   client fingerprint (Discord FileVersion, Sunbird version, image base/size, executable/code-page hash),
   per-feature locator/self-test pass/fail, hook-fire confirmation. Compare against `/logs` captured by the harness.
4. **Caching / reload (AGENTS Â§2.5.6)** â€” derived locators cached only if keyed by fingerprint; invalidated on
   fingerprint change; reload re-runs discovery; no saved offsets reused across builds.
5. **Capability detection (AGENTS Â§2.5.8)** â€” optional `Api` fields (`backdrop` etc.) / `query(...)` capability
   strings / WIT import availability checked before use; fallback path exists (e.g. text-only UI if listeners or
   images unavailable).
6. **Build/validation** â€” `.\build.ps1` (or equivalent) succeeds; `wasm-tools validate --features component-model
   dist\always-trust.wasm` exit 0; `target\selfcheck.exe` prints `selfcheck ok`; record rustc / wasm-tools versions
   and `Cargo.toml` pinned rev.
7. **Native SHA match and deploy state (if native)** — harness `preflight` reads all of this automatically; record its
   `native/*` lines. `NATIVE_DLL_SHA256` in `src/lib.rs` = sha256 of `dist/*.dll` = content sha256 and filename of
   `<data>/native/<sha>.dll` = every hash in `native.json` `always-trust.libraries` and `.running`; `libraries` must
   equal `running`; `native.json` format `{"always-trust":{"libraries":["<sha>"],"running":["<sha>"]}}` with other
   plugin entries unchanged (`otherEntriesDigest` in snapshots). Run `native` host build via `deploy.ps1 -DryRun` /
   `cargo build --release` in `native/`; confirm `Api` v1 size 112 / field offsets against the pinned rev's
   `crates/runtime/src/native.rs`; hook relay handling for `E9 rel32` / `FF 25 disp32` / `48 B8 imm64 FF E0` entries.
   - Update-resilience runtime proof (A/B): hook-fired counters in logs/events increase per trigger; trigger through
     the real UI with Discord foreground; `/events?match=native` trace `at` RVAs must match the RVAs logged as derived
     at startup; degraded path recorded per feature (never whole-plugin disable, never crash).
   - Native log hygiene: `storage/always-trust*.log` and host `[always-trust]` lines must not contain the debug token,
     auth headers, cookies, message contents, or full URLs with query strings (log host/extension or sanitized URL
     only); log files stay bounded/rotated so the harness 256 KiB tail window sees recent lines.
8. **Cleanup / scope** â€” no diagnostic/probe logging left in shipped build (or gated off by default); no probe
   scripts or RE scratch files in `plugins/`/`native/`; no unrelated repo files changed (compare
   `artifacts.json` repo hashes against `phase2-pending-baseline` / `live-baseline`: expected changed paths are only `src/**`, `native/**`,
   `dist/**`, `Cargo.*`, `build.ps1`, `deploy.ps1`, `README.md`, `NOTES.md`, and the allowed docs/tools; anything
   else is collateral). Live data: `plugins.json` and `native.json` differ only in the `always-trust` key; other
   plugin entries byte-identical (compare snapshots); no new errors in `/status` for other plugins.
9. **Pure policy model matches upstream** â€” `tools/selfcheck.rs` covers defaults, per-toggle gating,
   `confirmModal` live vs others restart, string constants ("Delete server?", "It's permanent, if that wasn't
   obvious.", "Delete", "Cancel"), missing-guild ignore. Passing it is necessary, not sufficient (no runtime path).
10. **Static audit commands** (record output):
    - `rg -n "unwrap\\(|expect\\(|panic!|unreachable!" src native plugin` â€” review native unsafe/panic paths; FP Fn detours must do all logging before calling the original and return the original result as the final expression (AGENTS Â§4 hook ABI hazards).
    - `rg -n "request_restart|setting_changed" src plugin` â€” restart semantics present for the three upstream keys only.
    - `rg -n "delete_guild|DeleteGuild|guild.*delete|/guilds/" src native` â€” confirm deletion goes through the
      authenticated client action on the confirmed guild id only, never a raw request with a constructed body.

---

## 6. Verification report template (copy into `docs/evidence/<run-id>/REPORT.md` and fill every placeholder)

```markdown
# AlwaysTrust verification report â€” {{RUN_ID}}

Verdict: {{APPROVED | APPROVED WITH OBSERVATIONS | REQUIRES CHANGES}}
Verifier: {{VERIFIER}}    Date/time (UTC): {{YYYY-MM-DDTHH:MM:SSZ}}
Commit/workspace state: {{GIT_COMMIT or "no git repo; file inventory sha256 in artifacts.json"}}

## Environment
- Sunbird version (`/status`): {{VERSION}}   `Sunbird\version.txt`: {{VERSION}}
- Cargo.toml `sunbird-sdk` rev: {{REV}}   matches running build: {{YES/NO}}
- Discord binary + version: {{Discord.exe / X.Y.Z}}
- Debug shell reachable: {{YES/NO}}   Token file present (bytes): {{32}}   Token redacted in all evidence: {{YES}}
- Processes before: {{PIDS + START TICKS}}   Crash handlers: {{0}}
- Plugin status: installed={{YES/NO}} enabled={{YES/NO}} supported={{YES/NO}} error={{null/TEXT}} version={{X.Y.Z}}
- Settings snapshot (`/status` + plugins.json): domain={{true/false}}, file={{true/false}},
  noDeleteSafety={{true/false}}, confirmModal={{true/false}}
- Disposable test guild id: {{GUILD_ID or "NONE PROVIDED â€” destructive tests BLOCKED"}}
- User authorization for destructive delete test: {{AUTHORIZED (quote/time) | NOT AUTHORIZED}}
- Live-phase authorization: install/reload/restart + safe A/B triggers={{AUTHORIZED per phase 2 brief}}; destructive guild delete={{NOT AUTHORIZED / BLOCKED}}

## Artifacts and build (AC-G1, AC-G2)
- dist/always-trust.wasm: {{BYTES}} bytes sha256 {{SHA256}} built {{TIMESTAMP}}
- Build command + exit: {{COMMAND}} -> {{EXIT}}   rustc: {{VERSION}}   wasm-tools: {{VERSION}}
- `wasm-tools validate --features component-model`: {{EXIT + output}}
- `tools/selfcheck.rs`: {{"selfcheck ok" / output}}
- Native present: {{YES/NO}}; `native/Cargo.toml` + host build command/exit: {{COMMAND}} -> {{EXIT}}
- Wrapper pin `const NATIVE_DLL_SHA256: &str = "..."` in src/lib.rs: {{SHA256 or absent}}
- dist/*.dll: {{PATH}} {{BYTES}} bytes sha256 {{SHA256}}
- Installed `<data>/native/<sha>.dll`: filename {{SHA256}}, content sha256 {{SHA256}}, exists {{YES/NO}}
- `native.json` always-trust entry: libraries {{HASHES}}, running {{HASHES}}; other-entries digest before/after
  {{DIGEST}} / {{DIGEST}} (unchanged {{YES/NO}})
- Hash agreement (wrapper = dist = installed file content/name = native.json): {{YES/NO}}; preflight native lines:
  {{paste native/source, native/wrapper-pin, native/dist-dll, native/dist-vs-pin, native/native-json, native/hash-checks}}
- Native log files: {{storage/always-trust*.log names/sizes/sha256 or NONE}}
- Api v1 layout asserts + pinned rev check: {{PASS/FAIL/N/A details}}
- Publish URL (if any): {{URL}} HTTP {{200}} sha256 {{SHA256}} match: {{YES/NO/N/A}}

## Acceptance results
| ID | Status (PASS/FAIL/BLOCKED/N/A/NOT RUN) | Evidence reference | Notes |
|---|---|---|---|
| AC-S1 settings keys/defaults | {{...}} | {{snapshot path / status excerpt}} | |
| AC-S2 serialized key names | {{...}} | {{plugins.json excerpt}} | |
| AC-S3 restart semantics | {{...}} | {{log/screenshot/code line}} | |
| AC-S4 descriptions/title | {{...}} | {{status excerpt}} | |
| AC-B1 domain=false modal (control) | {{...}} | {{screenshots/domain-off-modal.png}} | |
| AC-B2 domain=true no modal | {{...}} | {{screenshots/domain-on-direct.png}} | |
| AC-B3 file=false warning (control) | {{...}} | {{screenshots/file-off-modal.png or N/A proof}} | |
| AC-B4 file=true no warning | {{...}} | {{screenshots/file-on-no-modal.png}} | |
| AC-B5 noDeleteSafety=false name prompt | {{...}} | {{screenshots/delete-safety-off.png}} | disposable guild only |
| AC-B6 confirmModal=true alert + Cancel | {{...}} | {{screenshots/delete-confirm-modal.png, delete-cancel-still-present.png}} | no GUILD_DELETE, no delete HTTP |
| AC-B6 confirm delete (destructive) | {{...}} | {{screenshots/delete-confirmed-removed.png; /events?match=GUILD_DELETE}} | only if authorized |
| AC-B7 confirmModal=false direct delete | {{...}} | {{evidence}} | only if authorized; else NOT RUN/BLOCKED |
| AC-B8 missing guild ignored | {{...}} | {{code review lines; selfcheck result}} | |
| AC-B9 toggle independence | {{...}} | {{matrix results}} | |
| AC-G3 install/restart via launcher | {{...}} | {{commands + new PIDs/start ticks}} | |
| AC-G4 process stability per trigger | {{...}} | {{stability JSON before/after}} | no crash handler, same PIDs |
| AC-G5 foreground screenshots | {{...}} | {{screenshot paths + reviewed by}} | |
| AC-G6 interactive behaviour | {{...}} | {{/events, /http, guild list evidence}} | |
| AC-G7 update-resilience self-check | {{...}} | {{filtered [always-trust] log lines}} | fingerprint + per-feature result |
| AC-G8 no hardcoded offsets/version tables | {{...}} | {{grep outputs Â§5.1; code review notes}} | |
| AC-G9 diagnostic cleanup | {{...}} | {{grep outputs; artifact listing}} | |
| AC-G10 no unrelated changes / live entries | {{...}} | {{artifacts.json diff; plugins.json/native.json diff}} | |
| AC-G11 publish | {{...}} | {{URL status/hash}} | N/A if not published |
| AC-G12 uninstall/cleanup | {{...}} | {{before/after JSON diff; directory listing; stability}} | |

## Runtime log excerpts (filtered `/logs`, token redacted)
```
{{paste only [always-trust] lines: fingerprint, locator/self-test results, hook-fired counts, errors}}
```

## Events / HTTP evidence (ids and paths only; no headers/bodies with user data)
- domain trigger: {{/events match + /http paths}}
- file trigger: {{...}}
- delete trigger: {{GUILD_DELETE event id/time, delete request method/path/status}}
- native hook hits (if native): {{hook name, RVA, call count, thread/sample}}

## Process stability
- Baseline (`processes.json`): {{PIDS + START TICKS + crash=0}}
- After each trigger: {{same / changes}}
- After restart (launcher): {{new PIDs + start ticks; crash=0}}
- After uninstall/cleanup restart: {{PIDS + crash=0; other plugins load clean}}

## Unrelated-change and cleanup audit
- Repo files changed vs baseline: {{LIST}} â€” all expected: {{YES/NO}}
- `plugins.json` diff (other keys untouched): {{YES/NO}}; `native.json` diff (other plugins untouched): {{YES/NO}}
- Plugin files removed on uninstall: {{plugins/always-trust.wasm; native/<sha>.dll; entries; log files}}
- Leftover probe/diagnostic code: {{NONE or list}}
- Other plugins status errors after uninstall: {{NONE or list}}

## Material findings (severity, triage, evidence)
- {{finding 1: severity, real-ness (happening / real but unobserved / edge case / needs check), fix, blocking?}}

## What was verified / what was not
- Verified: {{...}}
- Not verified / limits: {{...}}

## Recommendation
{{Next steps}}
```

---

## 7. Constraints, risks and what this phase did NOT verify

1. **Phase 2 pending — native not yet landed at the baseline snapshot.** At `phase2-pending-baseline` the repo still had
   only the settings-only WASM scaffold (`grants: []`, no behaviour), no `native/`, no `dist/*.dll`, no wrapper pin,
   no `native.json` entry; `always-trust` is not installed live. Behaviour ACs (AC-B1..B4, AC-B5..B7) and the native
   gates (AC-G2 native, AC-G7 native traces) stay BLOCKED until the native implementation lands, is installed, and is
   exercised. Do not accept the scaffold or unverified native code as behaviour-complete.
2. **Debug-shell token is account-grade.** Anyone with it can call `/eval` and act as the signed-in account.
   The harness never prints it; do not paste DevTools URLs containing `?token=...`, `/logs` dumps, or `/http/<id>`
   headers/bodies into evidence. The token changes on each Sunbird start.
3. **`/eval` has no top-level await** (HTTP 500) and echoes its input into the Sunbird log ring; async probes use
   `globalThis.__at_verify_probe` polling. The probe leaves a harmless runtime global and only returns counts/ids.
4. **Live state is shared; live-phase A/B actions are authorized.** Sunbird runs 18 other plugins and native
   libraries; do not reload, disable, or alter them. The live verification phase may build, install/update
   (`deploy.ps1`), hot reload (`PUT /plugins/always-trust -Apply`), restart via the Sunbird launcher, send the benign
   test links, toggle the four settings, and capture evidence for features A/B. The harness itself remains read-only
   except `reload -Apply`. Uninstall, publish, and actions not listed in §3.7 still need explicit authorization.
5. **Destructive delete tests are blocked; feature C is pending RE.** Feature C architecture (native hook and/or
   native-to-WASM bridge for the guild-delete modal) is not yet implemented/verified. The account owns 2 of 24 guilds
   (ids omitted here; no disposable guild confirmed). Do not open the Delete Server page on a real guild at all, even
   to test Cancel. AC-B5, AC-B6 (alert/cancel/confirm), AC-B7 and live AC-B8 stay BLOCKED until feature C lands, a
   disposable guild id is provided, and explicit user authorization is recorded (destructive delete separately).
6. **Untrusted-domain negative control can pollute local prefs.** Ticking the "trust domain" checkbox persists the
   domain in `trusted_domains`; never tick it. If accidentally persisted, remove only that domain entry and restart.
7. **External side effects of benign triggers.** Opening `https://example.com` launches the default browser; do not
   screenshot the browser or inspect its tabs (privacy). `https://example.com/sample.exe` returns 404; nothing
   harmful downloads, and no real executable may be used for the file-warning test.
8. **GPUI pauses when backgrounded.** Hooks and screenshots require the Discord window foreground;
   `capture-window.ps1` focuses it, which briefly steals focus. Capture PNGs are real window-rectangle grabs
   (DPI-aware) and must be visually inspected, not just hashed.
9. **`wasm-tools` is not on `PATH`.** A 1.264.0 copy is under `%TEMP%\opencode\wasm-tools\...` (from `wt.zip`);
   `build.ps1` and the harness preflight discover it. If the temp copy disappears, AC-G1 validation is blocked until
   wasm-tools is available.
10. **`noDeleteSafety`/`file` trigger paths may differ in Phoenix.** The upstream patches target Discord's web
    bundle strings; Phoenix is GPUI/native. If a popup does not exist or is unreachable in the installed build,
    report it as N/A only with the negative-control proof; never claim a pass because "no popup appeared" when
    the stock client would not show one either.
11. **No git repository; concurrent implementation edits.** "git status clean" from AGENTS §6 is replaced by the
    repo-file hash inventory (`snapshot` -> `artifacts.json`). The implementation session is actively adding
    `native/**`, changing `src/lib.rs`, `dist/**`, `README.md`, `NOTES.md`, `build.ps1`, `deploy.ps1`; compare against
    the snapshot taken immediately before the verification run (`live-baseline`), not against older baselines, and
    treat only changes outside the expected plugin/build/docs paths as collateral. `native/target/` is excluded from
    the inventory.
12. **Not verified in phase 2 preparation:** native build/relink (no `native/` existed at the phase 2 snapshot), native
    DLL install, `native.json` update, hot reload, restart, any UI trigger, screenshots of plugin UI, uninstall,
    publishing, or any destructive/server-side action. What did run: rewritten harness `selftest` (offline fake
    native repo/data: pin parse, hash agreement/mismatch, other-plugin digest, log tail bounding, token redaction),
    read-only `preflight`/`logs`/`events`/`probe native-base`/`stability` against the live shell, and the read-only
    `phase2-pending-baseline` snapshot. At that time `native/source`, wrapper pin, dist DLL, native.json entry and
    native log files were all absent, so the native branches of preflight were exercised only by `selftest`.

---

## 8. Final live verification run — `final-20261218-1638`

Full report: `docs/evidence/final-20261218-1638/REPORT.md`; snapshots `docs/evidence/final-20261218-1638-{baseline,after-restart,domain-off,file-off,final-restored}/`.

- **Verdict:** APPROVED WITH OBSERVATIONS for features A/B and native install integrity; feature C live flow BLOCKED/NOT RUN; publish gate failed (release URL HTTP 404); uninstall (AC-G12) not run (plugin intentionally left installed).
- **Artifacts:** final build 0.3.0; `dist/always-trust.wasm` 88991 bytes sha256 `d06e65b0…cdf0`; `dist/always-trust-native.dll` 549888 bytes sha256 `719a29c3…f07`; wrapper pin = dist = installed `<data>/native/719a29c3…f07.dll` = `native.json` libraries/running; other-entries digest unchanged; independent `cargo test --release --offline` 6/6 passed.
- **A/B results:** AC-B1 PASS (domain=false → "Leaving Discord" modal, Go Back dismissed, trust checkbox untouched); AC-B2 PASS (domain=true → no modal, browser opened, domain hit log); AC-B3 PASS (file=false → "Potentially Dangerous Download" modal, Close dismissed); AC-B4 PASS (file=true → no modal, browser opened). AC-S1..S4 PASS (AC-S3 code review + persistence; host restart-prompt UI not screenshotted). Toggling used DevTools `POST /plugins/always-trust/setting` (`{"key":"domain","value":false}`), with launcher restarts and settings restored to all-true at the end.
- **C status:** startup logs show `guild_delete` derived + `status=PASS hook=installed` + self-test PASS; no delete flow was opened; AC-B5/B6/B7/live-B8 remain BLOCKED pending disposable guild + explicit authorization.
- **Observations:** `/events?match=native` returned 0 traces (ring only covers console hooks); hook evidence comes from native log `detour first hit (option=on bypass|option=off calling original) hits=N` lines + UI behavior; stale old DLL `b4ab3816…` remains on disk unreferenced; Sunbird dropped stale `disabled:["platform-spoof"]` from `plugins.json` when settings were saved (`remote_shell` true due `SUNBIRD_DEVTOOLS=1`); evidence screenshots are privacy-cropped modal/chat regions and raw temp captures were deleted.
---

## 9. AC-G12 clean uninstall / reinstall check — `uninstall-20261218-1649`

Full report: `docs/evidence/uninstall-20261218-1649/REPORT.md`; snapshots `docs/evidence/uninstall-20261218-1649-{pre,absent,reinstalled}/`.

- **Verdict: PASS.** Pre snapshot captured plugin 0.3.0 healthy (PIDs 104932/159172, crash 0). Stopped Discord cleanly, removed only `plugins/always-trust.wasm`, `native/719a29c3…f07.dll`, `storage/always-trust-native.log`, and removed only the `always-trust` keys from `native.json` / `plugins.json` (textual removal; other entries preserved; hashes recorded).
- **Uninstalled state:** launcher start with `SUNBIRD_DEVTOOLS=1` → `/status` 18 plugins with always-trust absent and 0 errors; no always-trust files or JSON keys; host logs 0 matches; PIDs 164548/164112, crash handlers 0, stability PASS. Other-entries digests unchanged; `remote_shell=false` and `disabled=["platform-spoof"]` preserved.
- **Reinstalled state:** `deploy.ps1` exit 0 rebuilt/installed the same final artifacts (`wasm d06e65b0…cdf0`, `native 719a29c3…f07`), clean launcher restart → PIDs 164312/165272, crash handlers 0. Full preflight PASS (four-way SHA match, native.json libraries=running, settings all true, health 75 patches). Startup logs show file/domain/guild_delete `status=PASS hook=installed`, self-test PASS, options all true, native status all PASS. `/status` 19 plugins, always-trust 0.3.0 enabled with 0 plugin errors; stability PASS.
- **Config after reinstall:** `native.json` byte-identical to pre-uninstall (`sha256 f9273052…6bd8`, always-trust appended); `plugins.json` has no `settings["always-trust"]` entry until the first toggle (defaults true in `/status`), sha256 `a71959e9…b5ce`, `remote_shell=false`, `disabled=["platform-spoof"]`; stale `b4ab3816…` DLL absent. Plugin left installed and healthy; nothing published.