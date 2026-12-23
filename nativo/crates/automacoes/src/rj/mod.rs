//! Recuperação Judicial (porta do `Recuperação Judicial/automacao_rj.py`): para a empresa do cadastro
//! (`nucleo::cadastro`, adaptador "rj": pastas, contas e os CSVs `rj_credores.csv` e `rj_desagio.csv`) procura a
//! planilha PRJ do mês em `{pasta}\AAAA\MM-AAAA\RJ\` e gera o TXT `data;debito;;credito;;valor;historico;empresa`:
//!   - credores com STATUS "Pago" no mês (o STATUS é conferido antes de buscar a conta):
//!     - pagos pelo Caixa -> PGTO (D credor / C caixa) + JUROS (D juros / C credor)
//!     - pagos por banco  -> só JUROS (o principal vem na importação do extrato)
//!       juros = valor atualizado - pagamento mínimo
//!   - deságio: lançamentos fixos do cadastro, no último dia do mês
//!
//! A parcela de cada credor e do deságio fica no CSV e sobe +1 a cada mês novo. "Simular" não grava nada; "Gerar
//! TXT" grava o TXT, as parcelas (nos CSVs) e o `rj_historico.json` (o mesmo arquivo da versão Python). O teste
//! `paridade_rj.rs` roda as funções do `.py` e confere que as daqui dão o mesmo resultado.

pub mod tela;

use crate::caminho;
use crate::comum::{self, round2};
pub use crate::comum::{comp_valida, empresas_pedidas, mes_anterior, moeda, num_txt};
use calamine::{Data, Reader};
use nucleo::py::{texto, texto_ou_vazio, verdadeiro};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::path::Path;
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

pub const HISTORICO: &str = "rj_historico.json";
pub const CAMPOS_CONTAS: [&str; 4] = ["FORNECEDOR", "CONTA", "PARCELA", "MES_REF"];

/// `ErroRJ` do Python: o texto aparece como "ERRO: ..." no registro.
#[derive(Debug, Clone, PartialEq)]
pub struct Erro(pub String);

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erro {}

fn erro<T>(msg: impl Into<String>) -> Result<T, Erro> {
    Err(Erro(msg.into()))
}

fn s(v: &Value) -> String {
    texto_ou_vazio(Some(v))
}

// ---------------------------------------------------------------- utilidades

/// Espaço para o `str.strip()` e o `\s` do Python (os separadores 0x1c-0x1f também contam).
fn espaco(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

fn strip(t: &str) -> &str {
    t.trim_matches(espaco)
}

/// `texto[a:b]` do Python, contando caracteres.
fn fatia(t: &str, de: usize, ate: Option<usize>) -> String {
    let cs = t.chars().skip(de);
    match ate {
        Some(n) => cs.take(n.saturating_sub(de)).collect(),
        None => cs.collect(),
    }
}

/// `int(texto)` do Python (aceita espaço em volta, sinal e dígitos de outras escritas).
fn int_py(t: &str) -> Option<i64> {
    let t = strip(t);
    let (sinal, t) = match t.strip_prefix('-') {
        Some(r) => ("-", r),
        None => ("", t.strip_prefix('+').unwrap_or(t)),
    };
    let d: Option<String> = t
        .chars()
        .map(|c| digito(c).and_then(|d| char::from_digit(d, 10)))
        .collect();
    format!("{sinal}{}", d.filter(|d| !d.is_empty())?)
        .parse()
        .ok()
}

/// `float(texto)` do Python.
fn float_py(t: &str) -> Option<f64> {
    let t = strip(t);
    if t.contains('_') {
        return None;
    }
    t.parse().ok()
}

/// Maiúsculo, sem acento e sem espaços extras, para comparar nomes.
pub fn normalizar(texto: &str) -> String {
    // Algumas planilhas trazem o Ç corrompido como "€" (ex.: BER€OS).
    let t: String = texto
        .replace('€', "Ç")
        .nfkd()
        .filter(|&c| canonical_combining_class(c) == 0)
        .collect();
    let mut junto = String::with_capacity(t.len());
    let mut antes_espaco = false;
    for c in t.chars() {
        if espaco(c) {
            if !antes_espaco {
                junto.push(' ');
            }
            antes_espaco = true;
        } else {
            junto.push(c);
            antes_espaco = false;
        }
    }
    strip(&junto).to_uppercase()
}

/// Onde começa cada sequência de 0 a 9 do Unicode (categoria Nd): o `\d` e o `int()` do Python aceitam todas.
const ZEROS: [u32; 68] = [
    0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66,
    0xde6, 0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90,
    0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0, 0xff10,
    0x104a0, 0x10d30, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x112f0, 0x11450, 0x114d0, 0x11650,
    0x116c0, 0x11730, 0x118e0, 0x11950, 0x11c50, 0x11d50, 0x11da0, 0x11f50, 0x16a60, 0x16ac0,
    0x16b50, 0x1d7ce, 0x1d7d8, 0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e950,
    0x1fbf0,
];

fn digito(c: char) -> Option<u32> {
    let c = c as u32;
    ZEROS
        .iter()
        .find(|&&z| (z..z + 10).contains(&c))
        .map(|z| c - z)
}

/// "87º" -> 87.
pub fn num_parcela(v: &str) -> Option<i64> {
    let d: String = v
        .chars()
        .skip_while(|c| digito(*c).is_none())
        .map_while(|c| digito(c).and_then(|d| char::from_digit(d, 10)))
        .collect();
    d.parse().ok()
}

fn mes_ano(comp: &str) -> Option<(i64, i64)> {
    Some((
        int_py(&fatia(comp, 0, Some(2)))?,
        int_py(&fatia(comp, 3, None))?,
    ))
}

/// Meses de `a` até `b` (as duas MM/AAAA).
pub fn meses_entre(a: &str, b: &str) -> Option<i64> {
    let ((ma, aa), (mb, ab)) = (mes_ano(a)?, mes_ano(b)?);
    Some((ab - aa) * 12 + (mb - ma))
}

pub fn validar_comp(comp: &str) -> Result<(), Erro> {
    if comp_valida(comp) {
        Ok(())
    } else {
        erro("Competência inválida. Use MM/AAAA (ex.: 09/2026).")
    }
}

// ---------------------------------------------------------------- CSV

/// Uma linha do `csv.DictReader`: campo -> valor, na ordem do cabeçalho; `None` = a linha acabou antes do campo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Linha(pub Vec<(String, Option<String>)>);

impl Linha {
    pub fn get(&self, campo: &str) -> Option<&Option<String>> {
        self.0.iter().find(|(k, _)| k == campo).map(|(_, v)| v)
    }

    /// `str(d.get(campo) or "")`
    pub fn texto(&self, campo: &str) -> String {
        self.get(campo).cloned().flatten().unwrap_or_default()
    }

    /// `f"{d[campo]}"`: campo que faltou na linha vira "None"; campo que não existe é o KeyError do Python.
    fn campo(&self, campo: &str) -> Result<String, Erro> {
        match self.get(campo) {
            Some(v) => Ok(v.clone().unwrap_or_else(|| "None".into())),
            None => erro(format!("Falta a coluna {campo} no cadastro.")),
        }
    }

    pub fn set(&mut self, campo: &str, valor: String) {
        match self.0.iter_mut().find(|(k, _)| k == campo) {
            Some((_, v)) => *v = Some(valor),
            None => self.0.push((campo.to_string(), Some(valor))),
        }
    }

    pub fn campos(&self) -> Vec<String> {
        self.0.iter().map(|(k, _)| k.clone()).collect()
    }
}

/// Os bytes 0x80 a 0x9F do cp1252 (os outros são iguais ao Latin-1); `None` = byte que o cp1252 não tem.
const CP1252: [Option<char>; 32] = [
    Some('€'),
    None,
    Some('‚'),
    Some('ƒ'),
    Some('„'),
    Some('…'),
    Some('†'),
    Some('‡'),
    Some('ˆ'),
    Some('‰'),
    Some('Š'),
    Some('‹'),
    Some('Œ'),
    None,
    Some('Ž'),
    None,
    None,
    Some('‘'),
    Some('’'),
    Some('“'),
    Some('”'),
    Some('•'),
    Some('–'),
    Some('—'),
    Some('˜'),
    Some('™'),
    Some('š'),
    Some('›'),
    Some('œ'),
    None,
    Some('ž'),
    Some('Ÿ'),
];

/// `utf-8-sig` e, se não for UTF-8, `cp1252` (o CSV salvo pelo Excel).
pub(crate) fn decodificar(bytes: &[u8]) -> Option<String> {
    if let Ok(t) = std::str::from_utf8(bytes) {
        return Some(t.strip_prefix('\u{feff}').unwrap_or(t).to_string());
    }
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9f => CP1252[(b - 0x80) as usize],
            b => Some(b as char),
        })
        .collect()
}

/// Os registros do `csv.reader` (dialeto excel, `;`): aspas, `""` dentro delas e quebra de linha `\r\n`, `\r`
/// ou `\n`. Linha vazia vira registro vazio.
fn registros_csv(texto: &str) -> Vec<Vec<String>> {
    registros_csv_com(texto, ';')
}

/// [`registros_csv`] com outro separador (CSV de adquirente com `,`).
pub(crate) fn registros_csv_com(texto: &str, sep: char) -> Vec<Vec<String>> {
    #[derive(PartialEq)]
    enum E {
        Inicio,
        Campo,
        NoCampo,
        Aspas,
        AspasNasAspas,
    }
    let (mut regs, mut reg, mut campo, mut e) = (Vec::new(), Vec::new(), String::new(), E::Inicio);
    let mut cs = texto.chars().peekable();
    while let Some(c) = cs.next() {
        let fim_linha = c == '\r' || c == '\n';
        if fim_linha && e != E::Aspas {
            if e != E::Inicio {
                reg.push(std::mem::take(&mut campo));
            }
            regs.push(std::mem::take(&mut reg));
            if c == '\r' && cs.peek() == Some(&'\n') {
                cs.next();
            }
            e = E::Inicio;
            continue;
        }
        e = match e {
            E::Inicio | E::Campo if c == '"' => E::Aspas,
            E::Inicio | E::Campo | E::NoCampo if c == sep => {
                reg.push(std::mem::take(&mut campo));
                E::Campo
            }
            E::Inicio | E::Campo | E::NoCampo => {
                campo.push(c);
                E::NoCampo
            }
            E::Aspas if c == '"' => E::AspasNasAspas,
            E::Aspas => {
                campo.push(c);
                E::Aspas
            }
            E::AspasNasAspas if c == '"' => {
                campo.push('"');
                E::Aspas
            }
            E::AspasNasAspas if c == sep => {
                reg.push(std::mem::take(&mut campo));
                E::Campo
            }
            E::AspasNasAspas => {
                campo.push(c);
                E::NoCampo
            }
        };
    }
    if e != E::Inicio {
        reg.push(campo);
        regs.push(reg);
    }
    regs
}

/// `list(csv.DictReader(f, delimiter=";"))` do arquivo (utf-8-sig ou cp1252).
pub fn ler_csv(arq: &str) -> Result<Vec<Linha>, Erro> {
    let bytes = match std::fs::read(arq) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return erro(format!("Cadastro não encontrado:\n{arq}"))
        }
        Err(e) => return erro(format!("Não consegui ler o cadastro:\n{arq}\n{e}")),
    };
    let Some(texto) = decodificar(&bytes) else {
        return erro(format!("Não consegui ler o cadastro:\n{arq}"));
    };
    let mut regs = registros_csv(&texto).into_iter();
    let Some(cab) = regs.next() else {
        return Ok(Vec::new());
    };
    Ok(regs
        .filter(|r| !r.is_empty())
        .map(|r| {
            let mut l = Linha::default();
            for (i, k) in cab.iter().enumerate() {
                match r.get(i) {
                    Some(v) => l.set(k, v.clone()),
                    None => match l.0.iter_mut().find(|(c, _)| c == k) {
                        Some((_, v)) => *v = None,
                        None => l.0.push((k.clone(), None)),
                    },
                }
            }
            l
        })
        .collect())
}

/// Um campo no `csv.writer` (QUOTE_MINIMAL): entre aspas se tiver `;`, aspas ou quebra de linha.
fn campo_csv(t: &str) -> String {
    if t.contains([';', '"', '\r', '\n']) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t.to_string()
    }
}

fn linha_csv(campos: &[String]) -> String {
    if campos.len() == 1 && campos[0].is_empty() {
        return "\"\"\r\n".into();
    }
    campos
        .iter()
        .map(|c| campo_csv(c))
        .collect::<Vec<_>>()
        .join(";")
        + "\r\n"
}

/// O texto que o `csv.DictWriter` grava (cabeçalho + linhas, campo que falta em branco), sem o BOM.
pub fn texto_csv(campos: &[String], linhas: &[Linha]) -> String {
    let mut t = linha_csv(campos);
    for l in linhas {
        t += &linha_csv(&campos.iter().map(|c| l.texto(c)).collect::<Vec<_>>());
    }
    t
}

/// Grava o CSV em utf-8-sig (com BOM, como o Python).
pub fn salvar_csv(arq: &str, campos: &[String], linhas: &[Linha]) -> Result<(), Erro> {
    let mut bytes = "\u{feff}".as_bytes().to_vec();
    bytes.extend(texto_csv(campos, linhas).into_bytes());
    nucleo::arquivo::gravar(arq, bytes).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            Erro(format!(
                "Não consegui gravar o cadastro (está aberto no Excel?):\n{arq}"
            ))
        } else {
            Erro(format!("Não consegui gravar o cadastro:\n{arq}\n{e}"))
        }
    })
}

// ---------------------------------------------------------------- busca de pastas

/// Ordem do `sorted()` de caminhos do Python: no Windows sem diferença de maiúsculas.
fn chave_ordem(nome: &str) -> String {
    if cfg!(windows) {
        nome.to_lowercase()
    } else {
        nome.to_string()
    }
}

fn subpasta(pai: &str, testa: impl Fn(&str) -> bool, descricao: &str) -> Result<String, Erro> {
    if !Path::new(pai).is_dir() {
        return erro(format!("Pasta não encontrada:\n{pai}"));
    }
    let mut achadas: Vec<String> = std::fs::read_dir(pai)
        .map_err(|e| Erro(format!("{pai}: {e}")))?
        .flatten()
        .filter(|d| d.path().is_dir())
        .map(|d| d.file_name().to_string_lossy().into_owned())
        .filter(|n| testa(n))
        .collect();
    achadas.sort_by_key(|n| chave_ordem(n));
    match achadas.first() {
        Some(n) => Ok(caminho::juntar(pai, &[n])),
        None => erro(format!("Pasta {descricao} não encontrada em:\n{pai}")),
    }
}

/// `{pasta}\AAAA\MM-AAAA` (aceita "9-2026", "09 - 2026", "09_2026"...).
pub fn pasta_mes(emp: &Value, comp: &str) -> Result<String, Erro> {
    let (m, a) = (int_py(&comp[..2]).unwrap_or(0), &comp[3..]);
    let ano = subpasta(
        &caminho::normal(&s(&emp["pasta_base"])),
        |n| strip(n) == a,
        &format!("do ano {a}"),
    )?;
    let re = Regex::new(&format!(r"^0?{m}\s*[-_.]\s*{a}\b")).expect("regex do mês");
    subpasta(&ano, |n| re.is_match(strip(n)), &format!("do mês {comp}"))
}

/// (pasta do mês, planilha PRJ): a única `PRJ*.xlsx` (ou `.xlsm`) da pasta RJ do mês.
pub fn localizar(emp: &Value, comp: &str) -> Result<(String, String), Erro> {
    let pm = pasta_mes(emp, comp)?;
    let rj = s(&emp["pasta_rj"]);
    let pasta_rj = subpasta(&pm, |n| normalizar(n) == normalizar(&rj), &rj)?;
    let achados: Vec<String> = std::fs::read_dir(&pasta_rj)
        .map_err(|e| Erro(format!("{pasta_rj}: {e}")))?
        .flatten()
        .filter(|d| d.path().is_file())
        .map(|d| d.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            let ext = Path::new(n)
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase());
            let baixo = n.to_lowercase();
            matches!(ext.as_deref(), Some("xlsx" | "xlsm"))
                && !["~$", "dados", "gera txt"]
                    .iter()
                    .any(|p| baixo.starts_with(p))
        })
        .collect();
    let so_prj: Vec<&String> = achados
        .iter()
        .filter(|n| n.to_uppercase().starts_with("PRJ"))
        .collect();
    let prj: Vec<&String> = if so_prj.is_empty() {
        achados.iter().collect()
    } else {
        so_prj
    };
    match prj.as_slice() {
        [] => erro(format!("Nenhuma planilha PRJ em\n{pasta_rj}")),
        [uma] => Ok((pm.clone(), caminho::juntar(&pasta_rj, &[uma]))),
        varias => {
            let lista: Vec<String> = varias.iter().map(|n| format!("  - {n}")).collect();
            erro(format!(
                "Mais de uma planilha PRJ em {pasta_rj}; deixe só uma:\n{}",
                lista.join("\n")
            ))
        }
    }
}

// ---------------------------------------------------------------- leitura da PRJ

/// `str(celula or "")` do Python sobre o valor que o openpyxl dá.
fn texto_celula(c: &Data) -> String {
    match c {
        Data::Empty => String::new(),
        Data::String(t) => t.clone(),
        Data::Bool(b) => (if *b { "True" } else { "" }).into(),
        Data::Int(0) => String::new(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) if *f == 0.0 => String::new(),
        // número inteiro no .xlsx o openpyxl lê como int ("87", não "87.0")
        Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e16 => format!("{}", *f as i64),
        Data::Float(f) => format!("{f}"),
        Data::DateTime(d) => d
            .as_datetime()
            .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default(),
        Data::DateTimeIso(t) | Data::DurationIso(t) => t.replace('T', " "),
        Data::Error(e) => e.to_string(),
    }
}

/// `float(celula or 0)`.
fn numero_celula(c: &Data, linha: usize) -> Result<f64, Erro> {
    let v = match c {
        Data::Empty => Some(0.0),
        Data::Int(i) => Some(*i as f64),
        Data::Float(f) => Some(*f),
        Data::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Data::String(t) if t.is_empty() => Some(0.0),
        Data::String(t) => float_py(t),
        _ => None,
    };
    v.ok_or_else(|| {
        Erro(format!(
            "Linha {linha}: valor que não é número ({}).",
            texto_celula(c)
        ))
    })
}

fn data_celula(c: &Data) -> Option<chrono::NaiveDateTime> {
    match c {
        Data::DateTime(d) if !d.is_duration() => d.as_datetime(),
        Data::DateTimeIso(t) => chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S%.f")
            .ok()
            .or_else(|| {
                chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d")
                    .ok()
                    .and_then(|d| d.and_hms_opt(0, 0, 0))
            }),
        _ => None,
    }
}

/// Colunas pelo nome do cabeçalho (as letras podem mudar).
pub fn mapear_colunas(cabecalho: &[String]) -> Result<HashMap<&'static str, usize>, Erro> {
    let nomes: Vec<String> = cabecalho.iter().map(|c| normalizar(c)).collect();
    let col = |trechos: &[&str]| {
        nomes
            .iter()
            .position(|n| trechos.iter().all(|t| n.contains(t)))
            .ok_or_else(|| {
                Erro(format!(
                    "Coluna '{}' não encontrada na planilha (layout diferente?).",
                    trechos.join(" ")
                ))
            })
    };
    Ok(HashMap::from([
        ("data", col(&["PGTO"])?),
        ("status", col(&["STATUS"])?),
        ("modo", col(&["MODO"])?),
        ("credor", col(&["CREDORES"])?),
        ("parcela", col(&["PARCELA"])?),
        ("minimo", col(&["PAGAMENTO MINIMO"])?),
        ("atualizado", col(&["ATUALIZADO"])?),
    ]))
}

/// Um credor pago no mês.
#[derive(Debug, Clone, PartialEq)]
pub struct Pago {
    pub linha: usize,
    pub data: String,
    pub modo: String,
    pub credor: String,
    pub parcela_prj: Option<i64>,
    pub total: f64,
    pub juros: f64,
}

/// As células da 1ª aba, da linha 1 e coluna A (como o openpyxl), mesmo que a planilha comece mais para baixo.
fn celulas(arq: &str) -> Result<Vec<Vec<Data>>, Erro> {
    let abrir = || -> Result<calamine::Range<Data>, calamine::XlsxError> {
        let mut wb: calamine::Xlsx<_> = calamine::open_workbook(arq)?;
        wb.worksheet_range_at(0)
            .unwrap_or_else(|| Ok(calamine::Range::empty()))
    };
    let range = abrir().map_err(|e| match e {
        calamine::XlsxError::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied => {
            Erro(format!(
            "Não consegui abrir a planilha (está aberta no Excel?). Feche e tente de novo:\n{arq}"
        ))
        }
        e => Erro(format!("Não consegui abrir a planilha:\n{arq}\n{e}")),
    })?;
    let Some((r0, c0)) = range.start() else {
        return Ok(Vec::new());
    };
    let mut linhas = vec![Vec::new(); r0 as usize];
    for r in range.rows() {
        let mut l = vec![Data::Empty; c0 as usize];
        l.extend(r.iter().cloned());
        linhas.push(l);
    }
    Ok(linhas)
}

/// Credores com STATUS "Pago" e data de pagamento no mês, e os avisos.
pub fn ler_pagamentos(arq: &str, comp: &str) -> Result<(Vec<Pago>, Vec<String>), Erro> {
    let (m, a) = mes_ano(comp).unwrap_or((0, 0));
    let linhas = celulas(arq)?;
    let Some(n_cab) = linhas
        .iter()
        .position(|l| l.iter().any(|v| normalizar(&texto_celula(v)) == "STATUS"))
    else {
        return erro("Cabeçalho (coluna STATUS) não encontrado na planilha.");
    };
    let cab: Vec<String> = linhas[n_cab].iter().map(texto_celula).collect();
    let c = mapear_colunas(&cab)?;
    let (mut pagos, mut avisos) = (Vec::new(), Vec::new());
    for (i, l) in linhas.iter().enumerate().skip(n_cab + 1) {
        let n = i + 1;
        let cel = |k: &str| l.get(c[k]).unwrap_or(&Data::Empty);
        // 1º filtro: STATUS "Pago". Só depois olhamos data, valores e conta.
        if normalizar(&texto_celula(cel("status"))) != "PAGO" {
            continue;
        }
        let Some(data) = data_celula(cel("data")) else {
            continue;
        };
        if (
            chrono::Datelike::month(&data) as i64,
            chrono::Datelike::year(&data) as i64,
        ) != (m, a)
        {
            continue;
        }
        let credor = strip(&texto_celula(cel("credor"))).to_string();
        let total = round2(numero_celula(cel("atualizado"), n)?);
        let minimo = round2(numero_celula(cel("minimo"), n)?);
        if total <= 0.0 {
            avisos.push(format!(
                "Linha {n}: {credor} está Pago no mês mas sem valor atualizado (ignorado)."
            ));
            continue;
        }
        pagos.push(Pago {
            linha: n,
            data: data.format("%d/%m/%Y").to_string(),
            modo: strip(&texto_celula(cel("modo"))).to_string(),
            credor,
            parcela_prj: num_parcela(&texto_celula(cel("parcela"))),
            total,
            juros: round2(total - minimo),
        });
    }
    Ok((pagos, avisos))
}

// ---------------------------------------------------------------- parcelas

/// Parcela = última do cadastro + 1 a cada mês novo; mesmo mês repete a parcela. Atualiza a linha do cadastro
/// (em memória) e devolve (parcela, avisos).
pub fn avancar_parcela(
    cad: &mut Linha,
    comp: &str,
    nome: &str,
    inicial: Option<i64>,
) -> Result<(i64, Vec<String>), Erro> {
    let parcela = cad.texto("PARCELA");
    let ultima =
        if strip(&parcela).is_empty() {
            None
        } else {
            Some(int_py(&parcela).ok_or_else(|| {
                Erro(format!("{nome}: PARCELA inválida no cadastro ({parcela})."))
            })?)
        };
    let ultimo_mes = strip(&cad.texto("MES_REF")).to_string();
    let (Some(ultima), false) = (ultima, ultimo_mes.is_empty()) else {
        let Some(inicial) = inicial else {
            return erro(format!(
                "{nome}: sem parcela no cadastro. Preencha PARCELA e MES_REF."
            ));
        };
        cad.set("PARCELA", inicial.to_string());
        cad.set("MES_REF", comp.to_string());
        return Ok((
            inicial,
            vec![format!(
                "{nome}: primeira vez no cadastro, parcela {inicial:02} tirada da planilha."
            )],
        ));
    };
    let dif = meses_entre(&ultimo_mes, comp).ok_or_else(|| {
        Erro(format!(
            "{nome}: MES_REF inválido no cadastro ({ultimo_mes})."
        ))
    })?;
    if dif == 0 {
        return Ok((ultima, Vec::new()));
    }
    if dif > 0 {
        cad.set("PARCELA", (ultima + 1).to_string());
        cad.set("MES_REF", comp.to_string());
        let aviso = if dif > 1 {
            vec![format!(
                "{nome}: último mês gerado foi {ultimo_mes}; parcela avançou só +1 ({:02}).",
                ultima + 1
            )]
        } else {
            Vec::new()
        };
        return Ok((ultima + 1, aviso));
    }
    // mês anterior ao último gerado: não mexe no cadastro
    Ok((
        ultima + dif,
        vec![format!(
            "{nome}: {comp} é anterior ao último mês gerado ({ultimo_mes}); parcela {:02} estimada, cadastro não será alterado.",
            ultima + dif
        )],
    ))
}

// ---------------------------------------------------------------- apuração

/// Resultado de `apurar`.
#[derive(Debug, Clone)]
pub struct Apuracao {
    pub arquivo: String,
    pub saida: String,
    pub credores: usize,
    pub pgtos: Vec<String>,
    pub juros: Vec<String>,
    pub desagio: Vec<String>,
    pub tot_pgto: f64,
    pub tot_juros: f64,
    pub tot_desagio: f64,
    /// os CSVs com as parcelas já avançadas (gravados no "Gerar TXT")
    pub contas_csv: Vec<Linha>,
    pub desagio_csv: Vec<Linha>,
    pub avisos: Vec<String>,
}

/// `modelo.format(parcela=..., total=...)` do Python (com `{{` e `}}`).
fn formatar(modelo: &str, valores: &[(&str, &str)]) -> Result<String, Erro> {
    let (mut t, mut cs) = (String::new(), modelo.chars().peekable());
    while let Some(c) = cs.next() {
        match c {
            '{' if cs.peek() == Some(&'{') => {
                cs.next();
                t.push('{');
            }
            '}' if cs.peek() == Some(&'}') => {
                cs.next();
                t.push('}');
            }
            '{' => {
                let nome: String = cs.by_ref().take_while(|&c| c != '}').collect();
                match valores.iter().find(|(k, _)| *k == nome) {
                    Some((_, v)) => t.push_str(v),
                    None => {
                        return erro(format!(
                            "Histórico do deságio com {{{nome}}} (use {{parcela}} e {{total}})."
                        ))
                    }
                }
            }
            c => t.push(c),
        }
    }
    Ok(t)
}

fn ultimo_dia(m: u32, a: i32) -> u32 {
    let (am, mm) = if m == 12 { (a + 1, 1) } else { (a, m + 1) };
    chrono::NaiveDate::from_ymd_opt(am, mm, 1)
        .and_then(|d| d.pred_opt())
        .map_or(31, |d| chrono::Datelike::day(&d))
}

/// Calcula tudo para a empresa/competência sem gravar nada. `empresas` = pasta `empresas` da automação (onde
/// ficam os CSVs das empresas fora do cadastro; os do cadastro já vêm com o caminho completo).
pub fn apurar(emp: &Value, comp: &str, empresas: &str) -> Result<Apuracao, Erro> {
    validar_comp(comp)?;
    let (pm, arq) = localizar(emp, comp)?;
    let (pagos, mut avisos) = ler_pagamentos(&arq, comp)?;
    if pagos.is_empty() {
        avisos.push(format!(
            "Nenhum credor com STATUS 'Pago' em {comp} na planilha."
        ));
    }

    let arquivo_contas = s(&emp["arquivo_contas"]);
    let mut contas_csv = ler_csv(&caminho::juntar(empresas, &[&arquivo_contas]))?;
    let mut contas: HashMap<String, usize> = HashMap::new();
    for (i, r) in contas_csv.iter().enumerate() {
        let f = r.texto("FORNECEDOR");
        if !f.is_empty() {
            contas.insert(normalizar(&f), i);
        }
    }
    let sem_conta: BTreeSet<&str> = pagos
        .iter()
        .filter(|p| !contas.contains_key(&normalizar(&p.credor)))
        .map(|p| p.credor.as_str())
        .collect();
    if !sem_conta.is_empty() {
        let lista: Vec<String> = sem_conta.iter().map(|s| format!("  - {s}")).collect();
        return erro(format!(
            "Credor(es) sem conta contábil em {arquivo_contas}:\n{}",
            lista.join("\n")
        ));
    }

    let (empresa, juros_cta) = (s(&emp["codigo_empresa"]), s(&emp["conta_juros"]));
    let pagamento: Vec<(String, Value)> = emp["contas_pagamento"]
        .as_object()
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    let contas_pgto: HashMap<String, Value> = pagamento
        .iter()
        .map(|(k, v)| (normalizar(k), v.clone()))
        .collect();
    let faltam: Vec<String> = std::iter::once(("juros".to_string(), json!(juros_cta)))
        .chain(pagamento.iter().cloned())
        .filter(|(_, v)| strip(&texto(v)).is_empty())
        .map(|(n, _)| n)
        .collect();
    if !faltam.is_empty() {
        // pagamento sem conta seria tratado como pago por banco e sumiria do TXT
        return erro(format!(
            "Falta a conta de {} (contas.json da empresa no cadastro).",
            faltam.join(", ")
        ));
    }
    let (mut pgtos, mut juros, mut tot_pgto, mut tot_juros) = (Vec::new(), Vec::new(), 0.0, 0.0);
    for p in &pagos {
        let cad = &mut contas_csv[contas[&normalizar(&p.credor)]];
        let (parc, av) = avancar_parcela(cad, comp, &p.credor, p.parcela_prj)?;
        avisos.extend(av);
        if let Some(prj) = p.parcela_prj.filter(|prj| *prj != parc) {
            avisos.push(format!(
                "{}: parcela {parc:02} (cadastro) diferente da planilha ({prj:02}).",
                p.credor
            ));
        }
        let referencia = format!("PARCELA {parc:02} REF RJ");
        let conta = cad.campo("CONTA")?;
        let cta_pgto = contas_pgto.get(&normalizar(&p.modo));
        if verdadeiro(cta_pgto) {
            // pago por banco já vem na importação do extrato
            pgtos.push(format!(
                "{};{conta};;{};;{};PGTO REF {} {referencia};{empresa}",
                p.data,
                texto(cta_pgto.unwrap()),
                num_txt(p.total),
                p.credor
            ));
            tot_pgto += p.total;
        }
        if p.juros > 0.0 {
            juros.push(format!(
                "{};{juros_cta};;{conta};;{};JUROS SOBRE - {referencia};{empresa}",
                p.data,
                num_txt(p.juros)
            ));
            tot_juros += p.juros;
        }
    }

    let (mut desagio_csv, mut desagio, mut tot_desagio) = (Vec::new(), Vec::new(), 0.0);
    if verdadeiro(emp.get("arquivo_desagio")) {
        desagio_csv = ler_csv(&caminho::juntar(empresas, &[&s(&emp["arquivo_desagio"])]))?;
        let (m, a) = mes_ano(comp).unwrap_or((1, 2000));
        let data = format!("{:02}/{comp}", ultimo_dia(m as u32, a as i32));
        let modelo = s(&emp["historico_desagio"]);
        for d in &mut desagio_csv {
            let debito = d.campo("DEBITO")?;
            let nome = format!("Deságio conta {debito}");
            let (parc, av) = avancar_parcela(d, comp, &nome, None)?;
            avisos.extend(av);
            let total = d.campo("TOTAL_PARCELAS")?;
            let n_total = int_py(&total)
                .ok_or_else(|| Erro(format!("{nome}: TOTAL_PARCELAS inválido ({total}).")))?;
            if parc > n_total {
                avisos.push(format!("{nome}: parcela {parc} passou do total ({total})."));
            }
            let hist = formatar(
                &modelo,
                &[("parcela", &format!("{parc:02}")), ("total", &total)],
            )?;
            let valor = d
                .get("VALOR")
                .cloned()
                .flatten()
                .ok_or_else(|| Erro(format!("{nome}: sem VALOR no cadastro.")))?;
            desagio.push(format!(
                "{data};{debito};;{};;{valor};{hist};{empresa}",
                d.campo("CREDITO")?
            ));
            tot_desagio += float_py(&valor.replace('.', "").replace(',', "."))
                .ok_or_else(|| Erro(format!("{nome}: VALOR inválido ({valor}).")))?;
        }
    }

    Ok(Apuracao {
        saida: caminho::juntar(&pm, &[&s(&emp["pasta_saida"]), &s(&emp["arquivo_saida"])]),
        arquivo: arq,
        credores: pagos.len(),
        pgtos,
        juros,
        desagio,
        tot_pgto: round2(tot_pgto),
        tot_juros: round2(tot_juros),
        tot_desagio: round2(tot_desagio),
        contas_csv,
        desagio_csv,
        avisos,
    })
}

/// O TXT: uma linha por lançamento, CRLF.
pub fn montar_txt(r: &Apuracao) -> String {
    r.pgtos
        .iter()
        .chain(&r.juros)
        .chain(&r.desagio)
        .map(|l| format!("{l}\r\n"))
        .collect()
}

// ---------------------------------------------------------------- tela (textos)

/// Linhas da tabela do histórico da empresa (mês, pagamentos, juros, deságio, planilha, gerado em), do mais novo.
pub fn linhas_historico(emp: &Value, hist: &Value) -> Vec<[String; 6]> {
    let Some(Value::Object(dados)) = hist.get(s(&emp["nome"])) else {
        return Vec::new();
    };
    let mut meses: Vec<(&String, &Value)> = dados.iter().collect();
    // sorted(key=(ano, mês), reverse=True): estável, então empates ficam na ordem de entrada
    meses.sort_by(|x, y| {
        let k = |c: &str| (fatia(c, 3, None), fatia(c, 0, Some(2)));
        k(y.0).cmp(&k(x.0))
    });
    let v = |d: &Value, k: &str| moeda(d[k].as_f64().unwrap_or(0.0));
    meses
        .into_iter()
        .map(|(comp, d)| {
            [
                comp.clone(),
                v(d, "total_pagamentos"),
                v(d, "total_juros"),
                v(d, "total_desagio"),
                texto_ou_vazio(d.get("arquivo")),
                texto_ou_vazio(d.get("gerado_em")),
            ]
        })
        .collect()
}

/// O que "Simular" escreve no registro: totais, avisos, onde vai o TXT e as linhas.
pub fn texto_simulacao(emp: &Value, comp: &str, r: &Apuracao) -> String {
    let mut t = vec![
        format!("{}  -  {comp}", s(&emp["nome"])),
        format!("Planilha: {}", r.arquivo),
        format!("Credores pagos no mês: {}", r.credores),
        format!(
            "Pagamentos (caixa): {:3} lançamento(s)  {}",
            r.pgtos.len(),
            moeda(r.tot_pgto)
        ),
        format!(
            "Juros:              {:3} lançamento(s)  {}",
            r.juros.len(),
            moeda(r.tot_juros)
        ),
        format!(
            "Deságio:            {:3} lançamento(s)  {}",
            r.desagio.len(),
            moeda(r.tot_desagio)
        ),
    ];
    if !r.avisos.is_empty() {
        t.push("\nAVISOS (conferir):".into());
        t.extend(r.avisos.iter().map(|a| format!("  ! {a}")));
    }
    t.push(format!("\nTXT que será gerado em:\n{}\n", r.saida));
    t.push(montar_txt(r).trim_end_matches(espaco).to_string());
    t.join("\n")
}

/// Texto da confirmação antes de gravar o TXT.
pub fn pergunta_gerar(emp: &Value, comp: &str, r: &Apuracao) -> String {
    let mut msg = format!(
        "Gerar o TXT de {} {comp}?\n\nPagamentos: {}\nJuros: {}\nDeságio: {}",
        s(&emp["nome"]),
        moeda(r.tot_pgto),
        moeda(r.tot_juros),
        moeda(r.tot_desagio)
    );
    if !r.avisos.is_empty() {
        msg += &format!(
            "\n\nHá {} aviso(s) para conferir no registro.",
            r.avisos.len()
        );
    }
    if Path::new(&r.saida).exists() {
        msg += &format!(
            "\n\nO arquivo já existe e será SUBSTITUÍDO:\n{}",
            caminho::nome(&r.saida)
        );
    }
    msg
}

/// Grava o TXT, as parcelas nos CSVs do cadastro e o mês no histórico (`agora` = "dd/mm/aaaa hh:mm").
/// Devolve onde ficou o TXT.
pub fn gravar(
    emp: &Value,
    comp: &str,
    r: &Apuracao,
    empresas: &str,
    hist: &mut Value,
    arq_hist: &Path,
    agora: &str,
) -> Result<String, Erro> {
    let saida = Path::new(&r.saida);
    let txt = (|| {
        if let Some(pasta) = saida.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(pasta)?;
        }
        nucleo::arquivo::gravar(saida, montar_txt(r))
    })();
    if let Err(e) = txt {
        return erro(if e.kind() == std::io::ErrorKind::PermissionDenied {
            format!("Não consegui gravar (arquivo aberto?):\n{}", r.saida)
        } else {
            format!("Não consegui gravar:\n{}\n{e}", r.saida)
        });
    }
    let campos: Vec<String> = CAMPOS_CONTAS.iter().map(|c| c.to_string()).collect();
    salvar_csv(
        &caminho::juntar(empresas, &[&s(&emp["arquivo_contas"])]),
        &campos,
        &r.contas_csv,
    )?;
    if let Some(primeira) = r.desagio_csv.first() {
        salvar_csv(
            &caminho::juntar(empresas, &[&s(&emp["arquivo_desagio"])]),
            &primeira.campos(),
            &r.desagio_csv,
        )?;
    }
    if !hist.is_object() {
        *hist = json!({});
    }
    let meses = hist
        .as_object_mut()
        .unwrap()
        .entry(s(&emp["nome"]))
        .or_insert_with(|| json!({}));
    if !meses.is_object() {
        *meses = json!({});
    }
    meses.as_object_mut().unwrap().insert(
        comp.to_string(),
        json!({
            "credores": r.credores,
            "total_pagamentos": r.tot_pgto,
            "total_juros": r.tot_juros,
            "total_desagio": r.tot_desagio,
            "arquivo": caminho::nome(&r.arquivo),
            "txt": r.saida,
            "gerado_em": agora,
        }),
    );
    nucleo::json::gravar_sem_quebra(arq_hist, hist).map_err(|e| {
        Erro(format!(
            "Não consegui gravar o histórico:\n{}\n{e}",
            arq_hist.display()
        ))
    })?;
    Ok(r.saida.clone())
}

/// (empresas, aviso): as do cadastro com a RJ ligada, no formato que a automação usa. `empresas` = pasta
/// `empresas` da automação (só aparece no aviso: as empresas fora do cadastro ficaram na versão Python).
pub fn empresas_do_cadastro(base: &Path, empresas: &str) -> (Vec<Value>, Option<String>) {
    match comum::empresas_ligadas(base, "rj") {
        Ok(lista) if !lista.is_empty() => (lista, None),
        Ok(_) => (
            Vec::new(),
            Some(format!("Nenhuma empresa configurada em\n{empresas}")),
        ),
        Err(e) => (Vec::new(), Some(e)),
    }
}
