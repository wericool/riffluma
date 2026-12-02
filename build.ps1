[CmdletBinding()]
param([switch]$Test)

$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed.' }
    $target = $metadata.target_directory
    $flags = @('-C', 'target-feature=+crt-static', '-C', 'link-arg=/PDBALTPATH:%_PDB%', '-C', 'link-arg=/Brepro')
    $prefixes = @(
        @($env:USERPROFILE, '/build/user'),
        @($env:CARGO_HOME, '/build/cargo'),
        @($env:RUSTUP_HOME, '/build/toolchains'),
        @($PSScriptRoot, '/build/riffluma'),
        @($target, '/build/target')
    )
    foreach ($pair in $prefixes) {
        if ([string]::IsNullOrWhiteSpace($pair[0])) { continue }
        $original = [IO.Path]::GetFullPath($pair[0])
        foreach ($form in @($original, $original.Replace('\', '/')) | Select-Object -Unique) {
            $flags += "--remap-path-prefix=$form=$($pair[1])"
        }
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed.' }
    if ($Test) {
        cargo test --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed.' }
    }
    $dist = Join-Path $PSScriptRoot 'dist'
    [void][IO.Directory]::CreateDirectory($dist)
    $exe = Join-Path $dist 'RiffLuma.exe'
    Copy-Item -LiteralPath (Join-Path $target 'x86_64-pc-windows-msvc/release/RiffLuma.exe') -Destination $exe
    $archive = Join-Path $dist 'RiffLuma-Windows-x64.zip'
    Compress-Archive -Force -CompressionLevel Optimal -LiteralPath $exe, (Join-Path $PSScriptRoot 'THIRD_PARTY.txt'), (Join-Path $PSScriptRoot 'licenses') -DestinationPath $archive
    Get-Item -LiteralPath $exe, $archive | Select-Object FullName, Length
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}
