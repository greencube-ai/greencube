# The one LLVM the Windows engine is built with, for the build machines: the C++ headers of
# their newer Visual Studio refuse the older LLVM they come with. Downloads LLVM's own installer,
# checks it, unpacks it without running it and puts its clang-cl first on PATH (Visual Studio has
# one of its own). A new version needs its SHA-256 from the GitHub release and new speed runs.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$version = '22.1.4'
$sha256 = '21b70c77e26e69cc14aa6e1023568868476748586bf14a978915ed6b3cf76ea1'
$folder = 'C:\llvm'
$installer = Join-Path ([IO.Path]::GetTempPath()) "LLVM-$version-win64.exe"

Invoke-WebRequest "https://github.com/llvm/llvm-project/releases/download/llvmorg-$version/LLVM-$version-win64.exe" -OutFile $installer
$found = (Get-FileHash $installer -Algorithm SHA256).Hash
if ($found -ne $sha256) { throw "LLVM $version has SHA-256 $found, not $sha256" }
& 7z x $installer "-o$folder" bin lib -y | Out-Null
if ($LASTEXITCODE -ne 0) { throw "7z could not unpack LLVM ($LASTEXITCODE)" }
Remove-Item $installer

foreach ($file in 'bin\clang-cl.exe', 'bin\libomp.dll', 'lib\libomp.lib') {
  if (-not (Test-Path "$folder\$file")) { throw "LLVM $version has no $file" }
}
$answer = (& "$folder\bin\clang-cl.exe" --version) -join "`n"
if ($LASTEXITCODE -ne 0 -or $answer -notmatch [regex]::Escape("version $version")) { throw "clang-cl answered: $answer" }
Write-Host $answer
if ($env:GITHUB_PATH) { "$folder\bin" | Out-File -Append -Encoding utf8 $env:GITHUB_PATH }
