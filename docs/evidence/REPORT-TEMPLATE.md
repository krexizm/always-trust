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
