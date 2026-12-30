# Drags the right side of the window outwards, and looks for anything behind the page that shows through: in a chat, then in a call.
param($App)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class V {
  public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hh, bool p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint f);
}
'@ -ReferencedAssemblies System.Drawing.Primitives, System.Runtime.InteropServices
[void][V]::SetProcessDPIAware()
function Shot($name, $b) {
  $m = [IO.MemoryStream]::new(); $b.Save($m, [Drawing.Imaging.ImageFormat]::Jpeg)
  "SHOT-BEGIN $name"; [Convert]::ToBase64String($m.ToArray()) -split '(.{200})' | Where-Object { $_ }; 'SHOT-END'
}
# Only a strip, because a whole screen takes too long to catch what shows for a moment.
function Strip($y) { $b = [Drawing.Bitmap]::new(640, 40); $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(384, $y - 20, 0, 0, $b.Size); $g.Dispose(); $b }
function Grab { $b = [Drawing.Bitmap]::new(1024, 700); $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose(); $b }
Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize AppsUseLightTheme 0
$dir = $env:NOTBADCHAT_DIR
$friend = Start-Process node -ArgumentList 'e2e/real/friend.mjs', $env:SELFTEST_LOG, $env:RUNNER_TEMP -RedirectStandardOutput "$env:RUNNER_TEMP\friend.log" -RedirectStandardError "$env:RUNNER_TEMP\friend.err" -PassThru
# One plain color behind everything, so the desktop is never taken for the window.
$back = [Windows.Forms.Form]@{ FormBorderStyle = 'None'; BackColor = 'Magenta'; WindowState = 'Maximized'; ShowInTaskbar = $false; TopMost = $true }
$back.Show(); [Windows.Forms.Application]::DoEvents()
$p = Start-Process $App -PassThru
foreach ($n in 1..120) { Start-Sleep 1; $p.Refresh(); if ($p.MainWindowHandle -ne 0 -and (Select-String "$env:RUNNER_TEMP\friend.log" -Pattern '^ONLINE' -Quiet)) { break } }
Get-Content $env:SELFTEST_LOG, "$env:RUNNER_TEMP\friend.log", "$env:RUNNER_TEMP\friend.err"
$h = $p.MainWindowHandle
[void][V]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 3)
Start-Sleep 3
$failed = 0
function Try-Resize($name, $fromTop, $fromBottom) {
  $bad = 0; $all = 0; $most = 0; $worst = $null
  foreach ($round in 1..6) {
    [void][V]::MoveWindow($h, 10, 40, 660, 560, $true); [void][V]::SetForegroundWindow($h); Start-Sleep 1
    $r = [V+R]::new(); [void][V]::GetWindowRect($h, [ref]$r)
    if ($round -eq 1) { $b = Grab; Shot "$name-still" $b; $b.Dispose() }
    $y = if ($fromTop) { $r.T + $fromTop } else { $r.B - $fromBottom }
    $strips = [Collections.Generic.List[Drawing.Bitmap]]::new()
    $x = $r.Rt - 1; [void][V]::SetCursorPos($x, 300); Start-Sleep -Milliseconds 200
    [V]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 100
    foreach ($i in 1..12) {
      $x += 27; [void][V]::SetCursorPos($x, 300)
      foreach ($k in 1..4) { $strips.Add((Strip $y)) }
    }
    [V]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 300
    # Looked at only now, so that the drag itself is quick.
    foreach ($b in $strips) {
        $all++; $n = 0
        foreach ($q in 0..639) { $c = $b.GetPixel($q, 20); $hi = [Math]::Max($c.R, [Math]::Max($c.G, $c.B)); $lo = [Math]::Min($c.R, [Math]::Min($c.G, $c.B)); if ($hi -le 8 -or $lo -ge 246) { $n++ } }
        if ($n -gt 4) { $bad++ }
        if ($n -gt $most) { $most = $n; if ($worst) { $worst.Dispose() }; $worst = $b } else { $b.Dispose() }
    }
  }
  $r2 = [V+R]::new(); [void][V]::GetWindowRect($h, [ref]$r2)
  "$(if ($bad) { 'FAIL' } else { 'ok  ' }) $name`: black or white behind the page in $bad of $all pictures, at most $most px wide (window $($r.Rt - $r.L) to $($r2.Rt - $r2.L) px)"
  if ($worst) { Shot "$name-worst" $worst }
  if ($bad -or $r2.Rt -le $r.Rt) { $script:failed++ }
}
Try-Resize 'chat' 188 0
New-Item "$env:RUNNER_TEMP\ring" | Out-Null; Start-Sleep 4
Try-Resize 'call' 0 30
Stop-Process -Id $p.Id -Force; Stop-Process -Id $friend.Id -Force
if ($failed) { exit 1 }
