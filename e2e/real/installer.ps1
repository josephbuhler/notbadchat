# Tests the Windows installer the way people and the updater use it. Needs old.exe (the newest release) and new.exe.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class W {
  public delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, Each f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, int[] r);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  public static string Text(IntPtr h) { var s = new StringBuilder(500); GetWindowTextW(h, s, 500); return s.ToString(); }
  public static IntPtr Find(string title) { IntPtr r = IntPtr.Zero; EnumWindows((h, l) => { if (IsWindowVisible(h) && Text(h).StartsWith(title)) { r = h; return false; } return true; }, IntPtr.Zero); return r; }
  public static string All(IntPtr p) { var s = new StringBuilder(); EnumChildWindows(p, (h, l) => { if (IsWindowVisible(h) && Text(h) != "") s.Append(Text(h).Replace("\r\n", " ")).Append(" | "); return true; }, IntPtr.Zero); return s.ToString(); }
  public static void Point(IntPtr h) { var r = new int[4]; GetWindowRect(h, r); SetCursorPos((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); }
  public static void Press() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
'@
$shots = New-Item -ItemType Directory -Force shots
$app = "$env:LOCALAPPDATA\NotBadChat"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\NotBadChat'
$title = 'NotBadChat Setup'
$n = 0
function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
  $script:n++
  $i.Save("$shots\{0:d2}-$name.png" -f $n)
  $i.Save("$shots\{0:d2}-$name.jpg" -f $n, [System.Drawing.Imaging.ImageFormat]::Jpeg)
}
function Check($what, $ok) { if (-not $ok) { Shot 'failed'; throw "FAILED: $what" }; Write-Host "ok  $what" }
function Until($what, $seconds, $test) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $test) { Write-Host ("ok  {0} ({1:n1} s)" -f $what, $t.Elapsed.TotalSeconds); return }; Start-Sleep -Milliseconds 50 }
  Shot 'failed'; throw "FAILED: $what, not after $seconds s"
}
function Window { [W]::Find($title) }
function Says($words) { $h = Window; $h -ne [IntPtr]::Zero -and [W]::All($h).Contains($words) }
function Running { [bool](Get-Process notbadchat-app -ErrorAction SilentlyContinue) }
function Stop-App { Get-Process notbadchat-app -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
function Version { (Get-ItemProperty $key -ErrorAction SilentlyContinue).DisplayVersion }
function Click-Button { [W]::PostMessageW([W]::GetDlgItem((Window), 1), 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }

# GitHub's ARM machine starts with Windows' own welcome screens over everything. Without them gone, the mouse can't be tested.
Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost*, SystemSettings -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep 2

Write-Host '--- First install, by hand'
$p = Start-Process ./new.exe -PassThru
Until 'the window opens' 30 { Says 'Install' }
[W]::SetForegroundWindow((Window)) | Out-Null; Start-Sleep 1; Write-Host ([W]::All((Window))); Shot 'install'
[W]::Point([W]::GetDlgItem((Window), 1)); Start-Sleep -Milliseconds 300; Shot 'install-hover'
[W]::Press(); Start-Sleep -Milliseconds 150
if ([W]::GetDlgItem((Window), 1) -ne [IntPtr]::Zero -and (Says 'Install')) { Write-Host '??  the mouse did not reach the button, so pressing it by message'; Click-Button }
Until 'it is installing' 10 { Says 'Hang on.' }
Shot 'installing'; Start-Sleep -Milliseconds 300; Shot 'installing'
Until 'it is ready' 120 { Says 'Not bad.' }
Start-Sleep -Milliseconds 300; Write-Host ([W]::All((Window))); Shot 'ready'
Check 'version 9.9.9 is registered' ((Version) -eq '9.9.9')
Check 'the Start menu has it' (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\NotBadChat.lnk")
Check 'the desktop has it' (Test-Path "$([Environment]::GetFolderPath('Desktop'))\NotBadChat.lnk")
Click-Button
Until 'the button opens the app' 20 { Running }
Until 'the installer closes' 20 { $p.HasExited }
Check "it ends well ($($p.ExitCode))" ($p.ExitCode -eq 0)
Start-Sleep 15; Shot 'app'

Write-Host '--- Again over itself, then close the last page with X'
$p = Start-Process ./new.exe -PassThru
Until 'it offers to reinstall' 30 { Says 'Reinstall' }
Shot 'reinstall'
[W]::SetForegroundWindow((Window)) | Out-Null; Start-Sleep -Milliseconds 300
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep -Milliseconds 300
if (Says 'Reinstall') { Write-Host '??  Enter did not reach the window, so pressing the button by message'; Click-Button } else { Write-Host 'ok  Enter presses the button' }
Until 'it is ready' 120 { Says 'Not bad.' }
Check 'the open app was closed' (-not (Running))
[W]::PostMessageW((Window), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Until 'X closes it' 10 { $p.HasExited }
Start-Sleep 2; Check 'X does not open the app' (-not (Running))
Check "it ends well ($($p.ExitCode))" ($p.ExitCode -eq 0)

Write-Host '--- Uninstall, silently'
Start-Process "$app\uninstall.exe" -ArgumentList '/S' -Wait; Start-Sleep 4
Check 'the app is gone' (-not (Test-Path "$app\notbadchat-app.exe"))
Check 'the version is gone' (-not (Version))

Write-Host '--- Over the released version, by hand, with the app open'
Start-Process ./old.exe -ArgumentList '/S' -Wait
$oldVersion = Version; Check "the released version is in ($oldVersion)" ($oldVersion -and $oldVersion -ne '9.9.9')
Set-Content "$app\keep-me.txt" 'a message'
Start-Process "$app\notbadchat-app.exe"; Start-Sleep 6; Check 'it runs' (Running)
$data = (Get-ChildItem $app -Recurse -File | Where-Object Extension -ne '.exe').Count
$p = Start-Process ./new.exe -PassThru
Until 'it offers the update' 30 { Says "Version $oldVersion becomes 9.9.9" }
[W]::SetForegroundWindow((Window)) | Out-Null; Start-Sleep -Milliseconds 500; Shot 'update'
Click-Button
Until 'it is ready' 120 { Says 'Not bad.' }
Check 'the new version is registered' ((Version) -eq '9.9.9')
Check "the data is still there ($data files)" ((Get-Content "$app\keep-me.txt") -eq 'a message')
Click-Button; Until 'the app opens' 20 { Running }
Stop-App

Write-Host '--- The updater: /P /R /UPDATE, with the app open'
Start-Process ./old.exe -ArgumentList '/S' -Wait; Check 'back on the released version' ((Version) -eq $oldVersion)
Remove-Item "$([Environment]::GetFolderPath('Desktop'))\NotBadChat.lnk" -ErrorAction SilentlyContinue
Start-Process "$app\notbadchat-app.exe"; Start-Sleep 6; $before = (Get-Process notbadchat-app).Id
$t = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process ./new.exe -ArgumentList '/P', '/R', '/UPDATE', '/ARGS' -PassThru
Until 'it says so' 30 { Says 'Updating.' }
Shot 'updating'
Until 'it closes by itself' 60 { $p.HasExited }
Write-Host ("the update took {0:n1} s" -f $t.Elapsed.TotalSeconds)
Until 'the app is open again' 20 { (Running) -and (Get-Process notbadchat-app).Id -ne $before }
Check 'the new version is registered' ((Version) -eq '9.9.9')
Check 'the data is still there' ((Get-Content "$app\keep-me.txt") -eq 'a message')
Check 'a deleted desktop shortcut stays deleted' (-not (Test-Path "$([Environment]::GetFolderPath('Desktop'))\NotBadChat.lnk"))
Stop-App

Write-Host '--- Silent'
Start-Process ./old.exe -ArgumentList '/S' -Wait
$p = Start-Process ./new.exe -ArgumentList '/S' -PassThru; $seen = $false
while (-not $p.HasExited) { if ((Window) -ne [IntPtr]::Zero) { $seen = $true }; Start-Sleep -Milliseconds 20 }
Check 'no window showed' (-not $seen)
Check 'the new version is registered' ((Version) -eq '9.9.9')

Write-Host '--- A file it cannot replace'
$lock = [IO.File]::Open("$app\notbadchat.exe", 'Open', 'Read', 'None')
$p = Start-Process ./new.exe -PassThru
Until 'the window opens' 30 { Says 'Reinstall' }
Click-Button
Until 'it says that it failed' 20 { Says 'Okay, bad.' }
Write-Host ([W]::All((Window))); Shot 'failed-page'
$lock.Close()
[W]::PostMessageW((Window), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Until 'X closes it' 10 { $p.HasExited }

Write-Host '--- A file that is held for a moment only, during an update'
$lock = [IO.File]::Open("$app\notbadchat.exe", 'Open', 'Read', 'None')
$p = Start-Process ./new.exe -ArgumentList '/P', '/R', '/UPDATE' -PassThru
Start-Sleep 5; Check 'it waits' (-not $p.HasExited); $lock.Close()
Until 'then it finishes' 15 { $p.HasExited }
Until 'the app is open again' 20 { Running }; Stop-App

Write-Host '--- Silent, and it cannot replace a file'
$lock = [IO.File]::Open("$app\notbadchat.exe", 'Open', 'Read', 'None')
$p = Start-Process ./new.exe -ArgumentList '/S' -PassThru -Wait; $lock.Close()
Check "it ends with an error ($($p.ExitCode))" ($p.ExitCode -ne 0)

Write-Host '--- Windows Defender'
$scan = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
if (Test-Path $scan) { & $scan -Scan -ScanType 3 -File (Resolve-Path ./new.exe).Path -DisableRemediation; Write-Host "Defender's answer: $LASTEXITCODE (0 is clean)" }
exit 0
