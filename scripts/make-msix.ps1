# Eko Studio için Microsoft Store MSIX paketi üretir (Windows).
#
# Önce: npx tauri build  (target\release\eko-studio.exe oluşur)
# Sonra: pwsh scripts/make-msix.ps1
#
# Kimlik değerleri (Name / Publisher / PublisherDisplayName) Partner Center'daki
# "Ürün kimliği" sayfasından src-tauri/msix/store-identity.json'a yazılır.
# Store paketi Microsoft imzalar; bu betik imzalamaz.
param(
  [string]$Exe = "target\release\eko-studio.exe",
  [string]$OutDir = "target\msix",
  [string]$Arch = "x64",
  [string]$IdentityFile = "src-tauri\msix\store-identity.json"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

function Find-SdkTool([string]$name) {
  $kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
  $hit = Get-ChildItem $kits -Directory -Filter "10.*" |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName "x64\$name" } |
    Where-Object { Test-Path $_ } | Select-Object -First 1
  if (-not $hit) { throw "$name bulunamadı (Windows SDK gerekli)" }
  return $hit
}

$makeappx = Find-SdkTool "makeappx.exe"
$makepri = Find-SdkTool "makepri.exe"

# Sürüm tek yerden: package.json (tauri.conf.json da oradan okur)
$conf = Get-Content (Join-Path $root "package.json") -Raw -Encoding UTF8 | ConvertFrom-Json
$id = Get-Content (Join-Path $root $IdentityFile) -Raw -Encoding UTF8 | ConvertFrom-Json
# Store, sürümün 4. hanesinin 0 olmasını ister
$parts = @($conf.version.Split(".") | ForEach-Object { [int]$_ })
while ($parts.Count -lt 3) { $parts += 0 }
$version = "{0}.{1}.{2}.0" -f $parts[0], $parts[1], $parts[2]

$out = Join-Path $root $OutDir
$layout = Join-Path $out "layout"
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Path $layout | Out-Null

Copy-Item (Join-Path $root $Exe) (Join-Path $layout "eko-studio.exe")
Copy-Item (Join-Path $root "src-tauri\msix\Assets") (Join-Path $layout "Assets") -Recurse

$manifest = Get-Content (Join-Path $root "src-tauri\msix\AppxManifest.template.xml") -Raw -Encoding UTF8
function Esc([string]$s) { [System.Security.SecurityElement]::Escape($s) }
$manifest = $manifest.Replace("{{IDENTITY_NAME}}", (Esc $id.identityName)).
  Replace("{{PUBLISHER}}", (Esc $id.publisher)).
  Replace("{{PUBLISHER_DISPLAY_NAME}}", (Esc $id.publisherDisplayName)).
  Replace("{{VERSION}}", $version).
  Replace("{{ARCH}}", $Arch)
if ($manifest -match "\{\{") { throw "Manifestte doldurulmamış alan kaldı" }
[System.IO.File]::WriteAllText((Join-Path $layout "AppxManifest.xml"), $manifest, (New-Object System.Text.UTF8Encoding $false))

# Ölçek / hedef boyut çeşitli logolar için resources.pri
$priconf = Join-Path $out "priconfig.xml"
& $makepri createconfig /cf $priconf /dq tr-TR /pv 10.0.0 /o | Out-Host
if ($LASTEXITCODE) { throw "makepri createconfig başarısız" }
& $makepri new /pr $layout /cf $priconf /mn (Join-Path $layout "AppxManifest.xml") /of (Join-Path $layout "resources.pri") /o | Out-Host
if ($LASTEXITCODE) { throw "makepri new başarısız" }

$name = "EkoStudio_${version}_${Arch}.msix"
$msix = Join-Path $out $name
& $makeappx pack /d $layout /p $msix /o | Out-Host
if ($LASTEXITCODE) { throw "makeappx pack başarısız" }

$placeholder = $id.publisher -eq "CN=EkoStudioTest"
Write-Host "MSIX: $msix ($version, $Arch)"
if ($placeholder) { Write-Host "UYARI: store-identity.json hâlâ test değerlerinde; Store'a yüklemeden önce Partner Center değerlerini yazın." }
if ($env:GITHUB_OUTPUT) {
  "msix=$msix" | Out-File $env:GITHUB_OUTPUT -Append -Encoding utf8
  "publisher=$($id.publisher)" | Out-File $env:GITHUB_OUTPUT -Append -Encoding utf8
}
