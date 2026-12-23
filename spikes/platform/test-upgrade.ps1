# Installs NeoDLP 0.4.5, upgrades it with the packaged platform check and verifies the result.
# Changes the machine it runs on, so it refuses to run outside GitHub Actions.
param(
	[Parameter(Mandatory)][ValidateSet("nsis", "msi")][string]$Kind,
	[Parameter(Mandatory)][ValidateSet("x64", "arm64")][string]$Arch,
	[Parameter(Mandatory)][string]$Bundles
)
$ErrorActionPreference = "Stop"
# Annotations are readable without signing in, unlike logs.
trap { Write-Host "::error title=Upgrade test ($Kind)::$_"; exit 1 }
if (-not $env:GITHUB_ACTIONS) { throw "This installs and removes programs; run it in GitHub Actions only." }

function Get-Entries {
	$roots = "HKCU:", "HKLM:" | ForEach-Object {
		"$_\Software\Microsoft\Windows\CurrentVersion\Uninstall\*"
		"$_\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*"
	}
	@(Get-ItemProperty $roots -ErrorAction SilentlyContinue |
		Where-Object { $_.PSObject.Properties["DisplayName"] -and $_.DisplayName -eq "NeoDLP" } |
		Sort-Object PSPath -Unique)
}

function Install([string]$File, [string]$Log) {
	if ($Kind -eq "nsis") { $p = Start-Process $File "/S" -Wait -PassThru }
	else { $p = Start-Process msiexec "/i `"$File`" /qn /norestart /l*v `"$Log`"" -Wait -PassThru }
	# 3010: installed, wants a restart.
	if ($p.ExitCode -notin 0, 3010) { throw "$File exited with code $($p.ExitCode)" }
}

function Confirm-Entry([string]$Version) {
	$entries = Get-Entries
	$entries | Format-List DisplayName, DisplayVersion, InstallLocation, UninstallString, PSPath | Out-Host
	if ($entries.Count -ne 1) { throw "Expected one installed NeoDLP, found $($entries.Count)" }
	if ($entries[0].DisplayVersion -ne $Version) { throw "Expected $Version, found $($entries[0].DisplayVersion)" }
	$entries[0]
}

$existing = Get-Entries
if ($existing.Count -ne 0) { throw "NeoDLP is already installed; an earlier step didn't clean up" }

$oldName = if ($Kind -eq "nsis") { "NeoDLP_0.4.5_$Arch-setup.exe" } else { "NeoDLP_0.4.5_${Arch}_en-US.msi" }
$old = Join-Path $env:RUNNER_TEMP $oldName
Invoke-WebRequest "https://github.com/neosubhamoy/neodlp/releases/download/v0.4.5/$oldName" -OutFile $old
Install $old (Join-Path $env:OUT "old-$Kind-install.log")
$null = Confirm-Entry "0.4.5"

$filter = if ($Kind -eq "nsis") { "*-setup.exe" } else { "*.msi" }
$new = @(Get-ChildItem $Bundles -Recurse -Filter $filter)
if ($new.Count -ne 1) { throw "Expected one $Kind package, found $($new.Count)" }
Install $new[0].FullName (Join-Path $env:OUT "new-$Kind-install.log")
$entry = Confirm-Entry "1.0.0"

# The browser extension and autostart depend on these registry values.
$hive = if ($Kind -eq "nsis") { "HKCU:" } else { "HKLM:" }
$manifest = (Get-ItemProperty "$hive\Software\Google\Chrome\NativeMessagingHosts\com.neosubhamoy.neodlp").'(default)'
if (-not (Test-Path $manifest)) { throw "The Chrome manifest is missing: $manifest" }
$autostart = (Get-ItemProperty "$hive\Software\Microsoft\Windows\CurrentVersion\Run").NeoDLP
if ($autostart -notmatch '^"(.+neodlp\.exe)" --hidden$') { throw "Unexpected autostart entry: $autostart" }
$exe = $Matches[1]

$log = Join-Path $env:OUT "installed-$Kind-install.log"
$app = Start-Process $exe -Wait -PassThru -RedirectStandardOutput $log
Get-Content $log
$marker = if ($Kind -eq "nsis") { "NSS" } else { "MSI" }
if (-not (Select-String "__TAURI_BUNDLE_TYPE_VAR_$marker" $log -SimpleMatch -Quiet)) { throw "The package type marker is wrong" }
if ($app.ExitCode -ne 0) { throw "The installed app's checks failed with code $($app.ExitCode)" }

if ($Kind -eq "nsis") {
	Start-Process $entry.UninstallString.Trim('"') "/S" -Wait
} else {
	Start-Process msiexec "/x $($entry.PSChildName) /qn /norestart" -Wait
}
# The NSIS uninstaller continues in a copy of itself after the first process ends.
for ($i = 0; $i -lt 30 -and (Get-Entries).Count -ne 0; $i++) { Start-Sleep 1 }
if ((Get-Entries).Count -ne 0) { throw "NeoDLP is still installed after uninstalling" }
Write-Host "Upgrade with $Kind works"
