# Проверка настоящей игры, около минуты: Windows Terminal и обычная консоль сразу.
# Главное меню, мостик, верфь, тренировочный ангар с лазером и прыжком, настройки, облики по Tab, пауза, победа, выход и продолжение, ячейки, испорченное сохранение. Отчёты и снимки в %TEMP%\moonfleet-check.
# Имя con.txt нельзя: в Windows con зарезервировано.
# NO_COLOR в окружении лишает игру цвета, поэтому убираем.
$env:NO_COLOR = $null
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$d = "$env:TEMP\moonfleet-check"; $root = Split-Path $PSScriptRoot
if (Test-Path $d) { Remove-Item "$d\*" }
New-Item -ItemType Directory -Force $d | Out-Null
$py = (Get-Command python).Source; $exe = "$root\moonfleet.exe"; $play = "$PSScriptRoot\play.py"
$easy = [IO.File]::ReadAllText("$root\config.toml") -replace '(?m)^waves = .*$', 'waves = [[5], [2, 4]]' -replace '(?m)^volume = [\d.]+', 'volume = 0.1' -replace '(?m)^music = [\d.]+', 'music = 0.2'
'wt', 'conhost' | ForEach-Object { [IO.File]::WriteAllText("$d\$_-easy.toml", $easy) }
wt.exe -w "mfcheck-$PID" --size 150,45 --title mf-wt --suppressApplicationTitle $py $play $exe "$d\wt.txt"
Start-Process conhost.exe -ArgumentList "`"$py`" `"$play`" `"$exe`" `"$d\conhost.txt`""
function Test-Done($f) { (Test-Path $f) -and (Select-String $f -Pattern '^END' -Quiet) }
$t = 0
while ($t -lt 120 -and -not ((Test-Done "$d\wt.txt") -and (Test-Done "$d\conhost.txt"))) { Start-Sleep 1; $t++ }
'wt', 'conhost' | ForEach-Object { "=== $_"; Get-Content "$d\$_.txt" -Encoding utf8 }
