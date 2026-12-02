# Signs one file with Azure Artifact Signing (docs/WINDOWS.md), as Rupert does.
# scripts/build-app-windows.sh calls it for pdfium.dll, and `tauri build` for
# roberto.exe, the uninstaller and the installer (bundle.windows.signCommand,
# set by that script). The release workflow provides SignTool, Microsoft's
# signing plug-in and its metadata: ROBERTO_SIGNTOOL, ROBERTO_SIGN_DLIB,
# ROBERTO_SIGN_METADATA.
#
# Sign-in has no password: GitHub's OIDC token for this run, trusted by the
# Azure app registration's federated credential. Those tokens are short-lived
# and the build takes a while, so every file gets a fresh one. Needs
# AZURE_CLIENT_ID and AZURE_TENANT_ID.
param([Parameter(Mandatory = $true)][string]$File)
$ErrorActionPreference = 'Stop'

if (!$env:ACTIONS_ID_TOKEN_REQUEST_URL) { throw 'No GitHub OIDC token (the job needs id-token: write)' }
$token = Invoke-RestMethod -Uri "$($env:ACTIONS_ID_TOKEN_REQUEST_URL)&audience=api://AzureADTokenExchange" `
  -Headers @{ Authorization = "bearer $($env:ACTIONS_ID_TOKEN_REQUEST_TOKEN)" }
$tokenFile = Join-Path $env:RUNNER_TEMP 'azure-federated-token'
Set-Content -Path $tokenFile -Value $token.value -NoNewline
$env:AZURE_FEDERATED_TOKEN_FILE = $tokenFile

& $env:ROBERTO_SIGNTOOL sign /v /fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256 `
  /d Roberto /dlib $env:ROBERTO_SIGN_DLIB /dmdf $env:ROBERTO_SIGN_METADATA $File
exit $LASTEXITCODE
