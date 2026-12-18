param(
   [string]$Sysroot = $env:WASM32_SYSROOT,
   [string]$WasmTools = "wasm-tools",
   [string]$CargoBin = "",
   [switch]$SkipSelfCheck
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

if (-not $Sysroot) {
   foreach ($base in @((Join-Path $env:TEMP "opencode"), (Join-Path $env:LOCALAPPDATA "Temp\opencode"))) {
      foreach ($name in @("sysroot-1.100.1", "sysroot")) {
         $candidate = Join-Path $base $name
         if (Test-Path $candidate) { $Sysroot = $candidate; break }
      }
      if ($Sysroot) { break }
   }
}
if (-not $Sysroot -or -not (Test-Path $Sysroot)) {
   throw "Set -Sysroot or WASM32_SYSROOT to the wasm32-unknown-unknown sysroot"
}
if ($CargoBin) {
   $env:PATH = "$CargoBin;$env:PATH"
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
   $fallback = "C:\Program Files\Rust stable MSVC 1.100\bin"
   if (Test-Path (Join-Path $fallback "cargo.exe")) {
      $env:PATH = "$fallback;$env:PATH"
   }
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw "cargo not found" }
if ($WasmTools -eq "wasm-tools" -and -not (Get-Command wasm-tools -ErrorAction SilentlyContinue)) {
   $found = $null
   foreach ($base in @((Join-Path $env:TEMP "opencode\wasm-tools"), (Join-Path $env:LOCALAPPDATA "Temp\opencode\wasm-tools"))) {
      if (-not (Test-Path $base)) { continue }
      $found = Get-ChildItem $base -Recurse -Filter "wasm-tools.exe" -ErrorAction SilentlyContinue |
         Select-Object -First 1
      if ($found) { break }
   }
   if ($found) { $WasmTools = $found.FullName }
}
if (-not (Test-Path $WasmTools) -and -not (Get-Command $WasmTools -ErrorAction SilentlyContinue)) {
   throw "wasm-tools not found"
}

New-Item -ItemType Directory -Force -Path (Join-Path $root "dist") | Out-Null
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

$nativeCargo = Join-Path $root "native\Cargo.toml"
$hasNative = Test-Path $nativeCargo
$nativeSha = ""
if ($hasNative) {
   Push-Location (Join-Path $root "native")
   try {
      & cargo build --release --target x86_64-pc-windows-msvc
      if ($LASTEXITCODE -ne 0) { throw "native cargo build failed" }
   } finally {
      Pop-Location
   }
   $releaseDir = Join-Path $root "native\target\x86_64-pc-windows-msvc\release"
   $dll = Join-Path $releaseDir "always_trust_native.dll"
   if (-not (Test-Path $dll)) {
      $candidate = Get-ChildItem $releaseDir -Filter "*.dll" -ErrorAction SilentlyContinue |
         Select-Object -First 1
      if (-not $candidate) { throw "native DLL not found under $releaseDir" }
      $dll = $candidate.FullName
   }
   $nativeSha = (Get-FileHash $dll -Algorithm SHA256).Hash.ToLowerInvariant()

   # Pin the exact DLL hash in the WASM wrapper before building it.
   $libPath = Join-Path $root "src\lib.rs"
   $lib = [System.IO.File]::ReadAllText($libPath)
   $pattern = 'const NATIVE_DLL_SHA256: &str =\s*"[0-9a-fA-F]{64}";'
   if ($lib -notmatch $pattern) { throw "NATIVE_DLL_SHA256 constant not found in src/lib.rs" }
   $updated = [regex]::Replace($lib, $pattern, "const NATIVE_DLL_SHA256: &str = `"$nativeSha`";")
   if ($updated -ne $lib) {
      [System.IO.File]::WriteAllText($libPath, $updated, $utf8NoBom)
   }
   Copy-Item $dll (Join-Path $root "dist\always-trust-native.dll") -Force
   Write-Output "native sha256: $nativeSha"
}

& cargo build --release --target wasm32-unknown-unknown --config "build.rustflags=['--sysroot=$Sysroot']"
if ($LASTEXITCODE -ne 0) { throw "wasm cargo build failed" }

$rawWasm = Join-Path $root "target\wasm32-unknown-unknown\release\always_trust.wasm"
$outWasm = Join-Path $root "dist\always-trust.wasm"
& $WasmTools component new $rawWasm -o $outWasm
if ($LASTEXITCODE -ne 0) { throw "wasm-tools component new failed" }
& $WasmTools validate --features component-model $outWasm
if ($LASTEXITCODE -ne 0) { throw "wasm-tools validate failed" }

if (-not $SkipSelfCheck) {
   $selfCheck = Join-Path $root "target\selfcheck.exe"
   & rustc --edition 2024 (Join-Path $root "tools\selfcheck.rs") -o $selfCheck
   if ($LASTEXITCODE -ne 0) { throw "selfcheck compile failed" }
   & $selfCheck
   if ($LASTEXITCODE -ne 0) { throw "selfcheck failed" }
}

$wasmSha = (Get-FileHash $outWasm -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Output "wasm sha256: $wasmSha"
Write-Output "built: $outWasm"
if ($hasNative) {
   Write-Output "built native: $(Join-Path $root "dist\always-trust-native.dll")"
}
