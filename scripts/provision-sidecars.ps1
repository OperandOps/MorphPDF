# Download qpdf and pdftoppm for Windows and copy them into src-tauri/binaries.
$ErrorActionPreference = "Stop"
$binDir = "src-tauri/binaries"
# Start clean, so old libraries in the repo can't end up in the installer.
Get-ChildItem $binDir -Include *.dll, *.exe -Recurse | Remove-Item -Force

function Get-Verified($url, $sha256, $file) {
  Invoke-WebRequest -Uri $url -OutFile $file
  $actual = (Get-FileHash $file -Algorithm SHA256).Hash
  if ($actual -ne $sha256) { throw "SHA256 mismatch for ${file}: expected $sha256, got $actual" }
  Expand-Archive -Path $file -DestinationPath "$file-files" -Force
}

# Update the hash whenever you change a version.
Get-Verified "https://github.com/qpdf/qpdf/releases/download/v11.9.1/qpdf-11.9.1-msvc64.zip" `
  "B5061E09AA45B63A36200C130B4CCE15DC322338EA91F698760C3B8732FC41EF" "qpdf.zip"
Get-Verified "https://github.com/oschwartz10612/poppler-windows/releases/download/v24.08.0-0/Release-24.08.0-0.zip" `
  "58A6F9AE269756231D2F9AA6CBA39D75FEC6DEACAF3C4A50683383B5F3D5A527" "poppler.zip"

foreach ($tool in @(@("qpdf.zip-files", "qpdf"), @("poppler.zip-files", "pdftoppm"))) {
  $exe = Get-ChildItem -Recurse -Path $tool[0] -Filter "$($tool[1]).exe" | Select-Object -First 1
  Copy-Item $exe.FullName "$binDir/$($tool[1])-x86_64-pc-windows-msvc.exe"
  Copy-Item "$($exe.DirectoryName)/*.dll" $binDir
}
Get-ChildItem $binDir
