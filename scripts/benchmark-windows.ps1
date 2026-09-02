<#
.SYNOPSIS
    Reference profile and measured budgets for AIOSON AudioText (AC-AAT-experience-06).

.DESCRIPTION
    Two jobs, and neither of them is "run the app for you".

    First it records the reference profile: CPU, cores, total and free RAM, free
    disk, and the toolchain versions. A p95 without the machine it was measured
    on is a number with no meaning, and the plan requires the profile to be
    recorded again at measurement time rather than copied from the inspection.

    Then it reads the app's own event log and computes the p95 of what the app
    actually did. The log records durations for exactly the events the budgets
    are about, and it records nothing else — no text, no paths, no content — so
    a benchmark can be run over real usage without becoming a second place the
    user's words end up.

    It measures what happened; it does not simulate. Run the app normally,
    exercise the flows, then run this.

.PARAMETER Samples
    Minimum samples per budget before a p95 is reported as meaningful. The plan
    asks for 30 warm samples; below that the number is printed with a warning
    rather than presented as a result.

.PARAMETER LogPath
    Overrides the log location. Defaults to the installed app's data directory.

.EXAMPLE
    npm run benchmark:windows
#>

[CmdletBinding()]
param(
    [int]    $Samples = 30,
    [string] $LogPath = "$env:APPDATA\com.aioson.audiotext\logs\audiotext.log"
)

$ErrorActionPreference = 'Stop'

function Write-Section([string] $Title) {
    Write-Host ''
    Write-Host "== $Title" -ForegroundColor Cyan
}

function Get-Percentile([double[]] $Values, [int] $Percentile) {
    if ($Values.Count -eq 0) { return $null }
    $sorted = $Values | Sort-Object
    $index = [Math]::Ceiling(($Percentile / 100.0) * $sorted.Count) - 1
    if ($index -lt 0) { $index = 0 }
    if ($index -ge $sorted.Count) { $index = $sorted.Count - 1 }
    return $sorted[$index]
}

# The capture pipeline writes 16 kHz mono 16-bit WAV, so one second of audio is
# exactly 32000 bytes. That is how a recorded size becomes a recorded length.
$bytesPerSecond = 16000 * 2

# The three budgets the plan names, with the event each one is measured from.
#
# `MaxBytes` carries the scope the PRD attaches to a budget, and the
# transcription budget has one: "p95 entre Stop e texto editavel de ate 15
# segundos para capturas de ate 60 segundos" (prd-aioson-audiotext.md). Reading
# that as a flat ceiling averages a three-minute recording into a gate that
# never promised to cover it, and then reports a failure for behaviour that is
# within spec. A budget without its scope is a different budget.
$budgets = @(
    @{ Event = 'transcription_completed'; Ceiling = 15000; Label = 'Transcricao (Stop -> texto)'
       MaxBytes = 60 * $bytesPerSecond; Scope = 'capturas de ate 60 s' },
    @{ Event = 'explain_completed';       Ceiling = 30000; Label = 'Explicacao (envio -> resposta)' },
    @{ Event = 'audio_played';            Ceiling = 3000;  Label = 'Inicio do audio mantido' }
)

Write-Section 'Perfil de referencia'

$cpu  = Get-CimInstance Win32_Processor | Select-Object -First 1
$os   = Get-CimInstance Win32_OperatingSystem
$disk = Get-PSDrive C

$profile = [ordered] @{
    'Medido em'      = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss zzz')
    'CPU'            = $cpu.Name.Trim()
    'Nucleos'        = "$($cpu.NumberOfCores) fisicos / $($cpu.NumberOfLogicalProcessors) logicos"
    'RAM total'      = '{0:N2} GiB' -f ($os.TotalVisibleMemorySize / 1MB)
    'RAM livre'      = '{0:N2} GiB' -f ($os.FreePhysicalMemory / 1MB)
    'Disco C livre'  = '{0:N1} GiB' -f ($disk.Free / 1GB)
    'Windows'        = "$($os.Caption) $($os.Version)"
}

foreach ($key in $profile.Keys) {
    Write-Host ('  {0,-15} {1}' -f $key, $profile[$key])
}

foreach ($tool in 'rustc --version', 'cargo --version', 'node --version') {
    $parts = $tool.Split(' ')
    try {
        $version = (& $parts[0] $parts[1] 2>$null) -join ' '
        Write-Host ('  {0,-15} {1}' -f $parts[0], $version)
    } catch {
        Write-Host ('  {0,-15} nao encontrado' -f $parts[0]) -ForegroundColor Yellow
    }
}

Write-Section 'Budgets medidos'

if (-not (Test-Path $LogPath)) {
    Write-Host "  Nenhum registro em $LogPath." -ForegroundColor Yellow
    Write-Host '  Use o aplicativo normalmente e rode este script de novo.' -ForegroundColor Yellow
    Write-Host ''
    Write-Host '  O registro so guarda estados, codigos, duracoes e tamanhos.' -ForegroundColor DarkGray
    exit 0
}

$lines = Get-Content -LiteralPath $LogPath -Encoding UTF8
Write-Host "  Registro: $LogPath ($($lines.Count) linhas)"

$failed = $false

foreach ($budget in $budgets) {
    $durations    = @()
    $outOfScope   = 0
    $unclassified = 0

    foreach ($line in $lines) {
        # <timestamp> <event> <outcome> [code=..] [duration_ms=..] [bytes=..]
        if ($line -notmatch "\s$($budget.Event)\sok\s") { continue }
        if ($line -notmatch 'duration_ms=(\d+)') { continue }
        $duration = [double] $Matches[1]

        if ($budget.ContainsKey('MaxBytes')) {
            if ($line -match 'bytes=(\d+)') {
                if ([double] $Matches[1] -gt $budget.MaxBytes) { $outOfScope++; continue }
            } else {
                # Written before the capture size was recorded. Its length cannot
                # be recovered, so it is counted out loud instead of being folded
                # into a p95 that would then mean something else.
                $unclassified++
                continue
            }
        }

        $durations += $duration
    }

    $scopeNote = ''
    if ($budget.ContainsKey('MaxBytes')) {
        $scopeNote = "    Escopo: $($budget.Scope). Fora do escopo: $outOfScope. Sem tamanho registrado: $unclassified."
    }

    $count = $durations.Count
    if ($count -eq 0) {
        Write-Host ('  {0,-32} sem amostras' -f $budget.Label) -ForegroundColor Yellow
        if ($scopeNote) { Write-Host $scopeNote -ForegroundColor DarkGray }
        continue
    }

    $p95 = Get-Percentile -Values $durations -Percentile 95
    $within = $p95 -le $budget.Ceiling
    $colour = if ($within) { 'Green' } else { 'Red' }
    if (-not $within) { $failed = $true }

    Write-Host ('  {0,-32} p95 {1,7:N0} ms  (teto {2:N0} ms, {3} amostras)' -f `
        $budget.Label, $p95, $budget.Ceiling, $count) -ForegroundColor $colour

    if ($scopeNote) { Write-Host $scopeNote -ForegroundColor DarkGray }

    if ($count -lt $Samples) {
        Write-Host ("    Menos de $Samples amostras: numero indicativo, nao um resultado.") -ForegroundColor Yellow
    }
}

Write-Section 'O que este script nao mede'

Write-Host '  - Abertura do overlay (250 ms): acontece na janela, antes de qualquer'
Write-Host '    evento do nucleo. Mecha o cronometro no smoke, com o app instalado.'
Write-Host '  - Responsividade durante a espera: e observacao, nao numero. Durante'
Write-Host '    uma transcricao, Cancelar precisa responder e a janela precisa'
Write-Host '    continuar rolando.'
Write-Host ''

if ($failed) {
    Write-Host 'Ao menos um budget ficou acima do teto.' -ForegroundColor Red
    exit 1
}

Write-Host 'Budgets medidos dentro dos tetos declarados.' -ForegroundColor Green
exit 0
