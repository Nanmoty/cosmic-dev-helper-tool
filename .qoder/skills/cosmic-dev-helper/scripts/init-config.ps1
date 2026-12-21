# Initialize cosmic tool config: copy *.example.json to real config files.
# Idempotent: existing config files are never overwritten.
$ErrorActionPreference = 'Stop'

$toolDir = Join-Path $PSScriptRoot 'cosmic'
$configDir = Join-Path $toolDir 'config'

$exe = Join-Path $toolDir 'cosmic.exe'
if (-not (Test-Path $exe)) { throw "cosmic.exe not found: $exe" }

$pairs = @(
    @('config.example.json', 'config.json'),
    @('environments.example.json', 'environments.json'),
    @('workspaces-registry.example.json', 'workspaces-registry.json')
)

foreach ($p in $pairs) {
    $src = Join-Path $configDir $p[0]
    $dst = Join-Path $configDir $p[1]
    if (Test-Path $dst) {
        Write-Output "exists:  $dst"
    } else {
        Copy-Item -LiteralPath $src -Destination $dst
        Write-Output "created: $dst"
    }
}

Write-Output "toolDir: $toolDir"
Write-Output 'Next steps:'
Write-Output "  1. Fill user/appId/appSecret/defaultEnv in $configDir\config.json"
Write-Output "  2. Fill environments (domain must contain /ierp, tenantid, accountId) in $configDir\environments.json"
Write-Output "  3. Verify: $exe env test --id <env>"
