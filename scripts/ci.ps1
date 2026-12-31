# Everything that must pass before a commit. While working:
#   .\scripts\ci.ps1 -Quick                  leaves out two slow tests
#   .\scripts\ci.ps1 -Quick -Package apps    checks one crate only
#   .\scripts\ci.ps1 -Quick -Nextest          the same tests, run faster
# -Nextest needs: cargo install cargo-nextest --locked
# The slow tests delete 10,000 files and time a scan of this PC.
# No switch replaces the full run.
param(
    [switch]$Quick,
    [switch]$Nextest,
    [string[]]$Package
)

# Cargo writes its progress and warnings to the error stream.
# When the output is redirected, PowerShell 5.1 would treat that
# as a failure, so only the exit codes decide.
$ErrorActionPreference = "Continue"

$scope = @("--workspace")
if ($Package) {
    $scope = @($Package | ForEach-Object { "-p"; $_ })
}
$skip = @()
if ($Quick) {
    $skip = @(
        "--",
        "--skip", "review_large_flat_tree_of_10000_files",
        "--skip", "real_scan_time_to_the_first_rows"
    )
}

$runner = @("test")
if ($Nextest) {
    if (-not (Get-Command cargo-nextest -ErrorAction SilentlyContinue)) {
        Write-Host "cargo-nextest is not installed. Run: cargo install cargo-nextest --locked"
        exit 1
    }
    $runner = @("nextest", "run")
}

$result = 0
Push-Location (Split-Path $PSScriptRoot -Parent) -ErrorAction Stop
try {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    cargo fmt --check
    $result = $LASTEXITCODE

    if ($result -eq 0) {
        $arguments = @("clippy") + $scope + @("--all-targets", "--", "-D", "warnings")
        & cargo $arguments
        $result = $LASTEXITCODE
        Write-Host ("Checks took {0:n0} s" -f $watch.Elapsed.TotalSeconds)
    }

    if ($result -eq 0) {
        $watch.Restart()
        # --no-fail-fast shows every failure in one run.
        $arguments = $runner + $scope + @("--no-fail-fast") + $skip
        & cargo $arguments
        $result = $LASTEXITCODE
        Write-Host ("Tests took {0:n0} s" -f $watch.Elapsed.TotalSeconds)
    }
}
finally {
    Pop-Location
}

if ($result -ne 0) {
    Write-Host "FAILED"
    exit $result
}
if ($Quick -or $Package -or $Nextest) {
    Write-Host "Partial run passed. Run it without switches before a commit."
}
else {
    Write-Host "Full run passed."
}
