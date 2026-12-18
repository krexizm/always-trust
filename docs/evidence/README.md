# Evidence directory

Evidence bundles produced by `tools/verify/always-trust-verify.ps1 snapshot -Label <label>` and by live
verification. See `docs/VERIFICATION.md` §3–§6 for triggers, expected evidence and the report template.

## Rules

- Never store the debug-shell token (or any DevTools URL containing `?token=`) in this directory.
- Never store usernames, emails, avatars, message contents, cookies, auth headers, or `/http/<id>` request/response
  bodies. Refer to people, guilds, channels and messages by numeric id only.
- Host `/logs` evidence must come from the harness filter (`always-trust` pattern) or another explicit narrow pattern;
  never save the unfiltered log ring. Plugin-owned `storage/always-trust*.log` files are saved only as a bounded tail
  (max 120 lines, 400 chars/line, 256 KiB read window, token redacted) via `logs`/`snapshot`.
- Screenshots must show only the Discord window (captured with `tools/verify/capture-window.ps1`, Discord in the
  foreground). Do not capture browser windows or the whole desktop. Inspect each PNG before keeping it.
- Only the `always-trust` keys may differ between before/after copies of `plugins.json` and `native.json`; do not
  copy other plugins' entries into evidence. Snapshots store `otherEntriesDigest` hashes so preservation of other
  plugins' entries can be verified without copying their settings or native hashes.
- Native DLLs/binaries are not copied here; only paths, sizes and sha256 hashes.

## Layout

```
docs/evidence/
  README.md
  REPORT-<run-id>.md                 # template copy from docs/VERIFICATION.md §6
  phase1-baseline/                   # read-only baseline (phase 1 scaffold, plugin not installed)
  phase2-pending-baseline/           # read-only baseline before native landed (no native/, no dist/*.dll, no entry)
  <run-id>/
    REPORT.md                        # filled report template
    snapshots/step-<n>/              # snapshot bundles (environment, plugin-state, processes, artifacts, health,
                                     #   logs-filtered, events, manifest) before/after each trigger
    screenshots/<name>.png           # Discord-window captures per docs/VERIFICATION.md §3.5
    logs/<step>.txt                  # harness `logs -LogSource both` output (host filtered + native file tail)
    events/<step>.json               # harness `events` output (e.g. -Match native -Limit 100)
    http/<step>.txt                  # path/method/status summary only (no headers/bodies)
    stability/<step>.json            # harness `stability` output (compare against last post-restart processes.json)
```

Snapshot contents (phase 2): `environment.json`, `plugin-state.json` (target status entry, `plugins.json` target
keys + other-entries digest, `nativeJson` target entry + installed DLL hash checks + other-entries digest,
`native.wrapperPin`/`distDlls`/`logFiles`/`hashProblems`, dist files), `processes.json`, `artifacts.json` (repo file
hashes excluding `target/` including `native/target/`, and `docs/evidence/`/`tools/verify/`), `health.json`,
`logs-filtered.txt` (host + native-file sources, token redacted), `events.json`, `manifest.json` (sha256 of each).