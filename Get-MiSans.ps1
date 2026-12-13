$ErrorActionPreference = 'Stop'
$fonts = @{
    'MiSans-Regular.ttf' = '9C120F0A849BC0AA5048DAAE2A3C0F6EECD828B5B33FCE682A9622833F5FEEA6'
    'MiSans-Semibold.ttf' = '77C23F31AE124867778344970155A0C8D34A89897DEDAAB81AEEE82FF00A4CE6'
}
$destination = Join-Path $PSScriptRoot 'TS6-SpeakerOverlay/Resources/Fonts'
[IO.Directory]::CreateDirectory($destination) | Out-Null
$missing = @($fonts.Keys | Where-Object { !(Test-Path -LiteralPath (Join-Path $destination $_)) })
if ($missing.Count) {
    $archivePath = [IO.Path]::GetTempFileName()
    try {
        Invoke-WebRequest -Uri 'https://hyperos.mi.com/font-download/MiSans.zip' -OutFile $archivePath -TimeoutSec 240
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive = [IO.Compression.ZipFile]::OpenRead($archivePath)
        try {
            foreach ($name in $missing) {
                $entry = $archive.GetEntry("MiSans/ttf/$name")
                $stream = $entry.Open()
                try {
                    $digest = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
                } finally { $stream.Dispose() }
                if ($digest -ne $fonts[$name]) { throw "Unexpected MiSans download: $name" }
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $destination $name))
            }
        } finally { $archive.Dispose() }
    } finally { Remove-Item -LiteralPath $archivePath }
}
foreach ($name in $fonts.Keys) {
    $hash = (Get-FileHash -LiteralPath (Join-Path $destination $name) -Algorithm SHA256).Hash
    if ($hash -ne $fonts[$name]) { throw "Unexpected local font: $name" }
}
