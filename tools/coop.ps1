# Кооператив двумя настоящими копиями игры, около минуты. Шесть пар в две очереди, чтобы не душить компьютер: через меню дома и через интернет, ключами через интернет по кодам, без помех, с задержкой и потерями, с обрывом.
# Окна в это время не трогать. Отчёты и снимки в %TEMP%\moonfleet-coop.
# Только некоторые пары: coop.ps1 menu,net
param([string[]]$Only)
$env:NO_COLOR = $null
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$d = "$env:TEMP\moonfleet-coop"; $root = Split-Path $PSScriptRoot
if (Test-Path $d) { Remove-Item "$d\*" }
New-Item -ItemType Directory -Force $d | Out-Null
$py = (Get-Command python).Source; $exe = "$root\moonfleet.exe"
$easy = [IO.File]::ReadAllText("$root\config.toml") -replace '(?m)^waves = .*$', 'waves = [[5], [2, 4]]' -replace '(?m)^volume = [\d.]+', 'volume = 0.05' -replace '(?m)^music = [\d.]+', 'music = 0.0'
$pairs = @(@('menu', 'menu', '-'), @('menunet', 'menunet', '-'), @('net', 'internet', '-'), @('clean', 7790, '-'), @('laggy', 7791, 'delay=75,jitter=20,loss=5'), @('cut', 7792, 'delay=25,cut=13-19'))
if ($Only) { $pairs = @($pairs | Where-Object { $Only -contains $_[0] }) }
function Test-Done($f) { (Test-Path $f) -and (Select-String $f -Pattern '^END' -Quiet) }
for ($i = 0; $i -lt $pairs.Count; $i += 3) {
    $files = foreach ($p in $pairs[$i..($i + 2)] | Where-Object { $_ }) {
        foreach ($role in 'host', 'guest') {
            $f = "$d\$($p[0])-$role"
            [IO.File]::WriteAllText("$f.toml", $easy)
            Start-Process conhost.exe -ArgumentList "`"$py`" `"$PSScriptRoot\coop.py`" `"$exe`" `"$f.txt`" $role $($p[1]) $($p[2])"
            "$f.txt"
            # Второй подключается к уже созданной игре: создателю даём время открыться.
            Start-Sleep -Milliseconds $(if ($role -eq 'host') { 1800 } else { 400 })
        }
    }
    $t = 0
    while ($t -lt 130 -and @($files | Where-Object { -not (Test-Done $_) }).Count) { Start-Sleep 1; $t++ }
    $files | ForEach-Object { "=== $(Split-Path $_ -Leaf)"; Get-Content $_ -Encoding utf8 }
}
