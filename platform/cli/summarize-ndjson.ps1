[CmdletBinding()]
param(
	[Parameter(Position = 0)]
	[string]$LogPath,
	[int]$Top = 25
)

if (-not $LogPath) {
	$cacheRoot = & sfm cache root show --output-format json 2>$null | ConvertFrom-Json -ErrorAction SilentlyContinue
	if ($cacheRoot -and $cacheRoot.cache_root) {
		$latest = Join-Path $cacheRoot.cache_root "logs\latest.json"
		if (Test-Path -LiteralPath $latest) {
			$meta = Get-Content -LiteralPath $latest -Raw | ConvertFrom-Json
			$LogPath = $meta.log_path
		}
	}
}

if (-not $LogPath -or -not (Test-Path -LiteralPath $LogPath)) {
	throw "NDJSON log not found: $LogPath"
}

$lines = Get-Content -LiteralPath $LogPath
if ($lines.Count -eq 0) {
	throw "NDJSON log is empty: $LogPath"
}

$firstTs = $null
$lastTs = $null
$phaseStats = @{}
$prepStats = @{}
$toolEvents = @()

foreach ($line in $lines) {
	if (-not $line.Trim()) { continue }
	$o = $line | ConvertFrom-Json
	$ts = [DateTimeOffset]::Parse($o.timestamp)
	if (-not $firstTs) { $firstTs = $ts }
	$lastTs = $ts
	$f = $o.fields
	$msg = "$($f.message)"

	if ($msg -eq 'warm_run_stage' -or ($msg -eq 'nfrt_preparation_phase' -and "$($f.event)" -eq 'end')) {
		$k = "$($f.phase)"
		if (-not $phaseStats.ContainsKey($k)) { $phaseStats[$k] = @{ count = 0; total_ms = 0L; max_ms = 0L } }
		$ms = if ($null -ne $f.elapsed_ms) { [int64]$f.elapsed_ms } else { 0L }
		$phaseStats[$k].count += 1
		$phaseStats[$k].total_ms += $ms
		if ($ms -gt $phaseStats[$k].max_ms) { $phaseStats[$k].max_ms = $ms }
	} elseif ($msg -match '^Projection preparation completed: (\S+)') {
		$k = "prep:$($Matches[1])"
		if (-not $prepStats.ContainsKey($k)) { $prepStats[$k] = @{ count = 0; total_ms = 0.0; max_ms = 0.0 } }
		$ms = if ($null -ne $f.elapsed_ms) { [double]$f.elapsed_ms } else { 0.0 }
		$prepStats[$k].count += 1
		$prepStats[$k].total_ms += $ms
		if ($ms -gt $prepStats[$k].max_ms) { $prepStats[$k].max_ms = $ms }
	} elseif ($msg -match '^(javac|ANTLR|JUnit tests:|NFRT child .* started|PERFORMANCE OVERRUN:|Retired exact|Published verified|Verified historical)') {
		$rel = ($ts - $firstTs).TotalSeconds
		$toolEvents += ("+{0,6:N2}s | {1}" -f $rel, $msg)
	}
}

$wallSec = ($lastTs - $firstTs).TotalSeconds
Write-Host ("Log:   {0}" -f $LogPath)
Write-Host ("Lines: {0} | Wall span: {1:N2}s" -f $lines.Count, $wallSec)

if ($prepStats.Count -gt 0) {
	Write-Host "`n--- Projection Preparation Phases (top $Top by total_ms) ---"
	$prepStats.GetEnumerator() |
		ForEach-Object { [PSCustomObject]@{ phase = $_.Key; count = $_.Value.count; total_ms = [Math]::Round($_.Value.total_ms, 1); max_ms = [Math]::Round($_.Value.max_ms, 1) } } |
		Sort-Object total_ms -Descending |
		Select-Object -First $Top |
		Format-Table -AutoSize | Out-String | Write-Host
}

if ($phaseStats.Count -gt 0) {
	Write-Host "--- Runtime / NFRT / Warm Stages (top $Top by total_ms) ---"
	$phaseStats.GetEnumerator() |
		ForEach-Object { [PSCustomObject]@{ phase = $_.Key; count = $_.Value.count; total_ms = $_.Value.total_ms; max_ms = $_.Value.max_ms } } |
		Sort-Object total_ms -Descending |
		Select-Object -First $Top |
		Format-Table -AutoSize | Out-String | Write-Host
}

if ($toolEvents.Count -gt 0) {
	Write-Host "--- Key Tool / Watchdog Events ---"
	$toolEvents | ForEach-Object { Write-Host $_ }
}
