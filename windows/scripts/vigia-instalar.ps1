# Instala (ou atualiza) o vigia do Coucou: copia vigia.ps1 para %LOCALAPPDATA%\Coucou, cria o
# vigia.vbs (que abre o PowerShell sem janela) e registra a tarefa CoucouBR-Vigia, que roda a cada
# 2 minutos enquanto o usuario esta logado. Pode rodar quantas vezes quiser: so troca o que mudou.
#
# Uso: powershell -ExecutionPolicy Bypass -File vigia-instalar.ps1            (instala ou atualiza)
#      powershell -ExecutionPolicy Bypass -File vigia-instalar.ps1 -Remover   (tira a tarefa)
param([switch]$Remover)
$ErrorActionPreference = 'Stop'
$nomeTarefa = 'CoucouBR-Vigia'
$pasta = Join-Path $env:LOCALAPPDATA 'Coucou'
$destino = Join-Path $pasta 'vigia.ps1'
$vbs = Join-Path $pasta 'vigia.vbs'

if ($Remover) {
  Unregister-ScheduledTask -TaskName $nomeTarefa -Confirm:$false -ErrorAction SilentlyContinue
  'vigia: tarefa removida'
  exit 0
}

New-Item -ItemType Directory -Force $pasta | Out-Null
$origem = Join-Path $PSScriptRoot 'vigia.ps1'
if (-not (Test-Path $origem)) { throw "vigia.ps1 nao encontrado em $PSScriptRoot" }
$novo = Get-Content $origem -Raw
$velho = if (Test-Path $destino) { Get-Content $destino -Raw } else { '' }
if ($novo -ne $velho) { Set-Content -Path $destino -Value $novo -Encoding ascii; 'vigia: script atualizado' }

$linha = 'CreateObject("WScript.Shell").Run "powershell.exe -NoProfile -ExecutionPolicy Bypass -File ""' + $destino + '""", 0, False'
if (-not (Test-Path $vbs) -or (Get-Content $vbs -Raw).Trim() -ne $linha) { Set-Content -Path $vbs -Value $linha -Encoding ascii }

if (Get-ScheduledTask -TaskName $nomeTarefa -ErrorAction SilentlyContinue) {
  'vigia: tarefa ja registrada'
  exit 0
}
$acao = New-ScheduledTaskAction -Execute 'wscript.exe' -Argument ('//B //Nologo "' + $vbs + '"')
$gatilho = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes 2) -RepetitionDuration (New-TimeSpan -Days 3650)
$config = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Minutes 1)
$principal = New-ScheduledTaskPrincipal -UserId ($env:USERDOMAIN + '\' + $env:USERNAME) -LogonType Interactive -RunLevel Limited
Register-ScheduledTask -TaskName $nomeTarefa -Action $acao -Trigger $gatilho -Settings $config -Principal $principal -Description 'Reabre o Coucou quando ele cai ou trava (vigia.ps1).' -Force | Out-Null
'vigia: tarefa registrada (a cada 2 minutos)'
