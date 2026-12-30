# Prova do `--dentro` (só no CI): uma janela qualquer faz de app, e o jogo tem de a ocupar, seguir o tamanho e fechar com ela.
# Uso: provar_dentro.ps1 PLAYER.exe JOGO
param([string]$player, [string]$jogo)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class U {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int e, t, d, b; }
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr j, uint q);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr j);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr j, out R r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr j, out uint p);
}
'@
[U]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
$f = New-Object System.Windows.Forms.Form
$f.Text = 'app'; $f.ClientSize = '900,520'; $f.BackColor = 'Red'; $f.StartPosition = 'Manual'; $f.Location = '40,40'; $f.TopMost = $true
# Faz de tela da app: tem de ficar escondida com o jogo à frente.
$t = New-Object System.Windows.Forms.Panel; $t.Dock = 'Fill'; $t.BackColor = 'Lime'; $f.Controls.Add($t)
$f.Show()
function Esperar($s) { $t = [DateTime]::Now.AddSeconds($s); while ([DateTime]::Now -lt $t) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 15 } }
function Conferir($p, $nome) {
  $filha = [U]::GetWindow($f.Handle, 5)
  if ([U]::IsWindowVisible($t.Handle)) { throw "${nome}: a tela da app ficou à mostra" }
  if ($filha -eq [IntPtr]::Zero) { throw "${nome}: o jogo não está dentro da app" }
  $dono = 0; [U]::GetWindowThreadProcessId($filha, [ref]$dono) | Out-Null
  if ($dono -ne $p.Id) { throw "${nome}: a filha não é do jogo" }
  if (-not [U]::IsWindowVisible($filha)) { throw "${nome}: o jogo está escondido" }
  $r = New-Object U+R; [U]::GetClientRect($filha, [ref]$r) | Out-Null
  $c = $f.ClientSize
  Write-Host "${nome}: app $($c.Width)x$($c.Height), jogo $($r.d)x$($r.b)"
  if ($r.d -ne $c.Width -or $r.b -ne $c.Height) { throw "${nome}: o tamanho não é o da app" }
  $b = New-Object System.Drawing.Bitmap $c.Width, $c.Height
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($f.PointToScreen('0,0'), '0,0', $c)
  $b.Save("$PWD\dentro_$nome.png")
}
$p = Start-Process -PassThru -NoNewWindow $player -ArgumentList @('--jogo', $jogo, '--app', 'Prova', '--id-jogo', 'prova', '--pasta-save', "$PWD\saves", '--dentro', "$($f.Handle)")
$null = $p.Handle # sem isto o PowerShell não guarda o código de saída
Esperar 5
if ($p.HasExited) { throw "o jogo fechou ($($p.ExitCode))" }
Conferir $p 'abriu'
$f.ClientSize = '640,600'; Esperar 2
Conferir $p 'mudou'
$f.Close(); Esperar 3
if (-not $p.HasExited) { $p.Kill(); throw 'o jogo ficou aberto sem a app' }
Write-Host "fechou com a app ($($p.ExitCode))"
if ($p.ExitCode -ne 0) { throw 'o jogo falhou ao fechar' }
