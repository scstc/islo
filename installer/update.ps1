param([Parameter(Mandatory=$true)][string]$WorkPath, [Parameter(Mandatory=$true)][string]$TargetExe, [int]$ParentProcessId, [switch]$NoRestart, [ValidateSet('zh-CN','en')][string]$Language = 'zh-CN')
$ErrorActionPreference = 'Stop'
function Text([string]$Chinese, [string]$English) { if ($Language -eq 'en') { $English } else { $Chinese } }
# 更新只使用当前 PowerShell 自带模块，避免继承其他终端版本的模块路径。
$env:PSModulePath = [IO.Path]::Combine($PSHOME, 'Modules')
$cacheAlias = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'islo\Updates')).TrimEnd('\')
$workRoot = [IO.Path]::GetFullPath($WorkPath).TrimEnd('\')
$target = [IO.Path]::GetFullPath($TargetExe)
$targetDir = Split-Path $target -Parent
$staged = $null
$cliStaged = $null
$workChecked = $false
$hasCli = $false
$cliExisted = $false
$cliReplaced = $false
$replaced = $false
$backupReady = $false
$cliBackupReady = $false
$exited = $false
function Invoke-WithFileRetry([scriptblock]$Operation) {
    for ($attempt = 0; ; $attempt++) {
        try { return (& $Operation) } catch {
            $code = $_.Exception.GetBaseException().HResult -band 0xffff
            # 文件扫描和退出中的进程可能暂时阻止读取或替换。
            if ($code -notin @(5,32,33,1175,1224) -or $attempt -ge 24) { throw }
            Start-Sleep -Milliseconds 250
        }
    }
}
function Test-LinkedPath([string]$PathToCheck) {
    $ancestor = [IO.Path]::GetFullPath($PathToCheck)
    while ($ancestor) {
        if ((Test-Path -LiteralPath $ancestor) -and ((Get-Item -LiteralPath $ancestor -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) { return $true }
        $ancestor = Split-Path $ancestor -Parent
    }
    return $false
}
function Assert-PlainPath([string]$PathToCheck) {
    if (Test-LinkedPath $PathToCheck) { throw (Text '更新目录不能包含目录链接。' 'Update folders cannot contain directory links.') }
}
function Restore-UpdateBackup([string]$Path, [string]$BackupPath, [string]$ExpectedHash) {
    Assert-PlainPath $Path
    if ([IO.File]::Exists($Path) -and (Invoke-WithFileRetry { (Get-FileHash -LiteralPath $Path).Hash }) -eq $ExpectedHash) { return $true }
    $restore = Join-Path $targetDir ('islo-restore-' + [Guid]::NewGuid().ToString('N') + '.exe')
    try {
        Assert-PlainPath $BackupPath
        Invoke-WithFileRetry { [IO.File]::Copy($BackupPath, $restore) }
        if ((Invoke-WithFileRetry { (Get-FileHash -LiteralPath $restore).Hash }) -ne $ExpectedHash) {
            throw (Text '备份校验失败。' 'Backup verification failed.')
        }
        Invoke-WithFileRetry {
            if ([IO.File]::Exists($Path)) { [IO.File]::Replace($restore, $Path, [NullString]::Value) }
            else { [IO.File]::Move($restore, $Path) }
        }
        return (Invoke-WithFileRetry { (Get-FileHash -LiteralPath $Path).Hash }) -eq $ExpectedHash
    } finally { Remove-Item -LiteralPath $restore -Force -ErrorAction SilentlyContinue }
}
function Resolve-UpdateRoot([string]$Directory) {
    $path = [IO.Path]::GetFullPath($Directory)
    if ($path.Length -gt [IO.Path]::GetPathRoot($path).Length) { $path = $path.TrimEnd('\') }
    if (-not (Test-LinkedPath $path)) { return $path }
    # Windows PowerShell 5.1 的 Resolve-Path 不会展开父目录联接，按目录句柄取得最终路径。
    if (-not ('IsloUpdatePath' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;
public static class IsloUpdatePath {
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    private static extern SafeFileHandle CreateFile(string path, uint access, uint share, IntPtr security,
        uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    private static extern uint GetFinalPathNameByHandle(SafeFileHandle handle, StringBuilder name, uint size, uint flags);
    public static string Directory(string path) {
        using (var file = CreateFile(path, 0, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero)) {
            if (file.IsInvalid) throw new Win32Exception();
            var name = new StringBuilder(32768);
            uint size = GetFinalPathNameByHandle(file, name, (uint)name.Capacity, 0);
            if (size == 0) throw new Win32Exception();
            if (size >= name.Capacity) throw new System.IO.PathTooLongException();
            string result = name.ToString();
            if (result.StartsWith(@"\\?\UNC\", StringComparison.OrdinalIgnoreCase)) return @"\\" + result.Substring(8);
            if (result.StartsWith(@"\\?\", StringComparison.Ordinal) && result.Length > 5 && result[5] == ':') return result.Substring(4);
            return result;
        }
    }
}
'@
    }
    return [IsloUpdatePath]::Directory($path)
}
try {
    if (-not $workRoot.StartsWith($cacheAlias + '\', [StringComparison]::OrdinalIgnoreCase)) { throw (Text '更新缓存目录无效。' 'Invalid update cache folder.') }
    $cacheRoot = Join-Path (Resolve-UpdateRoot $env:LOCALAPPDATA) 'islo\Updates'
    $workRoot = Join-Path $cacheRoot $workRoot.Substring($cacheAlias.Length + 1)
    Assert-PlainPath $workRoot
    $workChecked = $true
    $targetDir = Resolve-UpdateRoot $targetDir
    $target = Join-Path $targetDir ([IO.Path]::GetFileName($target))
    Assert-PlainPath $target
    $staged = Join-Path $targetDir ('islo-update-' + [Guid]::NewGuid().ToString('N') + '.exe')
    $backup = Join-Path $workRoot 'previous.exe'
    $cliTarget = Join-Path $targetDir 'islo-cli.exe'
    $cliStaged = Join-Path $targetDir ('islo-cli-update-' + [Guid]::NewGuid().ToString('N') + '.exe')
    $cliBackup = Join-Path $workRoot 'previous-cli.exe'
    if (-not (Test-Path -LiteralPath $target -PathType Leaf)) { throw (Text '找不到当前程序。' 'Current executable not found.') }
    $version = (Get-Content -LiteralPath (Join-Path $workRoot 'version.txt') -Raw).Trim()
    if ($version -notmatch '^\d+\.\d+\.\d+(?:\.\d+)?$') { throw (Text '更新版本号无效。' 'Invalid update version.') }
    $archive = Join-Path $workRoot 'update.zip'
    $expectedHash = (Get-Content -LiteralPath (Join-Path $workRoot 'hash.txt') -Raw).Trim()
    if ($expectedHash -notmatch '^[a-fA-F0-9]{64}$' -or (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expectedHash) { throw (Text '更新包校验失败。' 'Update package verification failed.') }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        $name = 'islo-v' + $version + '-windows-x64/islo.exe'
        $entries = @($zip.Entries | Where-Object {$_.FullName.Replace('\','/') -ceq $name})
        if ($entries.Count -ne 1 -or $entries[0].Length -gt 200MB) { throw (Text '更新包中缺少唯一的islo程序。' 'Update package must contain exactly one islo executable.') }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0], $staged)
        $cliName = 'islo-v' + $version + '-windows-x64/islo-cli.exe'
        $cliEntries = @($zip.Entries | Where-Object {$_.FullName.Replace('\','/') -ceq $cliName})
        if ($cliEntries.Count -gt 1 -or ($cliEntries.Count -eq 1 -and $cliEntries[0].Length -gt 200MB)) { throw (Text '更新包中的 CLI 无效。' 'Invalid CLI in update package.') }
        $hasCli = $cliEntries.Count -eq 1
        if ($hasCli) { [IO.Compression.ZipFileExtensions]::ExtractToFile($cliEntries[0], $cliStaged) }
        elseif (Test-Path -LiteralPath $cliTarget) { throw (Text '更新包缺少已有的 CLI，不能只更新桌面程序。' 'Update package is missing the installed CLI. Both executables must be updated together.') }
    } finally { $zip.Dispose() }
    $actual = [Diagnostics.FileVersionInfo]::GetVersionInfo($staged).FileVersion
    if ($actual -ne $version -and $actual -ne "$version.0") { throw (Text '安装包版本不匹配。' 'Package version mismatch.') }
    if ($hasCli) {
        $cliActual = [Diagnostics.FileVersionInfo]::GetVersionInfo($cliStaged).FileVersion
        if ($cliActual -ne $version -and $cliActual -ne "$version.0") { throw (Text 'CLI 版本不匹配。' 'CLI version mismatch.') }
        Assert-PlainPath $cliTarget
        $cliNewHash = Invoke-WithFileRetry { (Get-FileHash -LiteralPath $cliStaged).Hash }
    }
    $newHash = Invoke-WithFileRetry { (Get-FileHash -LiteralPath $staged).Hash }
    Set-Content -LiteralPath (Join-Path $workRoot 'ready') -Value 'ok'
    if ($ParentProcessId -gt 0) {
        $parent = Get-Process -Id $ParentProcessId -ErrorAction SilentlyContinue
        if ($parent -and -not $parent.WaitForExit(60000)) { throw (Text 'islo尚未退出，请稍后重试。' 'islo has not exited yet. Try again later.') }
    }
    $exited = $true
    # 缓存可能启用 EFS；先复制备份，避免原子替换时跨加密边界移动旧程序。
    Assert-PlainPath $backup
    Invoke-WithFileRetry { [IO.File]::Copy($target, $backup) }
    $oldHash = Invoke-WithFileRetry { (Get-FileHash -LiteralPath $target).Hash }
    if ((Invoke-WithFileRetry { (Get-FileHash -LiteralPath $backup).Hash }) -ne $oldHash) { throw (Text '原版本备份校验失败。' 'Previous executable backup verification failed.') }
    $backupReady = $true
    Invoke-WithFileRetry { [IO.File]::Replace($staged, $target, [NullString]::Value) }
    $replaced = $true
    if ($hasCli) {
        $cliExisted = Test-Path -LiteralPath $cliTarget
        if ($cliExisted) {
            $cliOldHash = Invoke-WithFileRetry { (Get-FileHash -LiteralPath $cliTarget).Hash }
            Assert-PlainPath $cliBackup
            Invoke-WithFileRetry { [IO.File]::Copy($cliTarget, $cliBackup) }
            if ((Invoke-WithFileRetry { (Get-FileHash -LiteralPath $cliBackup).Hash }) -ne $cliOldHash) { throw (Text '原 CLI 备份校验失败。' 'Previous CLI backup verification failed.') }
            $cliBackupReady = $true
            Invoke-WithFileRetry { [IO.File]::Replace($cliStaged, $cliTarget, [NullString]::Value) }
        } else { Invoke-WithFileRetry { [IO.File]::Move($cliStaged, $cliTarget) } }
        $cliReplaced = $true
        if ((Invoke-WithFileRetry { (Get-FileHash -LiteralPath $cliTarget).Hash }) -ne $cliNewHash) { throw (Text '更新后的 CLI 校验失败。' 'Updated CLI verification failed.') }
    }
    if ((Invoke-WithFileRetry { (Get-FileHash -LiteralPath $target).Hash }) -ne $newHash) { throw (Text '更新后的程序校验失败。' 'Updated executable verification failed.') }
    if (-not $NoRestart) {
        $app = Start-Process -FilePath $target -WorkingDirectory $targetDir -WindowStyle Hidden -PassThru
        try {
            if ($app.WaitForExit(2000) -and $app.ExitCode -ne 0) { throw (Text '新版 islo 启动时异常退出。' 'The new version of islo exited during startup.') }
        } finally { $app.Dispose() }
    }
    if (-not [IO.File]::Exists($target)) { throw (Text '更新后的程序已不在原位置。' 'The updated executable is missing.') }
} catch {
    $message = $_.Exception.GetBaseException().Message
    if ($exited) {
        $original = $false
        $cliOriginal = $true
        try {
            if ($backupReady) { $original = Restore-UpdateBackup $target $backup $oldHash }
            else { $original = [IO.File]::Exists($target) }
        } catch { $message += Text "`r`n恢复主程序失败：$($_.Exception.GetBaseException().Message)" "`r`nCould not restore the app: $($_.Exception.GetBaseException().Message)" }
        try {
            if ($cliBackupReady) { $cliOriginal = Restore-UpdateBackup $cliTarget $cliBackup $cliOldHash }
            elseif ($cliReplaced -and -not $cliExisted) {
                Assert-PlainPath $cliTarget
                Invoke-WithFileRetry { [IO.File]::Delete($cliTarget) }
            }
        } catch {
            $cliOriginal = $false
            $message += Text "`r`n恢复 CLI 失败：$($_.Exception.GetBaseException().Message)" "`r`nCould not restore the CLI: $($_.Exception.GetBaseException().Message)"
        }
        if ($original -and $cliOriginal) {
            $message += Text "`r`n原版本已保留，可稍后重试。程序位置：$target" "`r`nThe previous version was kept. Retry later. Executable: $target"
            if (-not $NoRestart) {
                try { Start-Process -FilePath $target -WorkingDirectory $targetDir -WindowStyle Hidden }
                catch { $message += Text "`r`n无法自动启动，请手动打开 islo。" "`r`nCould not restart islo. Open it manually." }
            }
        } else {
            $message += Text "`r`n未能确认原版本，请从官方下载页重新安装到原目录：$targetDir" "`r`nThe previous version could not be verified. Download the installer and reinstall into: $targetDir"
            if ($backupReady -and [IO.File]::Exists($backup)) { $message += Text "`r`n原版本备份：$backup" "`r`nPrevious executable backup: $backup" }
            if ($cliBackupReady -and [IO.File]::Exists($cliBackup)) { $message += Text "`r`n原 CLI 备份：$cliBackup" "`r`nPrevious CLI backup: $cliBackup" }
        }
    }
    if ($staged) { Remove-Item -LiteralPath $staged -Force -ErrorAction SilentlyContinue }
    if ($workChecked) {
        try {
            $errorPath = Join-Path $workRoot 'error.txt'
            Assert-PlainPath $errorPath
            [IO.File]::WriteAllText($errorPath, $message)
            if ($NoRestart) {
                $archive = Join-Path $workRoot 'update.zip'
                Assert-PlainPath $archive
                Remove-Item -LiteralPath $archive -Force -ErrorAction SilentlyContinue
            }
        } catch { }
    }
    if ($exited -and -not $NoRestart) {
        Add-Type -AssemblyName System.Windows.Forms
        [System.Windows.Forms.MessageBox]::Show((Text "更新未完成：$message" "Update failed: $message"), (Text 'islo 更新' 'islo update')) | Out-Null
    }
    exit 1
}
# 附带的安装信息维护失败时，不回滚已启动的程序。
try {
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\islo'
    $registered = Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue
    $registeredDir = $null
    if ($registered -and $registered.InstallLocation) { try { $registeredDir = Resolve-UpdateRoot $registered.InstallLocation } catch { } }
    if ([string]::Equals($registeredDir, $targetDir, [StringComparison]::OrdinalIgnoreCase)) {
        Set-ItemProperty -LiteralPath $key -Name DisplayVersion -Value $version -ErrorAction SilentlyContinue
        # 只统计岛仔自己的文件，软件管家不会把共享安装文件夹的大小算到岛仔头上。
        $own = @('islo.exe','islo-cli.exe','Uninstall.exe','LICENSE','LICENSES.md','THIRD_PARTY_NOTICES.txt') | ForEach-Object { Join-Path $targetDir $_ } | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }
        $sizeKb = [int][Math]::Ceiling((($own | ForEach-Object { (Get-Item -LiteralPath $_).Length }) | Measure-Object -Sum).Sum / 1KB)
        if ($sizeKb -gt 0) { Set-ItemProperty -LiteralPath $key -Name EstimatedSize -Value $sizeKb -Type DWord -ErrorAction SilentlyContinue }
        # 将旧版诊断快捷方式统一指向程序的诊断入口。失败不影响更新。
        try {
            $link = Join-Path ([Environment]::GetFolderPath('Programs')) '收集islo诊断.lnk'
            $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
            $shortcut.TargetPath = $target; $shortcut.Arguments = '--collect-diagnostics'
            $shortcut.WorkingDirectory = $targetDir; $shortcut.IconLocation = "$target,0"; $shortcut.Save()
        } catch { }
        foreach ($legacy in @('收集islo诊断.cmd', 'scripts\collect-diagnostics.ps1')) {
            try { $path = Join-Path $targetDir $legacy; if (Test-Path -LiteralPath $path -PathType Leaf) { Assert-PlainPath $path; Remove-Item -LiteralPath $path -Force } } catch { }
        }
        try { $scripts = Join-Path $targetDir 'scripts'; if ((Test-Path -LiteralPath $scripts) -and -not (Get-ChildItem -LiteralPath $scripts -Force)) { Remove-Item -LiteralPath $scripts -Force } } catch { }
    }
} catch { }
# 只清理已经确认位于专用缓存内的本次更新目录。
if ($workRoot.StartsWith($cacheRoot + '\', [StringComparison]::OrdinalIgnoreCase)) {
    try { Assert-PlainPath $workRoot; Remove-Item -LiteralPath $workRoot -Recurse -Force } catch { }
}
