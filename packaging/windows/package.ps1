# Builds Oriel for the kind of computer this runs on, and puts it into an archive in
# target/dist. It needs nothing that Windows does not have.
$ErrorActionPreference = "Stop"
Set-Location "$PSScriptRoot/../.."

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"$').Matches[0].Groups[1].Value
$machine = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
$target = if ($machine -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked --target $target -p oriel
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$name = "Oriel-$version-windows-$machine"
$folder = "target/package/$name"
Remove-Item -Recurse -Force target/package -ErrorAction Ignore
New-Item -ItemType Directory -Force "$folder/bin", target/dist | Out-Null
Copy-Item "target/$target/release/oriel.exe", LICENSE, README.md $folder
Copy-Item packaging/windows/oriel.cmd "$folder/bin"
# Whatever cannot even say its version is not worth shipping.
$said = (& "$folder/bin/oriel.cmd" version | Out-String).Trim()
if ($said -ne "Oriel $version") { throw "It says that it is '$said'" }
Compress-Archive -Force $folder "target/dist/$name.zip"
Write-Output "target/dist/$name.zip"
