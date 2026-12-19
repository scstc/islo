param([switch]$SkipBuild, [string]$Executable, [string]$CliExecutable, [string]$NsisCompiler, [string]$OutputDirectory, [string]$HaloExecutable, [string]$Toolchain = 'stable-x86_64-pc-windows-msvc')
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
Push-Location $projectRoot
try {
    $version = (Get-Content -LiteralPath VERSION -Raw).Trim()
    if ($version -notmatch '^\d+\.\d+\.\d+\.\d+$') { throw 'VERSION must contain four numeric components' }
    $cargoHome = if ($env:CARGO_HOME) { [IO.Path]::GetFullPath($env:CARGO_HOME) } else { Join-Path $env:USERPROFILE '.cargo' }
    $targetDirectory = if ($env:CARGO_TARGET_DIR) { [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR) } else { Join-Path $projectRoot 'target' }
    $privatePaths = @($targetDirectory, $projectRoot, $cargoHome, $env:USERPROFILE) | Where-Object { $_ } | Select-Object -Unique
    if (-not $SkipBuild) {
        $originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
        $originalCL = $env:CL
        $originalJobs = $env:CARGO_BUILD_JOBS
        $originalTestBuild = $env:DAOZAI_TEST_BUILD
        $originalBundledHalo = $env:DAOZAI_BUNDLED_HALO
        $originalCpuProbe = $env:DAOZAI_BUNDLED_CPU_PROBE
        try {
            if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = '2' }
            $env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static', "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$projectRoot=islo", '-C', 'link-arg=/PDBALTPATH:%_PDB%') -join [char]0x1f
            if ($env:CARGO_TARGET_DIR) { $env:CARGO_ENCODED_RUSTFLAGS += [string][char]0x1f + "--remap-path-prefix=$targetDirectory=target" }
            # QuickJS 的 C 断言使用宽字符源文件名，MSVC 单独裁剪路径。
            Remove-Item Env:DAOZAI_TEST_BUILD -ErrorAction SilentlyContinue
            if (!$HaloExecutable) {
                $haloOutput = Join-Path $targetDirectory 'halo-battery'
                & (Join-Path $projectRoot 'vendor/halo-battery/build.ps1') -OutputDirectory $haloOutput | Out-Host
                if ($LASTEXITCODE -ne 0) { throw '无线电量组件构建失败' }
                $HaloExecutable = Join-Path $haloOutput 'dist/daozai-halo.exe'
            }
            $env:DAOZAI_BUNDLED_HALO = (Get-Item -LiteralPath $HaloExecutable).FullName
            $cpuProbeOutput = Join-Path $targetDirectory 'cpu-temperature-probe'
            & (Join-Path $projectRoot 'tools/cpu-temperature-probe/publish.ps1') -OutputDirectory $cpuProbeOutput | Out-Host
            $env:DAOZAI_BUNDLED_CPU_PROBE = (Get-Item -LiteralPath (Join-Path $cpuProbeOutput 'CpuTemperatureProbe.exe')).FullName
            $trimFlags = $privatePaths | ForEach-Object { '"/d1trimfile:' + $_ + '"' }
            $env:CL = (@($originalCL) + $trimFlags) -join ' '
            cargo "+$Toolchain" build --locked --release --features sdk-js,sdk-material --bin islo --bin islo-cli --bin daozai-codex-adapter --target x86_64-pc-windows-msvc
            if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
        } finally {
            $env:CL = $originalCL
            $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
            $env:CARGO_BUILD_JOBS = $originalJobs
            $env:DAOZAI_TEST_BUILD = $originalTestBuild
            $env:DAOZAI_BUNDLED_HALO = $originalBundledHalo
            $env:DAOZAI_BUNDLED_CPU_PROBE = $originalCpuProbe
        }
    }
    if (-not $Executable) {
        $Executable = Join-Path $targetDirectory 'x86_64-pc-windows-msvc\release\islo.exe'
    }
    $binary = Get-Item -LiteralPath $Executable
    if (-not $CliExecutable) { $CliExecutable = Join-Path $binary.DirectoryName 'islo-cli.exe' }
    $cliBinary = Get-Item -LiteralPath $CliExecutable
    & (Join-Path $PSScriptRoot 'check-runtime.ps1') -Executable $binary.FullName
    & (Join-Path $PSScriptRoot 'check-runtime.ps1') -Executable $cliBinary.FullName
    if ($binary.VersionInfo.FileVersion -ne $version) { throw 'Executable version mismatch' }
    if ($cliBinary.VersionInfo.FileVersion -ne $version) { throw 'CLI version mismatch' }
    $adapter = Get-Item -LiteralPath (Join-Path $binary.DirectoryName 'daozai-codex-adapter.exe')
    & (Join-Path $PSScriptRoot 'check-runtime.ps1') -Executable $adapter.FullName
    if ($adapter.VersionInfo.FileVersion -ne $version) { throw 'Adapter version mismatch' }
    foreach ($file in @($binary, $cliBinary, $adapter)) {
        $bytes = [IO.File]::ReadAllBytes($file.FullName)
        foreach ($encoding in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) {
            $content = $encoding.GetString($bytes).Replace('/', '\')
            foreach ($private in $privatePaths) {
                if ($content.IndexOf($private.Replace('/', '\'), [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "发布程序 $($file.Name) 包含本机构建路径（$($encoding.WebName)）" }
            }
        }
    }
    if (-not $NsisCompiler) {
        $compiler = Get-Command makensis.exe -ErrorAction SilentlyContinue
        if ($compiler) { $NsisCompiler = $compiler.Source }
        elseif ($env:NSIS_HOME) { $NsisCompiler = Join-Path $env:NSIS_HOME 'makensis.exe' }
        else { $NsisCompiler = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe' }
    }
    if (-not (Test-Path -LiteralPath $NsisCompiler)) { throw 'NSIS compiler not found; install NSIS or pass -NsisCompiler' }
    $packageName = "islo-v$version-windows-x64"
    if (-not $OutputDirectory) { $OutputDirectory = Join-Path $projectRoot 'dist' }
    $outputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
    $stagingDirectory = Join-Path $outputDirectory $packageName
    if (Test-Path -LiteralPath $stagingDirectory) { throw 'Package directory already exists' }
    New-Item -ItemType Directory -Path $stagingDirectory -Force | Out-Null
    Copy-Item -LiteralPath $binary.FullName -Destination (Join-Path $stagingDirectory 'islo.exe')
    Copy-Item -LiteralPath $cliBinary.FullName -Destination (Join-Path $stagingDirectory 'islo-cli.exe')
    Copy-Item -LiteralPath $adapter.FullName -Destination $stagingDirectory
    # ZIP 保留给免安装使用和应用内更新；普通用户只需下载安装 EXE。
    @('LICENSE','LICENSES.md','THIRD_PARTY_NOTICES.txt') | ForEach-Object {
        Copy-Item -LiteralPath (Join-Path $projectRoot $_) -Destination $stagingDirectory -Recurse
    }
    Copy-Item -LiteralPath (Join-Path $projectRoot 'installer\收集islo诊断.cmd') -Destination $stagingDirectory
    $setup = Join-Path $outputDirectory "islo-Setup-v$version-x64.exe"
    & $NsisCompiler /V2 /WX "/DAPP_VERSION=$version" "/DAPP_FILE_VERSION=$version" "/DPROJECT_DIR=$projectRoot" "/DSOURCE_EXE=$($binary.FullName)" "/DSOURCE_CLI=$($cliBinary.FullName)" "/DOUTPUT_FILE=$setup" (Join-Path $projectRoot 'installer\setup.nsi')
    if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
    $archive = Join-Path $outputDirectory "$packageName.zip"
    Compress-Archive -LiteralPath $stagingDirectory -DestinationPath $archive
    @($setup, $archive) | ForEach-Object {
        $checksum = (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()
        "$checksum  $([IO.Path]::GetFileName($_))"
    } | Set-Content -LiteralPath (Join-Path $outputDirectory 'SHA256SUMS.txt') -Encoding ascii
    Write-Output $setup
    Write-Output $archive
} finally { Pop-Location }
