param(
    [string]$CurrentVersion = "0.1.0",
    [string]$Repo = "nafees178/Unify"
)

$ErrorActionPreference = "Stop"
$url = "https://api.github.com/repos/$Repo/releases/latest"
Write-Host "Checking latest GitHub Release for $Repo (current: v$CurrentVersion)..."

try {
    $release = Invoke-RestMethod -Uri $url -Headers @{ "User-Agent" = "Unify-UpdateCheck/1.0" } -UseBasicParsing
    $latest = ($release.tag_name -replace '^v', '')
    Write-Host "Latest release: $($release.tag_name)"
    Write-Host "Release page:   $($release.html_url)"
    if ($latest -ne $CurrentVersion) {
        Write-Host "Update available. Download manually and verify the .sha256 checksum before installing."
    } else {
        Write-Host "You are up to date."
    }
} catch {
    Write-Host "No published release found yet or GitHub API unreachable: $($_.Exception.Message)"
}
