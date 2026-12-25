# Installs the built installer on a clean Windows machine and checks that the app really records.
$ErrorActionPreference = 'Stop'
$evidence = New-Item -ItemType Directory -Force smoke
$installer = Get-ChildItem target/release/bundle/nsis/*.exe | Select-Object -First 1
Start-Process $installer.FullName -ArgumentList '/S' -Wait

$exe = Join-Path $env:LOCALAPPDATA 'Tempo\Tempo.exe'
if (-not (Test-Path $exe)) { throw "Tempo.exe was not installed at $exe" }

$report = Join-Path $evidence 'self-test.txt'
$run = Start-Process $exe -ArgumentList '--self-test', "`"$report`"" -Wait -PassThru
Get-Content $report
if ($run.ExitCode -ne 0) { throw "self-test exited with $($run.ExitCode)" }

function Save-Screen($name) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
  [System.Drawing.Graphics]::FromImage($bitmap).CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
  $bitmap.Save((Join-Path $evidence "$name.png"))
}

$database = Join-Path $env:LOCALAPPDATA 'com.vormelacore.tempo\tempo.db'

# First launch: the onboarding window, and nothing recorded before consent.
$app = Start-Process $exe -PassThru
Start-Sleep -Seconds 20
if ($app.HasExited) { throw 'Tempo exited on first launch' }
Save-Screen 'first-launch'
if (-not (Test-Path $database)) { throw "no database at $database" }
python scripts/smoke_db.py expect-empty $database
if ($LASTEXITCODE -ne 0) { throw 'activity was recorded before onboarding' }
Stop-Process -Id $app.Id -Force
Start-Sleep -Seconds 2

# Second launch, with onboarding completed: the collector must record the window in front.
python scripts/smoke_db.py onboard $database
$app = Start-Process $exe -PassThru
Start-Sleep -Seconds 8
$notepad = Start-Process notepad -PassThru
Start-Sleep -Seconds 12
Save-Screen 'recording'
if ($app.HasExited) { throw 'Tempo exited while recording' }
python scripts/smoke_db.py report $database | Tee-Object (Join-Path $evidence 'recorded.txt')
if ($LASTEXITCODE -ne 0) { throw 'nothing was recorded' }
Stop-Process -Id $app.Id -Force
Stop-Process -Id $notepad.Id -Force -ErrorAction SilentlyContinue
