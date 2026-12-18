#requires -Version 5.1
<#
Read-only-first verification harness for the AlwaysTrust port (Sunbird / Discord Phoenix).
Talks to Sunbird's localhost debug shell at http://127.0.0.1:4242 using the per-start token
from <sunbird data>\debug-shell-token, passed only in X-Sunbird-Token and never printed.
Only `reload -Apply` mutates live state (PUT /plugins/always-trust).

Commands: preflight | snapshot | logs | events | probe | stability | reload | selftest | help
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateSet('preflight', 'snapshot', 'logs', 'events', 'probe', 'stability', 'reload', 'selftest', 'help')]
    [string]$Command = 'preflight',
    [string]$Label = '',
    [string]$Match = '',
    [ValidateSet('both', 'host', 'files')]
    [string]$LogSource = 'both',
    [int]$MaxLines = 120,
    [int]$Limit = 25,
    [ValidateSet('capabilities', 'hooks', 'guilds-owned', 'native-base')]
    [string]$Name = 'capabilities',
    [int]$WaitSeconds = 0,
    [string]$BaselineFile = '',
    [string]$WasmPath = '',
    [switch]$Apply,
    [string]$EvidenceDir = '',
    [string]$DataDir = '',
    [string]$BaseUrl = 'http://127.0.0.1:4242'
)

$ErrorActionPreference = 'Stop'
$script:RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $DataDir) { $DataDir = Join-Path $env:LOCALAPPDATA 'DiscordPhoenix\sunbird' }
$script:DataDir = $DataDir
$script:TokenFile = Join-Path $script:DataDir 'debug-shell-token'
$script:BaseUrl = $BaseUrl.TrimEnd('/')
$script:DefaultMatch = 'always-trust|always trust|always-trust-native'
$script:PluginName = 'always-trust'
$script:Token = $null
$script:Failures = 0
$script:Utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Protect-Text {
    param([string]$Text)
    if ($null -eq $Text) { return '' }
    if ($script:Token) { return $Text.Replace($script:Token, '<redacted>') }
    return $Text
}

function Truncate-Text {
    param([string]$Text, [int]$Max = 400)
    if ($null -eq $Text) { return '' }
    $t = $Text.TrimEnd()
    if ($t.Length -le $Max) { return $t }
    return $t.Substring(0, $Max) + '...[truncated]'
}

function Select-MatchingLines {
    param([string[]]$Lines, [string]$Pattern, [int]$MaxLines)
    if ($MaxLines -lt 1) { $MaxLines = 1 }
    $rx = [regex]::new($Pattern, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)
    $matched = @()
    foreach ($line in @($Lines)) {
        if ($rx.IsMatch([string]$line)) {
            $matched += (Protect-Text (Truncate-Text ([string]$line) 400))
        }
    }
    if ($matched.Count -gt $MaxLines) {
        $matched = $matched[($matched.Count - $MaxLines)..($matched.Count - 1)]
    }
    return $matched
}

function Get-Sha256Hex {
    param([byte[]]$Bytes)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { return (($sha.ComputeHash($Bytes) | ForEach-Object { $_.ToString('x2') }) -join '') }
    finally { $sha.Dispose() }
}

function Get-FileDigest {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Write-Utf8Text {
    param([string]$Path, [string]$Text)
    $dir = Split-Path -Parent $Path
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    [System.IO.File]::WriteAllText($Path, $Text, $script:Utf8NoBom)
}

function Write-JsonFile {
    param([string]$Path, $Object)
    Write-Utf8Text -Path $Path -Text ($Object | ConvertTo-Json -Depth 10)
}

function Assert-SafeLabel {
    param([string]$Text)
    if ($Text -notmatch '^[A-Za-z0-9._-]{1,64}$') { throw 'label must match [A-Za-z0-9._-]{1,64}' }
}

function Initialize-Token {
    if ($script:Token) { return }
    if (-not (Test-Path -LiteralPath $script:TokenFile)) { throw 'debug-shell token file missing under data dir (expected <data>\debug-shell-token)' }
    $raw = (Get-Content -LiteralPath $script:TokenFile -Raw -ErrorAction Stop).Trim()
    if ([string]::IsNullOrEmpty($raw)) { throw 'debug-shell token file is empty' }
    $script:Token = $raw
}
# ---------------------------------------------------------------- HTTP / shell

function Invoke-ShellRequest {
    param(
        [string]$Method = 'GET',
        [string]$Path,
        [byte[]]$Body = $null,
        [string]$ContentType = 'text/plain',
        [int]$TimeoutSec = 25
    )
    Initialize-Token
    $headers = @{ 'X-Sunbird-Token' = $script:Token }
    $uri = $script:BaseUrl + $Path
    try {
        if ($null -ne $Body) {
            $resp = Invoke-WebRequest -Method $Method -Uri $uri -Headers $headers -Body $Body -ContentType $ContentType -TimeoutSec $TimeoutSec -UseBasicParsing
        } else {
            $resp = Invoke-WebRequest -Method $Method -Uri $uri -Headers $headers -TimeoutSec $TimeoutSec -UseBasicParsing
        }
        return [pscustomobject]@{ Ok = $true; Status = [int]$resp.StatusCode; Text = [string]$resp.Content; Error = '' }
    } catch {
        $status = 0
        $text = ''
        $response = $_.Exception.Response
        if ($null -ne $response) {
            try { $status = [int]$response.StatusCode } catch { }
            try {
                $stream = $response.GetResponseStream()
                if ($null -ne $stream) {
                    $reader = New-Object System.IO.StreamReader($stream)
                    $text = $reader.ReadToEnd()
                    $reader.Dispose()
                }
            } catch { }
        }
        if (-not $text) { $text = $_.Exception.Message }
        return [pscustomobject]@{
            Ok    = $false
            Status = $status
            Text  = (Protect-Text (Truncate-Text $text 400))
            Error = (Protect-Text (Truncate-Text ([string]$_.Exception.Message) 300))
        }
    }
}

function Invoke-EvalJs {
    param([string]$Js)
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($Js)
    return Invoke-ShellRequest -Method POST -Path '/eval' -Body $bytes -ContentType 'text/plain'
}

# ---------------------------------------------------------------- inventory

function Get-ProcessInventory {
    $all = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    $discord = @()
    foreach ($proc in @($all | Where-Object { $_.Name -eq 'Discord.exe' })) {
        $procId = [int]$proc.ProcessId
        $gp = Get-Process -Id $procId -ErrorAction SilentlyContinue
        $hasWindow = $false
        $startTicks = ''
        if ($null -ne $gp) {
            $hasWindow = ($gp.MainWindowHandle -ne [IntPtr]::Zero)
            try { $startTicks = [string]$gp.StartTime.ToUniversalTime().Ticks } catch { }
        }
        $discord += [pscustomobject]@{ Id = $procId; ParentId = [int]$proc.ParentProcessId; HasWindow = $hasWindow; StartTicks = $startTicks }
    }
    $crash = @()
    foreach ($proc in @($all | Where-Object { $_.Name -match 'Crash Handler|CrashHandler|crashpad_handler' })) {
        $crash += [pscustomobject]@{ Id = [int]$proc.ProcessId; Name = [string]$proc.Name }
    }
    $discord = @($discord | Sort-Object Id)
    return [pscustomobject]@{
        TimestampUtc      = (Get-Date).ToUniversalTime().ToString('o')
        Discord           = $discord
        DiscordCount      = @($discord).Count
        MainWindowPids    = @($discord | Where-Object { $_.HasWindow } | ForEach-Object { $_.Id })
        CrashHandlers     = @($crash)
        CrashHandlerCount = @($crash).Count
    }
}

function Get-PluginStatusEntry {
    param($Status)
    if ($null -eq $Status -or $null -eq $Status.plugins) { return $null }
    return ($Status.plugins | Where-Object { $_.name -eq $script:PluginName } | Select-Object -First 1)
}

function Get-WrapperPin {
    param([string]$LibSource)
    if (-not $LibSource) { return $null }
    $m = [regex]::Match($LibSource, 'NATIVE_DLL_SHA256\s*:\s*&str\s*=\s*"([0-9a-fA-F]{64})"')
    if ($m.Success) { return $m.Groups[1].Value.ToLowerInvariant() }
    return $null
}

function Get-OtherEntriesDigest {
    param($Object, [string]$ExcludedName)
    if ($null -eq $Object) { return $null }
    $parts = @()
    foreach ($prop in @($Object.PSObject.Properties | Where-Object { $_.Name -ne $ExcludedName } | Sort-Object Name)) {
        $parts += ($prop.Name + '=' + ($prop.Value | ConvertTo-Json -Depth 8 -Compress))
    }
    return (Get-Sha256Hex ([System.Text.Encoding]::UTF8.GetBytes(($parts -join "`n"))))
}

function Read-LogTailLines {
    param([string]$Path, [int]$MaxBytes = 262144)
    $fs = $null
    $sr = $null
    try {
        $fs = New-Object System.IO.FileStream($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        if ($fs.Length -gt $MaxBytes) { [void]$fs.Seek($fs.Length - $MaxBytes, [System.IO.SeekOrigin]::Begin) }
        $sr = New-Object System.IO.StreamReader($fs, [System.Text.Encoding]::UTF8)
        $text = $sr.ReadToEnd()
        return @($text -split "\r?\n" | Where-Object { $_ -ne '' })
    } catch {
        return @()
    } finally {
        if ($null -ne $sr) { $sr.Dispose() }
        if ($null -ne $fs) { $fs.Dispose() }
    }
}

function Get-NativeLogMatches {
    param([string]$Pattern, [int]$MaxLines)
    $files = @()
    $storage = Join-Path $script:DataDir 'storage'
    if (-not (Test-Path -LiteralPath $storage)) { return @() }
    foreach ($f in @(Get-ChildItem -LiteralPath $storage -File -Filter 'always-trust*.log' -ErrorAction SilentlyContinue | Sort-Object Name)) {
        $lines = @(Read-LogTailLines -Path $f.FullName -MaxBytes 262144)
        $sel = @(Select-MatchingLines -Lines $lines -Pattern $Pattern -MaxLines $MaxLines)
        $files += [pscustomobject]@{ Name = $f.Name; Bytes = [long]$f.Length; Lines = $sel }
    }
    return @($files)
}
function Get-NativeState {
    $libPath = Join-Path $script:RepoRoot 'src\lib.rs'
    $libSource = ''
    if (Test-Path -LiteralPath $libPath) { $libSource = Get-Content -LiteralPath $libPath -Raw }
    $nativeSource = Test-Path -LiteralPath (Join-Path $script:RepoRoot 'native\Cargo.toml')
    $pin = Get-WrapperPin $libSource
    $distDlls = @()
    $dist = Join-Path $script:RepoRoot 'dist'
    if (Test-Path -LiteralPath $dist) {
        foreach ($f in @(Get-ChildItem -LiteralPath $dist -File -Filter '*.dll' -ErrorAction SilentlyContinue | Sort-Object Name)) {
            $distDlls += [pscustomobject]@{ Path = 'dist/' + $f.Name; Bytes = [long]$f.Length; Sha256 = (Get-FileDigest $f.FullName) }
        }
    }
    $nativeJsonPath = Join-Path $script:DataDir 'native.json'
    $nativeJsonPresent = Test-Path -LiteralPath $nativeJsonPath
    $entry = $null
    $otherDigest = $null
    $parseError = ''
    if ($nativeJsonPresent) {
        try {
            $nj = Get-Content -LiteralPath $nativeJsonPath -Raw | ConvertFrom-Json
            $otherDigest = Get-OtherEntriesDigest -Object $nj -ExcludedName $script:PluginName
            $prop = $nj.PSObject.Properties[$script:PluginName]
            if ($prop) {
                $libs = @()
                if ($prop.Value.PSObject.Properties['libraries']) { $libs = @($prop.Value.libraries) }
                $run = @()
                if ($prop.Value.PSObject.Properties['running']) { $run = @($prop.Value.running) }
                $entry = [pscustomobject]@{ libraries = $libs; running = $run }
            }
        } catch { $parseError = Protect-Text (Truncate-Text $_.Exception.Message 200) }
    }
    $installed = @()
    if ($null -ne $entry) {
        $hashes = @(@($entry.libraries) + @($entry.running) | ForEach-Object { ([string]$_).ToLowerInvariant() } | Select-Object -Unique)
        foreach ($h in $hashes) {
            $fp = Join-Path (Join-Path $script:DataDir 'native') ($h + '.dll')
            $actual = Get-FileDigest $fp
            $installed += [pscustomobject]@{
                Hash                = $h
                FileExists          = [bool]$actual
                ActualSha256        = $actual
                HashMatchesFileName = ($actual -eq $h)
                MatchesWrapperPin   = [bool]($pin -and $actual -eq $pin)
                MatchesDistDll      = (@($distDlls | Where-Object { $_.Sha256 -eq $actual }).Count -gt 0)
            }
        }
    }
    $logFiles = @()
    $storage = Join-Path $script:DataDir 'storage'
    if (Test-Path -LiteralPath $storage) {
        foreach ($f in @(Get-ChildItem -LiteralPath $storage -File -Filter 'always-trust*.log' -ErrorAction SilentlyContinue | Sort-Object Name)) {
            $logFiles += [pscustomobject]@{ Name = $f.Name; Bytes = [long]$f.Length; Sha256 = (Get-FileDigest $f.FullName); LastWriteUtc = $f.LastWriteTimeUtc.ToString('o') }
        }
    }
    $expected = [bool]($nativeSource -or $pin -or @($distDlls).Count -gt 0 -or $null -ne $entry)
    $problems = @()
    if ($expected) {
        if (-not $pin) { $problems += 'wrapper NATIVE_DLL_SHA256 constant missing in src/lib.rs' }
        if (@($distDlls).Count -eq 0) { $problems += 'no dist/*.dll native artifact' }
        if ($pin -and @($distDlls).Count -gt 0 -and @($distDlls | Where-Object { $_.Sha256 -eq $pin }).Count -eq 0) { $problems += 'dist DLL sha256 does not match wrapper NATIVE_DLL_SHA256' }
        if ($null -eq $entry) { $problems += 'native.json has no always-trust entry' }
        else {
            if (@($entry.libraries).Count -eq 0) { $problems += 'native.json always-trust libraries empty' }
            if (@($entry.running).Count -eq 0) { $problems += 'native.json always-trust running empty' }
            if ((@($entry.libraries) -join ',') -ne (@($entry.running) -join ',')) { $problems += 'native.json libraries != running' }
            if ($pin) {
                foreach ($h in @(@($entry.libraries) + @($entry.running) | Select-Object -Unique)) {
                    if (([string]$h).ToLowerInvariant() -ne $pin) { $problems += "native.json hash $h != wrapper pin" }
                }
            }
        }
        foreach ($f in @($installed)) {
            if (-not $f.FileExists) { $problems += "installed native/<hash>.dll missing for $($f.Hash)" }
            elseif (-not $f.HashMatchesFileName) { $problems += "installed native file content sha256 mismatch for $($f.Hash)" }
        }
    }
    return [pscustomobject]@{
        nativeSourcePresent  = $nativeSource
        wrapperPin           = $pin
        distDlls             = @($distDlls)
        nativeJsonPresent    = $nativeJsonPresent
        nativeJsonEntry      = $entry
        installedFiles       = @($installed)
        otherEntriesDigest   = $otherDigest
        nativeJsonParseError = $parseError
        logFiles             = @($logFiles)
        hashProblems         = @($problems)
        NativeExpected       = $expected
    }
}

function Get-TargetDataState {
    $pluginsJson = Join-Path $script:DataDir 'plugins.json'
    $state = [ordered]@{ pluginsJson = $null; nativeJson = $null; livePluginWasm = $null; distFiles = @(); native = $null }
    if (Test-Path -LiteralPath $pluginsJson) {
        try {
            $pj = Get-Content -LiteralPath $pluginsJson -Raw | ConvertFrom-Json
            $settingsProp = $null
            if ($pj.PSObject.Properties['settings']) {
                $sp = $pj.settings.PSObject.Properties[$script:PluginName]
                if ($sp) { $settingsProp = $sp.Value }
            }
            $disabled = @(); if ($pj.PSObject.Properties['disabled']) { $disabled = @($pj.disabled) }
            $enabled = @(); if ($pj.PSObject.Properties['enabled']) { $enabled = @($pj.enabled) }
            $disabledOthers = @($disabled | Where-Object { [string]$_ -ne $script:PluginName } | Sort-Object)
            $enabledOthers = @($enabled | Where-Object { [string]$_ -ne $script:PluginName } | Sort-Object)
            $settingParts = @()
            if ($pj.PSObject.Properties['settings']) {
                foreach ($sp2 in @($pj.settings.PSObject.Properties | Where-Object { $_.Name -ne $script:PluginName } | Sort-Object Name)) {
                    $settingParts += ($sp2.Name + '=' + ($sp2.Value | ConvertTo-Json -Depth 8 -Compress))
                }
            }
            $digestText = 'disabled:' + ($disabledOthers -join ',') + "`n" + 'enabled:' + ($enabledOthers -join ',') + "`n" + ($settingParts -join "`n")
            $state.pluginsJson = [pscustomobject]@{
                disabledIncludesTarget = ($disabled -contains $script:PluginName)
                enabledIncludesTarget  = ($enabled -contains $script:PluginName)
                settingsTarget         = $settingsProp
                pluginCountDisabled    = $disabled.Count
                pluginCountEnabled     = $enabled.Count
                otherEntriesDigest     = (Get-Sha256Hex ([System.Text.Encoding]::UTF8.GetBytes($digestText)))
            }
        } catch {
            $state.pluginsJson = [pscustomobject]@{ parseError = (Protect-Text (Truncate-Text $_.Exception.Message 200)) }
        }
    }
    $ns = Get-NativeState
    if ($ns.nativeJsonParseError) { $state.nativeJson = [pscustomobject]@{ parseError = $ns.nativeJsonParseError } }
    elseif ($null -ne $ns.nativeJsonEntry) {
        $state.nativeJson = [pscustomobject]@{
            libraries          = @($ns.nativeJsonEntry.libraries)
            running            = @($ns.nativeJsonEntry.running)
            files              = @($ns.installedFiles)
            otherEntriesDigest = $ns.otherEntriesDigest
        }
    } elseif ($ns.nativeJsonPresent) {
        $state.nativeJson = [pscustomobject]@{ present = $false; otherEntriesDigest = $ns.otherEntriesDigest }
    }
    $liveWasm = Join-Path (Join-Path $script:DataDir 'plugins') ($script:PluginName + '.wasm')
    if (Test-Path -LiteralPath $liveWasm) {
        $fi = Get-Item -LiteralPath $liveWasm
        $state.livePluginWasm = [pscustomobject]@{ Present = $true; Bytes = [long]$fi.Length; Sha256 = (Get-FileDigest $liveWasm) }
    } else { $state.livePluginWasm = [pscustomobject]@{ Present = $false } }
    $dist = Join-Path $script:RepoRoot 'dist'
    if (Test-Path -LiteralPath $dist) {
        foreach ($f in @(Get-ChildItem -LiteralPath $dist -File -ErrorAction SilentlyContinue | Sort-Object Name)) {
            $state.distFiles += [pscustomobject]@{ Path = 'dist/' + $f.Name; Bytes = [long]$f.Length; Sha256 = (Get-FileDigest $f.FullName) }
        }
    }
    $state.native = [pscustomobject]@{
        nativeSourcePresent = $ns.nativeSourcePresent
        wrapperPin          = $ns.wrapperPin
        distDlls            = @($ns.distDlls)
        logFiles            = @($ns.logFiles)
        hashProblems        = @($ns.hashProblems)
        NativeExpected      = $ns.NativeExpected
    }
    return $state
}
function Get-RepoFileInventory {
    $skipTop = @('target', '.git')
    $files = @()
    foreach ($item in @(Get-ChildItem -LiteralPath $script:RepoRoot -Force)) {
        if ($item.Name -in $skipTop) { continue }
        if ($item.PSIsContainer) {
            $gathered = @()
            if ($item.Name -eq 'docs') {
                $gathered = @(Get-ChildItem -LiteralPath $item.FullName -Recurse -File -Force | Where-Object { $_.FullName -notmatch '\\docs\\evidence\\' })
            } elseif ($item.Name -eq 'tools') {
                $gathered = @(Get-ChildItem -LiteralPath $item.FullName -Recurse -File -Force | Where-Object { $_.FullName -notmatch '\\tools\\verify\\' })
            } else {
                $gathered = @(Get-ChildItem -LiteralPath $item.FullName -Recurse -File -Force)
            }
            $files += @($gathered | Where-Object { $_.FullName -notmatch '\\target\\' })
        } else {
            $files += $item
        }
    }
    $items = @()
    foreach ($f in $files) {
        $rel = $f.FullName.Substring($script:RepoRoot.Length).TrimStart('\').Replace('\', '/')
        $items += [pscustomobject]@{ Path = $rel; Bytes = [long]$f.Length; Sha256 = (Get-FileDigest $f.FullName) }
    }
    return @($items | Sort-Object Path)
}

function Get-LocalVersions {
    $sunbirdLocal = ''
    $vf = Join-Path $env:LOCALAPPDATA 'Sunbird\version.txt'
    if (Test-Path -LiteralPath $vf) { $sunbirdLocal = (Get-Content -LiteralPath $vf -Raw).Trim() }
    $discordName = ''
    $discordVersion = ''
    foreach ($candidate in @('Discord.exe', 'DiscordDevelopment.exe')) {
        $exe = Join-Path $env:LOCALAPPDATA ('DiscordPhoenix\app\' + $candidate)
        if (Test-Path -LiteralPath $exe) {
            $vi = (Get-Item -LiteralPath $exe).VersionInfo
            $discordName = $candidate
            $discordVersion = "$($vi.FileVersion) / $($vi.ProductVersion)"
            break
        }
    }
    return [pscustomobject]@{ sunbirdVersionFile = $sunbirdLocal; discordExeName = $discordName; discordFileVersion = $discordVersion }
}

function Find-WasmToolsPath {
    $cmd = Get-Command wasm-tools -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($base in @((Join-Path $env:TEMP 'opencode\wasm-tools'), (Join-Path $env:LOCALAPPDATA 'Temp\opencode\wasm-tools'))) {
        if (Test-Path -LiteralPath $base) {
            $found = @(Get-ChildItem -LiteralPath $base -Recurse -Filter 'wasm-tools.exe' -ErrorAction SilentlyContinue | Select-Object -First 1)
            if ($found.Count -gt 0) { return $found[0].FullName }
        }
    }
    return $null
}

# ---------------------------------------------------------------- commands

function Add-Result {
    param([string]$Level, [string]$Name, [string]$Detail)
    Write-Output ('[{0}] {1}: {2}' -f $Level, $Name, $Detail)
    if ($Level -eq 'FAIL') { $script:Failures++ }
}

function Get-HostLogMatches {
    param([string]$Pattern, [int]$MaxLines)
    $r = Invoke-ShellRequest -Method GET -Path '/logs'
    if (-not $r.Ok) { return [pscustomobject]@{ Ok = $false; Status = $r.Status; Error = $r.Error; Lines = @() } }
    $sel = @(Select-MatchingLines -Lines @($r.Text -split "\r?\n") -Pattern $Pattern -MaxLines $MaxLines)
    return [pscustomobject]@{ Ok = $true; Status = 200; Error = ''; Lines = $sel }
}

function Invoke-Preflight {
    $script:Failures = 0

    if (Test-Path -LiteralPath $script:TokenFile) {
        $len = (Get-Item -LiteralPath $script:TokenFile).Length
        if ($len -gt 0) { Add-Result 'PASS' 'token-file' "present (bytes=$len, contents not read into output)" }
        else { Add-Result 'FAIL' 'token-file' 'file exists but is empty' }
    } else {
        Add-Result 'FAIL' 'token-file' 'missing under data dir (start DevTools shell / Sunbird first)'
    }

    $status = $null
    $st = Invoke-ShellRequest -Method GET -Path '/status'
    if (-not $st.Ok) {
        Add-Result 'FAIL' 'debug-shell/status' "HTTP $($st.Status) $($st.Error)"
    } else {
        Add-Result 'PASS' 'debug-shell/status' 'HTTP 200'
        try { $status = $st.Text | ConvertFrom-Json }
        catch { Add-Result 'FAIL' 'debug-shell/status-json' 'response is not valid JSON' }
    }

    if ($status) {
        $ver = [string]$status.version
        Add-Result 'INFO' 'sunbird-version' $ver
        $cargoPath = Join-Path $script:RepoRoot 'Cargo.toml'
        if (Test-Path -LiteralPath $cargoPath) {
            $cargo = Get-Content -LiteralPath $cargoPath -Raw
            $m = [regex]::Match($cargo, 'sunbird-sdk\s*=\s*\{[^}]*rev\s*=\s*"([0-9a-f]{40})"')
            if ($m.Success) {
                $rev = $m.Groups[1].Value
                $short = ($ver -split '-')[-1]
                if ($short -and $rev.StartsWith($short)) { Add-Result 'PASS' 'sunbird-rev-match' "Cargo.toml rev $($rev.Substring(0,12))... matches running build $short" }
                else { Add-Result 'FAIL' 'sunbird-rev-match' "running build suffix '$short' is not a prefix of Cargo.toml rev $rev" }
            } else { Add-Result 'WARN' 'sunbird-rev-match' 'could not parse sunbird-sdk rev from Cargo.toml' }
        }
        $local = Get-LocalVersions
        if ($local.sunbirdVersionFile) {
            if ($local.sunbirdVersionFile -eq $ver) { Add-Result 'PASS' 'sunbird-version-file' 'matches /status version' }
            else { Add-Result 'WARN' 'sunbird-version-file' "version.txt '$($local.sunbirdVersionFile)' differs from /status '$ver'" }
        }
        if ($local.discordExeName) { Add-Result 'INFO' 'discord-binary' "$($local.discordExeName) FileVersion/ProductVersion=$($local.discordFileVersion)" }

        $entry = Get-PluginStatusEntry -Status $status
        if ($null -eq $entry) {
            Add-Result 'WARN' 'plugin/installed' 'always-trust is not installed in the running Sunbird (expected before the live install phase)'
        } else {
            $errText = ''
            if ($entry.PSObject.Properties['error'] -and $null -ne $entry.error) { $errText = [string]$entry.error }
            if ($errText) { Add-Result 'FAIL' 'plugin/error' (Protect-Text (Truncate-Text $errText 200)) }
            else { Add-Result 'PASS' 'plugin/error' 'null' }
            if ($entry.enabled) { Add-Result 'PASS' 'plugin/enabled' 'true' }
            else { Add-Result 'WARN' 'plugin/enabled' 'plugin is installed but disabled' }
            if ($entry.PSObject.Properties['supported'] -and -not $entry.supported) { Add-Result 'FAIL' 'plugin/supported' 'false' }
            else { Add-Result 'PASS' 'plugin/supported' 'true' }
            Add-Result 'INFO' 'plugin/version' "$($entry.version) author=$($entry.author)"

            $expected = [ordered]@{ domain = $true; file = $true; noDeleteSafety = $true; confirmModal = $true }
            $map = @{}
            foreach ($s in @($entry.settings)) { $map[[string]$s.key] = $s.value }
            foreach ($k in $expected.Keys) {
                if (-not $map.ContainsKey($k)) { Add-Result 'FAIL' "setting/$k" 'missing from /status plugin settings' }
                elseif ($map[$k] -isnot [bool]) { Add-Result 'FAIL' "setting/$k" "not boolean (value=$($map[$k]))" }
                elseif ($map[$k] -ne $expected[$k]) { Add-Result 'WARN' "setting/$k" "value=$($map[$k]), upstream default=true" }
                else { Add-Result 'PASS' "setting/$k" 'boolean default true' }
            }
            foreach ($k in $map.Keys) {
                if (-not $expected.Contains($k)) { Add-Result 'WARN' 'setting/extra' "unexpected setting key '$k'" }
            }
        }
    }

    $hl = Invoke-ShellRequest -Method GET -Path '/health'
    if (-not $hl.Ok) { Add-Result 'FAIL' 'debug-shell/health' "HTTP $($hl.Status) $($hl.Error)" }
    else {
        try {
            $h = $hl.Text | ConvertFrom-Json
            $patches = @($h.patches)
            $crit = @($patches | Where-Object { $_.kind -eq 'critical' }).Count
            if ($patches.Count -gt 0) { Add-Result 'PASS' 'debug-shell/health' "patches=$($patches.Count) critical=$crit window_seen=$($h.window_seen) modal_rendered=$($h.modal_rendered)" }
            else { Add-Result 'FAIL' 'debug-shell/health' 'no patches reported' }
        } catch { Add-Result 'FAIL' 'debug-shell/health-json' 'response is not valid JSON' }
    }

    $ev = Invoke-EvalJs 'JSON.stringify({ok:1,phoenixKeys:Object.keys(phoenix).length})'
    if ($ev.Ok -and $ev.Text -match '"ok":1') { Add-Result 'PASS' 'debug-shell/eval' $ev.Text }
    else { Add-Result 'FAIL' 'debug-shell/eval' "HTTP $($ev.Status) $($ev.Error)" }
    $inv = Get-ProcessInventory
    $mainPids = @($inv.MainWindowPids) -join ','
    if ($inv.DiscordCount -gt 0 -and @($inv.MainWindowPids).Count -gt 0) { Add-Result 'PASS' 'processes/discord' "count=$($inv.DiscordCount) mainWindowPids=$mainPids" }
    else { Add-Result 'FAIL' 'processes/discord' "count=$($inv.DiscordCount) mainWindowPids=$mainPids" }
    if ($inv.CrashHandlerCount -eq 0) { Add-Result 'PASS' 'processes/crash-handler' 'absent' }
    else { Add-Result 'FAIL' 'processes/crash-handler' ("running: " + (@($inv.CrashHandlers | ForEach-Object { $_.Name + '#' + $_.Id }) -join ', ')) }

    foreach ($tool in @('cargo', 'rustc', 'python')) {
        if (Get-Command $tool -ErrorAction SilentlyContinue) { Add-Result 'INFO' "toolchain/$tool" 'present' }
        else { Add-Result 'WARN' "toolchain/$tool" 'not on PATH' }
    }
    $wt = Find-WasmToolsPath
    if ($wt) { Add-Result 'PASS' 'toolchain/wasm-tools' ("present (" + (Split-Path -Leaf $wt) + ")") }
    else { Add-Result 'WARN' 'toolchain/wasm-tools' 'not found on PATH or temp\opencode\wasm-tools; component validation evidence is blocked until wasm-tools.exe is available' }

    $artifact = Join-Path $script:RepoRoot 'dist\always-trust.wasm'
    if (Test-Path -LiteralPath $artifact) {
        $fi = Get-Item -LiteralPath $artifact
        Add-Result 'INFO' 'artifact/dist-wasm' "bytes=$($fi.Length) sha256=$(Get-FileDigest $artifact)"
    } else { Add-Result 'WARN' 'artifact/dist-wasm' 'dist\always-trust.wasm not found' }

    $ns = Get-NativeState
    if ($ns.nativeSourcePresent) { Add-Result 'INFO' 'native/source' 'native/Cargo.toml present' }
    else { Add-Result 'INFO' 'native/source' 'native/Cargo.toml absent (WASM-only or native not landed yet)' }
    if ($ns.wrapperPin) { Add-Result 'PASS' 'native/wrapper-pin' ("src/lib.rs NATIVE_DLL_SHA256=" + $ns.wrapperPin) }
    elseif ($ns.NativeExpected) { Add-Result 'FAIL' 'native/wrapper-pin' 'NATIVE_DLL_SHA256 constant missing in src/lib.rs' }
    else { Add-Result 'INFO' 'native/wrapper-pin' 'absent (no native build present yet)' }
    if (@($ns.distDlls).Count -gt 0) {
        foreach ($d in $ns.distDlls) { Add-Result 'INFO' 'native/dist-dll' "$($d.Path) bytes=$($d.Bytes) sha256=$($d.Sha256)" }
        if ($ns.wrapperPin) {
            if (@($ns.distDlls | Where-Object { $_.Sha256 -eq $ns.wrapperPin }).Count -gt 0) { Add-Result 'PASS' 'native/dist-vs-pin' 'dist DLL sha256 matches wrapper NATIVE_DLL_SHA256' }
            else { Add-Result 'FAIL' 'native/dist-vs-pin' 'no dist DLL matches wrapper NATIVE_DLL_SHA256' }
        }
    } elseif ($ns.nativeSourcePresent) { Add-Result 'FAIL' 'native/dist-dll' 'native source present but no dist/*.dll artifact' }
    else { Add-Result 'INFO' 'native/dist-dll' 'no dist/*.dll artifact (native not built yet)' }
    if ($null -ne $ns.nativeJsonEntry) {
        $libs = @($ns.nativeJsonEntry.libraries) -join ','
        $run = @($ns.nativeJsonEntry.running) -join ','
        Add-Result 'INFO' 'native/native-json' "always-trust entry libraries=$libs running=$run"
        foreach ($f in @($ns.installedFiles)) {
            Add-Result 'INFO' 'native/installed' ("native/$($f.Hash).dll exists=$($f.FileExists) actual=$($f.ActualSha256) matchesPin=$($f.MatchesWrapperPin)")
        }
        if (@($ns.hashProblems).Count -eq 0) { Add-Result 'PASS' 'native/hash-checks' 'installed DLL hashes, native.json entry and wrapper pin agree' }
        else { Add-Result 'FAIL' 'native/hash-checks' (@($ns.hashProblems) -join '; ') }
    } elseif ($ns.NativeExpected) {
        Add-Result 'FAIL' 'native/native-json' 'native.json has no always-trust entry'
    } else { Add-Result 'INFO' 'native/native-json' 'no always-trust entry (native not installed yet)' }

    $hostLogs = Get-HostLogMatches -Pattern $script:DefaultMatch -MaxLines 5000
    if ($hostLogs.Ok) { Add-Result 'INFO' 'logs/host-always-trust' "lines=$(@($hostLogs.Lines).Count)" }
    else { Add-Result 'WARN' 'logs/host-always-trust' "HTTP $($hostLogs.Status) $($hostLogs.Error)" }
    if (@($ns.logFiles).Count -gt 0) {
        foreach ($lf in $ns.logFiles) { Add-Result 'PASS' 'native/log-file' "storage/$($lf.Name) bytes=$($lf.Bytes) sha256=$($lf.Sha256)" }
    } elseif ($ns.NativeExpected) { Add-Result 'INFO' 'native/log-file' 'no storage/always-trust*.log yet (native may log through host ring only)' }
    else { Add-Result 'INFO' 'native/log-file' 'none (native not installed)' }

    if ($script:Failures -gt 0) {
        Write-Output ("RESULT: {0} FAIL, preflight failed" -f $script:Failures)
        exit 1
    }
    Write-Output 'RESULT: preflight passed (warnings may still need review)'
}
function Invoke-Snapshot {
    $stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss')
    if (-not $Label) { $Label = 'snapshot-' + $stamp }
    Assert-SafeLabel $Label
    if ($EvidenceDir) { $rootDir = $EvidenceDir } else { $rootDir = Join-Path $script:RepoRoot 'docs\evidence' }
    $outDir = Join-Path $rootDir $Label
    if (-not (Test-Path -LiteralPath $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }

    $written = @()
    $status = $null
    $st = Invoke-ShellRequest -Method GET -Path '/status'
    $statusOk = $false
    if ($st.Ok) { try { $status = $st.Text | ConvertFrom-Json; $statusOk = $true } catch { } }
    $entry = $null
    if ($status) { $entry = Get-PluginStatusEntry -Status $status }

    $versions = Get-LocalVersions
    $envObj = [pscustomobject]@{
        RunLabel           = $Label
        CapturedAtUtc      = (Get-Date).ToUniversalTime().ToString('o')
        PowerShellVersion  = $PSVersionTable.PSVersion.ToString()
        SunbirdVersion     = if ($status) { [string]$status.version } else { '' }
        SunbirdVersionFile = $versions.sunbirdVersionFile
        DiscordExeName     = $versions.discordExeName
        DiscordFileVersion = $versions.discordFileVersion
        StatusReachable    = $statusOk
        PluginEntryPresent = ($null -ne $entry)
    }
    Write-JsonFile -Path (Join-Path $outDir 'environment.json') -Object $envObj
    $written += 'environment.json'

    $stateObj = [pscustomobject]@{
        RunLabel      = $Label
        CapturedAtUtc = (Get-Date).ToUniversalTime().ToString('o')
        statusEntry   = $entry
        data          = (Get-TargetDataState)
    }
    Write-JsonFile -Path (Join-Path $outDir 'plugin-state.json') -Object $stateObj
    $written += 'plugin-state.json'

    $procs = Get-ProcessInventory
    Write-JsonFile -Path (Join-Path $outDir 'processes.json') -Object $procs
    $written += 'processes.json'

    $artifacts = [pscustomobject]@{
        RunLabel      = $Label
        CapturedAtUtc = (Get-Date).ToUniversalTime().ToString('o')
        ToolWasmTools = [bool](Find-WasmToolsPath)
        RepoFiles     = (Get-RepoFileInventory)
    }
    Write-JsonFile -Path (Join-Path $outDir 'artifacts.json') -Object $artifacts
    $written += 'artifacts.json'

    $hl = Invoke-ShellRequest -Method GET -Path '/health'
    if ($hl.Ok) { Write-Utf8Text -Path (Join-Path $outDir 'health.json') -Text (Protect-Text $hl.Text) }
    else { Write-Utf8Text -Path (Join-Path $outDir 'health.json') -Text ('{"error":"HTTP ' + $hl.Status + '"}') }
    $written += 'health.json'

    $logOut = @()
    $pattern = if ($Match) { $Match } else { $script:DefaultMatch }
    if ($LogSource -ne 'files') {
        $logsRes = Invoke-ShellRequest -Method GET -Path '/logs'
        if ($logsRes.Ok) {
            $sel = @(Select-MatchingLines -Lines @($logsRes.Text -split "\r?\n") -Pattern $pattern -MaxLines $MaxLines)
            $logOut += "# host /logs filtered by pattern: $pattern (max $MaxLines lines, token redacted)"
            $logOut += "# host matched: $($sel.Count)"
            $logOut += $sel
        } else {
            $logOut += "# host /logs request failed: HTTP $($logsRes.Status) $($logsRes.Error)"
        }
    }
    if ($LogSource -ne 'host') {
        $filePattern = if ($Match) { $Match } else { '.' }
        $fileLogs = @(Get-NativeLogMatches -Pattern $filePattern -MaxLines $MaxLines)
        if ($fileLogs.Count -eq 0) { $logOut += '# storage/always-trust*.log: none' }
        foreach ($fl in $fileLogs) {
            $logOut += "# storage/$($fl.Name) bytes=$($fl.Bytes) (pattern '$filePattern', max $MaxLines lines, token redacted)"
            $logOut += @($fl.Lines)
        }
    }
    Write-Utf8Text -Path (Join-Path $outDir 'logs-filtered.txt') -Text (($logOut -join "`r`n") + "`r`n")
    $written += 'logs-filtered.txt'

    $evPath = '/events?limit=' + $Limit
    if ($Match) { $evPath += '&match=' + [Uri]::EscapeDataString($Match) }
    $evRes = Invoke-ShellRequest -Method GET -Path $evPath
    if ($evRes.Ok) { Write-Utf8Text -Path (Join-Path $outDir 'events.json') -Text (Protect-Text $evRes.Text) }
    else { Write-Utf8Text -Path (Join-Path $outDir 'events.json') -Text ('{"error":"HTTP ' + $evRes.Status + '"}') }
    $written += 'events.json'

    $manifestFiles = @()
    foreach ($name in $written) {
        $fp = Join-Path $outDir $name
        $fi = Get-Item -LiteralPath $fp
        $manifestFiles += [pscustomobject]@{ Name = $name; Bytes = [long]$fi.Length; Sha256 = (Get-FileDigest $fp) }
    }
    Write-JsonFile -Path (Join-Path $outDir 'manifest.json') -Object ([pscustomobject]@{
        RunLabel      = $Label
        CapturedAtUtc = (Get-Date).ToUniversalTime().ToString('o')
        Files         = $manifestFiles
    })
    $written += 'manifest.json'

    Write-Output ("snapshot written: docs/evidence/{0}/ -> {1}" -f $Label, ($written -join ', '))
    Write-Output ("plugin installed: {0}; discord pids: {1}; main window: {2}; crash handlers: {3}" -f ($null -ne $entry), (@($procs.Discord | ForEach-Object { $_.Id }) -join ','), (@($procs.MainWindowPids) -join ','), $procs.CrashHandlerCount)
    if (-not $statusOk) { exit 1 }
}

function Invoke-Logs {
    $pattern = if ($Match) { $Match } else { $script:DefaultMatch }
    $any = $false
    if ($LogSource -ne 'files') {
        $r = Invoke-ShellRequest -Method GET -Path '/logs'
        if (-not $r.Ok) { Write-Output ("[FAIL] host /logs: HTTP {0} {1}" -f $r.Status, $r.Error) }
        else {
            $any = $true
            $sel = @(Select-MatchingLines -Lines @($r.Text -split "\r?\n") -Pattern $pattern -MaxLines $MaxLines)
            Write-Output ("[host] pattern='{0}' matched={1} (max {2}; token redacted)" -f $pattern, $sel.Count, $MaxLines)
            if ($sel.Count -eq 0) { Write-Output '[host] no matching lines' }
            foreach ($line in $sel) { Write-Output $line }
        }
    }
    if ($LogSource -ne 'host') {
        $filePattern = if ($Match) { $Match } else { '.' }
        $files = @(Get-NativeLogMatches -Pattern $filePattern -MaxLines $MaxLines)
        if ($files.Count -eq 0) { Write-Output '[files] no storage/always-trust*.log files' }
        else {
            $any = $true
            foreach ($fl in $files) {
                Write-Output ("[file] storage/{0} bytes={1} pattern='{2}' matched={3} (max {4}; token redacted)" -f $fl.Name, $fl.Bytes, $filePattern, @($fl.Lines).Count, $MaxLines)
                foreach ($line in @($fl.Lines)) { Write-Output $line }
            }
        }
    }
    if (-not $any -and $LogSource -ne 'files') { exit 1 }
}
function Invoke-Events {
    $path = '/events?limit=' + $Limit
    if ($Match) { $path += '&match=' + [Uri]::EscapeDataString($Match) }
    $r = Invoke-ShellRequest -Method GET -Path $path
    if (-not $r.Ok) { Write-Output ("[FAIL] /events: HTTP {0} {1}" -f $r.Status, $r.Error); exit 1 }
    Write-Output ("[events] limit={0} match='{1}'" -f $Limit, $Match)
    try {
        $parsed = $r.Text | ConvertFrom-Json
        foreach ($item in $parsed) {
            $json = ($item | ConvertTo-Json -Depth 6 -Compress)
            Write-Output (Protect-Text (Truncate-Text $json 500))
        }
        Write-Output ("[events] traces={0}" -f @($parsed).Count)
    } catch {
        Write-Output (Protect-Text (Truncate-Text $r.Text 2000))
    }
}

function Invoke-Probe {
    switch ($Name) {
        'capabilities' {
            $js = 'JSON.stringify({phoenix:Object.keys(phoenix),ui:Object.keys(phoenix.ui),native:Object.keys(phoenix.native),commands:phoenix.commands.list().map(c=>typeof c==="string"?c:(c.name||c.type||c.id||"?"))})'
            $r = Invoke-EvalJs $js
            if (-not $r.Ok) { Write-Output ("[FAIL] /eval capabilities: HTTP {0} {1}" -f $r.Status, $r.Error); exit 1 }
            Write-Output (Protect-Text (Truncate-Text $r.Text 4000))
        }
        'hooks' {
            $r = Invoke-EvalJs 'JSON.stringify(phoenix.native.hooks())'
            if (-not $r.Ok) { Write-Output ("[FAIL] /eval hooks: HTTP {0} {1}" -f $r.Status, $r.Error); exit 1 }
            Write-Output (Protect-Text (Truncate-Text $r.Text 4000))
        }
        'native-base' {
            $r = Invoke-EvalJs 'JSON.stringify({base:phoenix.native.base,hooks:phoenix.native.hooks()})'
            if (-not $r.Ok) { Write-Output ("[FAIL] /eval native-base: HTTP {0} {1}" -f $r.Status, $r.Error); exit 1 }
            Write-Output (Protect-Text (Truncate-Text $r.Text 4000))
        }
        'guilds-owned' {
            $slot = '__at_verify_probe'
            $js = "globalThis.$slot='pending';(async()=>{try{const r=await phoenix.discord.get('/users/@me/guilds');const j=await r.json();const arr=Array.isArray(j)?j:[];globalThis.$slot=JSON.stringify({status:r.status,total:arr.length,owned:arr.filter(g=>g.owner).map(g=>g.id)});}catch(e){globalThis.$slot='ERR '+String(e);}})();'started'"
            $r = Invoke-EvalJs $js
            if (-not $r.Ok) { Write-Output ("[FAIL] /eval guilds-owned start: HTTP {0} {1}" -f $r.Status, $r.Error); exit 1 }
            $result = 'pending'
            for ($i = 0; $i -lt 16; $i++) {
                Start-Sleep -Milliseconds 500
                $pr = Invoke-EvalJs "globalThis.$slot"
                if ($pr.Ok -and $pr.Text -and $pr.Text.Trim() -ne 'pending') { $result = $pr.Text.Trim(); break }
            }
            if ($result -eq 'pending') { Write-Output '[FAIL] eval probe did not finish within 8s'; exit 1 }
            Write-Output (Protect-Text (Truncate-Text $result 1000))
        }
    }
}

function Invoke-Stability {
    $baseline = $null
    if ($BaselineFile) {
        if (-not (Test-Path -LiteralPath $BaselineFile)) { Write-Output '[FAIL] baseline file not found'; exit 1 }
        try { $baseline = Get-Content -LiteralPath $BaselineFile -Raw | ConvertFrom-Json }
        catch { Write-Output '[FAIL] baseline file is not valid JSON'; exit 1 }
    }
    $first = Get-ProcessInventory
    $problems = @()
    if ($baseline) {
        foreach ($b in @($baseline.Discord)) {
            $cur = @($first.Discord | Where-Object { $_.Id -eq $b.Id })
            if ($cur.Count -eq 0) { $problems += "Discord PID $($b.Id) from baseline is not alive" }
            elseif ($b.StartTicks -and $cur[0].StartTicks -ne $b.StartTicks) { $problems += "Discord PID $($b.Id) restarted (start time changed)" }
        }
    }
    if ($first.DiscordCount -lt 1) { $problems += 'no Discord.exe process' }
    if (@($first.MainWindowPids).Count -lt 1) { $problems += 'no Discord main window' }
    if ($first.CrashHandlerCount -gt 0) { $problems += ("crash handler running: " + (@($first.CrashHandlers | ForEach-Object { $_.Name + '#' + $_.Id }) -join ',')) }

    if ($WaitSeconds -gt 0) {
        Start-Sleep -Seconds $WaitSeconds
        $second = Get-ProcessInventory
        foreach ($b in @($first.Discord)) {
            $cur = @($second.Discord | Where-Object { $_.Id -eq $b.Id })
            if ($cur.Count -eq 0) { $problems += "Discord PID $($b.Id) died during wait" }
            elseif ($b.StartTicks -and $cur[0].StartTicks -ne $b.StartTicks) { $problems += "Discord PID $($b.Id) restarted during wait" }
        }
        if ($second.CrashHandlerCount -gt 0) { $problems += ("crash handler appeared: " + (@($second.CrashHandlers | ForEach-Object { $_.Name + '#' + $_.Id }) -join ',')) }
        $final = $second
    } else { $final = $first }

    $summary = [pscustomobject]@{
        CapturedAtUtc     = (Get-Date).ToUniversalTime().ToString('o')
        BaselineFile      = if ($BaselineFile) { Split-Path -Leaf $BaselineFile } else { '' }
        WaitSeconds       = $WaitSeconds
        Discord           = @($final.Discord)
        DiscordCount      = $final.DiscordCount
        MainWindowPids    = @($final.MainWindowPids)
        CrashHandlerCount = $final.CrashHandlerCount
        Problems          = @($problems)
        Pass              = (@($problems).Count -eq 0)
    }
    Write-Output ($summary | ConvertTo-Json -Depth 6)
    if ($problems.Count -gt 0) { Write-Output ("[FAIL] stability: " + ($problems -join '; ')); exit 1 }
    Write-Output '[PASS] stability: Discord alive, no restart, no crash handler'
}

function Invoke-Reload {
    if (-not $WasmPath) { $WasmPath = Join-Path $script:RepoRoot 'dist\always-trust.wasm' }
    if (-not (Test-Path -LiteralPath $WasmPath)) { Write-Output "[FAIL] wasm not found: $WasmPath"; exit 1 }
    $bytes = [System.IO.File]::ReadAllBytes($WasmPath)
    $sha = Get-Sha256Hex $bytes
    if (-not $Apply) {
        Write-Output ("[DRY-RUN] would PUT /plugins/{0} with {1} bytes sha256={2}; re-run with -Apply to hot reload" -f $script:PluginName, $bytes.Length, $sha)
        return
    }
    $r = Invoke-ShellRequest -Method PUT -Path ('/plugins/' + $script:PluginName) -Body $bytes -ContentType 'application/wasm' -TimeoutSec 40
    if (-not $r.Ok) {
        Write-Output ("[FAIL] PUT /plugins/{0}: HTTP {1} {2}" -f $script:PluginName, $r.Status, (Protect-Text (Truncate-Text $r.Text 300)))
        exit 1
    }
    Write-Output ("[PASS] PUT /plugins/{0}: HTTP {1}" -f $script:PluginName, $r.Status)
    $st = Invoke-ShellRequest -Method GET -Path '/status'
    if ($st.Ok) {
        try {
            $status = $st.Text | ConvertFrom-Json
            $entry = Get-PluginStatusEntry -Status $status
            if ($null -eq $entry) { Write-Output '[WARN] always-trust not present in /status after PUT' }
            else {
                $summary = [pscustomobject]@{
                    enabled   = $entry.enabled
                    installed = $entry.installed
                    supported = $entry.supported
                    error     = $entry.error
                    version   = $entry.version
                    settings  = @($entry.settings | ForEach-Object { [pscustomobject]@{ key = $_.key; value = $_.value } })
                }
                Write-Output ($summary | ConvertTo-Json -Depth 5)
            }
        } catch { Write-Output '[WARN] could not parse /status after reload' }
    }
    $inv = Get-ProcessInventory
    if ($inv.CrashHandlerCount -gt 0 -or $inv.DiscordCount -lt 1) {
        Write-Output ("[FAIL] process check after reload: discord={0} crashHandlers={1}" -f $inv.DiscordCount, $inv.CrashHandlerCount)
        exit 1
    }
    Write-Output ("[PASS] processes alive after reload: pids={0}" -f (@($inv.Discord | ForEach-Object { $_.Id }) -join ','))
}
function Invoke-SelfTest {
    $script:Token = 'AT-SELFTEST-TOKEN-0000000000000000'
    $masked = Protect-Text 'X-Sunbird-Token: AT-SELFTEST-TOKEN-0000000000000000 end'
    if ($masked -ne 'X-Sunbird-Token: <redacted> end') { throw 'redaction failed' }
    if ($masked -match [regex]::Escape($script:Token)) { throw 'token leaked through redaction' }

    $fakeLines = @(
        '12:00:00 [INFO] [always-trust] self-test ok fingerprint=abc',
        '12:00:01 [INFO] [other-plugin] unrelated user id 123',
        '12:00:02 [INFO] [always-trust] accidental AT-SELFTEST-TOKEN-0000000000000000 here',
        '12:00:03 [INFO] [always-trust-native] domain hook installed rva=+0x1234'
    )
    $sel = @(Select-MatchingLines -Lines $fakeLines -Pattern $script:DefaultMatch -MaxLines 10)
    if ($sel.Count -ne 3) { throw "line filter expected 3 matches, got $($sel.Count)" }
    $joined = ($sel -join "`n")
    if ($joined -match 'other-plugin') { throw 'line filter returned an unrelated line' }
    if ($joined -match [regex]::Escape($script:Token)) { throw 'log output leaked the token' }
    if ($sel[0] -notmatch 'self-test ok') { throw 'line filter changed order' }
    if ($joined -notmatch 'always-trust-native') { throw 'default filter missed always-trust-native line' }

    $many = @('a0', 'a1', 'a2', 'a3', 'a4', 'a5')
    $tail = @(Select-MatchingLines -Lines $many -Pattern '^a' -MaxLines 2)
    if ($tail.Count -ne 2 -or $tail[0] -ne 'a4' -or $tail[1] -ne 'a5') { throw 'max-lines tail selection failed' }
    $tr = Truncate-Text ('x' * 50) 10
    if ($tr.Length -ge 50 -or $tr -notmatch 'truncated') { throw 'truncate failed' }
    if ((Get-Sha256Hex ([System.Text.Encoding]::UTF8.GetBytes('abc'))) -ne 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad') { throw 'sha256 helper failed' }

    $pin = '0123456789abcdef' * 4
    if ((Get-WrapperPin ('const NATIVE_DLL_SHA256: &str = "' + $pin + '";')) -ne $pin) { throw 'wrapper pin parse failed' }
    if ((Get-WrapperPin ('const NATIVE_DLL_SHA256: &str = "' + $pin.ToUpperInvariant() + '";')) -ne $pin) { throw 'wrapper pin case normalize failed' }
    if ($null -ne (Get-WrapperPin 'const OTHER: &str = "x";')) { throw 'wrapper pin false positive' }

    $o1 = '{"always-trust":{"libraries":["a"]},"other-plugin":{"x":1}}' | ConvertFrom-Json
    $o2 = '{"always-trust":{"libraries":["b"]},"other-plugin":{"x":1}}' | ConvertFrom-Json
    $o3 = '{"always-trust":{"libraries":["a"]},"other-plugin":{"x":2}}' | ConvertFrom-Json
    $d1 = Get-OtherEntriesDigest -Object $o1 -ExcludedName 'always-trust'
    $d2 = Get-OtherEntriesDigest -Object $o2 -ExcludedName 'always-trust'
    $d3 = Get-OtherEntriesDigest -Object $o3 -ExcludedName 'always-trust'
    if ($d1 -ne $d2) { throw 'other-entries digest changed when only target entry changed' }
    if ($d1 -eq $d3) { throw 'other-entries digest ignored a change to another plugin' }

    $fakeRoot = Join-Path $env:LOCALAPPDATA ('Temp\opencode\always-trust-verify\selftest-' + $PID)
    $origRepo = $script:RepoRoot
    $origData = $script:DataDir
    $origTokenFile = $script:TokenFile
    try {
        $fakeRepo = Join-Path $fakeRoot 'repo'
        $fakeData = Join-Path $fakeRoot 'data'
        New-Item -ItemType Directory -Force -Path (Join-Path $fakeRepo 'src'), (Join-Path $fakeRepo 'dist'), (Join-Path $fakeRepo 'native'), (Join-Path $fakeData 'native'), (Join-Path $fakeData 'storage'), (Join-Path $fakeData 'plugins') | Out-Null
        $dllBytes = [System.Text.Encoding]::UTF8.GetBytes('fake-dll-for-selftest')
        $dllSha = Get-Sha256Hex $dllBytes
        [System.IO.File]::WriteAllBytes((Join-Path $fakeRepo 'dist\always-trust-native.dll'), $dllBytes)
        [System.IO.File]::WriteAllBytes((Join-Path $fakeData ('native\' + $dllSha + '.dll')), $dllBytes)
        Write-Utf8Text -Path (Join-Path $fakeRepo 'src\lib.rs') -Text ('const NATIVE_DLL_SHA256: &str = "' + $dllSha + '";')
        Write-Utf8Text -Path (Join-Path $fakeRepo 'native\Cargo.toml') -Text "[package]`nname = 'fake'"
        Write-Utf8Text -Path (Join-Path $fakeData 'native.json') -Text ('{"always-trust":{"libraries":["' + $dllSha + '"],"running":["' + $dllSha + '"]},"other-plugin":{"libraries":["deadbeef"],"running":[]}}')
        Write-Utf8Text -Path (Join-Path $fakeData 'plugins.json') -Text '{"disabled":["platform-spoof"],"enabled":[],"settings":{"always-trust":{"domain":true},"other-plugin":{"k":"v"}}}'
        Write-Utf8Text -Path (Join-Path $fakeData 'storage\always-trust.log') -Text ("line1 [always-trust] fingerprint=fake`nline2 token=" + $script:Token + "`nline3 hooks fired domain=2")
        $script:RepoRoot = $fakeRepo
        $script:DataDir = $fakeData
        $script:TokenFile = Join-Path $fakeData 'debug-shell-token'

        $ns = Get-NativeState
        if ($ns.wrapperPin -ne $dllSha) { throw 'native state wrapper pin mismatch' }
        if (@($ns.distDlls).Count -ne 1 -or $ns.distDlls[0].Sha256 -ne $dllSha) { throw 'native state dist dll hash mismatch' }
        if ($null -eq $ns.nativeJsonEntry -or (@($ns.nativeJsonEntry.libraries) -join ',') -ne $dllSha) { throw 'native state native.json entry mismatch' }
        if (@($ns.installedFiles).Count -ne 1 -or -not $ns.installedFiles[0].FileExists -or -not $ns.installedFiles[0].MatchesWrapperPin -or -not $ns.installedFiles[0].MatchesDistDll) { throw 'native state installed file check failed' }
        if (@($ns.hashProblems).Count -ne 0) { throw ('native state unexpected hash problems: ' + (@($ns.hashProblems) -join '; ')) }
        if (@($ns.logFiles).Count -ne 1 -or $ns.logFiles[0].Name -ne 'always-trust.log') { throw 'native state log file detection failed' }

        $ds = Get-TargetDataState
        if ($null -eq $ds.pluginsJson.settingsTarget.domain) { throw 'target data plugins settings missing' }
        if ($ds.pluginsJson.disabledIncludesTarget) { throw 'target data marked target disabled' }
        if ($ds.native.wrapperPin -ne $dllSha) { throw 'target data native wrapper pin missing' }
        if ($ds.nativeJson.libraries[0] -ne $dllSha) { throw 'target data nativeJson entry mismatch' }

        $fm = @(Get-NativeLogMatches -Pattern '.' -MaxLines 2)
        if ($fm.Count -ne 1 -or @($fm[0].Lines).Count -ne 2) { throw 'native log tail bounding failed' }
        if (($fm[0].Lines -join "`n") -match [regex]::Escape($script:Token)) { throw 'native log output leaked token' }
        if ($fm[0].Lines[1] -notmatch 'hooks fired') { throw 'native log tail did not keep last lines' }

        $badSha = 'f' * 64
        Write-Utf8Text -Path (Join-Path $fakeData ('native\' + $badSha + '.dll')) -Text 'not-matching'
        Write-Utf8Text -Path (Join-Path $fakeData 'native.json') -Text ('{"always-trust":{"libraries":["' + $badSha + '"],"running":["' + $badSha + '"]},"other-plugin":{"libraries":["deadbeef"],"running":[]}}')
        $ns2 = Get-NativeState
        if (@($ns2.hashProblems).Count -eq 0) { throw 'native state failed to flag hash mismatch' }
        if (@($ns2.hashProblems | Where-Object { $_ -match 'sha256 mismatch' }).Count -eq 0) { throw 'native state did not report content hash mismatch' }
    } finally {
        $script:RepoRoot = $origRepo
        $script:DataDir = $origData
        $script:TokenFile = $origTokenFile
        if (Test-Path -LiteralPath $fakeRoot) { Remove-Item -LiteralPath $fakeRoot -Recurse -Force -ErrorAction SilentlyContinue }
    }

    Write-Output 'selftest ok'
}

function Show-Help {
    Write-Output 'Usage: powershell -File tools\verify\always-trust-verify.ps1 <command> [options]'
    Write-Output 'Commands (read-only unless noted): preflight | snapshot | logs | events | probe | stability | reload | selftest | help'
    Write-Output '  snapshot -Label NAME            writes docs/evidence/NAME/ bundle (native state + filtered host/native logs)'
    Write-Output '  logs [-Match RX] [-LogSource both|host|files] [-MaxLines N]  filtered host /logs + storage/always-trust*.log tail'
    Write-Output '  events [-Match RX] [-Limit N]   /events traces (e.g. -Match "native|GUILD_DELETE")'
    Write-Output '  probe -Name capabilities|hooks|guilds-owned|native-base'
    Write-Output '  stability [-WaitSeconds N] [-BaselineFile PATH]'
    Write-Output '  reload [-WasmPath P] [-Apply]   DRY-RUN unless -Apply'
    Write-Output 'Options: -DataDir <dir> -BaseUrl http://127.0.0.1:4242 -EvidenceDir <dir>'
    Write-Output 'Token: read from <data>\debug-shell-token, sent only as X-Sunbird-Token, never printed.'
}

switch ($Command) {
    'preflight' { Invoke-Preflight }
    'snapshot'  { Invoke-Snapshot }
    'logs'      { Invoke-Logs }
    'events'    { Invoke-Events }
    'probe'     { Invoke-Probe }
    'stability' { Invoke-Stability }
    'reload'    { Invoke-Reload }
    'selftest'  { Invoke-SelfTest }
    'help'      { Show-Help }
}