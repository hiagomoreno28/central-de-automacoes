//! Conferência da Folha: a regra do `Revisão/Folha/conferencia_folha.py`, sem tela. Lê o balancete e os
//! relatórios da folha em PDF do Domínio (pelo `leitura::plumber`, o mesmo texto do pdfplumber do `.py`), tira
//! de cada relatório os valores das regras (rótulo e coluna, por centro de custo, por empregado com data no mês,
//! férias proporcionais aos dias) e confere o débito e o crédito de cada conta da folha com a fórmula dela.
//! Também os textos da tela e o CSV.

pub mod tela;

use crate::balancete::{Balancete, Conta, Saldo};
use crate::comum::formula::{self, ErroFormula};
use crate::comum::{linhas_py, round2, soma_py};
use chrono::NaiveDate;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// As regras padrão (o `PADRAO` do `.py`), calibradas com os PDFs da Cd Produtos de 09/2026.
pub const PADRAO: &str = include_str!("padrao.json");

pub fn padrao() -> Value {
    serde_json::from_str(PADRAO).expect("padrao.json")
}

/// Diferença máxima aceita (centavos de arredondamento).
pub const TOLERANCIA: f64 = 0.01;

/// O `SyntaxError` do `ast.parse` (o `.py` troca a mensagem do Python, que muda de versão para versão, por esta).
pub const ERRO_DIGITACAO: &str = "erro de digitação: confira parênteses e operadores";

pub fn nome_lado(lado: &str) -> String {
    match lado {
        "debito" => "Débito".into(),
        "credito" => "Crédito".into(),
        "c-d" => "Créd − Déb".into(),
        outro => outro.into(),
    }
}

static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-?\d{1,3}(?:\.\d{3})*,\d{2}").unwrap());
// 1754  2.1.3.01.00008  SALARIOS A PAGAR  139.458,27C  173.195,03  184.191,04  150.454,28C
static LINHA_BAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(\d+)\s+(\d[\d.]*)\s+(.+?)\s+(-?[\d.]+,\d{2}[DC]?)\s+(-?[\d.]+,\d{2})\s+(-?[\d.]+,\d{2})\s+(-?[\d.]+,\d{2}[DC]?)\s*$",
    )
    .unwrap()
});
// "50EVERTON SOUSA..." ou "289 CLARICE..."
static EMPREGADO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\s*[A-Za-zÀ-ÿ]").unwrap());
static DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{2}/(\d{2}/\d{4})").unwrap());
static DATA_INTEIRA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{2}/\d{2}/\d{4}").unwrap());

/// Minúsculas sem acento, com o mesmo tamanho do texto (para achar posições): de cada caractere, o 1º da
/// decomposição.
pub fn norm(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.chars()
        .flat_map(|c| {
            let c0 = std::iter::once(c).nfkd().next().unwrap_or(c);
            c0.to_lowercase()
        })
        .collect()
}

/// "5.339.656,37C" -> (5339656.37, "C")
pub fn num(s: &str) -> Saldo {
    crate::balancete::num(s)
}

/// (valor, "C"/"D") -> número com sinal: C positivo, D negativo.
pub fn saldo(par: &Saldo) -> f64 {
    if par.1 == "D" {
        -par.0
    } else {
        par.0
    }
}

pub fn brl(v: Option<f64>) -> String {
    crate::balancete::brl(v)
}

fn brl_v(v: f64) -> String {
    brl(Some(v))
}

/// `int(x)` do Python para um campo das regras (número, texto com número ou booleano).
fn inteiro(v: Option<&Value>, padrao: i64) -> i64 {
    match v {
        None | Some(Value::Null) => padrao,
        Some(Value::Bool(b)) => i64::from(*b),
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f.trunc() as i64))
            .unwrap_or(padrao),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(padrao),
        Some(_) => padrao,
    }
}

/// Índice do Python (negativo conta do fim); `None` = fora da lista.
fn indice(tam: usize, i: i64) -> Option<usize> {
    let tam = tam as i64;
    let j = if i < 0 { tam + i } else { i };
    (0..tam).contains(&j).then_some(j as usize)
}

// ---------------------------------------------------------------- leitura

/// O balancete a partir do texto do PDF (cabeçalho e contas; a mesma linha do `.py`, mais solta que a da Revisão
/// do Balancete).
pub fn ler_balancete_texto(caminho: &str, texto: &str) -> Balancete {
    let mut cab = Vec::new();
    let corte = Regex::new(r"\s{2,}|Folha:|Número livro:").unwrap();
    for chave in ["Empresa", "C.N.P.J.", "Período"] {
        let rx = Regex::new(&format!(r"{}:\s*(.+)", regex::escape(chave))).unwrap();
        if let Some(m) = rx.captures(texto) {
            let v = corte.split(&m[1]).next().unwrap_or("").trim().to_string();
            cab.push((chave.to_string(), v));
        }
    }
    let mut contas = Vec::new();
    for linha in linhas_py(texto) {
        let Some(m) = LINHA_BAL.captures(linha) else {
            continue;
        };
        contas.push(Conta {
            codigo: m[1].to_string(),
            classificacao: m[2].to_string(),
            descricao: m[3].trim().to_string(),
            saldo_anterior: num(&m[4]),
            debito: num(&m[5]).0,
            credito: num(&m[6]).0,
            saldo_atual: num(&m[7]),
            analitica: true,
        });
    }
    let maes = crate::balancete::analiticas(contas.iter().map(|c| c.classificacao.as_str()));
    for c in &mut contas {
        c.analitica = !maes.contains(&c.classificacao);
    }
    Balancete {
        cab,
        contas,
        texto: texto.to_string(),
        caminho: caminho.to_string(),
    }
}

/// O balancete do PDF.
pub fn ler_balancete(caminho: &str) -> Result<Balancete, String> {
    let texto = ler_pdf(caminho)?;
    Ok(ler_balancete_texto(caminho, &texto))
}

/// O texto de um PDF (o `leitura_pdf.texto_pdf` do `.py`).
pub fn ler_pdf(caminho: &str) -> Result<String, String> {
    leitura::pdf::texto_como_pdfplumber(Path::new(caminho), true, false).map_err(|e| e.to_string())
}

pub fn achar_conta<'a>(contas: &'a [Conta], r: &str) -> Option<&'a Conta> {
    let r = norm(r.trim());
    contas
        .iter()
        .find(|c| r == c.codigo || r == c.classificacao || norm(&c.descricao) == r)
}

/// MM/AAAA do relatório ("Competência: 09/2026" ou "no período de 01/09/2026 a ...") ou do balancete
/// ("Período: ... - 31/08/2026").
pub fn competencia(texto: &str) -> Option<String> {
    static PADROES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            Regex::new(r"Compet[êe]ncia:\s*(\d{2}/\d{4})").unwrap(),
            Regex::new(r"per[íi]odo de \d{2}/(\d{2}/\d{4})").unwrap(),
            Regex::new(r"Per[íi]odo:.*?-\s*\d{2}/(\d{2}/\d{4})").unwrap(),
        ]
    });
    PADROES
        .iter()
        .find_map(|rx| rx.captures(texto).map(|m| m[1].to_string()))
}

/// O tipo de relatório pelo nome do arquivo.
pub fn identificar(nome_arquivo: &str, regras: &Value) -> Option<String> {
    let n = norm(nome_arquivo);
    regras
        .get("relatorios")?
        .as_object()?
        .iter()
        .find_map(|(tipo, chaves)| {
            chaves
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .any(|k| n.contains(&norm(k)))
                .then(|| tipo.clone())
        })
}

/// Soma as linhas de empregado cuja n-ésima data é da competência (ex.: férias que começam no mês).
fn extrair_por_empregado(texto: &str, cfg: &Value, comp: Option<&str>) -> Option<f64> {
    let proprio = competencia(texto);
    let comp = comp.map(String::from).or(proprio)?;
    let k = inteiro(cfg.get("data_no_mes"), 0);
    let coluna = inteiro(cfg.get("coluna"), 1);
    let pular = inteiro(cfg.get("linha"), 0);
    let linhas = linhas_py(texto);
    let mut total = 0.0;
    for (n, linha) in linhas.iter().enumerate() {
        let datas: Vec<&str> = DATA
            .captures_iter(linha)
            .map(|m| m.get(1).unwrap().as_str())
            .collect();
        if !EMPREGADO.is_match(linha) || (datas.len() as i64) < k {
            continue;
        }
        let Some(d) = indice(datas.len(), k - 1).map(|i| datas[i]) else {
            continue;
        };
        let alvo = n as i64 + pular;
        if d != comp || alvo >= linhas.len() as i64 || alvo < 0 {
            continue;
        }
        let nums: Vec<&str> = NUM
            .find_iter(linhas[alvo as usize])
            .map(|m| m.as_str())
            .collect();
        let idx = if coluna > 0 { coluna - 1 } else { coluna };
        if let Some(i) = indice(nums.len(), idx) {
            total += num(nums[i]).0;
        }
    }
    Some(round2(total))
}

fn data(t: &str) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(
        t[6..].parse().ok()?,
        t[3..5].parse().ok()?,
        t[..2].parse().ok()?,
    )
}

/// (dias de `ini` a `fim` dentro da competência MM/AAAA, total de dias de `ini` a `fim`)
fn dias(ini: &str, fim: &str, comp: &str) -> Option<(i64, i64)> {
    let (a, b) = (data(ini)?, data(fim)?);
    let (m, y): (u32, i32) = (comp[..2].parse().ok()?, comp[3..].parse().ok()?);
    let c_ini = NaiveDate::from_ymd_opt(y, m, 1)?;
    let c_fim = NaiveDate::from_ymd_opt(y, m, crate::comum::ultimo_dia(m, y))?;
    let dentro = (b.min(c_fim) - a.max(c_ini)).num_days() + 1;
    Some((dentro.max(0), (b - a).num_days() + 1))
}

/// Relação de Férias: proventos de cada empregado na parte do gozo (e do abono) que cai na competência.
fn extrair_ferias_proporcionais(texto: &str, comp: Option<&str>) -> Option<f64> {
    let proprio = competencia(texto);
    let comp = comp.map(String::from).or(proprio)?;
    let linhas = linhas_py(texto);
    let mut total = 0.0;
    for n in 0..linhas.len().saturating_sub(1) {
        let linha = linhas[n];
        if !EMPREGADO.is_match(linha) {
            continue;
        }
        let ini: Vec<&str> = DATA_INTEIRA.find_iter(linha).map(|m| m.as_str()).collect();
        let fim: Vec<&str> = DATA_INTEIRA
            .find_iter(linhas[n + 1])
            .map(|m| m.as_str())
            .collect();
        let nums: Vec<f64> = NUM.find_iter(linha).map(|m| num(m.as_str()).0).collect();
        if ini.len() < 2 || fim.len() < 2 || nums.len() < 6 {
            continue;
        }
        let (vf, ab, terco, adiant13, outros) = (nums[0], nums[1], nums[2], nums[3], nums[4]);
        let Some((dentro, ds)) = dias(ini[1], fim[1], &comp).filter(|d| d.1 != 0) else {
            continue;
        };
        let terco_f = round2(vf / 3.0);
        // cada parte arredondada, como o Domínio
        let mut v =
            round2(vf * dentro as f64 / ds as f64) + round2(terco_f * dentro as f64 / ds as f64);
        if ini.len() >= 3 && fim.len() >= 3 && ab != 0.0 {
            if let Some((da, dsa)) = dias(ini[2], fim[2], &comp).filter(|d| d.1 != 0) {
                v += round2(ab * da as f64 / dsa as f64)
                    + round2((terco - terco_f) * da as f64 / dsa as f64);
            }
        }
        if ini[1][3..] == comp {
            v += adiant13 + outros;
        }
        total += v;
    }
    Some(round2(total))
}

/// Só as linhas dos centros de custo pedidos (de "C.Custos: X" até o próximo "C.Custos:").
fn linhas_da_secao<'a>(linhas: &[&'a str], secoes: &Value) -> Vec<&'a str> {
    let secoes: Vec<String> = match secoes {
        Value::String(s) => vec![norm(s)],
        Value::Array(a) => a.iter().map(|x| norm(&nucleo::py::texto(x))).collect(),
        outro => vec![norm(&nucleo::py::texto(outro))],
    };
    let mut dentro = false;
    let mut r = Vec::new();
    for linha in linhas {
        let n = norm(linha);
        if n.starts_with("c.custos:") {
            dentro = secoes.iter().any(|x| n.contains(x.as_str()));
        } else if dentro {
            r.push(*linha);
        }
    }
    r
}

/// Procura o rótulo nas linhas do texto e pega o número indicado depois dele.
pub fn extrair_valor(texto: &str, cfg: &Value, comp: Option<&str>) -> Option<f64> {
    if cfg.get("data_no_mes").is_some() {
        return extrair_por_empregado(texto, cfg, comp);
    }
    if nucleo::py::verdadeiro(cfg.get("ferias_dias_no_mes")) {
        return extrair_ferias_proporcionais(texto, comp);
    }
    let alvo: Vec<char> = norm(&nucleo::py::texto_ou_vazio(cfg.get("rotulo")))
        .chars()
        .collect();
    let alvo_s: String = alvo.iter().collect();
    let coluna = inteiro(cfg.get("coluna"), 1);
    let pular = inteiro(cfg.get("linha"), 0);
    let mut linhas = linhas_py(texto);
    if let Some(s) = cfg.get("secao").filter(|s| nucleo::py::verdadeiro(Some(s))) {
        linhas = linhas_da_secao(&linhas, s);
    }
    let mut achados = Vec::new();
    for (n, linha) in linhas.iter().enumerate() {
        let nl = norm(linha);
        let Some(b) = nl.find(&alvo_s) else {
            continue;
        };
        let nums: Vec<String> = if pular != 0 {
            // números na linha de baixo (ex.: descontos das férias)
            let alvo_l = n as i64 + pular;
            if alvo_l >= linhas.len() as i64 || alvo_l < 0 {
                continue;
            }
            NUM.find_iter(linhas[alvo_l as usize])
                .map(|m| m.as_str().to_string())
                .collect()
        } else {
            let i = nl[..b].chars().count();
            let resto: String = linha.chars().skip(i + alvo.len()).collect();
            NUM.find_iter(&resto)
                .map(|m| m.as_str().to_string())
                .collect()
        };
        let idx = if coluna > 0 { coluna - 1 } else { coluna };
        if let Some(k) = indice(nums.len(), idx) {
            achados.push(num(&nums[k]).0);
        }
    }
    if achados.is_empty() {
        return None;
    }
    match cfg
        .get("ocorrencia")
        .and_then(Value::as_str)
        .unwrap_or("primeira")
    {
        "somar" => Some(round2(soma_py(achados))),
        "ultima" => achados.last().copied(),
        _ => achados.first().copied(),
    }
}

/// Calcula a fórmula só com + - * / e nomes de valores (o `avaliar` do `.py`); valor `None` = sem dados.
pub fn avaliar(formula: &str, valores: &HashMap<String, Option<f64>>) -> Result<f64, ErroFormula> {
    formula::avaliar(
        formula,
        |k| valores.get(k).copied().flatten(),
        ERRO_DIGITACAO,
    )
}

// ---------------------------------------------------------------- conferência

/// Um valor lido dos relatórios: nome, valor somado dos PDFs e de onde faltou.
#[derive(Debug, Clone, PartialEq)]
pub struct Valor {
    pub nome: String,
    pub valor: Option<f64>,
    pub origem: String,
}

/// Os textos de cada tipo de relatório, na ordem em que foram carregados.
pub type Textos = [(String, Vec<String>)];

fn do_tipo<'a>(textos: &'a Textos, tipo: &str) -> &'a [String] {
    textos
        .iter()
        .find(|(t, _)| t == tipo)
        .map_or(&[], |(_, v)| v.as_slice())
}

/// Soma o valor de cada PDF do tipo (um por empresa).
pub fn valores(regras: &Value, textos: &Textos, comp: Option<&str>) -> Vec<Valor> {
    let mut saida = Vec::new();
    let Some(vs) = regras.get("valores").and_then(Value::as_object) else {
        return saida;
    };
    for (nome, cfg) in vs {
        let rel = nucleo::py::texto_ou_vazio(cfg.get("relatorio"));
        let ts = do_tipo(textos, &rel);
        if ts.is_empty() {
            saida.push(Valor {
                nome: nome.clone(),
                valor: None,
                origem: "relatório não carregado".into(),
            });
            continue;
        }
        let mut partes: Vec<Option<f64>> = ts.iter().map(|t| extrair_valor(t, cfg, comp)).collect();
        if let Some(p) = cfg.get("padrao") {
            // rubrica que pode não existir no mês
            for x in &mut partes {
                if x.is_none() {
                    *x = p.as_f64();
                }
            }
        }
        let achados: Vec<f64> = partes.iter().flatten().copied().collect();
        let origem = if achados.is_empty() {
            "rótulo não encontrado".to_string()
        } else if achados.len() < partes.len() {
            format!(
                "rótulo não encontrado em {} de {} PDF(s)",
                partes.len() - achados.len(),
                partes.len()
            )
        } else {
            String::new()
        };
        saida.push(Valor {
            nome: nome.clone(),
            valor: (!achados.is_empty()).then(|| round2(soma_py(achados))),
            origem,
        });
    }
    saida
}

/// O balancete é de uma competência e algum relatório de outra?
pub fn aviso_competencias(texto_bal: &str, textos: &Textos) -> Option<String> {
    let comp_bal = competencia(texto_bal)?;
    let outras: BTreeSet<String> = textos
        .iter()
        .flat_map(|(_, ts)| ts.iter().filter_map(|t| competencia(t)))
        .filter(|c| *c != comp_bal)
        .collect();
    if outras.is_empty() {
        return None;
    }
    Some(format!(
        "O balancete é de {comp_bal}, mas há relatório(s) de {}. As diferenças podem ser só do período.",
        outras.into_iter().collect::<Vec<_>>().join(", ")
    ))
}

/// O que o Registro mostra dos valores lidos.
pub fn linhas_valores(vals: &[Valor]) -> Vec<String> {
    let mut v = vec!["--- Valores lidos dos relatórios ---".to_string()];
    for x in vals {
        v.push(match x.valor {
            Some(n) => format!("  {} = {}", x.nome, brl_v(n)),
            None => format!("  {} = —  ({})", x.nome, x.origem),
        });
    }
    v
}

/// Uma linha da aba Conferência.
#[derive(Debug, Clone, PartialEq)]
pub struct Linha {
    pub conta: String,
    pub classificacao: String,
    pub lado: String,
    pub balancete: Option<f64>,
    pub relatorios: Option<f64>,
    pub diferenca: Option<f64>,
    pub formula: String,
    pub obs: String,
    pub status: String,
}

fn tolerancia(r: &Value) -> f64 {
    match r.get("tolerancia") {
        None => TOLERANCIA,
        Some(v) => v.as_f64().unwrap_or(TOLERANCIA),
    }
}

/// As linhas da aba Conferência: uma por conferência das regras.
pub fn conferir(contas: &[Conta], regras: &Value, vals: &[Valor]) -> Vec<Linha> {
    let origem: HashMap<&str, &str> = vals
        .iter()
        .map(|v| (v.nome.as_str(), v.origem.as_str()))
        .collect();
    let mut resultado = Vec::new();
    for r in nucleo::py::lista(regras, "conferencias") {
        let lado = r.get("lado").and_then(Value::as_str).unwrap_or("credito");
        let formula = nucleo::py::texto_ou_vazio(r.get("formula"));
        let conta_regra = nucleo::py::texto_ou_vazio(r.get("conta"));
        let obs = nucleo::py::texto_ou_vazio(r.get("obs"));
        let mut linha = Linha {
            conta: conta_regra.clone(),
            classificacao: String::new(),
            lado: nome_lado(lado),
            balancete: None,
            relatorios: None,
            diferenca: None,
            formula: formula.clone(),
            obs,
            status: String::new(),
        };
        if nucleo::py::verdadeiro(r.get("nao_configurado")) {
            // cadastro: a empresa ainda não disse qual conta é
            linha.status = "NÃO CONFIGURADA (contas.json da empresa)".into();
            resultado.push(linha);
            continue;
        }
        let conta = achar_conta(contas, &conta_regra);
        let mut vars: HashMap<String, Option<f64>> =
            vals.iter().map(|v| (v.nome.clone(), v.valor)).collect();
        if let Some(c) = conta {
            linha.conta = c.descricao.clone();
            linha.classificacao = c.classificacao.clone();
            linha.balancete = Some(match lado {
                "c-d" => round2(c.credito - c.debito),
                "debito" => c.debito,
                _ => c.credito,
            });
            vars.insert("saldo_anterior".into(), Some(saldo(&c.saldo_anterior)));
            vars.insert("saldo_atual".into(), Some(saldo(&c.saldo_atual)));
        }
        let mut status: Option<String> = None;
        // alternativas "a | b": fica a que chegar mais perto do balancete
        for alt in formula.split('|') {
            let alt = alt.trim_matches(|c: char| c.is_whitespace());
            match avaliar(alt, &vars) {
                Err(ErroFormula::Falta(k)) => {
                    let de = origem
                        .get(k.as_str())
                        .copied()
                        .unwrap_or("valor não definido");
                    status.get_or_insert(format!("SEM DADOS: {k} ({de})"));
                }
                Err(ErroFormula::Invalida(e)) => {
                    status.get_or_insert(format!("FÓRMULA INVÁLIDA: {e}"));
                }
                Ok(v) => {
                    let melhor = match (linha.relatorios, linha.balancete) {
                        (None, _) => true,
                        (Some(atual), Some(b)) if conta.is_some() => {
                            (b - v).abs() < (b - atual).abs()
                        }
                        _ => false,
                    };
                    if melhor {
                        linha.relatorios = Some(v);
                        if formula.contains('|') {
                            linha.formula = alt.to_string();
                        }
                    }
                }
            }
        }
        if conta.is_none() {
            linha.status = "CONTA NÃO ENCONTRADA".into();
        } else if let (Some(rel), Some(b)) = (linha.relatorios, linha.balancete) {
            let d = round2(b - rel);
            linha.diferenca = Some(d);
            linha.status = if d.abs() <= tolerancia(r) {
                "OK"
            } else {
                "DIVERGENTE"
            }
            .into();
        } else {
            linha.status = status.unwrap_or_default();
        }
        resultado.push(linha);
    }
    resultado
}

pub fn tag_status(status: &str) -> &'static str {
    match status {
        "OK" => "ok",
        "DIVERGENTE" => "erro",
        _ => "aviso",
    }
}

/// Linhas da aba Conferência: (cor, valores).
pub fn linhas_resultado(resultado: &[Linha]) -> Vec<(String, [String; 9])> {
    resultado
        .iter()
        .map(|l| {
            (
                tag_status(&l.status).to_string(),
                [
                    l.conta.clone(),
                    l.classificacao.clone(),
                    l.lado.clone(),
                    brl(l.balancete),
                    brl(l.relatorios),
                    brl(l.diferenca),
                    l.status.clone(),
                    l.formula.clone(),
                    l.obs.clone(),
                ],
            )
        })
        .collect()
}

/// (texto ao lado dos botões, linha do Registro)
pub fn resumo(resultado: &[Linha]) -> (String, String) {
    let conta = |t: &str| {
        resultado
            .iter()
            .filter(|l| tag_status(&l.status) == t)
            .count()
    };
    let (ok, div, av) = (conta("ok"), conta("erro"), conta("aviso"));
    (
        format!("OK: {ok}    Divergentes: {div}    Sem dados: {av}"),
        format!("Conferência: {ok} OK, {div} divergente(s), {av} sem dados"),
    )
}

/// Linhas da aba Contas do balancete: (cor, valores); cor "sint" = sintética, "aviso" = com movimento e sem regra.
pub fn linhas_contas(contas: &[Conta], regras: &Value) -> Vec<(String, [String; 8])> {
    let confs = nucleo::py::lista(regras, "conferencias");
    contas
        .iter()
        .map(|c| {
            let lados: BTreeSet<&str> = confs
                .iter()
                .filter(|r| {
                    achar_conta(
                        std::slice::from_ref(c),
                        &nucleo::py::texto_ou_vazio(r.get("conta")),
                    )
                    .is_some()
                })
                .map(
                    |r| match r.get("lado").and_then(Value::as_str).unwrap_or("credito") {
                        "debito" => "D",
                        "credito" => "C",
                        _ => "C−D",
                    },
                )
                .collect();
            let mut regra = lados.into_iter().collect::<Vec<_>>().join(", ");
            if regra.is_empty() && c.analitica {
                regra = "sem regra".into();
            }
            let tag = if !c.analitica {
                "sint"
            } else if regra == "sem regra" && (c.debito != 0.0 || c.credito != 0.0) {
                "aviso"
            } else {
                ""
            };
            (
                tag.to_string(),
                [
                    c.codigo.clone(),
                    c.classificacao.clone(),
                    c.descricao.clone(),
                    brl_v(c.saldo_anterior.0) + &c.saldo_anterior.1,
                    brl_v(c.debito),
                    brl_v(c.credito),
                    brl_v(c.saldo_atual.0) + &c.saldo_atual.1,
                    regra,
                ],
            )
        })
        .collect()
}

pub fn texto_cabecalho(bal: &Balancete) -> String {
    let partes: Vec<String> = bal.cab.iter().map(|(k, v)| format!("{k} {v}")).collect();
    format!("{}   ({} contas)", partes.join("   "), bal.contas.len())
}

/// `Path(p).stem` do Python.
fn stem(p: &str) -> String {
    let nome = crate::caminho::nome(p);
    match nome.rfind('.') {
        Some(i) if i > 0 => nome[..i].to_string(),
        _ => nome,
    }
}

/// PDFs escolhidos -> (balancete ou `None`, [(tipo, caminho)], [não identificados]). Só o 1º com "balancete" no
/// nome vira o balancete, e só se ainda não houver um.
pub fn classificar(
    ps: &[String],
    regras: &Value,
    tem_balancete: bool,
) -> (Option<String>, Vec<(String, String)>, Vec<String>) {
    let (mut bal, mut rels, mut nao) = (None, Vec::new(), Vec::new());
    for p in ps {
        let nome = stem(p);
        if norm(&nome).contains("balancete") {
            if !tem_balancete && bal.is_none() {
                bal = Some(p.clone());
            }
            continue;
        }
        match identificar(&nome, regras) {
            Some(t) => rels.push((t, p.clone())),
            None => nao.push(p.clone()),
        }
    }
    (bal, rels, nao)
}

/// O campo de um tipo de relatório: "(2) MATRIZ/Resumo.pdf  +  AGROLAR/Resumo.pdf".
pub fn texto_linha(ps: &[String], pasta: &str) -> String {
    if ps.is_empty() {
        return String::new();
    }
    let base = PathBuf::from(crate::caminho::normal(pasta));
    let nomes: Vec<String> = ps
        .iter()
        .map(|p| {
            let n = PathBuf::from(crate::caminho::normal(p));
            match n.strip_prefix(&base) {
                Ok(r) => crate::caminho::normal(&r.display().to_string()),
                Err(_) => crate::caminho::nome(p),
            }
        })
        .collect();
    format!("({}) {}", ps.len(), nomes.join("  +  "))
}

/// O "Ver texto" de um tipo de relatório: os textos de todos os PDFs dele.
pub fn texto_ver(arquivos: &[String], textos: &[String]) -> String {
    arquivos
        .iter()
        .zip(textos)
        .map(|(p, t)| format!("===== {p} =====\n{t}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn nome_csv(bal: Option<&Balancete>) -> String {
    let emp = bal
        .and_then(|b| b.cab.iter().find(|(k, _)| k == "Empresa"))
        .map_or("", |(_, v)| v.as_str());
    format!("Conferencia Folha - {emp}.csv").replace('/', "-")
}

/// As linhas do "Exportar CSV". `arquivos`: os caminhos de cada tipo de relatório, na ordem em que foram carregados.
pub fn linhas_csv(
    bal: Option<&Balancete>,
    arquivos: &[(String, Vec<String>)],
    resultado: &[Linha],
) -> Vec<Vec<String>> {
    let mut w: Vec<Vec<String>> = bal
        .map(|b| {
            b.cab
                .iter()
                .map(|(k, v)| vec![k.clone(), v.clone()])
                .collect()
        })
        .unwrap_or_default();
    w.push(vec![]);
    for (tipo, ps) in arquivos {
        let mut l = vec![tipo.clone()];
        l.extend(ps.iter().cloned());
        w.push(l);
    }
    w.push(vec![]);
    w.push(
        [
            "Conta",
            "Classificação",
            "Lado",
            "Balancete",
            "Relatórios",
            "Diferença",
            "Status",
            "Fórmula",
            "Obs.",
        ]
        .iter()
        .map(|x| x.to_string())
        .collect(),
    );
    for (_, v) in linhas_resultado(resultado) {
        w.push(v.to_vec());
    }
    w
}

pub fn gravar_csv(arq: &str, linhas: &[Vec<String>]) -> Result<(), String> {
    crate::balancete::gravar_csv(arq, linhas)
}

/// O nome digitado no "Criar valor" (sem espaços nem acentos).
pub fn nome_valor(nome: &str) -> String {
    static W: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\W").unwrap());
    W.replace_all(&norm(nome.trim()), "_").into_owned()
}

/// O "Criar valor": (cfg, valor somado ou `None`, detalhe por PDF).
pub fn valor_novo(
    tipo: &str,
    rotulo: &str,
    coluna: Option<i64>,
    linha: Option<i64>,
    textos: &[String],
) -> (Value, Option<f64>, String) {
    let cfg = json!({"relatorio": tipo, "rotulo": rotulo, "coluna": coluna.filter(|c| *c != 0).unwrap_or(1),
                     "linha": linha.unwrap_or(0), "ocorrencia": "ultima"});
    let partes: Vec<Option<f64>> = textos
        .iter()
        .map(|t| extrair_valor(t, &cfg, None))
        .collect();
    let achados: Vec<f64> = partes.iter().flatten().copied().collect();
    let v = (!achados.is_empty()).then(|| round2(soma_py(achados)));
    let detalhe = partes
        .iter()
        .map(|p| p.map_or("—".to_string(), brl_v))
        .collect::<Vec<_>>()
        .join("  +  ");
    (cfg, v, detalhe)
}

/// Os valores do "Nova conferência": (nomes, textos da lista).
pub fn itens_valores(regras: &Value, vals: &[Valor], conta: &Conta) -> (Vec<String>, Vec<String>) {
    let regs = regras.get("valores").and_then(Value::as_object);
    let mut nomes: Vec<String> = regs
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    nomes.push("saldo_anterior".into());
    nomes.push("saldo_atual".into());
    let itens = nomes
        .iter()
        .map(|n| {
            let cfg = regs.and_then(|m| m.get(n));
            let origem = match cfg {
                Some(c) => nucleo::py::texto_ou_vazio(c.get("relatorio")),
                None => "desta conta".to_string(),
            };
            let v = match n.as_str() {
                "saldo_anterior" => Some(saldo(&conta.saldo_anterior)),
                "saldo_atual" => Some(saldo(&conta.saldo_atual)),
                _ => vals.iter().find(|x| &x.nome == n).and_then(|x| x.valor),
            };
            format!("{n}   ({origem})   {}", v.map_or("—".to_string(), brl_v))
        })
        .collect();
    (nomes, itens)
}

/// A conferência do "Nova conferência"; `Err` com a mensagem se a fórmula não vale.
pub fn nova_conferencia(
    conta: &Conta,
    lado: &str,
    formula: &str,
    regras: &Value,
    nomes: &[String],
    com_id: bool,
) -> Result<Value, String> {
    let zeros: HashMap<String, Option<f64>> = nomes
        .iter()
        .cloned()
        .chain(["saldo_anterior".to_string(), "saldo_atual".to_string()])
        .map(|n| (n, Some(0.0)))
        .collect();
    if let Err(e) = avaliar(formula, &zeros) {
        let msg = match e {
            ErroFormula::Falta(k) => format!("'{k}'"),
            ErroFormula::Invalida(m) => m,
        };
        return Err(format!("Fórmula inválida: {msg}"));
    }
    let mut nova = Map::new();
    if com_id {
        // no cadastro toda conferência tem id (é por ele que a empresa troca ou acrescenta)
        let usados: BTreeSet<String> = nucleo::py::lista(regras, "conferencias")
            .iter()
            .filter_map(|c| c.get("id").map(nucleo::py::texto))
            .collect();
        let mut n = 1;
        while usados.contains(&format!("{}_{lado}_{n}", conta.codigo)) {
            n += 1;
        }
        nova.insert("id".into(), json!(format!("{}_{lado}_{n}", conta.codigo)));
    }
    nova.insert("conta".into(), json!(conta.classificacao));
    nova.insert("lado".into(), json!(lado));
    nova.insert("formula".into(), json!(formula.trim()));
    Ok(Value::Object(nova))
}

// ---------------------------------------------------------------- regras

/// As regras da empresa pedida pela Central (`cadastro.Regras.da_empresa`): (regras do cadastro, arquivo das
/// particularidades); `None` se ela não estiver no cadastro com a conferência ligada.
pub fn regras_da_empresa(base: &Path, pedida: &str) -> Result<Option<(Value, PathBuf)>, String> {
    crate::comum::regras_da_revisao(base, pedida, "conferencia_folha")
}

/// As regras sem cadastro: o `regras.json` da pasta da automação (criado com o padrão na 1ª vez).
pub fn carregar_regras(pasta: &Path) -> Result<Value, String> {
    let arq = pasta.join("regras.json");
    if arq.exists() {
        let t = std::fs::read_to_string(&arq).map_err(|e| format!("{}: {e}", arq.display()))?;
        return serde_json::from_str(&t).map_err(|e| format!("{}: {e}", arq.display()));
    }
    salvar_regras(pasta, &padrao())?;
    Ok(padrao())
}

/// Grava o `regras.json` (`json.dumps(indent=1, ensure_ascii=False)`, sem quebra no fim).
pub fn salvar_regras(pasta: &Path, regras: &Value) -> Result<(), String> {
    crate::balancete::salvar_regras(pasta, regras)
}

/// O que o "Editar regras" mostra com cadastro: as particularidades da empresa.
pub fn particularidades(arq: &Path) -> Result<Value, String> {
    crate::balancete::particularidades(arq)
}
