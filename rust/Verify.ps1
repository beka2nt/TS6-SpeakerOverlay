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
foreach($i in 1..5){
 $sw=[Diagnostics.Stopwatch]::StartNew()
 $proc=[Diagnostics.Process]::Start($exe,"--demo --sandbox")
 try{
 $hw=[intptr]::Zero
 do{
 $hw=[OverlayProbe]::FindWindowEx(0,$hw,'TS6RustOverlay','TS6 Speaker Overlay 2.0.0 test')
 if($hw -ne [intptr]::Zero){
 $owner=0
 [void][OverlayProbe]::GetWindowThreadProcessId($hw,[ref]$owner)
 if($owner -eq $proc.Id -and [OverlayProbe]::IsWindowVisible($hw)){break}
 }else{[Threading.Thread]::Sleep(2)}
 if($proc.HasExited -or $sw.ElapsedMilliseconds -gt 5000){throw "No visible window $($proc.HasExited) $($proc.ExitCode) $($proc.MainWindowHandle)"}
 }while($true)
 $elapsed=$sw.ElapsedMilliseconds
 Start-Sleep -Milliseconds 150
 $proc.Refresh()
 "visible ${elapsed}ms, working set $([math]::Round($proc.WorkingSet64/1MB,2)) MiB"
 if($i -eq 5){
 $cpu=$proc.TotalProcessorTime
 Start-Sleep -Seconds 6
 $proc.Refresh()
 "CPU time over 6 seconds $($proc.TotalProcessorTime.Subtract($cpu).TotalMilliseconds)ms, working set $($proc.WorkingSet64)"
 }
 }finally{
 if($hw -ne [intptr]::Zero -and $owner -eq $proc.Id){[void][OverlayProbe]::PostMessage($hw,16,0,0)}
 if(!$proc.WaitForExit(2500)){$proc.Kill();throw "Test instance did not close"}
 }
}

$exe=(Resolve-Path dist/illustrated/TS6-SpeakerOverlay.exe).Path
(Get-Item $exe).VersionInfo.FileVersion
(Get-Item $exe).Length
foreach($i in 5..5){
 $sw=[Diagnostics.Stopwatch]::StartNew()
 $proc=[Diagnostics.Process]::Start($exe,"--demo --sandbox")
 try{
 $hw=[intptr]::Zero
 do{
 $hw=[OverlayProbe]::FindWindowEx(0,$hw,'TS6RustOverlay','TS6 Speaker Overlay 2.0.0 test')
 if($hw -ne [intptr]::Zero){
 $owner=0
 [void][OverlayProbe]::GetWindowThreadProcessId($hw,[ref]$owner)
 if($owner -eq $proc.Id -and [OverlayProbe]::IsWindowVisible($hw)){break}
 }else{[Threading.Thread]::Sleep(2)}
 if($proc.HasExited -or $sw.ElapsedMilliseconds -gt 5000){throw "No visible window $($proc.HasExited) $($proc.ExitCode) $($proc.MainWindowHandle)"}
 }while($true)
 $elapsed=$sw.ElapsedMilliseconds
 Start-Sleep -Milliseconds 150
 $proc.Refresh()
 "visible ${elapsed}ms, working set $([math]::Round($proc.WorkingSet64/1MB,2)) MiB"
 if($i -eq 5){
foreach($i in 1..3){[void][OverlayProbe]::PostMessage($hw,32770,1,515);Start-Sleep -Milliseconds 200}
Start-Sleep -Milliseconds 300
$win=[OverlayProbe]::FindWindowEx(0,0,'TS6RustSettings','设置')
if($win -eq [intptr]::Zero){throw 'Settings missing'}
$who=0;[void][OverlayProbe]::GetWindowThreadProcessId($win,[ref]$who);if($who -ne $proc.Id){throw 'unexpected pid'}
$second=[OverlayProbe]::FindWindowEx(0,$win,'TS6RustSettings','设置')
"Win $win Second $second"
if($second -ne [intptr]::Zero){$who=0;[void][OverlayProbe]::GetWindowThreadProcessId($second,[ref]$who); if($who -eq $proc.Id){throw "duplicate window"}}
$sz=[int[]]::new(4);[void][OverlayProbe]::GetClientRect($win,$sz)
function Invoke-SettingClick([int]$x,[int]$y){
 $xy=[int]($x*$sz[2]/960)+65536*[int]($y*$sz[3]/720)
 [void][OverlayProbe]::PostMessage($win,513,1,$xy)
 [void][OverlayProbe]::PostMessage($win,514,0,$xy)
 Start-Sleep -Milliseconds 120
}
foreach($n in 0..6){
 if($n -eq 5){Invoke-SettingClick 70 274;Invoke-SettingClick 300 137}
 if($n -eq 6){Invoke-SettingClick 70 274;Invoke-SettingClick 510 137}
 Invoke-SettingClick 70 (118+($n%5)*52)
 Start-Sleep -Milliseconds 210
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

}
foreach($index in @(1,2,3,4,5,6,0)){
 Invoke-SettingClick 90 601
 Invoke-SettingClick 380 (164+40*$index)
 if($proc.HasExited){throw "language $index failed"}
}
Invoke-SettingClick 70 274;Invoke-SettingClick 770 137
Invoke-SettingClick 65 118
Invoke-SettingClick 395 132
Invoke-SettingClick 335 181
Invoke-SettingClick 764 470
Start-Sleep -Milliseconds 600
$config=Get-Content "$env:LOCALAPPDATA\TS6-SpeakerOverlay-Rust-Test\settings.json" -Raw|ConvertFrom-Json
$config|Select-Object AvatarDisplayMode,HorizontalAvatarOnly,PositionPreset,Language|Format-List
if($config.PositionPreset -ne 3 -or $config.AvatarDisplayMode -ne 3 -or !$config.HorizontalAvatarOnly -or $config.Language -ne 'zh-CN'){throw 'failed settings check'}
$proc.Refresh()
"settings memory $($proc.WorkingSet64)"
[void][OverlayProbe]::PostMessage($win,16,0,0)
}
 }finally{
 if($hw -ne [intptr]::Zero -and $owner -eq $proc.Id){[void][OverlayProbe]::PostMessage($hw,16,0,0)}
 if(!$proc.WaitForExit(2500)){$proc.Kill();throw "Test instance did not close"}
 }
}

$exe=(Resolve-Path dist/illustrated/TS6-SpeakerOverlay.exe).Path
(Get-Item $exe).VersionInfo.FileVersion
(Get-Item $exe).Length
$listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
$listener.Start()
$port=$listener.LocalEndpoint.Port
foreach($i in 5..5){
 $sw=[Diagnostics.Stopwatch]::StartNew()
 $proc=[Diagnostics.Process]::Start($exe,"--port $port --sandbox --capture --settings")
 try{
 $hw=[intptr]::Zero
 do{
 $hw=[OverlayProbe]::FindWindowEx(0,$hw,'TS6RustOverlay','TS6 Speaker Overlay 2.0.0 test')
 if($hw -ne [intptr]::Zero){
 $owner=0
 [void][OverlayProbe]::GetWindowThreadProcessId($hw,[ref]$owner)
 if($owner -eq $proc.Id -and [OverlayProbe]::IsWindowVisible($hw)){break}
 }else{[Threading.Thread]::Sleep(2)}
 if($proc.HasExited -or $sw.ElapsedMilliseconds -gt 5000){throw "No visible window $($proc.HasExited) $($proc.ExitCode) $($proc.MainWindowHandle)"}
 }while($true)
 $elapsed=$sw.ElapsedMilliseconds
 $conn=$listener.AcceptTcpClientAsync().WaitAsync([TimeSpan]::FromSeconds(4)).Result
$stream=$conn.GetStream()
$stream.ReadTimeout=3000
$header=''
while(!$header.EndsWith("`r`n`r`n")){ $byte=$stream.ReadByte(); if($byte -lt 0 -or $header.Length -gt 8192){throw 'Handshake'}; $header+=[char]$byte }
if($header -notmatch '(?im)^Sec-WebSocket-Key: (\S+)'){throw 'handshake missing'}
$accept=[Convert]::ToBase64String([Security.Cryptography.SHA1]::HashData([Text.Encoding]::ASCII.GetBytes($Matches[1]+'258EAFA5-E914-47DA-95CA-C5AB0DC85B11')))
$resp=[Text.Encoding]::ASCII.GetBytes("HTTP/1.1 101 Switching Protocols`r`nUpgrade: websocket`r`nConnection: Upgrade`r`nSec-WebSocket-Accept: $accept`r`n`r`n")
$stream.Write($resp,0,$resp.Length)
$ws=[Net.WebSockets.WebSocket]::CreateFromStream($stream,[Net.WebSockets.WebSocketCreationOptions]@{IsServer=$true})
$buf=[byte[]]::new(4096)
$ct=[Threading.CancellationTokenSource]::new(5000)
$received=$ws.ReceiveAsync([ArraySegment[byte]]::new($buf),$ct.Token).Result
if(($received.Count -lt 1) -or (([Text.Encoding]::UTF8.GetString($buf,0,$received.Count)|ConvertFrom-Json).type -ne 'auth')){throw 'no auth'}
foreach($frame in @('{"type":"auth","payload":{"connections":[]}}','{"type":"connectStatusChanged","payload":{"connectionId":9,"status":4}}')){
$ws.SendAsync([ArraySegment[byte]]::new([Text.Encoding]::UTF8.GetBytes($frame)),[Net.WebSockets.WebSocketMessageType]::Text,$true,$ct.Token).Wait()
}
$received=$ws.ReceiveAsync([ArraySegment[byte]]::new($buf),$ct.Token).Result
if(($received.Count -lt 1) -or (([Text.Encoding]::UTF8.GetString($buf,0,$received.Count)|ConvertFrom-Json).type -ne 'auth')){throw 'no refresh'}
'refreshed after joining server'
foreach($frame in @('{"type":"auth","payload":{"connections":[{"id":9,"clientId":1,"clientInfos":[{"id":1,"channelId":10,"properties":{"nickname":"小林","outputMuted":true}},{"id":2,"channelId":10,"properties":{"nickname":"Orbit","inputMuted":true}},{"id":3,"channelId":11,"properties":{"nickname":"Hidden"}}]}]}}','{"type":"talkStatusChanged","payload":{"connectionId":9,"clientId":2,"status":1}}')){
$ws.SendAsync([ArraySegment[byte]]::new([Text.Encoding]::UTF8.GetBytes($frame)),[Net.WebSockets.WebSocketMessageType]::Text,$true,$ct.Token).Wait()
}
Start-Sleep -Milliseconds 400
 $proc.Refresh()
 "visible ${elapsed}ms, working set $([math]::Round($proc.WorkingSet64/1MB,2)) MiB"
 if($i -eq 5){
$raw=[IO.File]::ReadAllBytes("$env:LOCALAPPDATA\TS6-SpeakerOverlay-Rust-Test\overlay.bgra")
$width=[BitConverter]::ToInt32($raw,0); $height=[BitConverter]::ToInt32($raw,4)
$bmp=[Drawing.Bitmap]::new($width,$height,[Drawing.Imaging.PixelFormat]::Format32bppPArgb)
$bits=$bmp.LockBits([Drawing.Rectangle]::new(0,0,$width,$height),[Drawing.Imaging.ImageLockMode]::WriteOnly,[Drawing.Imaging.PixelFormat]::Format32bppPArgb)
[Runtime.InteropServices.Marshal]::Copy($raw,8,$bits.Scan0,$raw.Length-8)
$bmp.UnlockBits($bits)
$bmp.Save("$root\target\verification\live2.png",[Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
$win=[OverlayProbe]::FindWindowEx(0,0,'TS6RustSettings','设置')
if($win -eq [intptr]::Zero){throw 'Settings missing'}
$who=0;[void][OverlayProbe]::GetWindowThreadProcessId($win,[ref]$who);if($who -ne $proc.Id){throw 'unexpected pid'}
$second=[OverlayProbe]::FindWindowEx(0,$win,'TS6RustSettings','设置')
"Win $win Second $second"
if($second -ne [intptr]::Zero){$who=0;[void][OverlayProbe]::GetWindowThreadProcessId($second,[ref]$who); if($who -eq $proc.Id){throw "duplicate window"}}
$sz=[int[]]::new(4);[void][OverlayProbe]::GetClientRect($win,$sz)
function Read-TestOverlay {
 Start-Sleep -Milliseconds 420
 $data=[IO.File]::ReadAllBytes("$env:LOCALAPPDATA\TS6-SpeakerOverlay-Rust-Test\overlay.bgra")
 $width=[BitConverter]::ToInt32($data,0)
 $bg=[BitConverter]::ToUInt32($data,8+4*(6*$width+64))
 "background $($bg.ToString('X8'))"
 return ,$data
}
[void][OverlayProbe]::PostMessage($hw,786,1,0)
Start-Sleep -Milliseconds 250
Invoke-SettingClick 428 315
Invoke-SettingClick 223 387
$sample=Read-TestOverlay; $sample[0]; $b=$sample[1]
if($b[11+4*(6*$width+64)] -ne 0){throw 'transparent fail'}
Invoke-SettingClick 672 387
$sample=Read-TestOverlay; $sample[0]; $b=$sample[1]
if([BitConverter]::ToUInt32($b,8+4*(6*$width+64)) -ne 4278190080){throw 'opaque fail'}
Invoke-SettingClick 634 185
$frame='{"type":"talkStatusChanged","payload":{"connectionId":9,"clientId":2,"status":0}}'
$ws.SendAsync([ArraySegment[byte]]::new([Text.Encoding]::UTF8.GetBytes($frame)),[Net.WebSockets.WebSocketMessageType]::Text,$true,[Threading.CancellationToken]::None).Wait()
$sample=Read-TestOverlay;$sample[0];$b=$sample[1]
if($b[11+4*(20*$width+44)] -ne 255 -or $b[11+4*(6*$width+260)] -ne 0){throw 'idle pill missing'}
'Idle indicator visible'
Invoke-SettingClick 634 228
$sample=Read-TestOverlay;$b=$sample[1]
if([Array]::FindIndex([byte[]]$b,8,[Predicate[byte]]{param($v) $v -ne 0}) -ge 0){throw 'not hidden'}
'Hide on idle works'
$frame='{"type":"talkStatusChanged","payload":{"connectionId":9,"clientId":2,"status":1}}'
$ws.SendAsync([ArraySegment[byte]]::new([Text.Encoding]::UTF8.GetBytes($frame)),[Net.WebSockets.WebSocketMessageType]::Text,$true,[Threading.CancellationToken]::None).Wait()
$sample=Read-TestOverlay;$b=$sample[1]
if($b[11+4*(6*$width+79)] -ne 255){throw 'speaker not restored'}
'Speaker restored'

$frame='{"type":"connectStatusChanged","payload":{"connectionId":9,"status":4}}'
$ws.SendAsync([ArraySegment[byte]]::new([Text.Encoding]::UTF8.GetBytes($frame)),[Net.WebSockets.WebSocketMessageType]::Text,$true,[Threading.CancellationToken]::None).Wait()
$ct=[Threading.CancellationTokenSource]::new(3000)
if(!$ws.ReceiveAsync([ArraySegment[byte]]::new($buf),$ct.Token).Result.Count){throw 'No refresh'}
Start-Sleep -Milliseconds 6900
if($conn.Client.Poll(1000,[Net.Sockets.SelectMode]::SelectRead) -and !$conn.Client.Available){throw 'Unexpected timeout disconnect'}
'Socket preserved beyond 6s'
 $cpu=$proc.TotalProcessorTime
 Start-Sleep -Seconds 1
 $proc.Refresh()
 "CPU time over 1 seconds $($proc.TotalProcessorTime.Subtract($cpu).TotalMilliseconds)ms, working set $($proc.WorkingSet64)"
 }
 }finally{
 $listener.Stop()
 if($hw -ne [intptr]::Zero -and $owner -eq $proc.Id){[void][OverlayProbe]::PostMessage($hw,16,0,0)}
 if(!$proc.WaitForExit(2500)){$proc.Kill();throw "Test instance did not close"}
 }
}
