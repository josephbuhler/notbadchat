# Makes the private key that signs NotBadChat's updates, on the owner's own Windows computer.
# The private key is never shown. It goes to a file, and to the clipboard for the GitHub page.
& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  $dir = Join-Path $HOME 'NotBadChat update key'
  $key = Join-Path $dir 'notbadchat.key'
  if (-not (Test-Path $key)) {
    # Tauri's own tool, at a fixed version, checked before it runs.
    $url = 'https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v2.13.1/cargo-tauri-x86_64-pc-windows-msvc.zip'
    $sum = 'b4ecddd30c3150e0c9ca829a2b65d8c56e03adfb94bb9bb2437cafb2c0b32f3c'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid())
    New-Item -ItemType Directory $tmp, $dir -Force | Out-Null
    try {
      Write-Host 'Getting the key maker...'
      Invoke-WebRequest $url -OutFile "$tmp\tool.zip" -UseBasicParsing
      if ((Get-FileHash "$tmp\tool.zip" -Algorithm SHA256).Hash -ne $sum) { throw 'The download is not the expected file. Nothing was made.' }
      Expand-Archive "$tmp\tool.zip" $tmp
      # It prints a note about passwords as an error, which must not stop this script.
      $ErrorActionPreference = 'Continue'
      & (Get-ChildItem $tmp -Recurse -Filter cargo-tauri.exe).FullName tauri signer generate --ci -w $key 2>$null | Out-Null
      $ErrorActionPreference = 'Stop'
      if (-not (Test-Path $key)) { throw 'The key could not be made.' }
    } finally { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
  }
  Set-Clipboard ([IO.File]::ReadAllText($key).Trim())
  Write-Host ''
  Write-Host 'Your private key is copied. A GitHub page is opening.' -ForegroundColor Green
  Write-Host '  1. Name:   UPDATE_KEY'
  Write-Host '  2. Secret: press Ctrl+V'
  Write-Host '  3. Press "Add secret", then come back here.'
  if (-not $env:CI) {
    Start-Process 'https://github.com/josephbuhler/notbadchat/settings/secrets/actions/new'
    Read-Host 'Press Enter when it is added' | Out-Null
  }
  $public = [IO.File]::ReadAllText("$key.pub").Trim()
  Set-Clipboard $public
  Write-Host ''
  Write-Host 'Done. Your PUBLIC key is copied now. Paste it to Claude. This one is safe to share:' -ForegroundColor Green
  Write-Host $public
  Write-Host ''
  Write-Host 'Last step: keep a copy of notbadchat.key in your password manager or on a USB stick.'
  Write-Host 'Never send that file to anyone, Claude included.'
  if (-not $env:CI) { Start-Process explorer.exe "`"$dir`"" }
}
