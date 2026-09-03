<#
.SYNOPSIS
    Sole authorized coordinator for every compiling command of AIOSON AudioText.

.DESCRIPTION
    The implementation plan makes this script the only entry point for dev,
    compiled tests, lint and bundle. It exists because Rust + Tauri link steps
    can exhaust the reference machine (15.9 GiB total RAM) and take the desktop
    down with them.

    Guarantees, in order of application:

      1. Single compilation at a time, enforced by a named mutex released in a
         finally block.
      2. Hard refusal below 5 GiB free RAM or 12 GiB free disk. There is no
         override switch: lowering the floor is what the control exists to
         prevent.
      3. Job selection: 1 cargo job below 8 GiB free RAM, 2 above. Never more.
      4. Node heap pinned at 1536 MiB.
      5. Below-normal process priority when Windows accepts it.
      6. RAM sampled every 2 s. Three consecutive samples under 2.5 GiB free
         terminate this script's own process tree and nothing else.
      7. Bundle output is promoted to artifacts/windows/<version> only after a
         successful build. Previously promoted installers are never deleted.

    -DryRun reports every decision and the command that would run, without
    compiling.

.PARAMETER Task
    dev     Run the Tauri development shell (npm run tauri:dev).
    test    Run compiled Rust tests (npm run test:rust).
    check   Run cargo fmt --check and clippy (npm run check:rust).
    e2e     Build the debug binary and drive it with WebdriverIO.
    bundle  Produce and promote the NSIS installer (npm run build:desktop).

.PARAMETER DryRun
    Print the resource decisions and the resolved command, then exit 0.

.PARAMETER Arguments
    Remaining arguments forwarded verbatim to the inner command.

.EXAMPLE
    npm run build:dry-run
    npm run test:rust -- --test desktop_shell
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('dev', 'test', 'check', 'e2e', 'bundle')]
    [string]$Task,

    [switch]$DryRun,

    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Arguments = @()
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# --- Floors. Not configurable by design. -----------------------------------
$MinFreeRamGiB      = 5.0
$MinFreeDiskGiB     = 12.0
$SingleJobBelowGiB  = 8.0
$AbortFreeRamGiB    = 2.5
$AbortSampleCount   = 3
$SampleIntervalSec  = 2
$NodeHeapMiB        = 1536
$MutexName          = 'Local\aioson-audiotext-build'

$RepoRoot    = Split-Path -Parent $PSScriptRoot
$TauriDir    = Join-Path $RepoRoot 'src-tauri'
$ArtifactDir = Join-Path $RepoRoot 'artifacts\windows'

# The build this script is monitoring, so the lock is never released over a
# compilation that is still running.
$MonitoredPid = 0

function Write-Step  { param([string]$Message) Write-Host "[build] $Message" }
function Write-Warn  { param([string]$Message) Write-Host "[build] $Message" -ForegroundColor Yellow }
function Write-Fail  { param([string]$Message) Write-Host "[build] $Message" -ForegroundColor Red }

function Get-Sha256 {
    param([string]$Path)

    # Get-FileHash is unavailable in some restricted PowerShell hosts used by
    # the IDE/build runner, so calculate the digest with the framework API.
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $stream = [System.IO.File]::OpenRead($Path)
        try {
            return ([System.BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-', '')
        }
        finally {
            $stream.Dispose()
        }
    }
    finally {
        $sha.Dispose()
    }
}

function Get-FreeRamGiB {
    $os = Get-CimInstance -ClassName Win32_OperatingSystem
    # FreePhysicalMemory is reported in KiB.
    return [math]::Round($os.FreePhysicalMemory / 1MB, 2)
}

function Get-FreeDiskGiB {
    param([string]$Path)
    $qualifier = (Split-Path -Qualifier (Resolve-Path $Path).Path).TrimEnd(':')
    $drive = Get-PSDrive -Name $qualifier
    return [math]::Round($drive.Free / 1GB, 2)
}

function Resolve-AppVersion {
    $packageJson = Join-Path $RepoRoot 'package.json'
    if (Test-Path $packageJson) {
        $version = (Get-Content $packageJson -Raw | ConvertFrom-Json).version
        if ($version) { return $version }
    }
    return '0.0.0'
}

# --- Inner command table ----------------------------------------------------
# Every entry is an npm script suffixed with :inner. Those scripts must never be
# invoked directly: they assume they are already inside a protected child.
function Resolve-InnerCommand {
    param([string]$Name, [string[]]$Extra)

    $map = @{
        'dev'    = 'tauri:dev:inner'
        'test'   = 'test:rust:inner'
        'check'  = 'check:rust:inner'
        'e2e'    = 'test:e2e:desktop:inner'
        'bundle' = 'build:desktop:inner'
    }

    $argv = @('run', $map[$Name])
    if ($Extra -and $Extra.Count -gt 0) { $argv += '--'; $argv += $Extra }
    return $argv
}

function Stop-ProcessTree {
    param([int]$ProcessId)
    # /T covers the whole descendant tree of this build only. No global sweep of
    # cargo/rustc: another shell's compilation is not ours to kill.
    & taskkill.exe /PID $ProcessId /T /F 2>&1 | Out-Null
}

function Test-TargetDirBusy {
    # Cargo holds `.cargo-lock` for as long as it owns the target directory.
    #
    # The named mutex is released when *this* script exits. On 2026-09-03 a
    # coordinator died while its cargo kept compiling; the next run took the
    # abandoned mutex, started a second release build beside the first, and the
    # desktop froze. The lock file answers what the mutex only approximates —
    # not "did a coordinator exit" but "is anything still building right now".
    foreach ($profileName in 'release', 'debug') {
        $lock = Join-Path $TauriDir "target\$profileName\.cargo-lock"
        if (-not (Test-Path $lock)) { continue }
        try {
            $handle = [System.IO.File]::Open($lock, 'Open', 'ReadWrite', 'None')
            $handle.Close()
        }
        catch [System.IO.IOException] {
            return $profileName
        }
    }
    return $null
}

function Invoke-Monitored {
    param([string[]]$NpmArgs, [int]$CargoJobs)

    $env:CARGO_BUILD_JOBS = "$CargoJobs"
    $env:NODE_OPTIONS     = "--max-old-space-size=$NodeHeapMiB"
    $env:AIOSON_BUILD_COORDINATOR = '1'

    $npm = (Get-Command npm.cmd -ErrorAction SilentlyContinue)
    if (-not $npm) { throw 'npm.cmd not found on PATH.' }

    $process = Start-Process -FilePath $npm.Source `
                             -ArgumentList $NpmArgs `
                             -WorkingDirectory $RepoRoot `
                             -NoNewWindow `
                             -PassThru

    # Reading .Handle caches it, and only a cached handle makes .ExitCode
    # readable after the process ends. Without this line `Start-Process
    # -PassThru` reports $null, `exit $null` becomes exit 0, and a failed
    # clippy or test run is indistinguishable from a passing one.
    $null = $process.Handle
    $script:MonitoredPid = $process.Id

    try { $process.PriorityClass = [System.Diagnostics.ProcessPriorityClass]::BelowNormal }
    catch { Write-Warn 'Below-normal priority refused by the OS; continuing at default priority.' }

    $lowSamples = 0
    $lowest     = [double]::MaxValue

    while (-not $process.HasExited) {
        Start-Sleep -Seconds $SampleIntervalSec
        if ($process.HasExited) { break }

        $free = Get-FreeRamGiB
        if ($free -lt $lowest) { $lowest = $free }

        if ($free -lt $AbortFreeRamGiB) {
            $lowSamples++
            Write-Warn "Free RAM $free GiB is below the $AbortFreeRamGiB GiB abort floor ($lowSamples/$AbortSampleCount)."
            if ($lowSamples -ge $AbortSampleCount) {
                Write-Fail "Terminating this build's process tree to keep the desktop responsive."
                Stop-ProcessTree -ProcessId $process.Id
                $process.WaitForExit()
                throw "Build aborted: free RAM stayed under $AbortFreeRamGiB GiB across $AbortSampleCount samples. Close applications and run the command again."
            }
        }
        else {
            $lowSamples = 0
        }
    }

    $process.WaitForExit()
    $script:MonitoredPid = 0
    if ($lowest -ne [double]::MaxValue) {
        Write-Step ("Lowest observed free RAM: {0} GiB." -f $lowest)
    }

    # Fail closed: an unreadable exit code is reported as a failure, never as a
    # pass. A verification gate that cannot tell the two apart is worse than no
    # gate at all.
    $code = $process.ExitCode
    if ($null -eq $code) {
        Write-Warn 'The inner process did not report an exit code; treating it as a failure.'
        return 1
    }
    return $code
}

function Publish-Bundle {
    param([string]$Version)

    $nsisDir = Join-Path $TauriDir 'target\release\bundle\nsis'
    if (-not (Test-Path $nsisDir)) {
        throw "Bundle succeeded but no NSIS output was found at $nsisDir."
    }

    # Only what carries the version being released. Tauri never clears this
    # directory, so the previous release's installer is still sitting in it,
    # and promoting everything found here copies that stale artifact into the
    # new version's folder — where its filename says one version and the
    # directory says another. verify:bundle catches it, but only after a
    # release directory has already been published with two answers in it,
    # and the next release would inherit both.
    $installers = @(Get-ChildItem -Path $nsisDir -Filter "*_${Version}_*-setup.exe" -File)
    if ($installers.Count -eq 0) {
        throw "Bundle succeeded but no installer for $Version was produced in $nsisDir."
    }

    # Promotion is additive. A previously promoted version stays on disk so a
    # failed upgrade always has something to fall back to.
    $target = Join-Path $ArtifactDir $Version
    New-Item -ItemType Directory -Path $target -Force | Out-Null

    foreach ($installer in $installers) {
        $destination = Join-Path $target $installer.Name
        Copy-Item -Path $installer.FullName -Destination $destination -Force
        $hash = Get-Sha256 -Path $destination
        $sizeMiB = [math]::Round($installer.Length / 1MB, 2)
        Write-Step "Promoted $($installer.Name) ($sizeMiB MiB) -> $destination"
        Write-Step "  sha256: $hash"
        Set-Content -Path "$destination.sha256" -Value "$hash  $($installer.Name)" -Encoding ascii
    }
}

# --- Main -------------------------------------------------------------------
$version   = Resolve-AppVersion
$freeRam   = Get-FreeRamGiB
$freeDisk  = Get-FreeDiskGiB -Path $RepoRoot
# Two jobs by default, one when the machine is already under pressure. These
# cover different failures and neither replaces the other: the RAM reading is a
# snapshot of how loaded the machine is right now, while a second build landing
# beside this one is caught by Test-TargetDirBusy before the lock is taken.
$cargoJobs = if ($freeRam -lt $SingleJobBelowGiB) { 1 } else { 2 }
$npmArgs   = Resolve-InnerCommand -Name $Task -Extra $Arguments

Write-Step "task           : $Task"
Write-Step "version        : $version"
Write-Step "free RAM       : $freeRam GiB (floor $MinFreeRamGiB, abort $AbortFreeRamGiB)"
Write-Step "free disk      : $freeDisk GiB (floor $MinFreeDiskGiB)"
Write-Step "cargo jobs     : $cargoJobs"
Write-Step "node heap      : $NodeHeapMiB MiB"
Write-Step "command        : npm $($npmArgs -join ' ')"

$blocked = @()
if ($freeRam -lt $MinFreeRamGiB)   { $blocked += "free RAM $freeRam GiB is below the $MinFreeRamGiB GiB floor" }
if ($freeDisk -lt $MinFreeDiskGiB) { $blocked += "free disk $freeDisk GiB is below the $MinFreeDiskGiB GiB floor" }

if ($blocked.Count -gt 0) {
    Write-Fail 'Refusing to start:'
    foreach ($reason in $blocked) { Write-Fail "  - $reason" }
    Write-Fail 'Close applications or free disk space, then run the same command again.'
    Write-Fail 'The floors are the control. Do not bypass this script to make a build pass.'
    exit 2
}

if ($DryRun) {
    Write-Step 'DryRun: resource check passed and no compilation was started.'
    exit 0
}

$mutex     = New-Object System.Threading.Mutex($false, $MutexName)
$acquired  = $false
$exitCode  = 1

try {
    Write-Step 'Acquiring the single-compilation lock...'
    try { $acquired = $mutex.WaitOne([TimeSpan]::FromMinutes(30)) }
    catch [System.Threading.AbandonedMutexException] {
        # A previous run died without releasing. We now own the mutex.
        Write-Warn 'Previous build ended without releasing the lock; taking ownership.'
        $acquired = $true
    }

    if (-not $acquired) {
        Write-Fail 'Another AudioText build is still running. Wait for it to finish.'
        exit 3
    }

    $busy = Test-TargetDirBusy
    if ($busy) {
        Write-Fail "A cargo build already owns src-tauri\target\$busy."
        Write-Fail 'Two release builds at once is what exhausts this machine; this refuses instead of competing.'
        exit 3
    }

    $exitCode = Invoke-Monitored -NpmArgs $npmArgs -CargoJobs $cargoJobs

    if ($exitCode -ne 0) {
        Write-Fail "Inner command failed with exit code $exitCode."
    }
    elseif ($Task -eq 'bundle') {
        Publish-Bundle -Version $version
    }
}
finally {
    # No orphans. Unwinding while the build is still running would release the
    # lock over a live compilation, and the next run would start a second one.
    if ($script:MonitoredPid -ne 0 -and (Get-Process -Id $script:MonitoredPid -ErrorAction SilentlyContinue)) {
        Write-Warn "Build still running as PID $script:MonitoredPid; terminating it before releasing the lock."
        Stop-ProcessTree -ProcessId $script:MonitoredPid
    }
    if ($acquired) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
    Remove-Item Env:\CARGO_BUILD_JOBS -ErrorAction SilentlyContinue
    Remove-Item Env:\AIOSON_BUILD_COORDINATOR -ErrorAction SilentlyContinue
}

exit $exitCode
