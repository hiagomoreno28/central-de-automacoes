# Prepara a pasta de dados da Central neste computador: %LOCALAPPDATA%\Central de Automacoes\dados
# O gerar_nativo.ps1 chama este arquivo; o raiz.txt do programa aponta para essa pasta. Os dados das empresas (cadastro,
# históricos, fechamento) ficam só nela, fora do repositório e do OneDrive. NADA que já está nela é trocado, fora as regras
# gerais (cadastro\geral), o _modelo e o LEIAME.md do cadastro, que vêm sempre do repositório.
# Uso sozinho: powershell -ExecutionPolicy Bypass -File dados_locais.ps1 [-Origem pasta]
#   -Origem: de onde trazer os dados das empresas que ainda faltam (ex.: uma cópia de segurança). Sem ela, só na primeira
#   vez (nenhuma empresa nos dados), procura na própria pasta do repositório.
param([string]$Origem = "", [string]$Destino = "")
$ErrorActionPreference = "Stop"
$repo = $PSScriptRoot
if (-not $Destino) { $Destino = Join-Path (Join-Path $env:LOCALAPPDATA "Central de Automacoes") "dados" }
if ($Origem) {
    if (-not (Test-Path -LiteralPath $Origem -PathType Container)) { throw "Não achei a pasta de origem: $Origem" }
    $Origem = (Resolve-Path -LiteralPath $Origem).ProviderPath
}

# Copia um arquivo; sem -Trocar, o que já existe no destino fica como está. Devolve $true se copiou.
function Copiar([string]$De, [string]$Para, [switch]$Trocar) {
    if (-not $Trocar -and (Test-Path -LiteralPath $Para)) { return $false }
    New-Item -ItemType Directory -Force -Path (Split-Path $Para -Parent) | Out-Null
    Copy-Item -LiteralPath $De -Destination $Para -Force
    if ((Get-FileHash -LiteralPath $De).Hash -ne (Get-FileHash -LiteralPath $Para).Hash) { throw "A cópia de $De não conferiu." }
    return $true
}

# Copia os arquivos de uma pasta (com as subpastas). Devolve quantos copiou.
function CopiarPasta([string]$De, [string]$Para, [switch]$Trocar) {
    $n = 0
    if (Test-Path -LiteralPath $De -PathType Container) {
        $base = (Resolve-Path -LiteralPath $De).ProviderPath.TrimEnd('\', '/')
        foreach ($f in Get-ChildItem -LiteralPath $base -Recurse -File) {
            if (Copiar $f.FullName (Join-Path $Para $f.FullName.Substring($base.Length + 1)) -Trocar:$Trocar) { $n++ }
        }
    }
    return $n
}

# As empresas de uma pasta de dados (as pastas com "_" não são empresas)
function Empresas([string]$Pasta) {
    $p = Join-Path (Join-Path $Pasta "cadastro") "empresas"
    if (-not (Test-Path -LiteralPath $p)) { return }
    Get-ChildItem -LiteralPath $p -Directory | Where-Object {
        $_.Name -notlike "_*" -and (Test-Path -LiteralPath (Join-Path $_.FullName "empresa.json"))
    }
}

# As pastas das automações: as que têm CONTEXTO.md, na raiz do repositório ou uma abaixo ("Revisão\Folha")
$automacoes = @()
foreach ($d in Get-ChildItem -LiteralPath $repo -Directory | Where-Object { $_.Name -notin "nativo", "docs", "cadastro", "nfse-nacional" }) {
    if (Test-Path -LiteralPath (Join-Path $d.FullName "CONTEXTO.md")) { $automacoes += $d.Name }
    foreach ($s in Get-ChildItem -LiteralPath $d.FullName -Directory) {
        if (Test-Path -LiteralPath (Join-Path $s.FullName "CONTEXTO.md")) { $automacoes += (Join-Path $d.Name $s.Name) }
    }
}
foreach ($a in $automacoes) { New-Item -ItemType Directory -Force -Path (Join-Path $Destino $a) | Out-Null }

# 1. dados das empresas
$primeira = -not @(Empresas $Destino).Count
if (-not $Origem -and $primeira) { $Origem = $repo }
$n = 0
if ($Origem) {
    foreach ($e in @(Empresas $Origem)) {
        $n += CopiarPasta $e.FullName (Join-Path (Join-Path (Join-Path $Destino "cadastro") "empresas") $e.Name)
    }
    $n += CopiarPasta (Join-Path $Origem "fechamento") (Join-Path $Destino "fechamento")
    foreach ($nome in "central.json", "central_historico.json") {
        $de = Join-Path $Origem $nome
        if ((Test-Path -LiteralPath $de) -and (Copiar $de (Join-Path $Destino $nome))) { $n++ }
    }
    # históricos, receitas, regras e calibração de cada automação
    foreach ($a in $automacoes) {
        $pasta = Join-Path $Origem $a
        if (-not (Test-Path -LiteralPath $pasta)) { continue }
        foreach ($f in Get-ChildItem -LiteralPath $pasta -File | Where-Object { $_.Extension -eq ".json" }) {
            if (Copiar $f.FullName (Join-Path (Join-Path $Destino $a) $f.Name)) { $n++ }
        }
        $n += CopiarPasta (Join-Path $pasta "alvos") (Join-Path (Join-Path $Destino $a) "alvos")
    }
}

# 2. o que vem com o programa: regras gerais e modelo sempre; receitas e regras editáveis, só se faltarem
$cad = Join-Path $repo "cadastro"
$null = CopiarPasta (Join-Path $cad "geral") (Join-Path (Join-Path $Destino "cadastro") "geral") -Trocar
$null = CopiarPasta (Join-Path (Join-Path $cad "empresas") "_modelo") (Join-Path (Join-Path (Join-Path $Destino "cadastro") "empresas") "_modelo") -Trocar
$null = Copiar (Join-Path $cad "LEIAME.md") (Join-Path (Join-Path $Destino "cadastro") "LEIAME.md") -Trocar
foreach ($a in $automacoes) {
    $pasta = Join-Path $repo $a
    foreach ($nome in "receitas.json", "regras.json") {
        $de = Join-Path $pasta $nome
        if (Test-Path -LiteralPath $de) { $null = Copiar $de (Join-Path (Join-Path $Destino $a) $nome) }
    }
    $null = CopiarPasta (Join-Path $pasta "alvos") (Join-Path (Join-Path $Destino $a) "alvos")
}

$total = @(Empresas $Destino).Count
Write-Host "Dados em ${Destino}: $total empresa(s), $n arquivo(s) trazido(s) de $(if ($Origem) { $Origem } else { 'nenhum lugar (já estavam aqui)' })"
if (-not $total) { Write-Warning "Nenhuma empresa nos dados. Se elas estão em outra pasta (uma cópia de segurança), rode: dados_locais.ps1 -Origem <pasta>" }
