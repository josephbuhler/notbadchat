# The real mouse and screen in Windows, for popup.mjs: screen.ps1 cover | click <x> <y> | shot <name>
param($Do, $A, $B)
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class S {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
}
'@
[void][S]::SetProcessDPIAware()
switch ($Do) {
  'cover' {
    # A window that was just opened comes to the front by itself.
    $p = Start-Process charmap.exe -PassThru; Start-Sleep 3; $p.Refresh(); [void][S]::SetForegroundWindow($p.MainWindowHandle); Start-Sleep 1
    $t = [Text.StringBuilder]::new(200); [void][S]::GetWindowText([S]::GetForegroundWindow(), $t, 200); "In front: $t"
  }
  'click' { [void][S]::SetCursorPos($A, $B); Start-Sleep -Milliseconds 150; [S]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 60; [S]::mouse_event(4, 0, 0, 0, 0) }
  'shot' {
    $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = [Drawing.Bitmap]::new($s.Width, $s.Height); [Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size)
    $m = [IO.MemoryStream]::new(); $b.Save($m, [Drawing.Imaging.ImageFormat]::Jpeg)
    "SHOT-BEGIN $A"; [Convert]::ToBase64String($m.ToArray()) -split '(.{200})' | Where-Object { $_ }; 'SHOT-END'
  }
}
