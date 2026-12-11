# VICEBOOT hardware probe (Windows host). Read-only; prints a Markdown report.
# Usage:  powershell -ExecutionPolicy Bypass -File tools\hwprobe.ps1 > hw-<machine>.md
# Run as Administrator to also get the Secure Boot state.
# Lists the PCI devices that matter for the VICEBOOT driver matrix (SPEC §5):
# display, network, audio, USB host, storage. Vendor/device IDs are what the
# kernel drivers match on, so they are the important column.

$ErrorActionPreference = 'SilentlyContinue'

function Get-PciId($pnp) {
    if ($pnp -match 'VEN_([0-9A-F]{4})&DEV_([0-9A-F]{4})') { return "$($Matches[1].ToLower()):$($Matches[2].ToLower())" }
    return '-'
}

$cs  = Get-CimInstance Win32_ComputerSystem
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$bb  = Get-CimInstance Win32_BaseBoard
$bios = Get-CimInstance Win32_BIOS
$sb = try { if (Confirm-SecureBootUEFI) { 'ON' } else { 'off' } } catch { 'unknown (run as admin)' }

# Not the computer name: these reports go into the repository (docs/hardware/).
"# Hardware probe: <give this PC a made-up name>"
""
"| Item | Value |"
"|---|---|"
"| CPU | $($cpu.Name.Trim()) ($($cpu.NumberOfCores) cores / $($cpu.NumberOfLogicalProcessors) threads) |"
"| Mainboard | $($bb.Manufacturer) $($bb.Product) |"
"| BIOS | $($bios.Manufacturer) $($bios.SMBIOSBIOSVersion) |"
"| RAM | $([math]::Round($cs.TotalPhysicalMemory/1GB)) GB |"
"| Firmware | $($env:firmware_type) |"
"| Secure Boot | $sb |"
""
"## PCI devices relevant to VICEBOOT"
""
"| Class | Device | PCI ven:dev |"
"|---|---|---|"

Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like 'PCI\*' } | ForEach-Object {
    $d = $_   # inside 'switch', $_ is the switch value, so keep the device here
    $label = $null
    switch ($d.Class) {
        'Display'     { $label = 'Display' }
        'Net'         { $label = 'Network' }
        'MEDIA'       { $label = 'Audio' }
        'USB'         { if ($d.FriendlyName -match 'Host Controller|xHCI|EHCI|eXtensible') { $label = 'USB host' } }
        'SCSIAdapter' { $label = 'Storage' }
        'HDC'         { $label = 'Storage' }
        'System'      { if ($d.FriendlyName -match 'Audio Controller') { $label = 'Audio (HDA controller)' } }
    }
    if ($label) { "| $label | $($d.FriendlyName) | $(Get-PciId $d.InstanceId) |" }
} | Sort-Object -Unique

""
"## HD Audio codecs"
""
# HDAUDIO\: codecs on a plain HDA controller. INTELAUDIO\FUNC_01: HDA codecs on the
# link of Intel's audio DSP (VICEBOOT drives them too, ADR 0024). INTELAUDIO\ without
# FUNC_ (e.g. SoundWire/DMIC endpoints) is listed separately: those are not HDA.
Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like 'HDAUDIO\*' -or $_.InstanceId -like 'INTELAUDIO\FUNC_*' } | ForEach-Object {
    $codec = if ($_.InstanceId -match 'VEN_([0-9A-F]{4})&DEV_([0-9A-F]{4})') { "$($Matches[1].ToLower()):$($Matches[2].ToLower())" } else { '-' }
    $via = if ($_.InstanceId -like 'INTELAUDIO\*') { ', on the Intel audio DSP' } else { '' }
    "- $($_.FriendlyName) (codec $codec$via)"
}
$other = Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like 'INTELAUDIO\*' -and $_.InstanceId -notlike 'INTELAUDIO\FUNC_*' }
foreach ($d in $other) { "- (not HDA) $($d.FriendlyName): $($d.InstanceId)" }

""
"## USB game controllers / HID"
""
Get-PnpDevice -PresentOnly -Class HIDClass | Where-Object { $_.FriendlyName -match 'game|joystick|controller|pad' } | ForEach-Object {
    $id = if ($_.InstanceId -match 'VID_([0-9A-F]{4})&PID_([0-9A-F]{4})') { "$($Matches[1].ToLower()):$($Matches[2].ToLower())" } else { '-' }
    "- $($_.FriendlyName) ($id)"
}
