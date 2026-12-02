# Checks the signatures of Roberto's installer and of the programs in it
# (unpacked with 7-Zip into $Inside): each valid and timestamped
# (scripts/build-app-windows.sh, for signed builds).
param(
  [Parameter(Mandatory = $true)][string]$Setup,
  [Parameter(Mandatory = $true)][string]$Inside
)
$ErrorActionPreference = 'Stop'

# The uninstaller is written when installing: checked if 7-Zip shows it.
$files = @(Get-Item $Setup) + @(Get-ChildItem -Recurse -Path $Inside -Include roberto.exe, pdfium.dll, uninstall.exe)
foreach ($n in 'roberto.exe', 'pdfium.dll') {
  if (!($files | Where-Object Name -eq $n)) { throw "$n is not in the installer" }
}
$bad = 0
foreach ($f in $files) {
  $s = Get-AuthenticodeSignature $f.FullName
  $stamped = $null -ne $s.TimeStamperCertificate
  Write-Output "$($f.Name): $($s.Status), $($s.SignerCertificate.Subject), timestamped: $stamped"
  if ($s.Status -ne 'Valid' -or !$stamped) { $bad++ }
}
exit $bad
