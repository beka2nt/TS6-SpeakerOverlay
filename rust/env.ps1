$env:CARGO_HOME = Join-Path $PSScriptRoot '.tools\cargo'
$env:RUSTUP_HOME = Join-Path $PSScriptRoot '.tools\rustup'
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
