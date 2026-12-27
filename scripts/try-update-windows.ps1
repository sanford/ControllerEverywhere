# As try-update-mac.sh, on Windows: a debug build is installed, and updates itself
# to a version that works, then to one that ends as it starts, which has to be put
# back. It installs and removes the app, so it's for a computer that's thrown away.
#
#   pwsh scripts/try-update-windows.ps1 VPK
param([Parameter(Mandatory)][string]$Vpk)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location "$PSScriptRoot\.."
$work = "$env:RUNNER_TEMP\try-update"
$root = "$env:LOCALAPPDATA\ControllerEverywhere"
$ours = "$env:APPDATA\ControllerEverywhere"
if ((Test-Path $root) -or -not $env:CI) { throw 'only for a computer without the app that is thrown away' }

function Make($version, $folder) {
    (Get-Content Cargo.toml -Raw) -replace '(?m)^version = ".*?"', "version = `"$version`"" | Set-Content Cargo.toml -NoNewline
    cargo update -q --workspace --offline
    cargo build -q -p controller-everywhere
    $app = "$work\app"
    Remove-Item -Recurse -Force $app -ErrorAction Ignore
    New-Item -ItemType Directory $app | Out-Null
    Copy-Item target\debug\ControllerEverywhere.exe $app
    & $Vpk pack --packId ControllerEverywhere --packVersion $version --packDir $app --mainExe ControllerEverywhere.exe --skipVeloAppCheck --noPortable --outputDir $folder | Out-Null
    $package = "ControllerEverywhere-$version-full.nupkg"
    @{ version = $version; windows = @{ name = $package; size = (Get-Item "$folder\$package").Length } } | ConvertTo-Json | Set-Content "$folder\updates.json"
}

function Try-It($feed, $expected, $version) {
    Remove-Item -Recurse -Force $ours -ErrorAction Ignore
    New-Item -ItemType Directory $ours | Out-Null
    '{}' | Set-Content "$ours\settings.json"
    & "$work\old\ControllerEverywhere-win-Setup.exe" --silent | Out-Null
    Get-Process ControllerEverywhere -ErrorAction Ignore | Stop-Process -Force
    Start-Sleep 2
    $env:CE_UPDATE_FROM = "$work\$feed"
    $env:CE_UPDATE_UNSIGNED = '1'
    $log = "$ours\update.log"
    $exe = "$root\current\ControllerEverywhere.exe"
    Start-Process $exe -RedirectStandardError "$work\$feed.txt"
    foreach ($i in 1..120) {
        Start-Sleep 1
        if ((Test-Path $log) -and (Select-String -Quiet -SimpleMatch $expected $log)) { break }
    }
    Get-Content $log, "$work\$feed.txt" -ErrorAction Ignore
    if (-not (Select-String -Quiet -SimpleMatch $expected $log)) { throw "$feed never said: $expected" }
    Start-Sleep 5
    if (-not (Get-Process ControllerEverywhere -ErrorAction Ignore | Where-Object Path -eq $exe)) { throw "$feed isn't running" }
    # A program with no console says nothing in one unless it's asked for its output.
    $says = (& $exe --version | Out-String).Trim()
    if ($says -ne $version) { throw "$feed is $says, not $version" }
    if (Test-Path "$ours\update-trying") { throw "$feed is still being tried" }
    Get-Process ControllerEverywhere | Stop-Process -Force
    "ok: $feed, and $version is running"
}

cargo fetch -q --locked
Make 90.0.0 "$work\old"
Make 90.1.0 "$work\good"
$main = 'crates\app\src\main.rs'
(Get-Content $main -Raw) -replace '(?m)^    ce_platform::prepare\(\);', '    std::process::exit(3);' | Set-Content $main -NoNewline
Make 90.1.0 "$work\bad"
Try-It good 'updated from 90.0.0 to 90.1.0' 90.1.0
& "$root\Update.exe" --silent uninstall | Out-Null
Start-Sleep 3
if (Test-Path "$root\current") { throw 'uninstalling left it there' }
Try-It bad '90.0.0 is back' 90.0.0
