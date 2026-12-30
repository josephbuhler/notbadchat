# Uses the real mouse on the app's own title bar in Windows, and checks what the window does.
param($App)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hh, bool p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(System.Drawing.Point p);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@ -ReferencedAssemblies System.Drawing.Primitives, System.Runtime.InteropServices
[void][W]::SetProcessDPIAware()
$failed = 0
function Check($what, $ok, $more = '') { "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $what $more"; if (-not $ok) { $script:failed++ } }
function Shot($name) {
  $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = [Drawing.Bitmap]::new($s.Width, $s.Height)
  [Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size)
  $m = [IO.MemoryStream]::new(); $b.Save($m, [Drawing.Imaging.ImageFormat]::Jpeg)
  "SHOT-BEGIN $name"; [Convert]::ToBase64String($m.ToArray()) -split '(.{200})' | Where-Object { $_ }; 'SHOT-END'
}
function Rect { $r = [W+R]::new(); [void][W]::GetWindowRect($h, [ref]$r); $r }
function Text($r) { "$($r.L),$($r.T) $($r.Rt - $r.L)x$($r.B - $r.T)" }
function Point($x, $y) { [void][W]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 120 }
function Down { [W]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 60 }
function Up { [W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 60 }
function Click($x, $y) { Point $x $y; Down; Up; Start-Sleep -Milliseconds 700 }
function Drag($x, $y, $dx, $dy) { Point $x $y; Down; foreach ($i in 1..10) { [W]::mouse_event(1, $dx / 10, $dy / 10, 0, 0); Start-Sleep -Milliseconds 40 }; [void][W]::SetCursorPos($x + $dx, $y + $dy); Start-Sleep -Milliseconds 200; Up; Start-Sleep -Milliseconds 500 }
# Anything else that came to the front, such as a message from the test machine, is put away first.
function Reset { $f = [W]::GetForegroundWindow(); if ($f -ne $h) { [void][W]::ShowWindow($f, 6) }; [void][W]::ShowWindow($h, 9); [void][W]::MoveWindow($h, 120, 60, 760, 560, $true); [void][W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 700 }

$p = Start-Process $App -PassThru
foreach ($n in 1..60) { Start-Sleep 1; $p.Refresh(); if ($p.MainWindowHandle -ne 0 -and (Test-Path $env:SELFTEST_LOG) -and (Select-String $env:SELFTEST_LOG -Pattern '^LINK')) { break } }
$h = $p.MainWindowHandle
"Screen $([Windows.Forms.Screen]::PrimaryScreen.Bounds)"
# A new test machine first asks about privacy, on top of everything. Next and Accept are in the same place.
foreach ($n in 1..4) { Reset; if ([W]::GetForegroundWindow() -eq $h) { break }; Click 867 657; Start-Sleep 4 }
Reset; Shot 'win-1-app'

$a = Rect; Drag ($a.L + 300) ($a.T + 20) 60 40; $b = Rect
Check 'dragging the bar moves the window' ($b.L - $a.L -eq 60 -and $b.T - $a.T -eq 40) "$(Text $a) to $(Text $b)"
Reset; $a = Rect; Point ($a.L + 300) ($a.T + 20); Down; Up; Down; Up; Start-Sleep 1
Check 'double-click fills the screen' ([W]::IsZoomed($h)) (Text (Rect)); Shot 'win-2-full'
$z = Rect; Point 300 20; Down; Up; Down; Up; Start-Sleep 1
Check 'double-click goes back' (-not [W]::IsZoomed($h)) (Text (Rect))

Reset; $a = Rect; $mx = $a.Rt - 69; $my = $a.T + 20
Point ($mx - 100) ($my + 200); Point $mx $my
$t = [W]::WindowFromPoint([Drawing.Point]::new($mx, $my))
$hit = [W]::SendMessage($t, 0x84, 0, [IntPtr](($my -shl 16) -bor $mx))
Check 'Windows sees a maximize button' ($hit -eq 9) $hit
foreach ($i in 1..6) { [W]::mouse_event(1, ($i % 2) * 2 - 1, 0, 0, 0); Start-Sleep -Milliseconds 300 }; Start-Sleep 1; Shot 'win-3-snap-layouts'
Reset; Click $mx $my; Check 'Maximize works' ([W]::IsZoomed($h)); Shot 'win-4-restore-button'
$z = Rect; $w = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea; Click ($w.Right - 69) 20
Check 'Restore works' (-not [W]::IsZoomed($h))

foreach ($e in @(@('right', 1, 0.5, 40, 0), @('bottom', 0.5, 1, 0, 40), @('left', 0, 0.5, -40, 0), @('top', 0.3, 0, 0, -30), @('corner', 1, 1, 40, 40))) {
  $done = $false
  foreach ($in in 1, 3, 5, 8, 11) {
    Reset; $a = Rect
    $x = if ($e[1] -eq 1) { $a.Rt - $in } elseif ($e[1] -eq 0) { $a.L + $in - 1 } else { $a.L + [int](($a.Rt - $a.L) * $e[1]) }
    $y = if ($e[2] -eq 1) { $a.B - $in } elseif ($e[2] -eq 0) { $a.T + $in - 1 } else { $a.T + [int](($a.B - $a.T) * $e[2]) }
    Drag $x $y $e[3] $e[4]; $b = Rect
    if (($b.Rt - $b.L) - ($a.Rt - $a.L) -eq [Math]::Abs($e[3]) -and ($b.B - $b.T) - ($a.B - $a.T) -eq [Math]::Abs($e[4])) { $done = $true; break }
  }
  Check "dragging the $($e[0]) edge resizes" $done "$in px inside, $(Text $a) to $(Text $b)"
}

Reset; $a = Rect; Point ($a.L + 300) ($a.T + 20); [W]::mouse_event(8, 0, 0, 0, 0); [W]::mouse_event(16, 0, 0, 0, 0); Start-Sleep 1; Shot 'win-5-right-click'
[Windows.Forms.SendKeys]::SendWait('{ESC}')
# Settings is the last button of the bottom row, in the 30% wide sidebar.
Reset; $a = Rect
foreach ($x in 180..300) { if ($x % 20 -eq 0) { Click ($a.L + $x) ($a.B - 36) } }; Shot 'win-6-settings'
Reset; Click $mx $my; Check 'Maximize works over an open dialog' ([W]::IsZoomed($h)); Click ($w.Right - 69) 20
Reset; Click ($a.Rt - 115) ($a.T + 20)
# A slow machine takes a moment to put the window away.
foreach ($n in 1..20) { if ([W]::IsIconic($h)) { break }; Start-Sleep -Milliseconds 200 }
Check 'Minimize works' ([W]::IsIconic($h)) "after $n looks"; Shot 'win-7-minimized'
Reset; Click ($a.Rt - 23) ($a.T + 20); $p.Refresh()
Check 'Close hides to the tray' (-not [W]::IsWindowVisible($h) -and -not $p.HasExited)
Stop-Process -Id $p.Id -Force
if ($failed) { "$failed checks failed"; exit 1 }
