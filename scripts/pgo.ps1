<#
.SYNOPSIS
Profile-guided optimization of vodka.exe, in stages.
.DESCRIPTION
generate  Builds a training vodka.exe (same flags as the release build, plus counters). It writes
          its profile into -PgoDir when the title ends the normal way (closing the game, not the
          launcher's Stop button). It is slower than a release build: its FPS does not count.
merge     Merges the recorded .profraw files into merged.profdata (needs `rustup component add
          llvm-tools`).
Then: scripts\build-release.ps1 -PgoProfile <merged.profdata>
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('generate', 'merge')][string]$Stage,
    [string]$PgoDir,
    [string]$TargetCpu = 'x86-64-v3'
)

$ErrorActionPreference = 'Stop'
$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
if (-not $PgoDir) { $PgoDir = Join-Path $repo 'target\pgo' }
$PgoDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($PgoDir)
if ($PgoDir -match '\s') { throw "PgoDir '$PgoDir' has a space in its path." }
$triple = 'x86_64-pc-windows-msvc'

if ($Stage -eq 'generate') {
    New-Item -ItemType Directory -Path $PgoDir -Force | Out-Null
    Get-ChildItem -LiteralPath $PgoDir -Filter '*.profraw' -File | Remove-Item
    $targetDir = Join-Path $repo 'target\pgo-gen'
    $exe = Join-Path $targetDir "$triple\release\vodka.exe"
    $saved = @{}
    $env = @{
        CARGO_TARGET_DIR = $targetDir
        CARGO_ENCODED_RUSTFLAGS = (@('-C', "target-cpu=$TargetCpu", '-C', "profile-generate=$PgoDir", '--cfg', 'vodka_pgo_generate') -join [char]0x1f)
        CARGO_PROFILE_RELEASE_LTO = 'fat'
        CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    }
    foreach ($name in $env.Keys) { $saved[$name] = [Environment]::GetEnvironmentVariable($name); [Environment]::SetEnvironmentVariable($name, $env[$name]) }
    [Environment]::SetEnvironmentVariable('RUSTFLAGS', $null)
    try {
        Push-Location $repo
        cargo build --release --locked -p larp --target $triple
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE." }
    } finally {
        Pop-Location
        foreach ($name in $env.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
    }
    Write-Host "Training vodka.exe: $exe"
    Write-Host "Profile files will appear in: $PgoDir"
    return
}

$sysroot = (rustc --print sysroot).Trim()
$profdata = Join-Path $sysroot "lib\rustlib\$triple\bin\llvm-profdata.exe"
if (-not (Test-Path -LiteralPath $profdata)) { throw "llvm-profdata.exe is missing. Run: rustup component add llvm-tools" }
$raw = @(Get-ChildItem -LiteralPath $PgoDir -Filter '*.profraw' -File)
if (-not $raw) { throw "No .profraw files in '$PgoDir'." }
$raw | ForEach-Object { '{0}  {1:N1} MB' -f $_.Name, ($_.Length / 1MB) }
$merged = Join-Path $PgoDir 'merged.profdata'
& $profdata merge -o $merged @($raw.FullName)
if ($LASTEXITCODE -ne 0) { throw "llvm-profdata merge failed with exit code $LASTEXITCODE." }
'{0}  {1:N1} MB' -f $merged, ((Get-Item -LiteralPath $merged).Length / 1MB)
