param(
    [ValidateSet('PortableLLVM', 'MSVC')][string]$Toolchain = 'PortableLLVM',
    [ValidateSet('Debug', 'Release')][string]$Configuration = 'Release',
    [switch]$SkipTests
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $projectRoot
try {
    $cargoToml = Get-Content -LiteralPath (Join-Path $projectRoot 'rust\inputflux-core\Cargo.toml') -Raw
    if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw 'Cannot read package version from rust/inputflux-core/Cargo.toml'
    }
    $version = $Matches[1]
    $baseVersion = ($version -split '-')[0]

    $depsRoot = Join-Path $projectRoot 'build\deps'
    $sqliteSource = Join-Path $depsRoot 'sqlite-amalgamation-3540100\sqlite3.c'
    $webviewLoader = Join-Path $depsRoot 'webview2\runtimes\win-x64\native\WebView2Loader.dll'
    if (-not (Test-Path -LiteralPath $sqliteSource) -or -not (Test-Path -LiteralPath $webviewLoader)) {
        throw 'Pinned dependencies missing; run tools/bootstrap-deps.ps1'
    }

    $rustRoot = Join-Path $projectRoot 'build\tools\rust'
    $cargoExe = Join-Path $rustRoot 'cargo\bin\cargo.exe'
    if (Test-Path -LiteralPath $cargoExe) {
        $env:CARGO_HOME = Join-Path $rustRoot 'cargo'
        $env:RUSTUP_HOME = Join-Path $rustRoot 'rustup'
        $env:RUSTUP_AUTO_INSTALL = '0'
        $env:RUSTUP_TOOLCHAIN = '1.93.1'
        $env:PATH = "$($env:CARGO_HOME)\bin;$env:PATH"
    } else {
        $cargoExe = 'cargo'
    }

    if ($Toolchain -eq 'PortableLLVM') {
        $llvmBin = Join-Path $projectRoot 'build\tools\llvm-mingw-20260616-ucrt-x86_64\bin'
        if (-not (Test-Path -LiteralPath (Join-Path $llvmBin 'clang.exe'))) {
            throw 'Portable LLVM toolchain missing under build/tools/llvm-mingw-20260616-ucrt-x86_64'
        }
        $target = 'x86_64-pc-windows-gnullvm'
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = (Join-Path $llvmBin 'clang.exe').Replace('\', '/')
        $env:PATH = "$llvmBin;$env:PATH"
        $outDir = Join-Path $projectRoot ("build\rust-$($Configuration.ToLower())")
    } else {
        $target = 'x86_64-pc-windows-msvc'
        $outDir = Join-Path $projectRoot ("build\msvc-$($Configuration.ToLower())")
    }
    $env:PULSETRACE_SQLITE_SOURCE = $sqliteSource.Replace('\', '/')

    $node = Get-Command node -ErrorAction SilentlyContinue
    if ($node) {
        & $node.Source (Join-Path $projectRoot 'tools\generate-locales.cjs')
        if ($LASTEXITCODE -ne 0) { throw 'Locale generation failed' }
    }

    $profileDir = if ($Configuration -eq 'Release') { 'release' } else { 'debug' }
    $targetDir = Join-Path $outDir 'cargo'
    $cargoArgs = @(
        'build', '--locked', '--offline',
        '--manifest-path', (Join-Path $projectRoot 'Cargo.toml'),
        '-p', 'inputflux-core',
        '--target', $target,
        '--target-dir', $targetDir,
        '--features', 'sqlite',
        '--bins'
    )
    if ($Configuration -eq 'Release') { $cargoArgs += '--release' }
    & $cargoExe @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }

    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    $binDir = Join-Path $targetDir "$target\$profileDir"
    foreach ($name in @('InputFlux.exe', 'InputFluxMaintenance.exe', 'InputFluxCollector.exe')) {
        Copy-Item -LiteralPath (Join-Path $binDir $name) -Destination (Join-Path $outDir $name) -Force
    }
    Copy-Item -LiteralPath $webviewLoader -Destination (Join-Path $outDir 'WebView2Loader.dll') -Force
    $webDest = Join-Path $outDir 'web\desktop'
    if (Test-Path -LiteralPath $webDest) { Remove-Item -LiteralPath $webDest -Recurse -Force }
    New-Item -ItemType Directory -Force -Path (Join-Path $outDir 'web') | Out-Null
    Copy-Item -LiteralPath (Join-Path $projectRoot 'web\desktop') -Destination $webDest -Recurse -Force

    [ordered]@{
        version = $version
        base_version = $baseVersion
        repository = 'zhangchengxuv/PulseTrace'
        configuration = $Configuration
        architecture = 'x64'
    } | ConvertTo-Json -Compress | Set-Content -LiteralPath (Join-Path $outDir 'version.json') -Encoding ASCII

    Write-Output "Built InputFlux $version ($Configuration / $Toolchain) -> $outDir"

    if (-not $SkipTests) {
        $testArgs = @(
            'test', '--locked', '--offline',
            '--manifest-path', (Join-Path $projectRoot 'Cargo.toml'),
            '-p', 'inputflux-core',
            '--target', $target,
            '--target-dir', $targetDir,
            '--all-features'
        )
        if ($Configuration -eq 'Release') { $testArgs += '--release' }
        & $cargoExe @testArgs
        if ($LASTEXITCODE -ne 0) { throw 'Rust unit tests failed' }

        if ($node) {
            $exe = Join-Path $outDir 'InputFlux.exe'
            $testDataRoot = Join-Path $outDir 'data\tests'
            $nodeTests = Get-ChildItem -Path (Join-Path $projectRoot 'tests') -Filter '*.cjs' | Sort-Object Name
            foreach ($testFile in $nodeTests) {
                Write-Output "Running tests/$($testFile.Name)..."
                if ($testFile.Name -eq 'startup_failure_tests.cjs') {
                    & $node.Source $testFile.FullName $exe (Join-Path $testDataRoot 'startup')
                } elseif ($testFile.Name -eq 'campus_background_tests.cjs') {
                    & $node.Source $testFile.FullName $exe (Join-Path $testDataRoot 'campus-background')
                } else {
                    & $node.Source $testFile.FullName
                }
                if ($LASTEXITCODE -ne 0) { throw "Node test failed: $($testFile.Name)" }
            }
        }
    }
} finally { Pop-Location }
