# Builds PLF IDE, installs the Haskell formatter and creates shortcuts.
# Usage: powershell -ExecutionPolicy Bypass -File tools\plf-ide\install.ps1
param([switch]$NoShortcuts)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$OrmoluUrl = 'https://github.com/tweag/ormolu/releases/download/0.9.0.0/ormolu-x86_64-windows.zip'
$OrmoluSha256 = 'afcde0c0a9bace9c8ae9bd98d027620b2901947670dfc54f63fa44c221d5b19d'

$data = Join-Path $env:LOCALAPPDATA 'plf-ide'
$tools = Join-Path $data 'bin'
$app = Join-Path $data 'app'

foreach ($required in 'cargo', 'ghc') {
    if (-not (Get-Command $required -ErrorAction SilentlyContinue)) {
        throw "'$required' was not found on PATH. Install it first (rustup.rs / ghcup)."
    }
}
if (Get-Process plf-ide -ErrorAction SilentlyContinue) {
    throw 'Close PLF IDE before installing.'
}
New-Item -ItemType Directory -Force $tools, $app | Out-Null

if (-not (Test-Path (Join-Path $tools 'ormolu.exe'))) {
    Write-Host 'Downloading the Ormolu formatter...'
    $temp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
    New-Item -ItemType Directory $temp | Out-Null
    try {
        $zip = Join-Path $temp 'ormolu.zip'
        Invoke-WebRequest -UseBasicParsing $OrmoluUrl -OutFile $zip
        if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $OrmoluSha256) {
            throw 'The Ormolu download does not match its expected checksum.'
        }
        Expand-Archive $zip -DestinationPath $tools -Force
    }
    finally {
        Remove-Item $temp -Recurse -Force
    }
}

Write-Host 'Building PLF IDE (the first build takes several minutes)...'
Push-Location $PSScriptRoot
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
}
finally {
    Pop-Location
}

$exe = Join-Path $app 'plf-ide.exe'
Copy-Item (Join-Path $PSScriptRoot 'target\release\plf-ide.exe') $exe -Force

if (-not $NoShortcuts) {
    $shell = New-Object -ComObject WScript.Shell
    $folders = [Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs')
    foreach ($folder in $folders) {
        $link = $shell.CreateShortcut((Join-Path $folder 'PLF IDE.lnk'))
        $link.TargetPath = $exe
        $link.WorkingDirectory = $app
        $link.Save()
    }
}

Write-Host "Installed: $exe"
