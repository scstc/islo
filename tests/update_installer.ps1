# 使用独立目录和最小测试程序验证更新，不启动或替换日常使用的islo。
param([switch]$EncryptedCache, [string]$FixtureVersion = '9.8.7', [ValidateSet('zh-CN','en')][string]$Language = 'zh-CN')
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$testRoot = Join-Path $project ('target\update-test-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testRoot | Out-Null
$oldLocal = $env:LOCALAPPDATA
try {
    $env:LOCALAPPDATA = if ($EncryptedCache) { Join-Path $oldLocal ('isloUpdateTest-' + [Guid]::NewGuid().ToString('N')) } else { Join-Path $testRoot 'local' }
    New-Item -ItemType Directory -Path $env:LOCALAPPDATA -Force | Out-Null
    if ($EncryptedCache -and -not ((Get-Item -LiteralPath $env:LOCALAPPDATA).Attributes -band [IO.FileAttributes]::Encrypted)) { throw '测试缓存目录必须启用 EFS 加密' }
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $source = Join-Path $testRoot 'fixture.cs'
    '[assembly:System.Reflection.AssemblyFileVersion("FIXTURE_VERSION")] class Fixture { static void Main() { System.IO.File.WriteAllText(System.IO.Path.Combine(System.AppDomain.CurrentDomain.BaseDirectory,"started.txt"),"ok"); } }'.Replace('FIXTURE_VERSION',$FixtureVersion) | Set-Content -LiteralPath $source
    $fixture = Join-Path $testRoot 'fixture.exe'
    & $compiler /nologo /target:winexe "/out:$fixture" $source
    if ($LASTEXITCODE -ne 0) { throw '测试程序编译失败' }
    $badCliSource = Join-Path $testRoot 'bad-cli.cs'
    [IO.File]::ReadAllText($source).Replace($FixtureVersion,'1.2.3.4') | Set-Content -LiteralPath $badCliSource
    $badCliFixture = Join-Path $testRoot 'bad-cli.exe'
    & $compiler /nologo /target:winexe "/out:$badCliFixture" $badCliSource
    if ($LASTEXITCODE -ne 0) { throw '错误版本 CLI 测试程序编译失败' }
    $crash = Join-Path $testRoot 'crash.exe'
    '[assembly:System.Reflection.AssemblyFileVersion("FIXTURE_VERSION")] class Fixture { static int Main() { return 1; } }'.Replace('FIXTURE_VERSION',$FixtureVersion) | Set-Content -LiteralPath $source
    & $compiler /nologo /target:winexe "/out:$crash" $source
    if ($LASTEXITCODE -ne 0) { throw '异常退出测试程序编译失败' }
    $installer = Join-Path $testRoot 'apply.ps1'
    $script = [IO.File]::ReadAllText((Join-Path $project 'installer\update.ps1'))
    [IO.File]::WriteAllText($installer, $script, [Text.UTF8Encoding]::new($true))
    $targetDir = Join-Path $testRoot 'installed'
    New-Item -ItemType Directory -Path $targetDir | Out-Null
    $localDir = $env:LOCALAPPDATA
    $profileLink = Join-Path $testRoot 'linked-profile'
    $installLink = Join-Path $testRoot 'linked-install'
    New-Item -ItemType Junction -Path $profileLink -Target $localDir | Out-Null
    New-Item -ItemType Junction -Path $installLink -Target $targetDir | Out-Null
    $data = Join-Path $targetDir 'settings.json'
    Set-Content -LiteralPath $data -Value 'keep-user-data'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    foreach ($case in @('transient-lock','persistent-lock','missing-target','blocked-restore','crash','outside','success','linked-profile','linked-install','inherited-shell','no-restart','bad-hash','bad-hash-no-restart','linked-work','wrong-version','legacy-no-cli','cli-wrong-version','missing-cli','traversal')) {
        $env:LOCALAPPDATA = if ($case -eq 'linked-profile') {$profileLink} else {$localDir}
        $target = if ($case -eq 'linked-install') { Join-Path $installLink 'islo.exe' } else { Join-Path $targetDir 'islo.exe' }
        Remove-Item -LiteralPath (Join-Path $targetDir 'started.txt') -ErrorAction SilentlyContinue
        if ($case -eq 'crash') { [IO.File]::Copy($fixture, $target, $true) }
        else { Set-Content -LiteralPath $target -Value 'previous-program' }
        $before = (Get-FileHash -LiteralPath $target).Hash
        $cliTarget = Join-Path $targetDir 'islo-cli.exe'
        if ($case -eq 'legacy-no-cli') { if (Test-Path -LiteralPath $cliTarget) { Remove-Item -LiteralPath $cliTarget } }
        else { Set-Content -LiteralPath $cliTarget -Value 'previous-cli' }
        $cliBefore = if (Test-Path -LiteralPath $cliTarget) { (Get-FileHash -LiteralPath $cliTarget).Hash } else { '' }
        $base = if ($case -eq 'outside') { $testRoot } else { $env:LOCALAPPDATA }
        $work = Join-Path $base ('islo\Updates\' + $case)
        New-Item -ItemType Directory -Path $work -Force | Out-Null
        $archive = Join-Path $work 'update.zip'
        $zip = [IO.Compression.ZipFile]::Open($archive, [IO.Compression.ZipArchiveMode]::Create)
        $versionParts = $FixtureVersion.Split('.')
        $versionParts[-1] = ([int]$versionParts[-1] + 1).ToString()
        $version = if ($case -eq 'wrong-version') {$versionParts -join '.'} else {$FixtureVersion}
        $entry = if ($case -eq 'traversal') {'../islo.exe'} else {"islo-v$version-windows-x64/islo.exe"}
        $program = if ($case -eq 'crash') { $crash } else { $fixture }
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $program, $entry) | Out-Null
        if ($case -notin @('legacy-no-cli','missing-cli')) {
            $cliSource = if ($case -eq 'cli-wrong-version') {$badCliFixture} else {$fixture}
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $cliSource, "islo-v$version-windows-x64/islo-cli.exe") | Out-Null
        }
        $zip.Dispose()
        Set-Content -LiteralPath (Join-Path $work 'version.txt') -Value $version
        $hash = if ($case -in @('bad-hash','bad-hash-no-restart')) {'a' * 64} else {(Get-FileHash -LiteralPath $archive).Hash}
        Set-Content -LiteralPath (Join-Path $work 'hash.txt') -Value $hash
        $shell = Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
        if ($case -eq 'linked-work') {
            $workLink = Join-Path (Split-Path $work -Parent) 'linked-work-alias'
            New-Item -ItemType Junction -Path $workLink -Target $work | Out-Null
            $work = $workLink
        }
        if ($case -eq 'crash') {
            # 保留真实进程启动与恢复逻辑，只跳过需要交互的消息框。
            $silent = Join-Path $testRoot 'silent.ps1'
            [IO.File]::WriteAllText($silent, $script.Replace('Add-Type -AssemblyName System.Windows.Forms', 'exit 1'), [Text.UTF8Encoding]::new($true))
            & $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $silent -WorkPath $work -TargetExe $target -Language $Language
            $code = $LASTEXITCODE
            for ($attempt=0; $attempt -lt 50 -and -not (Test-Path -LiteralPath (Join-Path $targetDir 'started.txt')); $attempt++) { Start-Sleep -Milliseconds 100 }
            if (-not (Test-Path -LiteralPath (Join-Path $targetDir 'started.txt'))) { throw '新版异常退出后没有重启原程序' }
        } elseif ($case -in @('missing-target','blocked-restore')) {
            # 模拟替换抛错时原路径已不存在，仅修改隔离目录内的脚本副本。
            $fault = Join-Path $testRoot 'fault.ps1'
            $replace = '[IO.File]::Replace($staged, $target, [NullString]::Value)'
            if (-not $script.Contains($replace)) { throw '找不到替换操作' }
            $failure = '[IO.File]::Delete($target); throw "missing"'
            if ($case -eq 'blocked-restore') { $failure = '[IO.File]::Delete($target); [IO.Directory]::CreateDirectory($target); throw "blocked"' }
            [IO.File]::WriteAllText($fault, $script.Replace($replace, $failure), [Text.UTF8Encoding]::new($true))
            & $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $fault -WorkPath $work -TargetExe $target -NoRestart -Language $Language
            $code = $LASTEXITCODE
        } elseif ($case -in @('inherited-shell','no-restart','transient-lock','persistent-lock')) {
            # 模拟应用继承 PowerShell 7 的模块路径，绕过交互式 shell 对子进程环境的自动修正。
            $start = [Diagnostics.ProcessStartInfo]::new($shell)
            $start.UseShellExecute = $false
            $start.CreateNoWindow = $true
            $start.EnvironmentVariables['PSModulePath'] = $env:PSModulePath
            $parent = $null
            $process = $null
            $lock = $null
            try {
                $start.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$installer`" -WorkPath `"$work`" -TargetExe `"$target`" -Language $Language"
                if ($case -eq 'no-restart') {
                    $wait = [Diagnostics.ProcessStartInfo]::new($shell, '-NoProfile -NonInteractive -Command "[Console]::ReadLine() | Out-Null"')
                    $wait.UseShellExecute = $false
                    $wait.CreateNoWindow = $true
                    $wait.RedirectStandardInput = $true
                    $parent = [Diagnostics.Process]::Start($wait)
                    $start.Arguments += " -ParentProcessId $($parent.Id) -NoRestart"
                }
                if ($case -like '*-lock') {
                    $lock = [IO.File]::Open($target, 'Open', 'Read', 'Read')
                    $start.Arguments += ' -NoRestart'
                }
                $process = [Diagnostics.Process]::Start($start)
                if ($case -eq 'transient-lock') {
                    $timer = [Diagnostics.Stopwatch]::StartNew()
                    while (-not [IO.File]::Exists((Join-Path $work 'previous.exe')) -and -not $process.HasExited -and $timer.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 20 }
                    Start-Sleep -Milliseconds 600
                    $lock.Dispose()
                }
                if ($parent) {
                    $timer = [Diagnostics.Stopwatch]::StartNew()
                    $ready = Join-Path $work 'ready'
                    while (-not (Test-Path -LiteralPath $ready) -and -not $process.HasExited -and $timer.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 50 }
                    if (-not (Test-Path -LiteralPath $ready) -or $parent.HasExited -or $process.HasExited) { throw '自动更新未就绪或提前退出' }
                    if ((Get-FileHash -LiteralPath $target).Hash -ne $before) { throw '自动更新在应用退出前替换了程序' }
                    $parent.StandardInput.Close()
                    if (-not $parent.WaitForExit(5000)) { throw '测试父进程未能正常退出' }
                }
                if (-not $process.WaitForExit(30000)) { throw "更新测试超时：$case" }
                $code = $process.ExitCode
            } finally {
                if ($lock) { $lock.Dispose() }
                if ($parent) { $parent.StandardInput.Close(); $parent.Dispose() }
                if ($process) { $process.Dispose() }
            }
        } else {
            $modeArgs = @(if ($case -eq 'bad-hash-no-restart') { '-NoRestart' })
            & $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $installer -WorkPath $work -TargetExe $target -ParentProcessId 0 -Language $Language @modeArgs
            $code = $LASTEXITCODE
        }
        if ($case -in @('success','linked-profile','linked-install','inherited-shell','no-restart','transient-lock','legacy-no-cli')) {
            if ($code -ne 0) { throw "更新安装失败：$case（$code），$(Get-Content -LiteralPath (Join-Path $work 'error.txt') -Raw -Encoding UTF8 -ErrorAction SilentlyContinue)" }
            if ((Get-FileHash -LiteralPath $target).Hash -ne (Get-FileHash -LiteralPath $fixture).Hash) { throw '未替换为新版程序' }
            if ($case -eq 'legacy-no-cli') { if (Test-Path -LiteralPath $cliTarget) { throw '旧包不应产生 CLI' } }
            elseif ((Get-FileHash -LiteralPath $cliTarget).Hash -ne (Get-FileHash -LiteralPath $fixture).Hash) { throw 'CLI 未同步更新' }
            if ($case -in @('no-restart','transient-lock')) {
                Start-Sleep -Milliseconds 500
                if (Test-Path -LiteralPath (Join-Path $targetDir 'started.txt')) { throw '退出时安装后意外重启' }
            } else {
                for ($attempt=0; $attempt -lt 50 -and -not (Test-Path -LiteralPath (Join-Path $targetDir 'started.txt')); $attempt++) { Start-Sleep -Milliseconds 100 }
                if (-not (Test-Path -LiteralPath (Join-Path $targetDir 'started.txt'))) { throw '更新后没有重启' }
            }
        } else {
            if ($code -eq 0) { throw "未拒绝无效更新：$case" }
            $hasError = Test-Path -LiteralPath (Join-Path $work 'error.txt')
            if ($hasError -ne ($case -notin @('linked-work','outside'))) { throw "更新错误记录不符合预期：$case" }
            if ($hasError) {
                $errorText = [IO.File]::ReadAllText((Join-Path $work 'error.txt'))
                if ($Language -eq 'en' -and $errorText -match '[\u4e00-\u9fff]') { throw "英文更新错误仍含中文：$case" }
            }
            if ($case -eq 'bad-hash-no-restart' -and (Test-Path -LiteralPath $archive)) { throw '自动更新失败时未清理下载包' }
            if ($case -eq 'blocked-restore') {
                $message = [IO.File]::ReadAllText((Join-Path $work 'error.txt'))
                if ($message.Contains('原版本已保留') -or $message.Contains('The previous version was kept') -or -not $message.Contains((Join-Path $work 'previous.exe'))) { throw '恢复受阻时未准确说明备份位置' }
                [IO.Directory]::Delete($target)
            } elseif ((Get-FileHash -LiteralPath $target).Hash -ne $before) { throw '无效更新修改了原程序' }
            if ($case -in @('persistent-lock','missing-target','blocked-restore')) {
                if ((Get-FileHash -LiteralPath (Join-Path $work 'previous.exe')).Hash -ne $before) { throw '未保留完整备份' }
                if (Test-Path -LiteralPath (Join-Path $targetDir 'started.txt')) { throw '退出更新失败后意外重启' }
            }
            if ((Get-FileHash -LiteralPath $cliTarget).Hash -ne $cliBefore) { throw '无效更新修改了 CLI' }
        }
        if ((Get-Content -LiteralPath $data -Raw).Trim() -ne 'keep-user-data') { throw '用户数据被修改' }
        Write-Output "通过：$case"
    }
} finally {
    $env:LOCALAPPDATA = $oldLocal
}
