#requires -Version 5.1

<#
.SYNOPSIS
Runs the local runtime and launcher checks without packaging or launching the game.
.DESCRIPTION
Runtime and Full check v0.7.2 cache compatibility after the CLI build. Source
checks always run. Use the release DXC for the 182-file shader comparison.
VODKA_SHADER_REPLACE_DIR selects a staged package instead of the default paths.
.PARAMETER Scope
Runtime runs the core library and CLI tests. Launcher builds the UI and tests
the Tauri workspace. Hustler builds and tests the second engine in its own
workspace; the checkout's path must be short. Full (the default) runs all.
.PARAMETER Hosted
For GitHub's machines. Leaves out the tests that need a D3D12 device, and the
shader byte comparison, because their DXC is not the release one. Packaging
still checks those bytes.
.EXAMPLE
.\scripts\check.ps1 -Scope Runtime
.EXAMPLE
.\scripts\check.ps1 -Scope Launcher
#>
[CmdletBinding()]
param(
    [ValidateSet('Runtime', 'Launcher', 'Hustler', 'Full')]
    [string]$Scope = 'Full',
    [switch]$Hosted
)

$ErrorActionPreference = 'Stop'

function Invoke-Check([string]$Program, [string[]]$Arguments) {
    Write-Host "[$PWD] $Program $($Arguments -join ' ')"
    # Windows PowerShell treats redirected native progress on stderr as errors.
    # Clear the previous status so a process that fails to start cannot pass.
    $ErrorActionPreference = 'Continue'
    $global:LASTEXITCODE = $null
    & $Program @Arguments
    if ($null -eq $global:LASTEXITCODE) { throw "Could not run $Program." }
    if ($global:LASTEXITCODE -ne 0) {
        throw "$Program $($Arguments -join ' ') failed with exit code $global:LASTEXITCODE."
    }
}

$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
$cargo = (Get-Command cargo -CommandType Application | Select-Object -First 1).Source
Push-Location -LiteralPath $repo
try {
    if ($Scope -in 'Runtime', 'Full') {
        $skip = @(if ($Hosted) {
            foreach ($test in @(
                'resource::idle::tests::default_off_skips_stamps'
                'resource::idle::tests::only_noted_idle_copies_lower_and_next_use_raises_once'
                'resource::placed_unmap_tests::last_anchor_detaches_views_and_tick_reaps_after_copy_release'
                'rr::tests::gather_clears_stale_gap_even_when_rr_is_off'
                # Without a graphics card these run on WARP and crash inside
                # d3d10warp.dll. They pass on a real card, so run them locally.
                'rrraw::distance::tests::rrraw_distance_accepts_interleaved_notes_for_both_consuming_frames'
                'rrraw::distance::tests::rrraw_distance_can_record_before_the_boot_producer'
                'rrraw::distance::tests::rrraw_distance_fill_rejects_bad_normals_and_maps_sky'
                'rrraw::distance::tests::rrraw_distance_future_draw_cannot_impersonate_the_current_clock'
                'rrraw::distance::tests::rrraw_distance_gpu_readback_is_fenced_and_tags_the_token'
                'rrraw::distance::tests::rrraw_distance_gpu_stamp_rejects_stale_frame_and_wrong_jitter'
                'rrraw::guides::specular_motion::tests::rrraw_camera_motion_reprojects_reflector_and_keeps_rough_primary_motion'
            )) { '--skip'; $test }
        })
        Invoke-Check $cargo (@(
            'test', '--locked', '--no-fail-fast', '--lib',
            '-p', 'larp-core', '-p', 'larp-loader', '-p', 'larp-pipeline', '-p', 'larp-formats',
            '-p', 'larp-deflate', '-p', 'larp-opus',
            '-p', 'larp-shader', '-p', 'larp-hle', '-p', 'larp-game', '-p', 'larp-ultrawide'
        ))
        # One at a time: some tests compare counters of the whole process, which
        # another test can change for a moment.
        Invoke-Check $cargo (@('test', '--locked', '--lib', '-p', 'larp-gpu', '--', '--test-threads=1') + $skip)
        Invoke-Check $cargo @('test', '--locked', '-p', 'larp')

        # The CLI build normally populates target/shader-replace. Skip only
        # absent outputs, never a partial tree or an explicit package path.
        $compat = @('test', '--locked', '-p', 'larp-gpu', '--test', 'v072_cache_compat')
        if ($Hosted) {
            Invoke-Check $cargo ($compat + @('--', '--skip', 'shipped_replacements'))
        } elseif ($env:VODKA_SHADER_REPLACE_DIR -or (Test-Path -LiteralPath 'target\shader-replace')) {
            Invoke-Check $cargo $compat
        } else {
            Write-Host 'No target/shader-replace directory. Skipping build tree hashes.'
            Invoke-Check $cargo ($compat + @('--', '--skip', 'shipped_replacements'))
        }

        # Packages exclude retired shaders, so check the staged tree strictly.
        $staged = Join-Path $repo 'dist\vodka-continued-win64\shader-replace'
        if (-not $env:VODKA_SHADER_REPLACE_DIR -and (Test-Path -LiteralPath $staged)) {
            try {
                $env:VODKA_SHADER_REPLACE_DIR = $staged
                Invoke-Check $cargo ($compat + @('--', '--exact', 'shipped_replacements'))
            } finally {
                $env:VODKA_SHADER_REPLACE_DIR = $null
            }
        }
    }

    if ($Scope -in 'Hustler', 'Full') {
        Set-Location -LiteralPath (Join-Path $repo 'engines\hustler')
        Invoke-Check $cargo @('test', '--locked', '-p', 'hustler-game', '-p', 'hustler-shadermaker',
            '-p', 'hustler-input', '-p', 'hustler-sound')
        # One at a time: each device takes address space below a fixed limit,
        # and side by side they run out of it. Both tests left out also fail in
        # CoinTosser's own source. The first compares bytes of one DXC build.
        # The second finds no ray hit after a bad instance on an RTX card.
        $skip = @(
            'the_quad_masks_program_is_its_sources_signed_and_takes_the_position_alone'
            'rays_hit_what_the_engine_described'
            if ($Hosted) { 'render::' }
        )
        Write-Host "Leaving out: $($skip -join ', ')"
        Invoke-Check $cargo (@('test', '--locked', '-p', 'hustler-pc', '--', '--test-threads=1') +
            @($skip | ForEach-Object { '--skip'; $_ }))
    }

    if ($Scope -in 'Launcher', 'Full') {
        Set-Location -LiteralPath (Join-Path $repo 'launcher')
        $pnpm = Get-Command pnpm -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        $prefix = @()
        if (-not $pnpm) {
            $pnpm = Get-Command corepack -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            if (-not $pnpm) { throw 'Launcher checks require pnpm or Corepack on PATH.' }
            $prefix = @('pnpm')
        }

        # Corepack shims can otherwise add packageManager to package.json.
        $autoPin = $env:COREPACK_ENABLE_AUTO_PIN
        try {
            $env:COREPACK_ENABLE_AUTO_PIN = '0'
            Invoke-Check $pnpm.Source ($prefix + @('install', '--frozen-lockfile'))
            Invoke-Check $pnpm.Source ($prefix + @('run', 'test'))
            # Tauri embeds this output. Reject a skipped build even on a warm checkout.
            $index = Join-Path $PWD 'dist\index.html'
            $previous = [IO.File]::GetLastWriteTimeUtc($index)
            Invoke-Check $pnpm.Source ($prefix + @('run', 'build'))
            $built = Get-Item -LiteralPath $index
            if ($built.PSIsContainer -or $built.Length -eq 0 -or $built.LastWriteTimeUtc -eq $previous) {
                throw "The frontend build did not regenerate $index."
            }
        } finally {
            $env:COREPACK_ENABLE_AUTO_PIN = $autoPin
        }

        Set-Location -LiteralPath (Join-Path $repo 'launcher\src-tauri')
        Invoke-Check $cargo @('test', '--locked')
    }
} finally {
    Pop-Location
}
Write-Host "$Scope checks passed."
