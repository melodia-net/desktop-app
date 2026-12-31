# Builds the Windows test build and its installer.
# Needs Rust, Visual Studio's C++ tools, CMake, Inno Setup 6 and cargo-about.
param(
    [Parameter(Mandatory)] [int] $Build,
    [string] $Output = 'target/installer',
    # The program that reads Finale files. Not in anything published until its
    # Finale 27 settings are replaced: see docs/plan/LICENSES.md.
    [switch] $FinaleReader
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (git rev-parse --show-toplevel)

$source = Get-Content -Raw crates/melodia-app/src/lib.rs
if ($source -notmatch 'pub const NAME: &str = "([^"]+)"') { throw 'No product name in melodia-app' }
$name = $Matches[1]

# An ordinary computer has no Visual C++ libraries, so they go into the program.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
$env:MELODIA_TEST_BUILD = $Build
cargo build --release --locked --package melodia-desktop

$files = 'target/installer-files'
if (Test-Path $files) { Remove-Item -Recurse $files }
$null = New-Item -ItemType Directory -Force "$files/licences", $Output
if ($FinaleReader) {
    $reader = 'target/finale-reader'
    cmake -S crates/melodia-finale/reader -B $reader -DCMAKE_BUILD_TYPE=Release
    cmake --build $reader --config Release --parallel
    cmake --install $reader --config Release --component reader --prefix $files
}

Copy-Item target/release/melodia.exe $files
Copy-Item LICENSE "$files/licences/$name.txt"
Copy-Item crates/melodia-audio/sounds/MuseScore_General_Lite.LICENSE.txt "$files/licences/sounds.txt"
# The fonts inside the program. Each folder of fonts holds its licence.
foreach ($folder in Get-ChildItem crates/*/fonts -Recurse -Include *.otf, *.ttf | Select-Object -ExpandProperty Directory -Unique) {
    $licence = Get-Item "$folder/*OFL.txt"
    if (-not $licence) { throw "No licence for the fonts in $folder" }
    $font = $folder.Name -eq 'fonts' ? ($licence.BaseName -replace '-OFL$', '') : $folder.Name
    Copy-Item $licence "$files/licences/font-$($font.ToLower()).txt"
}
cargo about generate --locked --fail --manifest-path crates/melodia-desktop/Cargo.toml --config packaging/about.toml --output-file "$files/licences/libraries.txt" packaging/about.hbs

foreach ($program in Get-ChildItem $files -Filter *.exe) {
    $bytes = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($program))
    if ($bytes -match '(?i)(vcruntime|msvcp)\d+') { throw "$($program.Name) needs $($Matches[0]).dll" }
}

$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
& $iscc /Qp "/DName=$name" "/DBuild=$Build" "/DFiles=$(Resolve-Path $files)" "/DOutput=$(Resolve-Path $Output)" packaging/windows/installer.iss
Get-ChildItem $Output
