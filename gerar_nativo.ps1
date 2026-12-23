# Gera a Central de Automações nativa (Rust) em %LOCALAPPDATA%\Programs\Central de Automacoes Nativa
# Uso: powershell -ExecutionPolicy Bypass -File gerar_nativo.ps1 [-Origem pasta]   (fechar a Central nativa antes)
# Os dados das empresas ficam em %LOCALAPPDATA%\Central de Automacoes\dados (ver dados_locais.ps1; -Origem é de lá).
# A Central Python (gerar_central.ps1) saiu do repo em 06/12/2026; se ainda estiver instalada no PC, não é mais atualizada.
# Precisa do Rust uma vez: https://rustup.rs (alvo x86_64-pc-windows-msvc). Versões das bibliotecas: nativo\Cargo.lock.
param([string]$Origem = "")
$ErrorActionPreference = "Stop"
$raiz = $PSScriptRoot
$nome = "Central de Automacoes Nativa"
$exe = "central-nativa.exe"
$app = Join-Path (Join-Path $env:LOCALAPPDATA "Programs") $nome

if (Get-Process -Name "central-nativa" -ErrorAction SilentlyContinue) { throw "Feche a Central nativa antes de gerar." }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw "cargo não encontrado. Instale o Rust: https://rustup.rs" }

& cargo build --release --locked --manifest-path (Join-Path $raiz "nativo\Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "cargo build falhou. A Central nativa instalada não foi alterada." }

# leitor de PDF (pdfium.dll, ao lado do .exe): baixado uma vez para nativo\pdfium, na versão do pdfium-render
# (nativo\Cargo.toml) e conferido pelo sha256, o mesmo do .github\workflows\nativo.yml
$pdfium = Join-Path $raiz "nativo\pdfium"
$dll = Join-Path $pdfium "bin\pdfium.dll"
if (-not (Test-Path $dll)) {
    New-Item -ItemType Directory -Force -Path $pdfium | Out-Null
    $tgz = Join-Path $pdfium "pdfium-win-x64.tgz"
    Invoke-WebRequest "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7881/pdfium-win-x64.tgz" -OutFile $tgz
    if ((Get-FileHash $tgz -Algorithm SHA256).Hash -ne "73CC0DE638AC2095E7445BF56A38200A5B7C7CA0E9F4BA144598F2457377AC08") {
        Remove-Item $tgz; throw "pdfium baixado não confere com o sha256 esperado. A Central nativa instalada não foi alterada."
    }
    & tar -xzf $tgz -C $pdfium
    if ($LASTEXITCODE -ne 0) { throw "Não consegui abrir $tgz." }
}
# a pasta dos dados antes do programa: se ela falhar, a Central instalada continua como estava
$dados = Join-Path (Join-Path $env:LOCALAPPDATA "Central de Automacoes") "dados"
& (Join-Path $raiz "dados_locais.ps1") -Origem $Origem -Destino $dados
# o .exe (fontes e ícone vão dentro) e o pdfium.dll; copia por cima do antigo, que só é trocado se a cópia der certo
New-Item -ItemType Directory -Force -Path $app | Out-Null
$novo = Join-Path $app "$exe.novo"
Copy-Item (Join-Path $raiz "nativo\target\release\$exe") $novo -Force
Move-Item $novo (Join-Path $app $exe) -Force
Copy-Item $dll (Join-Path $app "pdfium.dll") -Force
Set-Content -Path (Join-Path $app "raiz.txt") -Value $dados -Encoding utf8

# atalho na Área de Trabalho
$atalho = Join-Path ([Environment]::GetFolderPath("Desktop")) "Central de Automações (nativa).lnk"
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($atalho)
$s.TargetPath = Join-Path $app $exe
$s.WorkingDirectory = $app
$s.Save()
Write-Host "Gerado em $app"
