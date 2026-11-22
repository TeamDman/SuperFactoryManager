param(
    [ValidateNotNullOrEmpty()]
    [string]$ReleaseTag
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repo = "TeamDman/SuperFactoryManager"
$tagArgs = @()
if ($ReleaseTag) {
    $tagArgs = @('--', $ReleaseTag)
}
$releaseJson = gh release view --repo $repo --json 'name,isDraft' @tagArgs
if ($LASTEXITCODE -ne 0) {
    throw "Could not read the GitHub release for $repo."
}
$release = $releaseJson | ConvertFrom-Json
if ($release.isDraft) {
    throw "Publish the GitHub release before cleaning up its milestone."
}
$milestoneTitle = $release.name
if ($milestoneTitle -cnotmatch '^v[0-9]') {
    throw "Expected a GitHub release titled v<mod version>, found '$milestoneTitle'."
}

Write-Host "Preparing milestone $milestoneTitle for $repo"
$milestones = gh api "repos/$repo/milestones?state=open" --paginate | ConvertFrom-Json
$milestone = $milestones | Where-Object { $_.title -eq $milestoneTitle }
if ($null -eq $milestone) {
    Write-Host -ForegroundColor "Red" "Failed to find milestone $milestoneTitle, is it already closed?"
    exit 1
}

$milestoneIssues = gh issue list `
--repo $repo `
--milestone "$milestoneTitle" `
--state all `
--limit 500 `
--json number,labels,title,closed,milestone `
| ConvertFrom-Json

$issuesAwaitingRelease = @($milestoneIssues | Where-Object { -not $_.closed -and ($_.labels | Where-Object { $_.name -eq "implemented awaiting release" })})
Write-Host "Found $($issuesAwaitingRelease.Count) open issues awaiting release:"
foreach ($issue in $issuesAwaitingRelease) {
    Write-Host " - $($issue.title) (#$($issue.number))"
}

$closedIssues = @($milestoneIssues | Where-Object { $_.closed })
Write-Host "Found $($closedIssues.Count) closed issues in milestone"

if ($issuesAwaitingRelease.Count -gt 0) {
    $response = Read-Host "Close these issues? (y/n)"
    if ($response -eq "y") {
        foreach ($issue in $issuesAwaitingRelease) {
            gh issue close $issue.number --repo $repo
            gh issue edit $issue.number --repo $repo --remove-label "implemented awaiting release"
            Write-Host "Closed issue #$($issue.number) and removed label implemented awaiting release"
            $issue.closed = $true
        }
    } else {
        Write-Host "Aborting milestone cleanup"
        exit 0
    }
}

$issuesWithAwaitingReleaseLabel = @($milestoneIssues | Where-Object { $_.labels | Where-Object { $_.name -eq "implemented awaiting release" } })
$closedIssuesWithAwaitingReleaseLabel = @($issuesWithAwaitingReleaseLabel | Where-Object { $_.closed })

if ($closedIssuesWithAwaitingReleaseLabel.Count -gt 0) {
    Write-Host "Removing label implemented awaiting release from $($closedIssuesWithAwaitingReleaseLabel.Count) closed issues"
    foreach ($issue in $closedIssuesWithAwaitingReleaseLabel) {
        gh issue edit $issue.number --repo $repo --remove-label "implemented awaiting release"
        Write-Host "Removed label implemented awaiting release from closed issue #$($issue.number)"
    }
}

$unclosedIssues = @($milestoneIssues | Where-Object { -not $_.closed })
if ($unclosedIssues.Count -gt 0) {
    Write-Host "The following issues are still open, cannot close milestone:"
    foreach ($issue in $unclosedIssues) {
        Write-Host " - $($issue.title) (#$($issue.number))"
    }
    exit 1
}

$response = Read-Host "Close the milestone? (y/n)"
if ($response -eq "y") {
    gh api -X PATCH "repos/$repo/milestones/$($milestone.number)" -f state=closed
    Write-Host "Closed milestone $milestoneTitle"
} else {
    Write-Host "Milestone not closed"
}