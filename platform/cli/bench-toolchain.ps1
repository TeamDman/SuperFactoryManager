[CmdletBinding()]
param(
	[string[]]$Scenario = @('W1', 'W2'),
	[int]$Iterations = 3,
	[string]$SfmExe = '',
	[string]$Label = 'run',
	[string]$OutputDir = 'D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\benchmarks'
)

$ErrorActionPreference = 'Stop'
$validScenarios = @('W1', 'W2', 'W3', 'W4', 'W5')
$Scenario = @($Scenario | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
foreach ($sc in $Scenario) {
	if ($sc -notin $validScenarios) {
		throw "Invalid scenario '$sc'. Expected one of: $($validScenarios -join ', ')"
	}
}
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $SfmExe) {
	$candidate = Join-Path $PSScriptRoot 'target\release\sfm.exe'
	if (Test-Path -LiteralPath $candidate) {
		$SfmExe = $candidate
	} else {
		$SfmExe = (Get-Command sfm.exe -ErrorAction Stop).Source
	}
}

if (-not (Test-Path -LiteralPath $OutputDir)) {
	$null = New-Item -ItemType Directory -Path $OutputDir -Force
}

$sfmVersion = (& $SfmExe --version 2>&1) -join ' '
$gitRev = (& git -C $repoRoot rev-parse --short HEAD 2>&1) -join ' '
$timestamp = (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssZ')
$reportPath = Join-Path $OutputDir "$timestamp-$Label.json"

function Invoke-TimedSfm {
	param(
		[string]$Name,
		[int]$Iter,
		[string[]]$ArgsList
	)
	$logPath = Join-Path $OutputDir "$timestamp-$Label-$Name-iter$Iter.ndjson"
	$fullArgs = @('--log-file', $logPath, '--log-filter', 'info') + $ArgsList
	$sw = [System.Diagnostics.Stopwatch]::StartNew()
	$output = & $SfmExe @fullArgs 2>&1
	$sw.Stop()
	$exitCode = $LASTEXITCODE
	Write-Host ("[{0} iter {1}] exit={2} elapsed={3:N2}s" -f $Name, $Iter, $exitCode, $sw.Elapsed.TotalSeconds)
	return [PSCustomObject]@{
		scenario   = $Name
		iteration  = $Iter
		exit_code  = $exitCode
		elapsed_ms = [int64]$sw.ElapsedMilliseconds
		elapsed_s  = [Math]::Round($sw.Elapsed.TotalSeconds, 3)
		log_path   = $logPath
		args       = $ArgsList
		tail       = ($output | Select-Object -Last 8) -join "`n"
	}
}

$results = @()
foreach ($sc in $Scenario) {
	for ($i = 1; $i -le $Iterations; $i++) {
		switch ($sc) {
			'W1' {
				$results += Invoke-TimedSfm -Name 'W1' -Iter $i -ArgsList @(
					'sync', '--repo-root', $repoRoot, '--projection', '*', '--allow-dirty'
				)
			}
			'W2' {
				$results += Invoke-TimedSfm -Name 'W2' -Iter $i -ArgsList @(
					'test', 'run', '--repo-root', $repoRoot, '--projection', 'sfm-dev/mc-1.19.2', '--filter', 'Multiplexer'
				)
			}
			'W3' {
				# Touch one comment line inside a test file to trigger incremental test recompile, then restore
				$testFile = Join-Path $repoRoot 'platform\minecraft\core-liquid-template\src\test\java\ca\teamdman\sfm\client\screen\workspace\SFMScreenMultiplexerEscapeCloseTests.java'
				$orig = Get-Content -LiteralPath $testFile -Raw
				try {
					$marker = "// bench-touch-$timestamp-$i`r`n"
					Set-Content -LiteralPath $testFile -Value ($orig + $marker) -NoNewline
					$results += Invoke-TimedSfm -Name 'W3' -Iter $i -ArgsList @(
						'test', 'run', '--repo-root', $repoRoot, '--projection', 'sfm-dev/mc-1.19.2', '--filter', 'Multiplexer'
					)
				} finally {
					Set-Content -LiteralPath $testFile -Value $orig -NoNewline
				}
			}
			'W4' {
				$results += Invoke-TimedSfm -Name 'W4' -Iter $i -ArgsList @(
					'test', 'run', '--repo-root', $repoRoot, '--projection', 'sfm-dev/mc-1.21.1', '--filter', 'Workspace'
				)
			}
			'W5' {
				$outName = "bench-w5-$timestamp-$i.jar"
				try {
					$results += Invoke-TimedSfm -Name 'W5' -Iter $i -ArgsList @(
						'matrix', '--repo-root', $repoRoot, '--projection', 'sfm-4.35.0/*', '--stage', 'compile', '--stage', 'jar', '--stage', 'junit', '--junit-filter', 'ca.teamdman.sfm', '--output-name', $outName
					)
				} finally {
					Get-ChildItem (Join-Path $repoRoot 'platform\minecraft\projections\sfm-4.35.0') -Directory | ForEach-Object {
						$libs = Join-Path $_.FullName 'build\libs'
						Remove-Item -LiteralPath (Join-Path $libs $outName), (Join-Path $libs "$outName.sfm-release.json") -Force -ErrorAction SilentlyContinue
					}
				}
			}
		}
	}
}

$medians = $results | Group-Object scenario | ForEach-Object {
	$sorted = @($_.Group | Sort-Object elapsed_ms)
	$mid = [int][Math]::Floor($sorted.Count / 2)
	[PSCustomObject]@{
		scenario  = $_.Name
		runs      = $sorted.Count
		all_ok    = (@($sorted | Where-Object { $_.exit_code -ne 0 }).Count -eq 0)
		min_s     = $sorted[0].elapsed_s
		median_s  = $sorted[$mid].elapsed_s
		max_s     = $sorted[$sorted.Count - 1].elapsed_s
	}
}

$summary = [PSCustomObject]@{
	timestamp_utc = $timestamp
	label         = $Label
	git_rev       = $gitRev
	sfm_exe       = $SfmExe
	sfm_version   = $sfmVersion
	medians       = $medians
	results       = $results
}
$summary | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $reportPath -Encoding UTF8
Write-Host "`nBenchmark report saved to: $reportPath"
$results | Format-Table scenario, iteration, exit_code, elapsed_s, elapsed_ms -AutoSize
$medians | Format-Table scenario, runs, all_ok, min_s, median_s, max_s -AutoSize

if ($Scenario -contains 'W3') {
	& $SfmExe sync --repo-root $repoRoot --projection sfm-dev/mc-1.19.2 --allow-dirty *> $null
}
