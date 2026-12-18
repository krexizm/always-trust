# Publish verification — v0.3.0

Date: 2026-12-18
Repository: <https://github.com/krexizm/always-trust>
Release: <https://github.com/krexizm/always-trust/releases/tag/v0.3.0>

Public URLs fetched with `curl -L` (no auth):

| URL | HTTP | Bytes | SHA-256 |
|---|---|---|---|
| `https://github.com/krexizm/always-trust/releases/latest/download/always-trust-native.dll` | 200 | 549888 | `719a29c3f8c96a20d7fe1d54cf9d656af0ca82c0db5ad9cf033b87ff4ce60f07` |
| `https://github.com/krexizm/always-trust/releases/latest/download/always-trust.wasm` | 200 | 88991 | `d06e65b097de62a4fb7f0dda1e24b56870f9d16c57ab81e1ca35f583d5ffcdf0` |
| `https://raw.githubusercontent.com/krexizm/always-trust/main/dist/always-trust.wasm` | 200 | 88991 | `d06e65b097de62a4fb7f0dda1e24b56870f9d16c57ab81e1ca35f583d5ffcdf0` |
| `https://github.com/krexizm/always-trust/releases/latest/download/external.json` | 200 | 433 | (index JSON, `sha256` field matches wasm) |

The published DLL hash matches `NATIVE_DLL_SHA256` in `src/lib.rs`, the local
`dist/always-trust-native.dll`, the installed cached copy, and the `native.json`
entry from the uninstall/reinstall run (`docs/evidence/uninstall-20261218-1649/REPORT.md`).

`external.json` lists `name: always-trust`, `platform: desktop`, `format: wasm`
and the wasm SHA-256 above.
