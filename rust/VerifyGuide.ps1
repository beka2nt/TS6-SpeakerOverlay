# Run in a new PowerShell 7.4+ session in an interactive Windows desktop.
$root = $PSScriptRoot
Set-Location -LiteralPath $root
[void][IO.Directory]::CreateDirectory("$root\target\verification")
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class OverlayProbe {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string cls,string name);
 [DllImport("user32.dll")]public static extern int GetWindowThreadProcessId(IntPtr h,out int id);
 [DllImport("user32.dll")]public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr h,[Out]int[] rect);
 [DllImport("user32.dll")]public static extern IntPtr GetDC(IntPtr h);
 [DllImport("user32.dll")]public static extern int ReleaseDC(IntPtr h,IntPtr dc);
 [DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,int m,int a,int b);
 [DllImport("gdi32.dll")]public static extern bool BitBlt(IntPtr dst,int x,int y,int w,int h,IntPtr src,int a,int b,int rop);
}
"@

if([OverlayProbe]::FindWindowEx(0,0,'TS6RustOverlay','TS6 Speaker Overlay 2.0.0 test') -ne [intptr]::Zero){throw "Close the existing sandbox test instance first"}
$exe=(Resolve-Path dist/illustrated/TS6-SpeakerOverlay.exe).Path
(Get-Item $exe).VersionInfo.FileVersion
(Get-Item $exe).Length

$env:LOCALAPPDATA=Join-Path $root ("target/verification/first-"+[guid]::NewGuid())
function Get-GuideWindow{
 $ptr=[intptr]::Zero
 do{
 $ptr=[OverlayProbe]::FindWindowEx(0,$ptr,'TS6RustSettings','设置')
 if($ptr -eq [intptr]::Zero){return $ptr}
 $who=0;[void][OverlayProbe]::GetWindowThreadProcessId($ptr,[ref]$who)
 }while($who -ne $proc.Id)
 return $ptr
}
foreach($pass in 1..2){
$proc=[Diagnostics.Process]::Start($exe,'--sandbox --demo --test-first-run')
Start-Sleep -Milliseconds 950
$hw=[OverlayProbe]::FindWindowEx(0,0,'TS6RustOverlay','TS6 Speaker Overlay 2.0.0 test')
$owner=0;[void][OverlayProbe]::GetWindowThreadProcessId($hw,[ref]$owner)
if($owner -ne $proc.Id){throw 'wrong pid'}
try{
$win=Get-GuideWindow
if($pass -eq 2){
 if($win -ne [intptr]::Zero){throw 'repeated'}
 [void][OverlayProbe]::PostMessage($hw,32770,1,515)
 Start-Sleep -Milliseconds 600
 $win=Get-GuideWindow
}
if($win -eq [intptr]::Zero){throw 'missing'}
$sz=[int[]]::new(4);[void][OverlayProbe]::GetClientRect($win,$sz)
function Invoke-SettingClick([int]$x,[int]$y){
 $xy=[int]($x*$sz[2]/960)+65536*[int]($y*$sz[3]/720)
 [void][OverlayProbe]::PostMessage($win,513,1,$xy)
 [void][OverlayProbe]::PostMessage($win,514,0,$xy)
 Start-Sleep -Milliseconds 120
}

if($pass -eq 2){Invoke-SettingClick 70 326;Start-Sleep -Milliseconds 300;Invoke-SettingClick 300 210}
$n="guide$pass"
Start-Sleep -Milliseconds 400
 $rc=[int[]]::new(4)
 [void][OverlayProbe]::GetClientRect($win,$rc)
 $bmp=[Drawing.Bitmap]::new($rc[2],$rc[3])
 $g=[Drawing.Graphics]::FromImage($bmp)
 $dc=$g.GetHdc()
 $src=[OverlayProbe]::GetDC($win)
 [void][OverlayProbe]::BitBlt($dc,0,0,$rc[2],$rc[3],$src,0,0,0xCC0020)
 [void][OverlayProbe]::ReleaseDC($win,$src)
 $g.ReleaseHdc($dc)
 $bmp.Save("$root\target\verification\page$n.png")
 $g.Dispose()
 $bmp.Dispose()
if($pass -eq 1){Invoke-SettingClick 805 640;Invoke-SettingClick 300 640;foreach($step in 1..5){Invoke-SettingClick 805 640;Start-Sleep -Milliseconds 180}}else{Invoke-SettingClick 800 50}
if((Get-GuideWindow) -ne [intptr]::Zero){throw "close failed $pass"}
"passed $pass"
}finally{[void][OverlayProbe]::PostMessage($hw,16,0,0);[void]$proc.WaitForExit(2500)}
}
