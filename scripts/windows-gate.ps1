# windows-gate.ps1 <gate dir> <expected sha256>: runs on the Windows PC (scripts/windows-gate.sh
# copies the exe and this script there). Checks, against that exact viper.exe:
#   1. it is the file the publisher is about to upload (SHA-256);
#   2. Microsoft Defender finds nothing in it (on-demand scan; and no detection of it since);
#   3. `viper.exe --self-test` passes;
#   4. `viper.exe --self-test-ui` passes: the real launcher page renders in WebView2 (run in the
#      logged-on user's session, on a hidden desktop, with a private profile).
# Prints one line per check and `GATE PASS` or `GATE FAIL: <reasons>`; exits 0 only on pass.
param([string]$Dir, [string]$Sha)
$ErrorActionPreference = 'Continue'
$fail = @()
$exe = Join-Path $Dir 'viper.exe'
$t0 = Get-Date

# 1. The exact file.
$have = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
if ($have -ne $Sha.ToLower()) { $fail += "sha256 $have, expected $Sha" } else { "ok   sha256 $have" }

# 2. Defender: on-demand scan of the folder, then any detection that names it.
$mp = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
if (Test-Path $mp) {
  $scan = & $mp -Scan -ScanType 3 -File $Dir -DisableRemediation 2>&1 | Out-String
  $sig = (Get-MpComputerStatus -ErrorAction SilentlyContinue).AntivirusSignatureVersion
  if ($scan -match 'found no threats') { "ok   Defender scan: no threats (signatures $sig)" }
  else { $fail += "Defender scan: " + (($scan -split "`n" | ? { $_ -match '\S' } | Select -Last 3) -join ' / ') }
} else { "warn Defender's MpCmdRun.exe is not on this PC: scan skipped" }

# 3. --self-test (no window).
$env:LOCALAPPDATA = "$Dir\lad"; New-Item -ItemType Directory -Force "$Dir\lad" | Out-Null
$p = Start-Process -FilePath $exe -ArgumentList '--self-test' -WorkingDirectory $Dir -Wait -PassThru -NoNewWindow -RedirectStandardOutput "$Dir\st-out.txt" -RedirectStandardError "$Dir\st-err.txt"
$st = ((Get-Content "$Dir\st-out.txt","$Dir\st-err.txt" -ErrorAction SilentlyContinue) -join ' ').Trim()
if ($p.ExitCode -eq 0) { "ok   --self-test: $st" } else { $fail += "--self-test exit $($p.ExitCode): $st" }

# 4. --self-test-ui in the interactive session (an InteractiveToken task), on a hidden desktop.
$task = 'ViperGateUi'
$user = if ($env:USERDOMAIN -and $env:USERDOMAIN -ne 'WORKGROUP') { "$env:USERDOMAIN\$env:USERNAME" } else { "$env:COMPUTERNAME\$env:USERNAME" }
$arg = "--headless powershell.exe -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$Dir\windows-gate-ui.ps1`" -Dir `"$Dir`""
$xml = @"
<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Principals><Principal id="Author"><UserId>$user</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT5M</ExecutionTimeLimit><Enabled>true</Enabled><AllowStartOnDemand>true</AllowStartOnDemand><Priority>5</Priority></Settings>
  <Actions Context="Author"><Exec><Command>conhost.exe</Command><Arguments>$([Security.SecurityElement]::Escape($arg))</Arguments><WorkingDirectory>$Dir</WorkingDirectory></Exec></Actions>
</Task>
"@
[IO.File]::WriteAllText("$Dir\task.xml", $xml, [Text.Encoding]::Unicode)
schtasks /create /tn $task /xml "$Dir\task.xml" /f | Out-Null
Remove-Item "$Dir\ui-code.txt" -ErrorAction SilentlyContinue
schtasks /run /tn $task | Out-Null
$deadline = (Get-Date).AddSeconds(150)
while (-not (Test-Path "$Dir\ui-code.txt") -and (Get-Date) -lt $deadline) { Start-Sleep 1 }
schtasks /delete /tn $task /f | Out-Null
if (-not (Test-Path "$Dir\ui-code.txt")) {
  $fail += "--self-test-ui never reported (no logged-on user session for the InteractiveToken task?)"
} else {
  $code = (Get-Content "$Dir\ui-code.txt" -Raw).Trim()
  $ui = ((Get-Content "$Dir\ui-out.txt","$Dir\ui-err.txt" -ErrorAction SilentlyContinue) -join ' ').Trim()
  if ($code -eq '0') { "ok   --self-test-ui: $ui" } else { $fail += "--self-test-ui exit ${code}: $ui" }
}

# Defender again: anything it flagged in the gate folder while the program ran.
$hits = @(Get-MpThreatDetection -ErrorAction SilentlyContinue | ? { $_.InitialDetectionTime -ge $t0 -and (($_.Resources) -join ' ') -like "*$Dir*" })
foreach ($h in $hits) { $fail += "Defender detection $($h.ThreatID) on $(($h.Resources) -join ',')" }

if ($fail.Count -eq 0) { "GATE PASS"; exit 0 } else { "GATE FAIL: " + ($fail -join ' | '); exit 1 }
