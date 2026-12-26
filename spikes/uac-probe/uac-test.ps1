# Phase 0.2: answer real Windows permission prompts with a controller.
# Run it in an ordinary PowerShell window, not as administrator.
#   -NoHelper        no helper at all: can Windows' own navigation do it?
#   -NavigationOff   turns Windows' controller navigation off for the whole PC
#                    while the helper runs, then puts it back
param([int]$Rounds = 6, [switch]$NoHelper, [switch]$NavigationOff)
$here = $PSScriptRoot; $exe = "$here\uac-probe.exe"; $log = "$env:ProgramFiles\ControllerUacTest\log.txt"
$me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if ($me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { 'Run this in an ordinary PowerShell window, not as administrator.'; return }

# Another program that drives the pointer from a controller spoils the result.
function Others { Get-Process ControllerCompanion, steam, reWASD*, JoyToKey, antimicrox, PadForge, Gopher*, overlay* -EA SilentlyContinue }
$others = Others
if ($others) { "CLOSE THESE FIRST, they also use the controller: $(($others.Name | Sort-Object -Unique) -join ', ')"; return }

if (-not $NoHelper) {
"SETUP: Windows will ask for permission. Click Yes with your MOUSE this time."
"It starts a temporary helper with full system rights, which is removed at the end."
try { Start-Process $exe $(if ($NavigationOff) { '--install --nav-off' } else { '--install' }) -Verb RunAs } catch { 'You chose No, so nothing was started.'; return }
$ready = $false
foreach ($i in 1..60) { Start-Sleep -Milliseconds 250; if ((Test-Path $log) -and (Select-String -Quiet 'driver ready' $log)) { $ready = $true; break } }
if (-not $ready) { 'THE HELPER DID NOT START.'; if (Test-Path $log) { Get-Content $log }; return }

}
''
$(if ($NoHelper) { 'NO HELPER THIS TIME: the pointer will not move. See if the stick and A can pick a button.' })
'SETUP IS DONE. Put the mouse down: every prompt from here on is for the controller.'
'Each one says which answer to choose. Left stick moves, A clicks.'
# The prompt hides this window, so the answer is in the name the prompt shows.
$ask = @{ No = "$here\Choose NO.exe"; Yes = "$here\Choose YES.exe" }
$ask.Values | ForEach-Object { Copy-Item $exe $_ -Force }
$script:kept = @()
function Keep { $l = @(Get-Content $log -EA SilentlyContinue); if ($l.Count -ge $script:kept.Count) { $script:kept = $l } }
$result = "uac-result$(if ($NoHelper) { '-nohelper' })$(if ($NavigationOff) { '-navoff' }).txt"
$right = 0; $lines = @()
try {
    foreach ($n in 1..$Rounds) {
        $want = if ($n % 2) { 'No' } else { 'Yes' }
        ''
        "ROUND $n of ${Rounds}: use the CONTROLLER to pick $($want.ToUpper()). The prompt says so too."
        '  The prompt opens in 4 seconds. If the controller does nothing, use the mouse.'
        Start-Sleep 4
        Keep
        if (-not $NoHelper -and (Get-Service ControllerUacTest -EA SilentlyContinue).Status -ne 'Running') { $lines += "round ${n}: THE HELPER HAS STOPPED, so the test ends here"; $lines[-1]; break }
        if (Others) { $lines += "round ${n}: $((Others).Name -join ', ') HAS STARTED, so the test ends here"; $lines[-1]; break }
        $t = Get-Date
        $got = try { Start-Process $ask[$want] '--harmless' -Verb RunAs -Wait -WindowStyle Hidden; 'Yes' } catch { 'No' }
        $line = "round ${n}: wanted $want, Windows got $got, $([math]::Round(((Get-Date) - $t).TotalSeconds, 1)) s"
        if (Others) { $line += "  (DOESN'T COUNT: $((Others).Name -join ', ') started meanwhile)" } elseif ($got -eq $want) { $right++ }
        $lines += $line; "  $line"
        Keep
    }
} finally {
    if (-not $NoHelper) { try { $e = [Threading.EventWaitHandle]::OpenExisting('Global\ControllerUacTestStop', [Security.AccessControl.EventWaitHandleRights]'Modify,Synchronize'); [void]$e.Set(); $e.Dispose() }
    catch { try { $e = [Threading.EventWaitHandleAcl]::OpenExisting('Global\ControllerUacTestStop', [Security.AccessControl.EventWaitHandleRights]'Modify,Synchronize'); [void]$e.Set(); $e.Dispose() } catch { 'Could not ask the helper to stop; it ends by itself within 10 minutes.' } } }
    Start-Sleep 1
    Keep
    $ask.Values | ForEach-Object { Remove-Item $_ -EA SilentlyContinue }
    $all = @("===== UAC TEST: $right of $Rounds right$(if ($NoHelper) { ', no helper' })$(if ($NavigationOff) { ', navigation off' }) =====") + $lines + '--- helper log ---' + $script:kept
    $all | Set-Content "$here\$result"
    ''; $all[0]
    Start-Sleep 9
    $left = @(); if (Get-Service ControllerUacTest -EA SilentlyContinue) { $left += 'service' }; if (Test-Path "$env:ProgramFiles\ControllerUacTest") { $left += 'folder' }
    if ($NavigationOff -and (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Input\Settings\ControllerProcessor\ControllerToVKMapping' -EA SilentlyContinue).Enabled -eq 0) { $left += 'navigation switched off' }
    $c = if ($left) { "STILL THERE: $($left -join ', ')" } else { 'Cleaned up: the service and its folder are gone.' }
    $c; Add-Content "$here\$result" $c
}
