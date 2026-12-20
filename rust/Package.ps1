$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
if(Test-Path .tools/cargo/bin/cargo.exe){. ./env.ps1}
./Get-MiSans.ps1
cargo fmt --check
if($LASTEXITCODE){throw 'format'}
cargo test --release --locked
if($LASTEXITCODE){throw 'tests'}
cargo build --release --locked
if($LASTEXITCODE){throw 'build'}
[void][IO.Directory]::CreateDirectory("$PSScriptRoot/dist/v2.0.1/fonts")
Copy-Item dist/fonts/*.ttf dist/v2.0.1/fonts/
Copy-Item target/release/TS6-SpeakerOverlay.exe dist/v2.0.1/
$exe=Get-Item dist/v2.0.1/TS6-SpeakerOverlay.exe
if($exe.VersionInfo.FileVersion -ne '2.0.1.0'){throw 'File version'}
$exe|Select-Object Name,Length
Compress-Archive -Path $exe.FullName,dist/v2.0.1/fonts -DestinationPath dist/v2.0.1/TS6-SpeakerOverlay-v2.0.1.zip -Force
Get-FileHash $exe.FullName,dist/v2.0.1/TS6-SpeakerOverlay-v2.0.1.zip|Format-List
