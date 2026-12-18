# AC-G12 clean uninstall / reinstall verification — uninstall-20261218-1649

Verdict: **PASS** (uninstall clean; reinstall restored final build 0.3.0 healthy). No publish performed.
Snapshots: `docs/evidence/uninstall-20261218-1649-pre/`, `...-absent/`, `...-reinstalled/`.
Logs: `docs/evidence/uninstall-20261218-1649/logs/{uninstall,uninstalled-logs,reinstall-deploy,reinstalled-logs,preflight-reinstalled,reinstall-state}.txt`.
Stability: `docs/evidence/uninstall-20261218-1649/stability/{absent,reinstalled}.txt`.

## 1. Pre-uninstall state (`-pre` snapshot)
- Plugin `always-trust` 0.3.0 installed/enabled; settings all true; preflight PASS; PIDs `104932` (window) + `159172`; crash handlers 0.
- Files: `<data>\plugins\always-trust.wasm` 88991 B sha256 `d06e65b0…cdf0`; `<data>\native\719a29c3…f07.dll` 549888 B sha256 `719a29c3…f07`; `<data>\storage\always-trust-native.log` 1656 B.
- Stale `b4ab3816…` DLL already absent (integrator cleanup). `plugins.json`: `remote_shell=false`, `disabled=["platform-spoof"]`, settings included `always-trust:{domain:true,file:true}` plus fix-embeds/platform-spoof/spotify-controls. `native.json`: spotify-controls, who-reacted, always-trust.
- File hashes before removal: `native.json` sha256 `f9273052…6bd8`; `plugins.json` sha256 `7e2af5ef…a2cc`.

## 2. Uninstall actions (only always-trust owned state)
- Stopped Discord processes cleanly (`Stop-Process -Force` for `Discord` + crash-handler process names), waited 4 s, verified 0 remaining Discord/crash processes.
- Removed: `<data>\plugins\always-trust.wasm`, `<data>\native\719a29c3…f07.dll`, `<data>\storage\always-trust-native.log`; no other `always-trust*` files existed under `<data>`.
- `native.json`: textual removal of `,"always-trust":{…}` only → remaining file contains spotify-controls and who-reacted entries byte-identical to before; new sha256 `7473f4d9…b4366`.
- `plugins.json`: textual removal of `"always-trust":{…},` from `settings` only → `disabled:["platform-spoof"]`, `enabled:[]`, `settings:{fix-embeds,platform-spoof,spotify-controls}`, `staff:true`, `remote_shell:false` preserved exactly; new sha256 `a71959e9…b5ce`.
- Result: no `always-trust` string/files remaining under `<data>`.

## 3. Uninstalled runtime check (`-absent` snapshot)
- Started `%LOCALAPPDATA%\Sunbird\sunbird.exe` with `SUNBIRD_DEVTOOLS=1`; debug shell ready; never launched `Discord.exe` directly.
- `/status`: 18 plugins, **always-trust absent**, 0 plugin errors. `/plugins` endpoint: no always-trust entry.
- Files/config: 0 always-trust plugin/native/log files; no always-trust key in `native.json` or `plugins.json`; host `/logs` filtered matches = 0.
- PIDs `164548` (main window) + `164112` (child); crash handlers 0; `stability -WaitSeconds 3` vs `-absent/processes.json`: **PASS**.
- Other plugins state: `plugins.json` other-entries digest `88aa4d48…4e28` and `native.json` other-entries digest `fdeb6189…2cd` identical to `-pre`. No host rewrite of `plugins.json` occurred (`remote_shell=false`, `disabled=["platform-spoof"]` intact). `native.json` sha256 `7473f4d9…b4366`, `plugins.json` sha256 `a71959e9…b5ce` while uninstalled.

## 4. Reinstall and restart (`-reinstalled` snapshot)
- Ran `.\deploy.ps1` (non-DryRun) exit 0: `build.ps1` ok, `selfcheck ok`, wasm sha `d06e65b0…cdf0`, native sha `719a29c3…f07`; installed `<data>\plugins\always-trust.wasm`, `<data>\native\719a29c3…f07.dll`; `native.json updated for always-trust`.
- Clean launcher restart with `SUNBIRD_DEVTOOLS=1`; debug shell ready ~4.5 s; PIDs `164312` (main window) + `165272` (child); crash handlers 0.
- Preflight: **all PASS, exit 0** — plugin 0.3.0 enabled/supported/error null; four settings boolean true; health 75 patches/6 critical; 2 Discord processes with main window; no crash handler; wrapper pin `719a29c3…f07` = dist DLL = installed `<data>\native\719a29c3…f07.dll` (filename+content) = `native.json` libraries/running; host logs 13 lines; native log 1656 B present. (`logs/preflight-reinstalled.txt`)
- Startup logs: fingerprint + derived anchors; `file: status=PASS … hook=installed`; `domain: status=PASS … hook=installed`; `guild_delete: status=PASS … hook=installed`; `self-test: PASS relay_jumps=ok options_wire=ok none_layout=ok guild_id=ok command_wire=ok`; `native bridge loaded (library 1)`; `options: domain=true file=true noDeleteSafety=true confirmModal=true`; `native status: file=PASS domain=PASS guild_delete=PASS … file_hook=1 domain_hook=1 guild_delete_hook=1 …`.
- `/status`: 19 plugins, always-trust present, 0 errors for any plugin; `/plugins` includes always-trust.
- Stability: `stability -WaitSeconds 3` vs `-reinstalled/processes.json`: **PASS** (same PIDs, no crash handler).

## 5. JSON key diffs (pre → uninstalled → reinstalled)
| File | Pre | Uninstalled | Reinstalled |
|---|---|---|---|
| `native.json` keys | spotify-controls, who-reacted, always-trust | spotify-controls, who-reacted | spotify-controls, who-reacted, always-trust (raw sha256 identical to pre: `f9273052…6bd8`) |
| `native.json` always-trust | libraries=running=[`719a29c3…f07`] | absent | libraries=running=[`719a29c3…f07`] |
| `plugins.json` settings keys | always-trust, fix-embeds, platform-spoof, spotify-controls | fix-embeds, platform-spoof, spotify-controls | fix-embeds, platform-spoof, spotify-controls (same as uninstalled; sha256 `a71959e9…b5ce`) |
| `plugins.json` top-level | disabled=["platform-spoof"], enabled=[], staff=true, remote_shell=false | unchanged | unchanged |
| Other-entries digests | plugins `88aa4d48…`, native `fdeb6189…` | identical | identical |

## 6. Observations
- Reinstall leaves `plugins.json` without a `settings["always-trust"]` entry (fresh defaults apply in `/status`: all four true); the entry is written on first setting toggle. `native.json` was restored byte-identically to the pre-uninstall file (same sha256) with always-trust appended after the two other entries.
- `SUNBIRD_DEVTOOLS=1` on launcher starts did not rewrite `plugins.json` (`remote_shell` stayed `false`) in this run; no host rewrite needed reverting.
- Stale old native DLL `b4ab3816…` remained absent throughout. Only always-trust files/entries were touched; no other plugin entry, library, or setting changed.
- Plugin is left installed, enabled, preflight-passing, with Discord running (PIDs 164312/165272, no crash handler). No publish action was taken.