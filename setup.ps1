# Sets everything up on this PC, once:
#
#     powershell -ExecutionPolicy Bypass -File setup.ps1
#
# It signs in to Cloudflare in the browser, puts the mailbox there, makes a key that is never shown, builds the program and
# lets it start with Windows. Running it again changes the key and updates the rest. To undo it: `setup.ps1 -Remove`.
# `-Wrangler` is the path of a wrangler.js that is already here; without it, npx brings the newest one.
param(
  [switch]$Remove,
  [string]$Startup = [Environment]::GetFolderPath('Startup'),
  [string]$Wrangler
)
$ErrorActionPreference = 'Stop'
$env:WRANGLER_SEND_METRICS = 'false'
Set-Location $PSScriptRoot

if ($Wrangler) { $tool = 'node'; $first = @($Wrangler) } else { $tool = 'npx'; $first = @('--yes', 'wrangler') }
$program = Join-Path $PSScriptRoot 'now-playing.exe'
$link = Join-Path $Startup 'now-playing.lnk'

function Stop-Player {
  Get-Process now-playing -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $program } |
    Stop-Process -Force -Confirm:$false
  Start-Sleep -Milliseconds 400
}

function Assert-Done($what) {
  if ($LASTEXITCODE) { throw "$what did not work. Nothing after it was done." }
}

if ($Remove) {
  Stop-Player
  if (Test-Path $link) { Remove-Item $link }
  cmdkey /delete:now-playing | Out-Null
  'The program no longer runs nor starts with Windows, and its key is gone from this PC.'
  'The mailbox is taken down with: npx wrangler delete'
  return
}

'1/5  Cloudflare'
$me = & $tool @first whoami --json | Out-String
if ($LASTEXITCODE) {
  & $tool @first login
  Assert-Done 'Signing in'
  $me = & $tool @first whoami --json | Out-String
  Assert-Done 'Signing in'
}
$accounts = @(($me | ConvertFrom-Json).accounts)
$at = 0
if (-not $accounts) { throw 'That sign-in has no Cloudflare account.' }
if ($accounts.Count -gt 1) {
  for ($i = 0; $i -lt $accounts.Count; $i++) { "     $($i + 1)  $($accounts[$i].name)" }
  $at = [int](Read-Host '     Which account, by its number') - 1
  if ($at -lt 0 -or $at -ge $accounts.Count) { throw 'There is no such number.' }
}
$env:CLOUDFLARE_ACCOUNT_ID = $accounts[$at].id
"     $($accounts[$at].name)"

'2/5  The mailbox'
$notes = [IO.Path]::GetTempFileName()
$env:WRANGLER_OUTPUT_FILE_PATH = $notes
& $tool @first deploy
Assert-Done 'Uploading the mailbox'
$address = Get-Content $notes |
  ForEach-Object { $_ | ConvertFrom-Json } |
  Where-Object { $_.type -eq 'deploy' } |
  ForEach-Object { $_.targets } |
  Where-Object { $_ -match '^https://' } |
  Select-Object -First 1
Remove-Item $notes
$env:WRANGLER_OUTPUT_FILE_PATH = $null
if (-not $address) { throw 'The mailbox is up, but its address could not be read.' }

'3/5  The key'
$bytes = New-Object byte[] 32
$dice = [Security.Cryptography.RandomNumberGenerator]::Create()
$dice.GetBytes($bytes)
$dice.Dispose()
$key = -join ($bytes | ForEach-Object { $_.ToString('x2') })
$key | & $tool @first secret put KEY
Assert-Done 'Leaving the key in the mailbox'
cmdkey /generic:now-playing /user:me /pass:$key | Out-Null
Assert-Done 'Leaving the key in Windows'
$key = $null
$bytes = $null

'4/5  The program'
Stop-Player
cargo build --release
Assert-Done 'Building the program'
Copy-Item target\release\now-playing.exe $program -Force

'5/5  Starting with Windows'
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
$shortcut.TargetPath = $program
$shortcut.Arguments = $address
$shortcut.WorkingDirectory = $PSScriptRoot
$shortcut.Save()
Start-Process $program $address

"`nDone. The address of the mailbox, for the page: $address"
