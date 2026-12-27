# Whether the app tells another program's mouse from its own, which is how it
# notices Steam. It moves the pointer, so it's for a computer nobody's using.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'only for a computer nobody is using' }
Set-Location "$PSScriptRoot\.."
cargo build -q --release --locked -p ce-platform --example others
if ($LASTEXITCODE) { throw 'it did not build' }
$other = Start-Job {
    Add-Type -Namespace Win -Name Mouse -MemberDefinition '[DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, System.UIntPtr e);'
    while ($true) {
        if (Test-Path $using:env:RUNNER_TEMP\go) { [Win.Mouse]::mouse_event(1, 1, 0, 0, [UIntPtr]::Zero) }
        Start-Sleep -Milliseconds 20
    }
}
Start-Sleep 5
function Count { $o = target\release\examples\others.exe; $o | Out-Host; $o | Select-String '(\d+) of 100' | ForEach-Object { [int]$_.Matches[0].Groups[1].Value } }
$alone = @(Count)
New-Item "$env:RUNNER_TEMP\go" | Out-Null
$with = @(Count)
Remove-Item "$env:RUNNER_TEMP\go"
Stop-Job $other
if (($alone | Measure-Object -Sum).Sum -ne 0) { throw 'it took its own for somebody else''s' }
if ($with[1] -lt 20) { throw 'it missed the other program' }
'ok'
