# Packs what `cargo build --release` made. Used by both workflows, so a test build and a release
# are packed the same way. Everything goes to installer\Output:
#   TronicPrinterUSB\                          the three programs and the licences
#   TronicPrinterUSB-<version>-portable.zip    the same folder, zipped
#   TronicPrinterUSB-Setup-<version>.exe       the installer (needs Inno Setup 6)
param(
    [ValidateSet('All', 'Folder', 'Portable', 'Installer')]
    [string]$Step = 'All'
)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $PSScriptRoot 'Output'
$folder = Join-Path $out 'TronicPrinterUSB'
$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value

if ($Step -in 'All', 'Folder') {
    New-Item -ItemType Directory -Force $folder | Out-Null
    foreach ($exe in 'tronic-printer.exe', 'tronic-print.exe', 'tronic-mcp.exe') {
        Copy-Item (Join-Path $root "target\release\$exe") $folder
    }
    Copy-Item (Join-Path $root 'LICENSE') (Join-Path $folder 'LICENSE.txt')
    Copy-Item (Join-Path $root 'assets\icons\LICENSE') (Join-Path $folder 'LICENSE-icons.txt')
    $pictures = New-Item -ItemType Directory -Force (Join-Path $folder 'licences')
    Copy-Item (Join-Path $root 'assets\pictures\*') $pictures -Include '*.md', '*.txt'
}

if ($Step -in 'All', 'Portable') {
    Compress-Archive -Path $folder -DestinationPath (Join-Path $out "TronicPrinterUSB-$version-portable.zip") -Force
}

if ($Step -in 'All', 'Installer') {
    $iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    if (-not (Test-Path $iscc)) { throw "Inno Setup 6 not found at $iscc" }
    & $iscc "/DAppVersion=$version" (Join-Path $PSScriptRoot 'tronic-printer.iss')
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }
}

Get-ChildItem $out -File | ForEach-Object { '{0}  {1:N1} MB' -f $_.Name, ($_.Length / 1MB) }
