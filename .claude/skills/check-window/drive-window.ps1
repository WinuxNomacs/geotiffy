# Starts the program with a file, and offers functions to press its buttons through the accessibility interface of Windows. The
# clicks are sent to the window itself, so the real mouse is left alone. Dot-sourced by the other scripts, which set $Out and
# $File, and run from the repository root.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class Shot {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint message, IntPtr w, IntPtr l);
  delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string type, string title);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint process);
  // The program that was started: a dialog of another one, which a script beside this one drives, has the same title.
  public static uint Program;
  static IntPtr Dialog(string title) { IntPtr d = IntPtr.Zero; uint of;
    while ((d = FindWindowEx(IntPtr.Zero, d, null, title)) != IntPtr.Zero) { GetWindowThreadProcessId(d, out of); if (of == Program) return d; }
    return d; }
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, P p, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint message, IntPtr w, string text);
  // Writes the name into the one field of the dialog and presses its first button.
  public static bool SaveAs(string title, string file) { IntPtr d = Dialog(title), field = IntPtr.Zero;
    if (d == IntPtr.Zero) return false;
    EnumChildWindows(d, (c, l) => { var s = new System.Text.StringBuilder(50); GetClassName(c, s, 50);
      if (s.ToString() == "Edit" && IsWindowVisible(c)) { field = c; return false; } return true; }, IntPtr.Zero);
    if (field == IntPtr.Zero) return false;
    SendMessage(field, 0xC, IntPtr.Zero, file); PostMessage(d, 0x111, (IntPtr)1, IntPtr.Zero); return true; }
  [DllImport("user32.dll")] static extern bool ScreenToClient(IntPtr h, ref Point p);
  public static Point Inside(IntPtr h, int x, int y) { var p = new Point(x, y); ScreenToClient(h, ref p); return p; }
  public static void Move(IntPtr h, int x, int y) { PostMessage(h, 0x200, IntPtr.Zero, (IntPtr)((y << 16) | x)); }
  // While the real mouse is elsewhere, Windows says right after a movement that the mouse has left the window, which ends a
  // click. So everything is sent at once.
  public static void Click(IntPtr h, int x, int y) { var at = (IntPtr)((y << 16) | x);
    Move(h, x, y); PostMessage(h, 0x201, (IntPtr)1, at); PostMessage(h, 0x202, IntPtr.Zero, at); }
  // Two clicks after one movement, for the same reason.
  public static void DoubleClick(IntPtr h, int x, int y) { var at = (IntPtr)((y << 16) | x); Move(h, x, y);
    for (int i = 0; i < 2; i++) { PostMessage(h, 0x201, (IntPtr)1, at); PostMessage(h, 0x202, IntPtr.Zero, at); } }
  // With the left button down, in steps, so that the program sees the pointer move between frames. It is pressed at once, as in Click, and
  // let go right after the last movement, to a new place: once Windows has said that the mouse left, the program no longer hears the button, and the drag never ends.
  public static void Drag(IntPtr h, int x0, int y0, int x1, int y1) {
    Move(h, x0, y0);
    PostMessage(h, 0x201, (IntPtr)1, (IntPtr)((y0 << 16) | x0)); System.Threading.Thread.Sleep(50);
    for (int i = 1; i < 20; i++) { int x = x0 + (x1 - x0) * i / 20, y = y0 + (y1 - y0) * i / 20;
      PostMessage(h, 0x200, (IntPtr)1, (IntPtr)((y << 16) | x)); System.Threading.Thread.Sleep(30); }
    PostMessage(h, 0x200, (IntPtr)1, (IntPtr)((y1 << 16) | x1)); PostMessage(h, 0x202, IntPtr.Zero, (IntPtr)((y1 << 16) | x1)); }
  // The same with the right button.
  public static void RightDrag(IntPtr h, int x0, int y0, int x1, int y1) {
    Move(h, x0, y0);
    PostMessage(h, 0x204, (IntPtr)2, (IntPtr)((y0 << 16) | x0)); System.Threading.Thread.Sleep(50);
    for (int i = 1; i < 20; i++) { int x = x0 + (x1 - x0) * i / 20, y = y0 + (y1 - y0) * i / 20;
      PostMessage(h, 0x200, (IntPtr)2, (IntPtr)((y << 16) | x)); System.Threading.Thread.Sleep(30); }
    PostMessage(h, 0x200, (IntPtr)2, (IntPtr)((y1 << 16) | x1)); PostMessage(h, 0x205, IntPtr.Zero, (IntPtr)((y1 << 16) | x1)); }
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int width, int height, uint flags);
  // Gives the window another size, in pixels, where it is.
  public static void Size(IntPtr h, int width, int height) { SetWindowPos(h, IntPtr.Zero, 0, 0, width, height, 0x16); }
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Point p);
  // Turns the wheel by notches over a place of the window: forward is positive. Windows gives the wheel the place on the screen.
  public static void Wheel(IntPtr h, int x, int y, int notches) { var p = new Point(x, y); ClientToScreen(h, ref p); Move(h, x, y);
    for (int i = 0; i < Math.Abs(notches); i++) { int delta = notches > 0 ? 120 : -120;
      PostMessage(h, 0x20A, (IntPtr)(delta << 16), (IntPtr)((p.Y << 16) | (p.X & 0xFFFF))); System.Threading.Thread.Sleep(40); } }
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint key, uint kind);
  // Windows puts the character at the end of the queue, and the program looks for it right behind the key. So the key goes up later.
  public static void Key(IntPtr h, int key) { int scan = (int)MapVirtualKey((uint)key, 0) << 16;
    PostMessage(h, 0x100, (IntPtr)key, (IntPtr)(scan | 1)); System.Threading.Thread.Sleep(60); PostMessage(h, 0x101, (IntPtr)key, (IntPtr)(scan | 1 | unchecked((int)0xC0000000))); }
  public static void Save(IntPtr h, string p) { R r; GetWindowRect(h, out r);
    using (var b = new Bitmap(r.Rt - r.L, r.B - r.T)) { using (var g = Graphics.FromImage(b)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); } b.Save(p); } }
}
'@
[Shot]::SetProcessDPIAware() | Out-Null
$A=[Windows.Automation.AutomationElement]; $T=[Windows.Automation.TreeScope]
# Settings go to $Out, never to those of the user, and start new: the steps expect the panels where they first are.
$env:GEOTIFFY_SETTINGS=Join-Path (Resolve-Path $Out) 'settings.ron'; Remove-Item $env:GEOTIFFY_SETTINGS -ErrorAction SilentlyContinue
# A script that sets $Program before this one starts another program, as upgrade.ps1 does with an earlier release.
if(-not $Program){ $Program=Join-Path $PWD 'target\release\geotiffy.exe' }
$p=Start-Process $Program -ArgumentList "`"$File`"" -PassThru; $null=$p.Handle; [Shot]::Program=$p.Id
$clock=[Diagnostics.Stopwatch]::StartNew()
while($p.MainWindowTitle -ne 'Geotiffy' -and $clock.ElapsedMilliseconds -lt 15000){Start-Sleep -Milliseconds 25;$p.Refresh()}
"window after $($clock.ElapsedMilliseconds) ms"
$h=$p.MainWindowHandle; $w=$A::FromHandle($h)
function Find($n){ $c=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$n); for($i=0;$i -lt 40;$i++){ $e=$w.FindFirst($T::Descendants,$c); if($e){return $e}; Start-Sleep -Milliseconds 100 }; throw "not found: $n" }
function Press($n){ $e=Find $n; $toggle=$null; if($e.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern,[ref]$toggle)){$toggle.Toggle()}else{$e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()}; "pressed $n"; Start-Sleep -Milliseconds 700 }
# Brings what is far down a panel into sight with the wheel. A turn of it moves a panel only a little here, and only after the
# pointer has moved, so it takes many. Ends when the panel moves no further.
function Scroll-To($n){ $still=0; $was=$null
  for($i=0;$i -lt 200 -and $still -lt 6;$i++){ $r=(Find $n).Current.BoundingRectangle; $m=(Find 'Map').Current.BoundingRectangle
    if($r.Y+$r.Height -lt $m.Y+$m.Height-10){ break }
    if($r.Y -eq $was){ $still++ }else{ $still=0 }; $was=$r.Y
    $at=[Shot]::Inside($h,[int]($r.X+60+$i%2),[int]($m.Y+$m.Height-120)); [Shot]::Wheel($h,$at.X,$at.Y,-1); Start-Sleep -Milliseconds 150 } }
# Opens a section that folds, which takes a click.
function Open-Section($n){ Scroll-To $n; ClickOn (Find $n); "opened $n" }
function ClickOn($e){ $r=$e.Current.BoundingRectangle; $at=[Shot]::Inside($h,[int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2)); Click $at.X $at.Y }
# Opens the list behind a label, and chooses from it.
function Choose($list,$entry){ $type=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::ComboBox)
  $name=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$list); $both=New-Object Windows.Automation.AndCondition($type,$name)
  $e=$w.FindFirst($T::Descendants,$both); if(-not $e){throw "no list: $list"}
  # One far down a panel is out of sight.
  $scroll=$null; if($e.TryGetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern,[ref]$scroll)){ $scroll.ScrollIntoView(); Start-Sleep -Milliseconds 500; $e=$w.FindFirst($T::Descendants,$both) }
  ClickOn $e
  [Shot]::Save($h,"$Out\list-$($entry -replace '[\\/:*?"<>|]','-').png"); $e=Find $entry
  # A long list scrolls.
  $scroll=$null; if($e.TryGetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern,[ref]$scroll)){ $scroll.ScrollIntoView(); Start-Sleep -Milliseconds 300 }
  ClickOn (Find $entry); "chose $entry" }
# Types numbers into a field, with their digits, point and minus. Sizes are in metres or feet, by the region of the system: type one that works as both.
function Enter-Number($field,$text){ $type=New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
  $name=New-Object Windows.Automation.PropertyCondition($A::NameProperty,$field); $both=New-Object Windows.Automation.AndCondition($type,$name)
  $e=$w.FindFirst($T::Descendants,$both); if(-not $e){throw "no field: $field"}; ClickOn $e
  foreach($c in $text.ToCharArray()){ [Shot]::Key($h, $(switch($c){ '.' {0xBE} '-' {0xBD} default {[int]$c} })) }; Start-Sleep -Milliseconds 500; "typed $text" }
function Click($x,$y){ [Shot]::Click($h,$x,$y); Start-Sleep -Milliseconds 700 }
function Stop-It {
  if(-not $p.HasExited){ $p.CloseMainWindow()|Out-Null }
  if(-not $p.WaitForExit(6000)){'had to be stopped';Stop-Process -Id $p.Id;$p.WaitForExit()}
  'exit code 0x{0:X}' -f $p.ExitCode
  # A step that failed, or a program that crashed, fails the script too.
  if($failed -or $p.ExitCode -ne 0){ exit 1 }
}
