param(
   [string]$Sysroot = $env:WASM32_SYSROOT,
   [string]$WasmTools = "wasm-tools",
   [string]$CargoBin = "",
   [string]$DataDir = "",
   [switch]$DryRun,
   [switch]$Restart
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

if (-not $DataDir) {
   foreach ($candidate in @(
      (Join-Path $env:LOCALAPPDATA "DiscordPhoenix\sunbird"),
      (Join-Path $env:APPDATA "DiscordPhoenix\sunbird")
   )) {
      if (Test-Path $candidate) { $DataDir = $candidate; break }
   }
}
if (-not $DataDir -or -not (Test-Path $DataDir)) {
   throw "Sunbird data dir not found; pass -DataDir"
}

$pluginName = "always-trust"
$pluginDir = Join-Path $DataDir "plugins"
$nativeDir = Join-Path $DataDir "native"
$nativeJson = Join-Path $DataDir "native.json"
$outWasm = Join-Path $root "dist\always-trust.wasm"
$outDll = Join-Path $root "dist\always-trust-native.dll"
$installedWasm = Join-Path $pluginDir "$pluginName.wasm"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

$buildArgs = @{}
if ($Sysroot) { $buildArgs.Sysroot = $Sysroot }
if ($WasmTools -ne "wasm-tools") { $buildArgs.WasmTools = $WasmTools }
if ($CargoBin) { $buildArgs.CargoBin = $CargoBin }
& (Join-Path $root "build.ps1") @buildArgs
if (-not (Test-Path $outWasm)) { throw "built wasm missing at $outWasm" }
$wasmSha = (Get-FileHash $outWasm -Algorithm SHA256).Hash.ToLowerInvariant()
$hasNative = Test-Path $outDll
$nativeSha = ""
if ($hasNative) {
   $nativeSha = (Get-FileHash $outDll -Algorithm SHA256).Hash.ToLowerInvariant()
}

if ($DryRun) {
   Write-Output "dry run: would install $outWasm -> $installedWasm"
   if ($hasNative) {
      Write-Output "dry run: native sha256 $nativeSha"
      Write-Output "dry run: would install $outDll -> $(Join-Path $nativeDir "$nativeSha.dll")"
      Write-Output "dry run: would update $nativeJson for $pluginName only"
   } elseif (Test-Path $nativeJson) {
      Write-Output "dry run: wasm-only; would leave other plugins' $nativeJson entries intact"
   }
   exit 0
}

New-Item -ItemType Directory -Force -Path $pluginDir | Out-Null

$native = $null
if (Test-Path $nativeJson) {
   $raw = Get-Content $nativeJson -Raw
   if ($raw -and $raw.Trim()) { $native = $raw | ConvertFrom-Json }
}

if ($hasNative) {
   New-Item -ItemType Directory -Force -Path $nativeDir | Out-Null
   $installedNative = Join-Path $nativeDir "$nativeSha.dll"
   if (Test-Path $installedNative) {
      $present = (Get-FileHash $installedNative -Algorithm SHA256).Hash.ToLowerInvariant()
      if ($present -ne $nativeSha) { Copy-Item $outDll $installedNative -Force }
   } else {
      Copy-Item $outDll $installedNative -Force
   }

   if (-not $native) { $native = New-Object psobject }
   $oldHashes = @()
   if ($native.PSObject.Properties.Name -contains $pluginName) {
      $oldEntry = $native.$pluginName
      if ($oldEntry -and $oldEntry.PSObject.Properties.Name -contains "libraries") {
         $oldHashes = @($oldEntry.libraries)
      }
      $native.$pluginName = [pscustomobject]@{ libraries = @($nativeSha); running = @($nativeSha) }
   } else {
      $entry = [pscustomobject]@{ libraries = @($nativeSha); running = @($nativeSha) }
      $native | Add-Member -NotePropertyName $pluginName -NotePropertyValue $entry
   }
   [System.IO.File]::WriteAllText($nativeJson, ($native | ConvertTo-Json -Depth 8 -Compress), $utf8NoBom)

   # Drop only old cached libraries this plugin owned and no other entry still lists.
   $otherHashes = @()
   foreach ($prop in $native.PSObject.Properties) {
      if ($prop.Name -eq $pluginName) { continue }
      if ($prop.Value -and $prop.Value.PSObject.Properties.Name -contains "libraries") {
         $otherHashes += @($prop.Value.libraries)
      }
   }
   foreach ($old in $oldHashes) {
      if ($old -and $old -ne $nativeSha -and $old -match '^[0-9a-fA-F]{64}$' -and ($otherHashes -notcontains $old)) {
         $oldPath = Join-Path $nativeDir "$($old.ToLowerInvariant()).dll"
         if (Test-Path $oldPath) {
            try { Remove-Item $oldPath -Force -ErrorAction Stop } catch {
               Write-Output "note: could not remove stale native library $old (may be loaded until restart)"
            }
         }
      }
   }
} elseif ($native -and ($native.PSObject.Properties.Name -contains $pluginName)) {
   # WASM-only build: remove only our stale entry, keeping every other plugin's.
   $native.PSObject.Properties.Remove($pluginName)
   [System.IO.File]::WriteAllText($nativeJson, ($native | ConvertTo-Json -Depth 8 -Compress), $utf8NoBom)
}

Copy-Item $outWasm $installedWasm -Force

Write-Output "wasm sha256: $wasmSha"
if ($hasNative) {
   Write-Output "native sha256: $nativeSha"
   Write-Output "installed native: $(Join-Path $nativeDir "$nativeSha.dll")"
   Write-Output "native.json updated for $pluginName"
} else {
   Write-Output "native build skipped (WASM-only)"
}
Write-Output "installed: $installedWasm"
if ($Restart) {
   Get-Process -Name "Discord", "DiscordDevelopment", "Discord Phoenix Crash Handler" -ErrorAction SilentlyContinue |
      ForEach-Object { Stop-Process -Id $_.Id -Force }
   Start-Sleep -Seconds 4
   Start-Process (Join-Path $env:LOCALAPPDATA "Sunbird\sunbird.exe")
   Write-Output "Sunbird restarted"
} else {
   Write-Output "Reload the plugin or restart Sunbird to load the new build."
}
