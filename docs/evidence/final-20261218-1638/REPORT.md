# AlwaysTrust verification report — final-20261218-1638

Verdict: **APPROVED WITH OBSERVATIONS for features A/B (domain/file) and native install integrity.** Feature C
(guild delete) live flow is **BLOCKED / NOT RUN**; uninstall and publish are not done; cross-platform is a known gap.
Verifier: independent verification agent. Date: 2026-12-18 (local ~16:30–16:47 CET / UTC 15:30–15:47).
Workspace: no git repository; repo file inventory hashes are in each snapshot's `artifacts.json`.

## Environment
- Sunbird version (`/status`): `2026.12.17.1810-f215d3acb`; `Sunbird\version.txt` same; `Cargo.toml` `sunbird-sdk` rev
  `f215d3acb6178fdba9d79081217a8113791be3b1` matches running build suffix.
- Discord binary: `Discord.exe` FileVersion / ProductVersion `2.0.101321`.
- Debug shell reachable at `http://127.0.0.1:4242`; token file 32 bytes; token passed only via `X-Sunbird-Token`,
  never printed or stored in evidence; `SUNBIRD_DEVTOOLS=1` used on launcher restarts so the shell starts.
- Processes (final, plugin loaded): PIDs `104932` (main window) + `159172` (child), started 16:43:28 / 16:43:33.
  Crash-handler processes: 0 at every check. No Discord restarts outside the intentional launcher restarts below.
- Plugin status: `always-trust` version `0.3.0`, `enabled=true`, `installed=true`, `supported=true`, `error=null`;
  settings `domain=true`, `file=true`, `noDeleteSafety=true`, `confirmModal=true` (defaults; restored after tests).
- Test location: owned guild `1580180034868609097` (~1 member), text channel `1580180036005396572`.
  Benign messages sent via `phoenix.discord.post`: `[example](https://example.com)` (id `1583508363868901398`) and
  `[sample](https://example.com/sample.exe)` (id `1583508365672194108`); plus one benign multi-line filler message
  (id `1583508362228662273`) to scroll unrelated older channel history out of the evidence viewport. Earlier copies
  (ids `1583508023312384205`, `1583508026910974192`, filler `1583508181974515873`) were deleted via REST (204) and
  are not used in evidence. Channel/message content is not reproduced here; IDs only.
- Disposable test guild id: **NONE** — destructive delete tests BLOCKED. No delete flow was opened on any guild.
- Authorization: live phase authorized deploy/restart + safe non-destructive A/B triggers; destructive feature C and
  uninstall/publish were not authorized/executed.

## Artifacts and build (AC-G1, AC-G2)
- `.\deploy.ps1` (non-DryRun) exit 0: `build.ps1` succeeded (`wasm-tools component new` + `validate --features
  component-model` exit 0 enforced by build script), `selfcheck ok`, native release build finished; output:
  `wasm sha256 d06e65b097de62a4fb7f0dda1e24b56870f9d16c57ab81e1ca35f583d5ffcdf0`,
  `native sha256 719a29c3f8c96a20d7fe1d54cf9d656af0ca82c0db5ad9cf033b87ff4ce60f07`.
- `dist/always-trust.wasm`: 88991 bytes, sha256 `d06e65b097de62a4fb7f0dda1e24b56870f9d16c57ab81e1ca35f583d5ffcdf0`.
- `dist/always-trust-native.dll`: 549888 bytes, sha256 `719a29c3f8c96a20d7fe1d54cf9d656af0ca82c0db5ad9cf033b87ff4ce60f07`.
- Wrapper pin `const NATIVE_DLL_SHA256: &str = "..."` in `src/lib.rs`: `719a29c3...f07` (matches).
- Installed `<data>/native/719a29c3...f07.dll`: exists, actual sha256 `719a29c3...f07`, filename hash matches.
- `native.json` always-trust entry: `libraries = running = ["719a29c3...f07"]`; other-entries digest
  `fdeb6189fdc2c0fb360578cb8fe2d98be12529f1719f17a647b4d2196b13e2cd` identical in baseline, after-restart, domain-off,
  file-off and final-restored snapshots. Four-way match: **PASS** (preflight `native/hash-checks` PASS).
- Independent `cargo test --release --offline` in `native/`: **6 passed, 0 failed** (derive helper patterns, relay jump
  encodings, options round-trip, pure self-check, guild-delete queue protocol, `derives_on_installed_build`) —
  `logs/native-cargo-test.txt`.
- Publish URL check: HEAD `https://github.com/krexizm/always-trust/releases/latest/download/always-trust-native.dll`
  returned **HTTP 404** — artifact is not published at the URL baked into the WASM wrapper (AC-G11 not satisfied).
- Build logs/process: `build.ps1`/`deploy.ps1` ran; no source files were modified by the verifier.

## Acceptance results
| ID | Status | Evidence reference | Notes |
|---|---|---|---|
| AC-S1 settings keys/defaults | PASS | `final-20261218-1638-after-restart/plugin-state.json`, `logs/preflight-final.txt` | 4 switch settings, all boolean true on fresh load; persisted values survive restart and restore |
| AC-S2 serialized key names | PASS | `logs/preflight-final.txt`, live `plugins.json` after toggles | keys `domain`, `file`, `noDeleteSafety`, `confirmModal`; persisted `domain`/`file` only; no `no_delete_safety` leak |
| AC-S3 restart semantics | PASS (code review + persistence) | `src/lib.rs` `setting_changed`; `tools/selfcheck.rs`; restart transcript | `domain`/`file`/`noDeleteSafety` call `request_restart()`, `confirmModal` live; values persisted across launcher restart. Host restart-prompt dialog itself was not screenshotted. Also native options update is pushed immediately on setting change (`options:` log line) while a restart was still performed for domain/file per upstream semantics |
| AC-S4 descriptions/title | PASS | `logs/preflight-final.txt` / `/status` entry | upstream descriptions preserved; Sunbird titles present; plugin description matches upstream |
| AC-B1 domain=false modal (control) | PASS | `screenshots/domain-off-modal.png`, `logs/domain-off.txt` | "Leaving Discord" modal: URL `https://example.com/`, checkbox "Trust example.com links from now on" (left unchecked), Go Back / Visit site; native log `domain: detour first hit (option=off calling original) hits=1`; no new browser process; Go Back dismissed; trust not persisted |
| AC-B2 domain=true no modal | PASS | `screenshots/domain-on-no-modal.png`, `logs/domain-on.txt` | same masked link opened directly in browser (2 new browser processes), no modal; native log `file: detour first hit (option=on bypass) hits=1` and `domain: detour first hit (option=on bypass) hits=1`; stability PASS |
| AC-B3 file=false warning (control) | PASS | `screenshots/file-off-modal.png`, `logs/file-off.txt` | "Potentially Dangerous Download" modal with Close / Continue to download; no new browser process; native log `file: detour first hit (option=off calling original) hits=1`; Close dismissed |
| AC-B4 file=true no warning | PASS | `screenshots/file-on-no-modal.png`, `logs/file-on.txt`, `stability/file-on.txt` | same `sample.exe` link produced no warning modal; browser opened (1 new process); stability PASS. Native log unchanged after this second same-mode hit because `detour first hit` is logged once per option state (first `option=on` hit already logged on the earlier domain-on click); bypass verified by behavior + hook installed |
| AC-B5 noDeleteSafety=false name prompt | BLOCKED / NOT RUN | startup logs only | feature C flow not opened; no disposable guild |
| AC-B6 confirmModal=true alert + Cancel / confirm | BLOCKED / NOT RUN | startup logs only | guild_delete hook installed PASS at startup, hits=0; live UI flow not exercised (destructive/real guild protection) |
| AC-B7 confirmModal=false direct delete | BLOCKED / NOT RUN | — | destructive; no disposable guild |
| AC-B8 missing guild ignored | BLOCKED (live) / code review only | `tools/selfcheck.rs` pure policy | live part not run; pure policy ignores unknown guild |
| AC-B9 toggle independence | PASS (A/B) / NOT RUN (C) | logs + screenshots | domain=false/file=true → domain modal; domain=true/file=false → file modal; both true → both bypassed; C toggles not live-tested |
| AC-G1 build/validate | PASS | deploy output, `logs/native-cargo-test.txt` | deploy rebuilt and validated; wasm-tools validate exit 0; selfcheck ok |
| AC-G2 native SHA/deploy state | PASS | `final-20261218-1638-after-restart/plugin-state.json`, `logs/preflight-final.txt` | four-way SHA match, libraries==running, other native entries unchanged; stale previous-build DLL `b4ab3816...` remains on disk (unreferenced) |
| AC-G3 install/restart via launcher | PASS | deploy transcript, snapshot PIDs/start ticks | `deploy.ps1` exit 0; clean stop of Discord processes + `%LOCALAPPDATA%\Sunbird\sunbird.exe` launch (with `SUNBIRD_DEVTOOLS=1`); never launched `Discord.exe` directly; debug shell ready ~4.5 s |
| AC-G4 process stability | PASS | `stability/*.txt`, snapshots | stability PASS after reload and after every trigger against the current-lifetime baseline; no crash handler; all restarts were intentional launcher restarts |
| AC-G5 foreground screenshots | PASS (privacy-cropped) | `screenshots/*.png` | real foreground Discord window captures; cropped to modal or chat-message region only (no usernames/emails/names retained); inspection confirmed content. One initial raw capture with unrelated channel history was deleted immediately and not retained; all raw temp captures deleted |
| AC-G6 interactive behaviour | PASS (A/B) / NOT RUN (C) | logs + screenshots + stability | clicks on links, modal dismissal (Go Back / Close), setting toggles via DevTools + launcher restarts verified for A/B |
| AC-G7 update-resilience self-check/logs | PASS with observations | `logs/domain-on.txt`, `logs/domain-off.txt`, `logs/file-off.txt`, `logs/final-restored.txt` | startup logs show fingerprint, derived anchors for file/domain/guild_delete, `status=PASS ... hook=installed`, self-test PASS; native bridge loaded; options line; native status line. `/events?match=native` returned 0 traces for every trigger (console-only ring; plugin Api hooks not surfaced) and hit counters beyond the first hit per option state are not logged — see findings |
| AC-G8 no hardcoded offsets/version tables | PASS | `logs/static-audit.txt` | no RVAs from this build in `src/`/`native/src/`; no build/version dispatch tables; hex literals are bounds/PE/fingerprint/test constants; every feature derives at runtime and validates; `cfg(test)` unwrap/expect only in derive tests |
| AC-G9 diagnostic cleanup | PASS | `logs/static-audit.txt`, source review | no probe scripts in plugin dirs; logs are durable startup/status/options/first-hit lines; no debug leftovers found |
| AC-G10 no unrelated changes/live entries | PASS WITH OBSERVATIONS | snapshot digests, `artifacts.json` | repo changes are implementation + verifier scripts/docs only; `native.json` other entries digest unchanged; `plugins.json` `settings["always-trust"]` added and Sunbird dropped stale `disabled:["platform-spoof"]` when saving settings, `remote_shell` flipped true because DevTools shell env var was set; other plugin settings values unchanged (see findings) |
| AC-G11 publish | **FAIL / NOT DONE** | HEAD request | wrapper's release URL returns HTTP 404; artifacts not published |
| AC-G12 uninstall/cleanup | NOT RUN | — | plugin intentionally left installed for C work; stale old native DLL remains; uninstall verification pending |
## Runtime log excerpts (filtered, token redacted; full files under `logs/`)
Startup (final build 0.3.0, 16:39:08; `logs/domain-on.txt` / snapshot `logs-filtered.txt`):
```
[always-trust] fingerprint: api=v1 sunbird=0.8.5.0 file=Discord.exe ... version=2.0.101321 image_base=0x7ff746da1000 image_end=0x7ff764cd7bd4 image_size=0x1df36bd4 parts_base=0x7ff746da1000 module_base=0x7ff746da0000 code_fnv1a64=0x6e3e3986fdf4bf4d hashed_bytes=0x800000 platform=windows
[always-trust] file: derived rva=0xaec3480 size=0x61c anchor=source:markup/src/suspicious_download.rs callers=6 host_const=true literal=true
[always-trust] domain: derived open_checked_rva=0xf125452 open_anchor=source:ops-chat/src/masked_links.rs+calls_classifier loader_rva=0xf125396 loader_anchor=strs:libdiscord.masked_link.trusted slot=0x16662db8 slots=5 loader_candidates=4 domain_pred_rva=0xf132833 domain_size=0xc9 domain_anchor=larger_bool_caller_of_loader(allowlist_adapter) protocol_pred_rva=0xf132af3 protocol_size=0x66
[always-trust] guild_delete: derived rva=0x2886ee0 size=0x28c shim_rva=0x27f3ec0 anchor=source:delete_guild.rs+literal:delete_guild::DeleteGuildModal
[always-trust] file: status=PASS anchor=source:markup/src/suspicious_download.rs hook=installed target_rva=0xaec3480 orig=0x7ff6ddb70b00
[always-trust] domain: status=PASS anchor=larger_bool_caller_of_loader(allowlist_adapter) ... hook=installed target_rva=0xf132833 orig=0x7ff6ddb70c00
[always-trust] guild_delete: status=PASS anchor=source:delete_guild.rs+literal:delete_guild::DeleteGuildModal hook=installed target_rva=0x2886ee0 shim_rva=0x27f3ec0 orig=0x7ff6ddb70d00
[always-trust] self-test: PASS relay_jumps=ok options_wire=ok none_layout=ok guild_id=ok command_wire=ok
[always-trust] loaded native library C:\Users\Krexizm\AppData\Local\DiscordPhoenix\sunbird\native\719a29c3f8c96a20d7fe1d54cf9d656af0ca82c0db5ad9cf033b87ff4ce60f07.dll
[always-trust] native bridge loaded (library 1)
[always-trust] options: domain=true file=true noDeleteSafety=true confirmModal=true
[always-trust] native status: file=PASS domain=PASS guild_delete=PASS file_rva=0xaec3480 domain_rva=0xf132833 guild_delete_rva=0x2886ee0 file_hook=1 domain_hook=1 guild_delete_hook=1 file_hits=0 domain_hits=0 guild_delete_hits=0 guild_delete_enqueued=0 options=1,1,1,1
```
Trigger markers (first hit per option state; `logs/domain-on.txt`, `logs/domain-off.txt`, `logs/file-off.txt`):
```
domain=true,file=true  clicking [example]:   file: detour first hit (option=on bypass) hits=1
                                             domain: detour first hit (option=on bypass) hits=1   (browser opened, no modal)
domain=true,file=true  clicking [sample.exe]: browser opened, no modal; no new line (option=on first hit already logged)
domain=false,file=true clicking [example]:   file: detour first hit (option=on bypass) hits=1
                                             domain: detour first hit (option=off calling original) hits=1  (modal, no browser)
domain=true,file=false clicking [sample.exe]: file: detour first hit (option=off calling original) hits=1 (modal, no browser)
```
Setting changes (DevTools `POST /plugins/always-trust/setting` body `{"key":"domain","value":false}` etc., HTTP 200
`{ "saved": "<key>" }`; persisted on disk, native updated immediately; launcher restart applied each change):
```
options: domain=false file=true noDeleteSafety=true confirmModal=true
options: domain=true file=false noDeleteSafety=true confirmModal=true
options: domain=true file=true noDeleteSafety=true confirmModal=true   (restored defaults, final)
```

## Events / HTTP evidence
- `GET /events?match=native&limit=20` after `/clear`: **0 traces** for domain-on, file-on, domain-off, file-off, final
  (`events/native-*.txt`). Sunbird's Events "native" ring only records hooks installed through the console
  (`phoenix.native.hook`), not plugin `Api::hook` detours; verification therefore relied on native log lines and
  observable UI/browser behavior.
- Browser process deltas around each click (IDs/counts only): domain-on +2 new browser PIDs; file-on +1; domain-off 0;
  file-off 0.
- Benign message REST posts returned HTTP 200 with IDs above; deletions (cleanup of earlier copies) HTTP 204.
- No `/http/<id>` headers or bodies were fetched or saved.

## Process stability
| Step | Processes (PIDs; start ticks in snapshots) | Crash handler | Stability vs current-lifetime baseline |
|---|---|---|---|
| Before final deploy (`-baseline` snapshot) | old build 0.2.0 live: 153892, 155544 | 0 | baseline captured (old build) |
| After deploy + clean launcher restart (`-after-restart`) | 158504 (window), 158820 | 0 | PASS (3 s wait) |
| domain=true + file=true clicks (`domain-on`) | same 158504/158820 | 0 | PASS (2 s wait, vs after-restart snapshot) |
| file=true `sample.exe` click (`file-on`) | same 158504/158820 | 0 | PASS (`stability/file-on.txt`, vs after-restart snapshot) |
| domain=false restart (`-domain-off`) | 155704 (window), 146848 | 0 | snapshot + baseline used; PASS after trigger (`stability/domain-off.txt`) |
| file=false restart (`-file-off`) | 150160 (window), 160756 | 0 | snapshot taken after dismiss; PASS (`stability/file-off.txt`) |
| Restore defaults + restart (`-final-restored`) | 104932 (window), 159172 | 0 | PASS (`stability/final-restored.txt`, 2 s wait) |

Observation: one stability check right after the `file=false` restart was mistakenly pointed at the prior
`domain-off` baseline and reported the expected PID change as FAIL (intentional restart, not a crash); it was rerun
against the correct post-restart baseline and passed. No unexpected exits, crash dialogs or crash-handler processes
occurred during the run.

## Unrelated-change and cleanup audit
- Repo files changed vs `-baseline` snapshot: implementation files (`native/**`, `src/**`, `dist/**`, `Cargo.*`,
  `README.md`, `NOTES.md`, `build.ps1`, `deploy.ps1`) and verifier-owned files (`tools/verify/always-trust-verify.ps1`,
  `tools/verify/click-window.ps1` [new], `tools/verify/capture-window.ps1`, `docs/VERIFICATION.md`, `docs/evidence/**`).
  No unexpected third-party files changed.
- Live data: `native.json` only the `always-trust` entry changed/added (`otherEntriesDigest` unchanged); `plugins.json`
  gained `settings["always-trust"]` (`domain`, `file` persisted; both restored to true); Sunbird's settings-save also
  removed pre-existing stale `"platform-spoof"` from `disabled` (host behavior; not present in `/status`) and
  `remote_shell` flipped `false -> true` because the debug shell was started with `SUNBIRD_DEVTOOLS=1`. Other plugin
  settings (`fix-embeds`, `platform-spoof`, `spotify-controls`) values unchanged.
- Installed live files: `plugins/always-trust.wasm` (new final build), `native/719a29c3...f07.dll` (new).
  Stale previous-build `native/b4ab3816...d6723.dll` remains on disk (deploy could not remove it while the old process
  had it loaded; `native.json` no longer references it) — remove during cleanup/uninstall.
- Evidence privacy: raw full-window captures were used only in the temp directory and deleted; the one early capture
  that included unrelated channel history was deleted immediately and not retained. Retained screenshots are
  privacy-cropped modal or chat-message regions (no usernames, emails, avatars, or unrelated messages).
- Test-channel residue: benign messages (filler + two links, plus "Deleted" placeholders kept by message-logger) remain
  in owned 1-member guild `1580180034868609097`, channel `1580180036005396572`; not removed from Discord history.

## Material findings
1. **[Observation, low] `/events?match=native` does not show plugin hook hits.** All checks returned 0 traces;
   hooks are installed via Sunbird `Api::hook`, while Events only records console `phoenix.native.hook` probes.
   Hook activity was proven by native log `detour first hit` lines (option=on bypass / option=off calling original)
   and by the UI/browser behavior. `always_trust_status` counters are only logged at init (`*_hits=0`); later hits
   increment internally but are not logged after the first hit per option state.
2. **[Observation, low] Sunbird rewrote `plugins.json` on setting save.** `disabled:["platform-spoof"] -> []`
   (stale entry for a plugin not in `/status`), plus `remote_shell:false -> true` from `SUNBIRD_DEVTOOLS=1`. Not
   caused by plugin code; noted because `plugins.json` other-entries digest therefore differs from baseline.
3. **[Observation, low] Stale old native DLL `b4ab3816...` remains** in `<data>/native/` after upgrading to the final
   build; unreferenced by `native.json`; delete during cleanup.
4. **[Gap, medium] Publish URL 404.** The wrapper's `NATIVE_DLL_URL`
   (`https://github.com/krexizm/always-trust/releases/latest/download/always-trust-native.dll`) returns HTTP 404.
   Local deploy works (DLL installed into `<data>/native/` + `native.json` entry), but a fresh install relying on the
   release URL would fail to load the native library. AC-G11 not satisfied.
5. **[Gap, medium] Platform coverage.** Plugin manifest is `platform: "windows-x86_64"` only; Linux/macOS/arm64 and
   mobile are unsupported. Cross-platform adaptation is not implemented.
6. **[Blocked, high for feature completeness] Feature C not live-verified.** Startup logs show `guild_delete` anchor
   derived, `status=PASS hook=installed`, self-test PASS, `guild_delete_hook=1`, `guild_delete_hits=0`,
   `guild_delete_enqueued=0`, and the WASM has `discord_write`; but no delete flow was opened. AC-B5, AC-B6
   (alert/Cancel/confirm), AC-B7 and live AC-B8 remain BLOCKED/NOT RUN until a disposable guild is provided and the
   user authorizes non-destructive C testing (and separately destructive deletion on that guild).
7. **[Observation, info] Host `/health` flags** showed `window_seen=false` while the window was not yet foregrounded
   and `true` after capture helpers restored it; `modal_rendered` was `false` at the sampled rest states (before and
   after modal dismissal). No runtime patch errors (`/health` 75 patches, 6 critical).

## What was verified / what was not
- Verified: final build 0.3.0 deploy via `deploy.ps1`, clean launcher restart, four-way native SHA pin, native.json
  format/digest preservation, four settings keys/defaults/descriptions, restart persistence, AC-B1..B4 live with
  screenshots + native logs, toggle independence for A/B, foreground behavior, process stability, startup fingerprint/
  anchors/self-test/hook install logs, independent native cargo tests (6/6), static audit for hardcoded RVAs/version
  tables.
- Not verified: feature C live flow (blocked), feature C toggles (`noDeleteSafety`, `confirmModal` live), destructive
  deletion, uninstall/cleanup (AC-G12 kept for later), publish (URL 404), multi-build/update simulation (only the
  current installed build was exercised), cross-platform behavior, and host restart-prompt UI screenshot.

## Recommendation
Accept features A/B and the native install/sha/self-check work for this build; keep feature C blocked pending an
authorized disposable test guild. Before publishing/claiming complete: host the native DLL at the release URL (or
update `NATIVE_DLL_URL`) and verify HTTP 200 + SHA, remove the stale old DLL, decide on stale test messages in the
owned test guild, and only then run the uninstall/cleanup check (AC-G12) once C work is finished.