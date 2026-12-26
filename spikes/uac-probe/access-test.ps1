# Phase 0.2: the accessibility version. Windows itself starts our program at
# each permission prompt. Run in an ordinary PowerShell window.
#   -Install   adds a folder in Program Files and an accessibility entry; both stay
#   (nothing)  runs the test prompts
#   -Remove    takes everything away again
param([switch]$Install, [switch]$Remove, [int]$Rounds = 4)
$here = $PSScriptRoot; $exe = "$here\uac-probe.exe"; $name = 'controlleraccesstest'
$dir = "$env:ProgramFiles\ControllerAccessTest"; $log = "$dir\log.txt"; $result = "$here\access-result.txt"
$key = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Accessibility\ATs\$name"
$mine = 'HKCU:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Accessibility'
$session = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Accessibility\Session$((Get-Process -Id $PID).SessionId)"
$who = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if ($who.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { 'Run this in an ordinary PowerShell window, not as administrator.'; return }
function Others { Get-Process ControllerCompanion, steam, reWASD*, JoyToKey, antimicrox, PadForge, Gopher*, overlay* -EA SilentlyContinue }
function Turned { "$((Get-ItemProperty $mine -EA SilentlyContinue).Configuration)" }
function State { "turned on for me: [$(Turned)], this session: [$((Get-ItemProperty $session -EA SilentlyContinue).Configuration)], copies running: $(@(Get-Process uac-access -EA SilentlyContinue).Count)" }
# Only our own name is added or taken out; anything else in the list stays.
function Set-Mine([bool]$on) {
    $l = @((Turned) -split ',' | Where-Object { $_ -and $_ -ne $name }); if ($on) { $l += $name }
    if (-not (Test-Path $mine)) { if (-not $on) { return }; New-Item $mine -Force | Out-Null }
    Set-ItemProperty $mine Configuration ($l -join ',')
}

if ($Remove) {
    Set-Mine $false
    if ((Test-Path $key) -or (Test-Path $dir)) {
        'Windows will ask for permission to remove it. Choose Yes.'
        try { Start-Process $exe '--access-remove' -Verb RunAs -Wait } catch { 'You chose No, so it is still installed.'; Set-Mine $true; return }
    }
    $left = @(); if (Test-Path $key) { $left += 'accessibility entry' }; if (Test-Path $dir) { $left += 'folder' }; if ((Turned) -match $name) { $left += 'setting' }
    if ($left) { "STILL THERE: $($left -join ', ')" } else { 'Removed: nothing of it is left.' }
    return
}
if (Others) { "CLOSE THESE FIRST, they also use the controller: $(((Others).Name | Sort-Object -Unique) -join ', ')"; return }
if ($Install) {
    'Windows will ask for permission. Click Yes with your MOUSE this time.'
    try { Start-Process $exe '--access-install' -Verb RunAs -Wait } catch { 'You chose No, so nothing was installed.'; return }
    if (-not (Test-Path $key)) { 'IT WAS NOT INSTALLED.'; return }
    Set-Mine $true
    Start-Process "$env:windir\System32\AtBroker.exe" "/start $name"
    Start-Sleep 3
    'INSTALLED. It stays until you run: .\access-test.ps1 -Remove'
    State
    'Now run: .\access-test.ps1'
    return
}
if (-not (Test-Path $key)) { 'Not installed yet. Run: .\access-test.ps1 -Install'; return }

'Use the CONTROLLER at every prompt. Each one says which answer to choose.'
$ask = @{ No = "$here\Choose NO.exe"; Yes = "$here\Choose YES.exe" }
$ask.Values | ForEach-Object { Copy-Item $exe $_ -Force }
$skip = @(Get-Content $log -EA SilentlyContinue).Count; $right = 0; $lines = @("before: $(State)")
try {
    foreach ($n in 1..$Rounds) {
        $want = if (Get-Random 2) { 'No' } else { 'Yes' }
        ''; "ROUND $n of ${Rounds}: pick $($want.ToUpper()). The prompt opens in 4 seconds."
        '  If the controller does nothing, use the mouse and tell Claude.'
        Start-Sleep 4
        if (Others) { $lines += "round ${n}: $((Others).Name -join ', ') HAS STARTED, so the test ends here"; $lines[-1]; break }
        $t = Get-Date
        $got = try { Start-Process $ask[$want] '--harmless' -Verb RunAs -Wait -WindowStyle Hidden; 'Yes' } catch { 'No' }
        $line = "round ${n}: wanted $want, Windows got $got, $([math]::Round(((Get-Date) - $t).TotalSeconds, 1)) s"
        if (Others) { $line += "  (DOESN'T COUNT: $((Others).Name -join ', ') started meanwhile)" } elseif ($got -eq $want) { $right++ }
        $lines += $line; "  $line"
    }
} finally {
    Start-Sleep 1
    $lines += "after: $(State)"
    $ask.Values | ForEach-Object { Remove-Item $_ -EA SilentlyContinue }
    $all = @("===== ACCESSIBILITY TEST: $right of $Rounds right =====") + $lines + '--- log ---' + @(Get-Content $log -EA SilentlyContinue | Select-Object -Skip $skip)
    $all | Set-Content $result
    ''; $all[0]
    'It is still installed. To remove it: .\access-test.ps1 -Remove'
}
