# Vigia do Coucou. Roda a cada 2 minutos (tarefa CoucouBR-Vigia, por vigia-instalar.ps1) e reabre
# o Coucou quando ele cai ou trava, para o atendimento do WhatsApp nao ficar parado.
#
# - Sumiu: reabre depois de 2 verificacoes seguidas sem o processo (uma troca de versao leva segundos).
# - Travou: se alguma janela dele fica "sem resposta" em 3 verificacoes seguidas (uns 4 a 6 minutos),
#   encerra e reabre.
# - Fechado de proposito (menu da bandeja, Configuracoes, atualizacao): o app grava fechado.flag ao
#   sair normalmente e o vigia deixa fechado. Queda e travamento nunca passam por ali. Uma marca mais
#   velha que a ultima ligacao do PC nao vale (o Coucou abre de novo quando o PC liga).
# - Ao reabrir, deixa reaberto-pelo-vigia.json: o Coucou, ao abrir, avisa o dono no WhatsApp quanto
#   tempo ficou fora do ar.
#
# Arquivos em %LOCALAPPDATA%\Coucou: vigia-estado.json, vigia.log, fechado.flag.
param(
  [string]$Exe = (Join-Path $env:LOCALAPPDATA 'Coucou\coucou.exe'),
  [string]$Nome = 'coucou',
  [string]$Pasta = (Join-Path $env:LOCALAPPDATA 'Coucou'),
  [int]$LimiteAusente = 2,
  [int]$LimiteTravado = 3,
  [switch]$SoVerificar
)
$ErrorActionPreference = 'Stop'
$arquivoLog = Join-Path $Pasta 'vigia.log'
$arquivoEstado = Join-Path $Pasta 'vigia-estado.json'
$arquivoFechado = Join-Path $Pasta 'fechado.flag'
$arquivoAviso = Join-Path $Pasta 'reaberto-pelo-vigia.json'

function Log($mensagem) {
  try {
    ("{0:yyyy-MM-dd HH:mm:ss} {1}" -f (Get-Date), $mensagem) | Out-File -FilePath $arquivoLog -Append -Encoding ascii
    $linhas = @(Get-Content $arquivoLog -ErrorAction SilentlyContinue)
    if ($linhas.Count -gt 400) { $linhas | Select-Object -Last 200 | Set-Content $arquivoLog -Encoding ascii }
  } catch {}
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class CoucouJanelas {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsHungAppWindow(IntPtr h);
  // True when some top-level window of the process does not answer messages (Windows: 5 s).
  public static bool AlgumaTravada(int pid, out int janelas) {
    int total = 0; bool travada = false;
    EnumWindows(delegate (IntPtr h, IntPtr l) {
      uint dono; GetWindowThreadProcessId(h, out dono);
      if (dono == (uint)pid) { total++; if (IsHungAppWindow(h)) travada = true; }
      return true;
    }, IntPtr.Zero);
    janelas = total;
    return travada;
  }
}
'@

try {
  New-Item -ItemType Directory -Force $Pasta | Out-Null
  $agora = Get-Date
  $estado = @{ ausente = 0; travado = 0; visto = '' }
  if (Test-Path $arquivoEstado) {
    try {
      $lido = Get-Content $arquivoEstado -Raw | ConvertFrom-Json
      $estado.ausente = [int]$lido.ausente; $estado.travado = [int]$lido.travado; $estado.visto = [string]$lido.visto
    } catch {}
  }

  $processo = Get-Process -Name $Nome -ErrorAction SilentlyContinue | Select-Object -First 1
  $acao = ''
  $situacao = ''
  if ($processo) {
    $estado.ausente = 0
    $janelas = 0
    $travado = [CoucouJanelas]::AlgumaTravada($processo.Id, [ref]$janelas)
    if ($travado) {
      $estado.travado++
      $situacao = "janela sem resposta ($($estado.travado)/$LimiteTravado)"
      if ($estado.travado -ge $LimiteTravado) { $acao = 'travado' }
    } else {
      $estado.travado = 0
      $estado.visto = $agora.ToString('yyyy-MM-dd HH:mm:ss')
      $situacao = "ok ($janelas janelas)"
    }
  } else {
    $estado.travado = 0
    $inicio = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
    if ((Test-Path $arquivoFechado) -and ((Get-Item $arquivoFechado).LastWriteTime -gt $inicio)) {
      $estado.ausente = 0
      $situacao = 'fechado pelo usuario: deixado fechado'
    } else {
      $estado.ausente++
      $situacao = "ausente ($($estado.ausente)/$LimiteAusente)"
      if ($estado.ausente -ge $LimiteAusente) { $acao = 'ausente' }
    }
  }

  if ($SoVerificar) {
    "situacao: $situacao; acao: $(if ($acao) { $acao } else { 'nenhuma' })"
    exit 0
  }
  if ($situacao -notlike 'ok*') { Log $situacao }

  if ($acao) {
    Log "reabrindo o Coucou ($acao)"
    Get-Process -Name $Nome -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    # O GOWA que o Coucou abriu fica orfao quando ele cai: o proximo Coucou abre os dele.
    Get-Process gowa* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 3
    $desde = 'antes'
    if ($estado.visto) { try { $desde = [datetime]::ParseExact($estado.visto, 'yyyy-MM-dd HH:mm:ss', $null).ToString('dd/MM HH:mm') } catch {} }
    $aviso = @{ motivo = $(if ($acao -eq 'travado') { 'travou' } else { 'fechou sozinho' }); desde = $desde; reaberto = $agora.ToString('dd/MM HH:mm') }
    ($aviso | ConvertTo-Json) | Set-Content -Path $arquivoAviso -Encoding ascii
    Start-Process -FilePath $Exe
    $estado.ausente = 0
    $estado.travado = 0
    Log 'Coucou reaberto'
  }
  ($estado | ConvertTo-Json) | Set-Content -Path $arquivoEstado -Encoding ascii
} catch {
  Log ("erro: " + $_.Exception.Message)
}
