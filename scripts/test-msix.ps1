# CI testi: MSIX'i geçici bir test sertifikasıyla imzalar, kurar, uygulamayı paket
# içinden başlatır, çalıştığını doğrular ve kaldırır. Store'a giden dosya imzasız kalır.
param([Parameter(Mandatory)][string]$Msix, [Parameter(Mandatory)][string]$Publisher)
$ErrorActionPreference = "Stop"

$kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
$signtool = Get-ChildItem $kits -Directory -Filter "10.*" | Sort-Object { [version]$_.Name } -Descending |
  ForEach-Object { Join-Path $_.FullName "x64\signtool.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1

$work = Join-Path $env:RUNNER_TEMP "msix-test"
New-Item -ItemType Directory -Force -Path $work | Out-Null
$signed = Join-Path $work "test-imzali.msix"
Copy-Item $Msix $signed -Force

$cert = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature `
  -FriendlyName "Eko Studio MSIX test" -CertStoreLocation "Cert:\CurrentUser\My" `
  -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
$pw = ConvertTo-SecureString -String "test" -Force -AsPlainText
$pfx = Join-Path $work "test.pfx"
Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $pw | Out-Null
$cer = Join-Path $work "test.cer"
Export-Certificate -Cert $cert -FilePath $cer | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation "Cert:\LocalMachine\TrustedPeople" | Out-Null

& $signtool sign /fd SHA256 /a /f $pfx /p test $signed
if ($LASTEXITCODE) { throw "signtool başarısız" }

Add-AppxPackage -Path $signed
$pkg = Get-AppxPackage | Where-Object { $_.Publisher -eq $Publisher } | Select-Object -First 1
if (-not $pkg) { throw "Paket kurulmadı" }
Write-Host "Kuruldu: $($pkg.PackageFullName) -> $($pkg.InstallLocation)"

Start-Process "shell:AppsFolder\$($pkg.PackageFamilyName)!EkoStudio"
$proc = $null
for ($i = 0; $i -lt 30 -and -not $proc; $i++) {
  Start-Sleep -Seconds 1
  $proc = Get-Process -Name "eko-studio" -ErrorAction SilentlyContinue | Select-Object -First 1
}
if (-not $proc) { throw "Uygulama paketten başlatılamadı" }
Start-Sleep -Seconds 8
$proc.Refresh()
if ($proc.HasExited) { throw "Uygulama açıldıktan sonra kapandı (çıkış kodu $($proc.ExitCode))" }
$path = $proc.Path
Write-Host "Çalışıyor: PID $($proc.Id), $path, pencere: '$($proc.MainWindowTitle)'"
if ($path -notlike "*WindowsApps*") { throw "Çalışan süreç paket konumundan değil: $path" }

Stop-Process -Id $proc.Id -Force
Start-Sleep -Seconds 2
Remove-AppxPackage -Package $pkg.PackageFullName
Write-Host "MSIX testi geçti."
