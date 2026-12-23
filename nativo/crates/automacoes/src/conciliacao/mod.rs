//! Conciliação bancária pelo saldo diário (porta do `Revisão/conciliação bancaria/conciliacao_bancaria.py`): o
//! extrato do banco (OFX, um ou vários, ou o Excel do Sicoob, que traz o saldo de cada dia) contra o razão do banco
//! exportado do Domínio em Excel. Compara o saldo de cada dia e marca o dia em que a diferença mudou; num dia, casa
//! os lançamentos pelo valor e, nos pagamentos que sobram, junta várias NFs do mesmo fornecedor.
//!
//! Não grava nada além do CSV que a pessoa pede ("Exportar CSV"). O resto é o mesmo do `.py`, conferido pelo
//! teste `paridade_conciliacao.rs`.

pub mod lote;
pub mod pares;
pub mod tela;

use crate::caminho;
use crate::comum::round2;
use chrono::{Datelike, NaiveDate};
use nucleo::cadastro::{self, Cadastro};
use nucleo::py::texto_ou_vazio;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

pub const TOL: f64 = 0.005;

/// Erro que a tela mostra (o `ValueError` do Python).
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

fn re(p: &str) -> Regex {
    Regex::new(p).expect("regex da conciliação")
}

/// Sem acento (NFKD sem as marcas), minúsculo e sem espaço nas pontas.
pub fn norm(s: &str) -> String {
    use unicode_normalization::char::is_combining_mark;
    use unicode_normalization::UnicodeNormalization;
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
        .trim()
        .to_string()
}

/// "1.234,56" (sem "R$").
pub fn brl(v: f64) -> String {
    crate::comum::moeda(v).chars().skip(3).collect()
}

/// `round(v * 100)` do Python (arredonda o meio para o par).
pub fn centavos(v: f64) -> i64 {
    (v * 100.0).round_ties_even() as i64
}

fn data_br(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn dia_mes(d: NaiveDate) -> String {
    d.format("%d/%m").to_string()
}

/// Um lançamento do extrato ou do razão.
#[derive(Debug, Clone, PartialEq)]
pub struct Mov {
    pub data: NaiveDate,
    pub valor: f64,
    pub historico: String,
    pub doc: String,
    /// só no razão: o saldo da linha e a contrapartida (`Cta.C.Part.`)
    pub saldo: Option<f64>,
    pub cpart: String,
}

impl Mov {
    fn novo(data: NaiveDate, valor: f64, historico: String, doc: String) -> Self {
        Mov {
            data,
            valor,
            historico,
            doc,
            saldo: None,
            cpart: String::new(),
        }
    }
}

/// O extrato lido (OFX ou Excel).
#[derive(Debug, Clone, PartialEq)]
pub struct Extrato {
    pub banco: String,
    pub conta: String,
    pub movs: Vec<Mov>,
    pub saldo_final: f64,
    pub data_saldo: NaiveDate,
    pub depois: f64,
    pub saldo_anterior: f64,
    /// saldo de cada dia informado pelo banco (só no extrato em Excel)
    pub saldos_dia: Option<BTreeMap<NaiveDate, f64>>,
    pub outros_saldos: Vec<(NaiveDate, String, f64)>,
}

// ---------------------------------------------------------------- OFX

/// Valor de `<NOME>...` (OFX SGML: a tag pode não ter fechamento).
fn tag(bloco: &str, nome: &str) -> String {
    re(&format!(r"(?i)<{}>([^<\r\n]*)", regex::escape(nome)))
        .captures(bloco)
        .map(|m| m[1].trim().to_string())
        .unwrap_or_default()
}

fn data_ofx(t: &str) -> Result<NaiveDate, Erro> {
    let oito: String = t.chars().take(8).collect();
    NaiveDate::parse_from_str(&oito, "%Y%m%d")
        .map_err(|_| Erro(format!("Data do OFX inválida: {t}")))
}

fn numero_ofx(t: &str) -> Result<f64, Erro> {
    t.replace(',', ".")
        .trim()
        .parse()
        .map_err(|_| Erro(format!("Valor do OFX inválido: {t}")))
}

/// `decode("cp1252", errors="replace")`.
fn cp1252(bytes: &[u8]) -> String {
    const ALTOS: [char; 32] = [
        '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž',
        '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{fffd}', 'ž', 'Ÿ',
    ];
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9f => ALTOS[(b - 0x80) as usize],
            b => b as char,
        })
        .collect()
}

/// Um ou mais OFX da mesma conta (o BTG manda um por dia). Lançamentos repetidos (mesmo FITID) entram uma vez.
pub fn ler_ofx(caminhos: &[String]) -> Result<Extrato, Erro> {
    let (mut movs, mut vistos, mut saldos) = (Vec::new(), BTreeSet::new(), Vec::new());
    let mut contas = BTreeSet::new();
    let trn = re(r"(?is)<STMTTRN>(.*?)</STMTTRN>");
    let led = re(r"(?is)<LEDGERBAL>(.*?)</LEDGERBAL>");
    for p in caminhos {
        let bytes = std::fs::read(p).map_err(|e| Erro(format!("{p}: {e}")))?;
        let txt = cp1252(&bytes);
        contas.insert((tag(&txt, "BANKID"), tag(&txt, "ACCTID")));
        for (i, m) in trn.captures_iter(&txt).enumerate() {
            let bloco = &m[1];
            let mut fitid = tag(bloco, "FITID");
            if fitid.is_empty() {
                fitid = format!("{p}#{i}");
            }
            if !vistos.insert(fitid) {
                continue;
            }
            let (memo, nome) = (tag(bloco, "MEMO"), tag(bloco, "NAME"));
            let historico = [memo, nome]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            let mut doc = tag(bloco, "CHECKNUM");
            if doc.is_empty() {
                doc = tag(bloco, "REFNUM");
            }
            movs.push(Mov::novo(
                data_ofx(&tag(bloco, "DTPOSTED"))?,
                numero_ofx(&tag(bloco, "TRNAMT"))?,
                historico,
                doc,
            ));
        }
        if let Some(l) = led.captures(&txt) {
            saldos.push((
                data_ofx(&tag(&l[1], "DTASOF"))?,
                numero_ofx(&tag(&l[1], "BALAMT"))?,
            ));
        }
    }
    if saldos.is_empty() {
        return erro("O OFX não tem saldo (LEDGERBAL).");
    }
    if contas.len() > 1 {
        let lista: Vec<String> = contas
            .iter()
            .map(|(b, c)| format!("banco {b} conta {c}"))
            .collect();
        return erro(format!(
            "Os OFX são de contas diferentes: {}",
            lista.join(", ")
        ));
    }
    // o mais recente (max de (data, saldo))
    let (data_saldo, saldo_final) = saldos
        .iter()
        .copied()
        .reduce(|a, b| {
            if (b.0, b.1).partial_cmp(&(a.0, a.1)) == Some(std::cmp::Ordering::Greater) {
                b
            } else {
                a
            }
        })
        .unwrap();
    // lançamentos depois da data do saldo (não deveria haver) não entram na conta
    let depois = movs
        .iter()
        .filter(|m| m.data > data_saldo)
        .fold(0.0, |t, m| t + m.valor);
    movs.sort_by_key(|m| m.data);
    let ate = movs
        .iter()
        .filter(|m| m.data <= data_saldo)
        .fold(0.0, |t, m| t + m.valor);
    let (banco, conta) = contas.into_iter().next().unwrap();
    Ok(Extrato {
        banco,
        conta,
        movs,
        saldo_final,
        data_saldo,
        depois,
        saldo_anterior: round2(saldo_final - ate),
        saldos_dia: None,
        outros_saldos: Vec::new(),
    })
}

// ---------------------------------------------------------------- planilhas

/// Uma célula como o openpyxl (`.xlsx`) ou o xlrd (`.xls`) a dão para o `.py`.
#[derive(Debug, Clone, PartialEq)]
pub enum Celula {
    Vazia,
    Int(i64),
    Num(f64),
    Texto(String),
    Data(NaiveDate),
    Bool(bool),
}

/// `repr(float)` do Python ("13.0", "1234.5", "1e+16").
pub fn repr_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let e = format!("{f:e}");
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let (sinal, mant) = mant.strip_prefix('-').map_or(("", mant), |m| ("-", m));
    let digitos: String = mant.chars().filter(|c| *c != '.').collect();
    if (-4..16).contains(&exp) {
        let n = digitos.len() as i32;
        if exp >= 0 {
            if n <= exp + 1 {
                format!("{sinal}{digitos}{}.0", "0".repeat((exp + 1 - n) as usize))
            } else {
                let (a, b) = digitos.split_at((exp + 1) as usize);
                format!("{sinal}{a}.{b}")
            }
        } else {
            format!("{sinal}0.{}{digitos}", "0".repeat((-exp - 1) as usize))
        }
    } else {
        let (a, b) = digitos.split_at(1);
        let m = if b.is_empty() {
            a.to_string()
        } else {
            format!("{a}.{b}")
        };
        format!(
            "{sinal}{m}e{}{:02}",
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    }
}

impl Celula {
    /// `str(celula)`.
    pub fn texto(&self) -> String {
        match self {
            Celula::Vazia => String::new(),
            Celula::Int(i) => i.to_string(),
            Celula::Num(f) => repr_float(*f),
            Celula::Texto(t) => t.clone(),
            Celula::Data(d) => d.format("%Y-%m-%d").to_string(),
            Celula::Bool(b) => if *b { "True" } else { "False" }.into(),
        }
    }

    /// `str(celula).strip()` não vazio.
    fn preenchida(&self) -> bool {
        !self.texto().trim().is_empty()
    }
}

/// Número da célula: 1234.5, "1.234,50", "1.234,50D", "1.234,50C" (C negativo); vazio -> `None`.
pub fn valor(c: &Celula) -> Result<Option<f64>, Erro> {
    let t = match c {
        Celula::Vazia => return Ok(None),
        Celula::Texto(t) if t.is_empty() => return Ok(None),
        Celula::Int(i) => return Ok(Some(*i as f64)),
        Celula::Num(f) => return Ok(Some(*f)),
        Celula::Bool(b) => return Ok(Some(if *b { 1.0 } else { 0.0 })),
        outra => outra.texto(),
    };
    let mut s: String = t.trim().to_uppercase().replace(' ', "");
    let nat = s.chars().last().filter(|c| *c == 'D' || *c == 'C');
    s = s.trim_end_matches(['D', 'C']).to_string();
    if !re(r"^-?[\d.,]+$").is_match(&s) {
        return Ok(None);
    }
    if s.contains(',') {
        s = s.replace('.', "").replace(',', ".");
    }
    let v: f64 = s
        .parse()
        .map_err(|_| Erro(format!("could not convert string to float: '{s}'")))?;
    Ok(Some(if nat == Some('C') { -v } else { v }))
}

/// A data da célula: data, ou texto "dd/mm/aaaa".
pub fn como_data(c: &Celula) -> Option<NaiveDate> {
    match c {
        Celula::Data(d) => Some(*d),
        Celula::Texto(t) => {
            let m = re(r"^\s*(\d{2})/(\d{2})/(\d{4})\s*$").captures(t)?;
            NaiveDate::from_ymd_opt(m[3].parse().ok()?, m[2].parse().ok()?, m[1].parse().ok()?)
        }
        _ => None,
    }
}

fn celula_calamine(c: &calamine::Data, xls: bool) -> Celula {
    use calamine::Data;
    match c {
        Data::Empty => Celula::Vazia,
        Data::String(t) => Celula::Texto(t.clone()),
        // o xlrd dá todo número como float; o openpyxl dá int quando o número é inteiro
        Data::Int(i) if xls => Celula::Num(*i as f64),
        Data::Int(i) => Celula::Int(*i),
        Data::Float(f) if !xls && f.fract() == 0.0 && f.abs() < 1e16 => Celula::Int(*f as i64),
        Data::Float(f) => Celula::Num(*f),
        Data::Bool(b) if xls => Celula::Num(if *b { 1.0 } else { 0.0 }),
        Data::Bool(b) => Celula::Bool(*b),
        Data::DateTime(d) => match d.as_datetime() {
            Some(dt) if !d.is_duration() => Celula::Data(dt.date()),
            _ => Celula::Num(d.as_f64()),
        },
        Data::DateTimeIso(t) => NaiveDate::parse_from_str(&t[..t.len().min(10)], "%Y-%m-%d")
            .map(Celula::Data)
            .unwrap_or_else(|_| Celula::Texto(t.clone())),
        Data::DurationIso(t) => Celula::Texto(t.clone()),
        Data::Error(e) => Celula::Texto(e.to_string()),
    }
}

/// FNV-1a de 64 bits: dá sempre o mesmo número para o mesmo texto (o `DefaultHasher` pode mudar com a versão do Rust).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn caminho_completo(p: &str) -> String {
    std::fs::canonicalize(p)
        .map(|c| {
            c.display()
                .to_string()
                .trim_start_matches(r"\\?\")
                .to_string()
        })
        .unwrap_or_else(|_| p.to_string())
}

/// Prefixo das cópias convertidas de um .xls no TEMP (`conciliacao_{nome}_`).
fn prefixo_da_copia(p: &str) -> String {
    let stem = Path::new(p)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("conciliacao_{stem}_")
}

/// Onde fica a cópia .xlsx de um .xls convertido pelo Excel: no TEMP, com o nome do .xls e uma chave do caminho,
/// do tamanho e da hora em que ele foi salvo. O mesmo .xls reaproveita a cópia (o Excel leva vários segundos para
/// abrir e salvar); se o .xls mudar (exportado de novo), a chave muda e ele é convertido de novo.
pub fn copia_convertida(p: &str) -> PathBuf {
    let meta = std::fs::metadata(p).ok();
    let tamanho = meta.as_ref().map_or(0, |m| m.len());
    let salvo = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let origem = caminho_completo(p).to_lowercase();
    let chave = fnv1a(format!("{origem}|{tamanho}|{salvo}").as_bytes());
    std::env::temp_dir().join(format!("{}{chave:016x}.xlsx", prefixo_da_copia(p)))
}

/// Apaga as cópias antigas do mesmo .xls (de antes de ele mudar), para o TEMP não encher.
fn apagar_copias_antigas(p: &str, atual: &Path) {
    let prefixo = prefixo_da_copia(p);
    let Ok(itens) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for e in itens.flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        let resto = nome
            .strip_prefix(&prefixo)
            .and_then(|r| r.strip_suffix(".xlsx"));
        // só "{prefixo}{16 dígitos hex}.xlsx": outro .xls com nome que começa igual fica
        if resto.is_some_and(|r| r.len() == 16 && r.chars().all(|c| c.is_ascii_hexdigit()))
            && e.path() != atual
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Alguns .xls do Domínio (os grandes) não abrem direto, mas o Excel abre: salva uma cópia .xlsx no TEMP
/// ([`copia_convertida`]), que fica guardada para a próxima vez. O Excel salva num nome provisório e só depois a
/// cópia ganha o nome de verdade: uma conversão que parou no meio não é reaproveitada.
fn converter_pelo_excel(p: &str) -> Result<String, Erro> {
    let destino = copia_convertida(p);
    if destino.is_file() {
        return Ok(destino.display().to_string());
    }
    let provisorio = destino.with_extension(format!("parcial-{}.xlsx", std::process::id()));
    let script = "$xl = New-Object -ComObject Excel.Application; $xl.DisplayAlerts = $false; \
                  try { $wb = $xl.Workbooks.Open($env:ORIGEM, 0, $true); $wb.SaveAs($env:DESTINO, 51); $wb.Close($false) } \
                  finally { $xl.Quit() }";
    let origem = caminho_completo(p);
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", script])
        .env("ORIGEM", origem)
        .env("DESTINO", &provisorio);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let r = cmd.output();
    let falhou = |extra: String| {
        Erro(format!(
            "Não consegui abrir o .xls nem pelo Excel. Salve como .xlsx e tente de novo.\n{extra}"
        ))
    };
    match r {
        Ok(o) if o.status.success() && provisorio.is_file() => {
            std::fs::rename(&provisorio, &destino).map_err(|e| falhou(e.to_string()))?;
            apagar_copias_antigas(p, &destino);
            Ok(destino.display().to_string())
        }
        Ok(o) => {
            let _ = std::fs::remove_file(&provisorio);
            let e = String::from_utf8_lossy(&o.stderr).into_owned();
            let fim: String = e
                .chars()
                .rev()
                .take(300)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            Err(falhou(fim))
        }
        Err(e) => Err(falhou(e.to_string())),
    }
}

/// As linhas da 1ª aba, desde A1 (como o openpyxl e o xlrd), todas com a mesma largura; datas viram data.
pub fn ler_planilha(p: &str) -> Result<Vec<Vec<Celula>>, Erro> {
    let xls = Path::new(p)
        .extension()
        .is_some_and(|e| e.to_string_lossy().to_lowercase() == "xls");
    let range = if xls {
        let aberto = calamine::open_workbook::<calamine::Xls<_>, _>(p)
            .map_err(|e| e.to_string())
            .and_then(|mut wb| {
                use calamine::Reader;
                wb.worksheet_range_at(0)
                    .unwrap_or_else(|| Ok(calamine::Range::empty()))
                    .map_err(|e| e.to_string())
            });
        match aberto {
            Ok(r) => r,
            Err(_) => return ler_planilha(&converter_pelo_excel(p)?),
        }
    } else {
        use calamine::Reader;
        let mut wb: calamine::Xlsx<_> = calamine::open_workbook(p).map_err(|e| match e {
            calamine::XlsxError::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied => Erro(
                format!("Não consegui abrir a planilha (está aberta no Excel?). Feche e tente de novo:\n{p}"),
            ),
            e => Erro(e.to_string()),
        })?;
        wb.worksheet_range_at(0)
            .unwrap_or_else(|| Ok(calamine::Range::empty()))
            .map_err(|e| Erro(e.to_string()))?
    };
    let Some((r0, c0)) = range.start() else {
        return Ok(Vec::new());
    };
    let (_, c1) = range.end().unwrap_or((r0, c0));
    let largura = c1 as usize + 1;
    let mut linhas = vec![vec![Celula::Vazia; largura]; r0 as usize];
    for r in range.rows() {
        let mut l = vec![Celula::Vazia; c0 as usize];
        l.extend(r.iter().map(|c| celula_calamine(c, xls)));
        l.resize(largura, Celula::Vazia);
        linhas.push(l);
    }
    Ok(linhas)
}

fn juntar_espacos(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn stem(p: &str) -> String {
    let nome = caminho::nome(p);
    match nome.rfind('.') {
        Some(i) if i > 0 => nome[..i].to_string(),
        _ => nome,
    }
}

// ---------------------------------------------------------------- extrato em Excel (Sicoob)

/// Extrato em Excel com DATA, DOCUMENTO, HISTÓRICO, (INFORMAÇÕES COMPLEMENTARES), VALOR e as linhas
/// "SALDO ANTERIOR" / "SALDO DO DIA" (layout do Sicoob). O saldo de cada dia vem do próprio banco.
pub fn ler_extrato_excel(p: &str) -> Result<Extrato, Erro> {
    let linhas = ler_planilha(p)?;
    let normas = |l: &[Celula]| l.iter().map(|x| norm(&x.texto())).collect::<Vec<_>>();
    let Some(cab) = linhas.iter().position(|l| {
        let n = normas(l);
        n.iter().any(|x| x == "data") && n.iter().any(|x| x == "valor")
    }) else {
        return erro("Não achei o cabeçalho DATA ... VALOR do extrato em Excel.");
    };
    let titulos = normas(&linhas[cab]);
    let c_data = titulos.iter().position(|t| t == "data").unwrap();
    let c_valor = titulos.iter().position(|t| t == "valor").unwrap();
    let c_doc = titulos.iter().position(|t| t.starts_with("documento"));
    let c_hist: Vec<usize> = (0..titulos.len())
        .filter(|i| titulos[*i].starts_with("historico") || titulos[*i].starts_with("informac"))
        .collect();
    let (mut movs, mut saldos_dia, mut outros, mut saldo_ant) =
        (Vec::new(), BTreeMap::new(), Vec::new(), None);
    for l in &linhas[cab + 1..] {
        let (Some(d), Some(v)) = (como_data(&l[c_data]), valor(&l[c_valor])?) else {
            continue;
        };
        let hist = c_hist
            .iter()
            .filter(|i| l[**i].preenchida())
            .map(|i| juntar_espacos(&l[*i].texto()))
            .collect::<Vec<_>>()
            .join(" | ");
        let doc = c_doc.map_or(String::new(), |i| l[i].texto().trim().to_string());
        let rotulo = norm(if hist.is_empty() { &doc } else { &hist });
        if rotulo.starts_with("saldo do dia")
            || rotulo.starts_with("saldo anterior")
            || rotulo.starts_with("saldo bloq")
        {
            // linha de saldo, não lançamento
            if rotulo.starts_with("saldo do dia") {
                saldos_dia.insert(d, v);
            } else if rotulo == "saldo anterior" {
                saldo_ant = Some(v);
            } else {
                // bloqueado, bloqueio judicial...
                outros.push((d, if hist.is_empty() { doc } else { hist }, v));
            }
            continue;
        }
        movs.push(Mov::novo(d, v, hist, doc));
    }
    let Some((&data_saldo, &saldo_final)) = saldos_dia.iter().next_back() else {
        return erro("O extrato em Excel não tem as linhas 'SALDO DO DIA'.");
    };
    movs.sort_by_key(|m| m.data);
    let saldo_ant = saldo_ant
        .unwrap_or_else(|| round2(saldo_final - movs.iter().fold(0.0, |t, m| t + m.valor)));
    Ok(Extrato {
        banco: "Excel".into(),
        conta: stem(p),
        movs,
        saldo_final,
        data_saldo,
        depois: 0.0,
        saldo_anterior: saldo_ant,
        saldos_dia: Some(saldos_dia),
        outros_saldos: outros,
    })
}

/// Extrato da Stone em Excel (`importacao_extrato::stone`): os movimentos com a tarifa somada por dia e o saldo
/// de cada dia que o próprio arquivo traz.
fn extrato_da_stone(p: &str, linhas: &[Vec<Celula>]) -> Result<Extrato, Erro> {
    let s = crate::importacao_extrato::stone::ler(p, linhas).map_err(|e| Erro(e.0))?;
    let movs = s
        .ofx
        .linhas
        .iter()
        .map(|l| Mov::novo(l.data, l.valor, l.memo.clone(), String::new()))
        .collect();
    let data_saldo = *s
        .saldos_dia
        .keys()
        .next_back()
        .expect("extrato com movimento");
    Ok(Extrato {
        banco: "Stone".into(),
        conta: s.ofx.conta,
        movs,
        saldo_final: s.saldo_final,
        data_saldo,
        depois: 0.0,
        saldo_anterior: s.saldo_inicial,
        saldos_dia: Some(s.saldos_dia),
        outros_saldos: Vec::new(),
    })
}

/// OFX (um ou vários) ou um extrato em Excel.
pub fn ler_extrato(caminhos: &[String]) -> Result<Extrato, Erro> {
    let exts: BTreeSet<String> = caminhos
        .iter()
        .map(|p| {
            let n = caminho::nome(p);
            match n.rfind('.') {
                Some(i) if i > 0 => n[i..].to_lowercase(),
                _ => String::new(),
            }
        })
        .collect();
    if !exts.is_empty() && exts.iter().all(|e| e == ".ofx") {
        return ler_ofx(caminhos);
    }
    if exts.iter().all(|e| e == ".xls" || e == ".xlsx") && caminhos.len() == 1 {
        if exts.contains(".xlsx") {
            let linhas = ler_planilha(&caminhos[0])?;
            if crate::importacao_extrato::stone::e_stone(&linhas) {
                return extrato_da_stone(&caminhos[0], &linhas);
            }
        }
        return ler_extrato_excel(&caminhos[0]);
    }
    erro("Escolha um ou mais OFX, ou um único extrato em Excel.")
}

// ---------------------------------------------------------------- razão

/// Uma conta do razão: nome, saldo anterior e lançamentos (valor = débito - crédito).
#[derive(Debug, Clone, PartialEq)]
pub struct Conta {
    pub nome: String,
    pub saldo_anterior: f64,
    pub movs: Vec<Mov>,
}

/// O razão lido: as linhas "Nome: valor" do topo e as contas.
#[derive(Debug, Clone, PartialEq)]
pub struct Razao {
    pub info: Vec<(String, String)>,
    pub contas: Vec<Conta>,
}

fn sem_ponto_zero(t: &str) -> &str {
    t.strip_suffix(".0").unwrap_or(t)
}

/// `str(int(x)) if isinstance(x, float) else str(x)`.
fn inteiro_ou_texto(c: &Celula) -> String {
    match c {
        Celula::Num(f) => format!("{}", f.trunc() as i64),
        outra => outra.texto(),
    }
}

/// Razão do Domínio em Excel. Saldo com sinal: positivo = devedor (dinheiro no banco).
pub fn ler_razao(p: &str) -> Result<Razao, Erro> {
    let linhas = ler_planilha(p)?;
    let Some(cab) = linhas
        .iter()
        .position(|l| !l.is_empty() && norm(&l[0].texto()) == "data")
    else {
        return erro(
            "Não achei a linha de cabeçalho (Data, Número, Histórico, Débito, Crédito, Saldo).",
        );
    };
    let titulos: Vec<String> = linhas[cab].iter().map(|t| norm(&t.texto())).collect();
    let col = |nomes: &[&str]| {
        titulos
            .iter()
            .position(|t| nomes.iter().any(|n| t.starts_with(n)))
    };
    let (c_deb, c_cred, c_saldo) = (col(&["debito"]), col(&["credito"]), col(&["saldo"]));
    let (c_hist, c_num) = (
        col(&["contrapartida", "historico"]),
        col(&["numero", "lote"]),
    );
    // Cta.C.Part.: conta do fornecedor (agrupa pagamentos)
    let c_cp = col(&["cta.c", "cta c"]);
    let (Some(c_deb), Some(c_cred)) = (c_deb, c_cred) else {
        return erro("Não achei as colunas Débito e Crédito no razão.");
    };

    let mut info: Vec<(String, String)> = Vec::new();
    for l in &linhas[..cab] {
        let textos: Vec<String> = l
            .iter()
            .map(|x| x.texto().trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        if textos.len() >= 2 && textos[0].ends_with(':') {
            let k = textos[0].trim_end_matches(':').to_string();
            match info.iter_mut().find(|(c, _)| *c == k) {
                Some(par) => par.1 = textos[1].clone(),
                None => info.push((k, textos[1].clone())),
            }
        }
    }
    let nome_padrao = info
        .iter()
        .find(|(k, _)| k == "Conta")
        .map_or_else(|| stem(p), |(_, v)| v.clone());

    struct Lida {
        nome: String,
        saldo_anterior: Option<f64>,
        movs: Vec<Mov>,
    }
    let mut contas: Vec<Lida> = Vec::new();
    let nova = |contas: &mut Vec<Lida>, nome: String| {
        contas.push(Lida {
            nome,
            saldo_anterior: None,
            movs: Vec::new(),
        });
        contas.len() - 1
    };
    let mut atual: Option<usize> = None;
    for l in &linhas[cab + 1..] {
        if !l.iter().any(Celula::preenchida) {
            continue;
        }
        let textos: Vec<String> = l
            .iter()
            .map(|x| x.texto().trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        let primeiro = norm(&textos[0]);
        let Some(d) = como_data(&l[0]) else {
            if primeiro.starts_with("conta") {
                // "Conta: 11012 - Banco ..." (razão de várias contas)
                let nome = textos
                    .iter()
                    .map(|t| sem_ponto_zero(t))
                    .collect::<Vec<_>>()
                    .join(" ")
                    .replace("Conta:", "")
                    .trim()
                    .to_string();
                atual = Some(nova(&mut contas, nome));
            } else if textos.iter().any(|t| norm(t).contains("saldo anterior")) {
                let i = match atual {
                    Some(i) => i,
                    None => nova(&mut contas, nome_padrao.clone()),
                };
                atual = Some(i);
                let mut vals = Vec::new();
                for x in l {
                    if let Some(v) = valor(x)? {
                        vals.push(v);
                    }
                }
                if let Some(v) = vals.last() {
                    contas[i].saldo_anterior = Some(*v);
                }
            }
            continue;
        };
        let i = match atual {
            Some(i) => i,
            None => nova(&mut contas, nome_padrao.clone()),
        };
        atual = Some(i);
        let deb = valor(&l[c_deb])?.filter(|v| *v != 0.0).unwrap_or(0.0);
        let cred = valor(&l[c_cred])?.filter(|v| *v != 0.0).unwrap_or(0.0);
        let saldo = match c_saldo {
            Some(c) => valor(&l[c])?,
            None => None,
        };
        let hist = c_hist.map_or(String::new(), |c| juntar_espacos(&l[c].texto()));
        let num = c_num.map_or(String::new(), |c| inteiro_ou_texto(&l[c]));
        let cp = c_cp.map_or(String::new(), |c| match &l[c] {
            Celula::Num(f) => format!("{}", f.trunc() as i64),
            outra => outra.texto().trim().to_string(),
        });
        contas[i].movs.push(Mov {
            data: d,
            valor: round2(deb - cred),
            historico: hist,
            doc: num,
            saldo,
            cpart: cp,
        });
    }

    let mut saida = Vec::new();
    for c in contas {
        let saldo_anterior = match c.saldo_anterior {
            Some(s) => s,
            None => {
                let Some(k) = c.movs.iter().position(|m| m.saldo.is_some()) else {
                    return erro(format!(
                        "Conta {}: sem saldo anterior nem coluna de saldo.",
                        c.nome
                    ));
                };
                // saldo da 1ª linha menos o próprio lançamento (e os anteriores a ela)
                let antes = c.movs[..=k].iter().fold(0.0, |t, m| t + m.valor);
                round2(c.movs[k].saldo.unwrap() - antes)
            }
        };
        let mut movs = c.movs;
        // sort estável: mantém a ordem do dia
        movs.sort_by_key(|m| m.data);
        if !movs.is_empty() || saldo_anterior != 0.0 {
            saida.push(Conta {
                nome: c.nome,
                saldo_anterior,
                movs,
            });
        }
    }
    Ok(Razao {
        info,
        contas: saida,
    })
}

// ---------------------------------------------------------------- comparação

/// Chave do fornecedor de um lançamento do razão: a contrapartida, senão o nome em "PAGTO <nome> NF ...".
pub fn fornecedor(m: &Mov) -> Option<String> {
    if !m.cpart.is_empty() {
        return Some(format!("cp {}", m.cpart));
    }
    re(r"pagto\s+(.+?)\s+nf\b")
        .captures(&norm(&m.historico))
        .map(|c| format!("nome {}", &c[1]))
}

pub fn nf(m: &Mov) -> String {
    re(r"\bnf\s*(\d+)")
        .captures(&norm(&m.historico))
        .map(|c| c[1].to_string())
        .unwrap_or_default()
}

/// Índices de itens [(i, centavos)] que somam `alvo` (mais de um item), ou `None`.
pub fn subconjunto(itens: &[(usize, i64)], alvo: i64, limite: usize) -> Option<Vec<usize>> {
    // dict do Python: a ordem de entrada conta (a primeira soma achada fica)
    let mut somas: Vec<(i64, Vec<usize>)> = vec![(0, Vec::new())];
    let mut onde: HashMap<i64, usize> = HashMap::from([(0, 0)]);
    for &(i, v) in itens {
        let n = somas.len();
        for k in 0..n {
            let t = somas[k].0 + v;
            if let std::collections::hash_map::Entry::Vacant(e) = onde.entry(t) {
                let mut idx = somas[k].1.clone();
                idx.push(i);
                e.insert(somas.len());
                let achou = t == alvo && idx.len() > 1;
                somas.push((t, idx));
                if achou {
                    return Some(somas.last().unwrap().1.clone());
                }
            }
        }
        if somas.len() > limite {
            break;
        }
    }
    None
}

/// Um lançamento do extrato = soma de vários do razão do mesmo fornecedor (pagamento de várias NFs juntas).
/// Primeiro o grupo inteiro do fornecedor no dia; senão, parte dele. Se mais de um fornecedor servir, não casa.
/// Devolve [(i_ext, [i_raz, ...])] e tira os casados das sobras.
pub fn agrupar(
    ext: &[Mov],
    raz: &[Mov],
    sobra_ext: &mut Vec<usize>,
    sobra_raz: &mut Vec<usize>,
) -> Vec<(usize, Vec<usize>)> {
    let mut grupos = Vec::new();
    let mut ordem = sobra_ext.clone();
    ordem.sort_by(|a, b| ext[*a].valor.total_cmp(&ext[*b].valor));
    for i in ordem {
        let alvo = centavos(ext[i].valor);
        // só pagamentos: nos recebimentos a contrapartida é a mesma para todos os clientes
        if alvo >= 0 {
            continue;
        }
        let mut por_forn: Vec<(String, Vec<usize>)> = Vec::new();
        for &j in sobra_raz.iter() {
            if let Some(f) = fornecedor(&raz[j]).filter(|_| raz[j].valor < 0.0) {
                match por_forn.iter_mut().find(|(k, _)| *k == f) {
                    Some((_, v)) => v.push(j),
                    None => por_forn.push((f, vec![j])),
                }
            }
        }
        let soma = |js: &[usize]| js.iter().map(|j| centavos(raz[*j].valor)).sum::<i64>();
        let inteiros: Vec<&Vec<usize>> = por_forn
            .iter()
            .map(|(_, js)| js)
            .filter(|js| js.len() > 1 && soma(js) == alvo)
            .collect();
        let mut achou = if inteiros.len() == 1 {
            Some(inteiros[0].clone())
        } else {
            None
        };
        if inteiros.is_empty() {
            let partes: Vec<Vec<usize>> = por_forn
                .iter()
                .filter(|(_, js)| js.len() > 2)
                .filter_map(|(_, js)| {
                    let itens: Vec<(usize, i64)> =
                        js.iter().map(|j| (*j, centavos(raz[*j].valor))).collect();
                    subconjunto(&itens, alvo, 20000)
                })
                .collect();
            achou = if partes.len() == 1 {
                Some(partes[0].clone())
            } else {
                None
            };
        }
        if let Some(mut achou) = achou {
            achou.sort();
            sobra_ext.retain(|x| *x != i);
            for j in &achou {
                if let Some(k) = sobra_raz.iter().position(|x| x == j) {
                    sobra_raz.remove(k);
                }
            }
            grupos.push((i, achou));
        }
    }
    grupos
}

/// O casamento de um dia: os sem par de cada lado e os grupos [(i_ext, [i_raz, ...])].
pub type Casamento = (Vec<usize>, Vec<usize>, Vec<(usize, Vec<usize>)>);

/// Casa os lançamentos de um dia pelo valor (mesmo sinal); o que sobra, tenta agrupar por fornecedor.
pub fn casar(ext: &[Mov], raz: &[Mov]) -> Casamento {
    let mut livres: HashMap<i64, std::collections::VecDeque<usize>> = HashMap::new();
    for (i, m) in raz.iter().enumerate() {
        livres.entry(centavos(m.valor)).or_default().push_back(i);
    }
    let mut sobra_ext = Vec::new();
    for (i, m) in ext.iter().enumerate() {
        match livres.get_mut(&centavos(m.valor)) {
            Some(fila) if !fila.is_empty() => {
                fila.pop_front();
            }
            _ => sobra_ext.push(i),
        }
    }
    let mut sobra_raz: Vec<usize> = livres.into_values().flatten().collect();
    sobra_raz.sort();
    let grupos = agrupar(ext, raz, &mut sobra_ext, &mut sobra_raz);
    (sobra_ext, sobra_raz, grupos)
}

/// "ARCOS S/A: NF 22347864 + NF 22347863"
pub fn descrever_grupo(raz: &[Mov], js: &[usize]) -> String {
    let nome = re(r"(?i)PAGTO\s+(.+?)\s+NF\b")
        .captures(&raz[js[0]].historico)
        .map(|c| c[1].to_string());
    let nfs = js
        .iter()
        .map(|j| {
            let n = nf(&raz[*j]);
            if n.is_empty() {
                brl(raz[*j].valor)
            } else {
                format!("NF {n}")
            }
        })
        .collect::<Vec<_>>()
        .join(" + ");
    match nome {
        Some(n) => format!("{n}: {nfs}"),
        None => nfs,
    }
}

/// Uma linha da tabela dos dias (a primeira é o saldo anterior, sem data).
#[derive(Debug, Clone, PartialEq)]
pub struct Linha {
    pub data: Option<NaiveDate>,
    pub ext: f64,
    pub raz: f64,
    pub dif: f64,
    pub mudou: bool,
    pub mov_ext: f64,
    pub mov_raz: f64,
    pub n_ext: usize,
    pub n_raz: usize,
    pub sem_par: usize,
    pub agrupados: usize,
    pub fora: f64,
}

/// Lançamentos por dia.
pub type PorDia = BTreeMap<NaiveDate, Vec<Mov>>;

/// Saldo de cada dia dos dois lados, a diferença e se ela mudou; e os lançamentos de cada lado por dia.
pub fn comparar(ofx: &Extrato, conta: &Conta) -> (Vec<Linha>, PorDia, PorDia) {
    let (mut ext_dia, mut raz_dia) = (PorDia::new(), PorDia::new());
    for m in &ofx.movs {
        ext_dia.entry(m.data).or_default().push(m.clone());
    }
    for m in &conta.movs {
        raz_dia.entry(m.data).or_default().push(m.clone());
    }
    // saldo informado pelo banco (extrato em Excel)
    let vazio = BTreeMap::new();
    let saldos_dia = ofx.saldos_dia.as_ref().unwrap_or(&vazio);
    let dias: BTreeSet<NaiveDate> = ext_dia
        .keys()
        .chain(raz_dia.keys())
        .chain(saldos_dia.keys())
        .copied()
        .collect();
    let (mut s_ext, mut s_raz) = (ofx.saldo_anterior, conta.saldo_anterior);
    let mut dif_ant = round2(s_raz - s_ext);
    let mut linhas = vec![Linha {
        data: None,
        ext: s_ext,
        raz: s_raz,
        dif: dif_ant,
        mudou: dif_ant.abs() > TOL,
        mov_ext: 0.0,
        mov_raz: 0.0,
        n_ext: 0,
        n_raz: 0,
        sem_par: 0,
        agrupados: 0,
        fora: 0.0,
    }];
    for d in dias {
        // o defaultdict do Python cria o dia vazio dos dois lados
        let e = ext_dia.entry(d).or_default().clone();
        let r = raz_dia.entry(d).or_default().clone();
        let me = e.iter().fold(0.0, |t, m| t + m.valor);
        let mr = r.iter().fold(0.0, |t, m| t + m.valor);
        let calc = round2(s_ext + me);
        // saldo do banco que não fecha com os lançamentos listados = algo mexeu no saldo fora do extrato
        s_ext = saldos_dia.get(&d).copied().unwrap_or(calc);
        let fora = round2(s_ext - calc);
        s_raz = round2(s_raz + mr);
        let dif = round2(s_raz - s_ext);
        let (se, sr, grupos) = casar(&e, &r);
        linhas.push(Linha {
            data: Some(d),
            ext: s_ext,
            raz: s_raz,
            dif,
            mudou: (dif - dif_ant).abs() > TOL,
            mov_ext: me,
            mov_raz: mr,
            n_ext: e.len(),
            n_raz: r.len(),
            sem_par: se.len() + sr.len(),
            agrupados: grupos.len(),
            fora,
        });
        dif_ant = dif;
    }
    (linhas, ext_dia, raz_dia)
}

/// Dias (os mais próximos primeiro, até 3) em que o mesmo valor aparece do outro lado.
pub fn onde_mais(valor_c: i64, dia: NaiveDate, outros_dias: &PorDia) -> Vec<NaiveDate> {
    let mut achou: Vec<NaiveDate> = outros_dias
        .iter()
        .filter(|(d, ms)| **d != dia && ms.iter().any(|m| centavos(m.valor) == valor_c))
        .map(|(d, _)| *d)
        .collect();
    achou.sort_by_key(|d| ((*d - dia).num_days().abs(), *d));
    achou.truncate(3);
    achou
}

/// Explicação de um histórico conhecido (cadastro/geral/conciliacao_bancaria.json), ou "".
pub fn explicar(historico: &str, conhecidos: &[Value]) -> String {
    let h = norm(historico);
    conhecidos
        .iter()
        .find(|c| h.contains(&norm(&texto_ou_vazio(c.get("texto")))))
        .map(|c| texto_ou_vazio(c.get("explicacao")))
        .unwrap_or_default()
}

pub fn so_digitos(t: &str) -> String {
    re(r"\D").replace_all(t, "").into_owned()
}

/// Índice da conta do razão que é a do banco: pelo código contábil no início do nome ou pelo número da conta.
pub fn conta_do_banco(contas: &[Conta], banco: &Value) -> Option<usize> {
    let contabil = banco.get("contabil");
    let cod = if nucleo::py::verdadeiro(contabil) {
        texto_ou_vazio(contabil).trim().to_string()
    } else {
        String::new()
    };
    let num = so_digitos(&texto_ou_vazio(banco.get("conta")));
    if !cod.is_empty() {
        if let Some(i) = contas
            .iter()
            .position(|c| c.nome.split_whitespace().next().unwrap_or("") == cod)
        {
            return Some(i);
        }
    }
    if num.is_empty() {
        return None;
    }
    contas
        .iter()
        .position(|c| so_digitos(&c.nome).contains(&num))
}

/// `fnmatch` de um nome (`*`, `?`, `[...]`); no Windows sem diferença de maiúsculas, como o `pathlib.glob`.
fn casa_nome(nome: &str, padrao: &str) -> bool {
    let mut rx = String::from(if cfg!(windows) { "(?is)^" } else { "(?s)^" });
    let cs: Vec<char> = padrao.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            '*' => rx.push_str(".*"),
            '?' => rx.push('.'),
            '[' => match cs[i + 1..].iter().position(|c| *c == ']') {
                Some(k) if k > 0 || cs.get(i + 2) == Some(&']') => {
                    let fim = i + 1 + if k == 0 { 1 } else { k };
                    let mut dentro: String = cs[i + 1..fim].iter().collect();
                    if let Some(r) = dentro.strip_prefix('!') {
                        dentro = format!("^{r}");
                    }
                    rx.push('[');
                    rx.push_str(&dentro.replace('\\', r"\\"));
                    rx.push(']');
                    i = fim;
                }
                _ => rx.push_str(r"\["),
            },
            c => rx.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    rx.push('$');
    Regex::new(&rx).is_ok_and(|r| r.is_match(nome))
}

/// `Path(pasta).glob(padrao)`: os caminhos (relativos a `pasta`, por partes) que casam.
fn glob(pasta: &Path, partes: &[&str], rel: Vec<String>, saida: &mut Vec<Vec<String>>) {
    let Some((primeira, resto)) = partes.split_first() else {
        saida.push(rel);
        return;
    };
    if *primeira == "**" {
        glob(pasta, resto, rel.clone(), saida);
        let Ok(itens) = std::fs::read_dir(pasta) else {
            return;
        };
        for d in itens.flatten().filter(|d| d.path().is_dir()) {
            let mut r = rel.clone();
            r.push(d.file_name().to_string_lossy().into_owned());
            glob(&d.path(), partes, r, saida);
        }
        return;
    }
    if !primeira.contains(['*', '?', '[']) {
        let p = pasta.join(primeira);
        if p.exists() {
            let mut r = rel;
            r.push(primeira.to_string());
            if resto.is_empty() {
                saida.push(r);
            } else if p.is_dir() {
                glob(&p, resto, r, saida);
            }
        }
        return;
    }
    let Ok(itens) = std::fs::read_dir(pasta) else {
        return;
    };
    for d in itens.flatten() {
        let nome = d.file_name().to_string_lossy().into_owned();
        if !casa_nome(&nome, primeira) {
            continue;
        }
        let mut r = rel.clone();
        r.push(nome);
        if resto.is_empty() {
            saida.push(r);
        } else if d.path().is_dir() {
            glob(&d.path(), resto, r, saida);
        }
    }
}

/// Arquivo do extrato do mês: `{pasta}\AAAA\MM-AAAA\{padrao}`. O padrão pode ter `*`
/// (ex.: `EXTRATOS\EXCEL\*95.678-9*.xls*`).
pub fn extrato_do_mes(pasta: &str, comp: &str, padrao: &str) -> Result<String, Erro> {
    let (mes, achados) = achados_do_mes(pasta, comp, padrao)?;
    if achados.is_empty() {
        return erro(format!("Nenhum extrato '{padrao}' em\n{mes}"));
    }
    if achados.len() > 1 {
        let lista: Vec<String> = achados
            .iter()
            .map(|r| format!("  - {}", r.last().unwrap()))
            .collect();
        return erro(format!(
            "Mais de um extrato '{padrao}' em {mes}; deixe só um:\n{}",
            lista.join("\n")
        ));
    }
    let r: Vec<&str> = achados[0].iter().map(String::as_str).collect();
    Ok(caminho::juntar(&mes, &r))
}

/// Todos os arquivos do padrão na pasta do mês, em ordem (a conciliação em lote aceita vários OFX).
pub fn arquivos_do_mes(pasta: &str, comp: &str, padrao: &str) -> Result<Vec<String>, Erro> {
    let (mes, achados) = achados_do_mes(pasta, comp, padrao)?;
    Ok(achados
        .iter()
        .map(|r| {
            let r: Vec<&str> = r.iter().map(String::as_str).collect();
            caminho::juntar(&mes, &r)
        })
        .collect())
}

/// (pasta do mês, arquivos achados por partes, em ordem e sem os `~$` do Excel).
fn achados_do_mes(
    pasta: &str,
    comp: &str,
    padrao: &str,
) -> Result<(String, Vec<Vec<String>>), Erro> {
    let (m, a) = (&comp[..2], &comp[3..]);
    let mes = caminho::juntar(pasta, &[a, &format!("{m}-{a}")]);
    if !Path::new(&mes).is_dir() {
        return erro(format!("Pasta do mês não encontrada:\n{mes}"));
    }
    let partes: Vec<&str> = padrao
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let mut achados = Vec::new();
    glob(Path::new(&mes), &partes, Vec::new(), &mut achados);
    let mut achados: Vec<Vec<String>> = achados
        .into_iter()
        .filter(|r| {
            let p = r
                .iter()
                .fold(Path::new(&mes).to_path_buf(), |p, x| p.join(x));
            p.is_file() && !r.last().is_some_and(|n| n.starts_with("~$"))
        })
        .collect();
    // sorted(Path): por partes (no Windows, sem diferença de maiúsculas)
    let chave = |r: &Vec<String>| -> Vec<String> {
        r.iter()
            .map(|x| {
                if cfg!(windows) {
                    x.to_lowercase()
                } else {
                    x.clone()
                }
            })
            .collect()
    };
    achados.sort_by_key(chave);
    achados.dedup();
    Ok((mes, achados))
}

// ---------------------------------------------------------------- textos da tela

/// (arquivo, linha de informação, aviso) do extrato carregado.
pub fn info_extrato(o: &Extrato, ps: &[String], pasta: &str) -> (String, String, Option<String>) {
    let arquivo = if ps.len() == 1 {
        ps[0].clone()
    } else {
        format!("{} arquivos em {pasta}", ps.len())
    };
    let periodo = match (o.movs.first(), o.movs.last()) {
        (Some(a), Some(b)) => format!("{} a {}", data_br(a.data), data_br(b.data)),
        _ => "sem lançamentos".into(),
    };
    let origem = if o.saldos_dia.as_ref().is_some_and(|s| !s.is_empty()) {
        "Excel: saldo diário do banco".to_string()
    } else {
        format!("Banco {}  conta {}", o.banco, o.conta)
    };
    let outros: String = o
        .outros_saldos
        .iter()
        .filter(|(_, _, v)| v.abs() > TOL)
        .map(|(_, h, v)| format!("  |  {h} {}", brl(*v)))
        .collect();
    let info = format!(
        "{origem}  |  {} lançamentos, {periodo}  |  saldo anterior {}  saldo em {} {}{outros}",
        o.movs.len(),
        brl(o.saldo_anterior),
        data_br(o.data_saldo),
        brl(o.saldo_final)
    );
    let aviso = (o.depois.abs() > TOL).then(|| {
        format!(
            "Há lançamentos depois da data do saldo ({}), somando {}. O saldo diário pode sair errado.",
            data_br(o.data_saldo),
            brl(o.depois)
        )
    });
    (arquivo, info, aviso)
}

/// (nomes das contas para o combo, linha de informação) do razão carregado.
pub fn info_razao(r: &Razao) -> (Vec<String>, String) {
    let nomes: Vec<String> = r
        .contas
        .iter()
        .map(|c| format!("{}  ({} lançamentos)", c.nome, c.movs.len()))
        .collect();
    let partes: Vec<String> = r
        .info
        .iter()
        .filter(|(k, _)| ["Empresa", "Período", "Conta"].contains(&k.as_str()))
        .map(|(k, v)| format!("{k}: {v}"))
        .collect();
    let texto = format!("{}  |  {} conta(s)", partes.join("  |  "), nomes.len());
    (nomes, texto)
}

/// A frase do canto: tudo batendo, ou a 1ª divergência e a diferença final.
pub fn resumo(linhas: &[Linha]) -> String {
    let final_ = linhas.last().unwrap();
    let mudou: Vec<&Linha> = linhas.iter().filter(|l| l.mudou).collect();
    let Some(p) = mudou.first() else {
        return format!("Tudo batendo dia a dia. Saldo final {}", brl(final_.raz));
    };
    let quando = p.data.map_or("no saldo anterior".to_string(), |d| {
        format!("em {}", data_br(d))
    });
    format!(
        "1ª divergência {quando}  |  {} dia(s) com diferença nova  |  diferença final {}",
        mudou.len(),
        brl(final_.dif)
    )
}

/// Cor de uma linha das tabelas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cor {
    Erro,
    Arrasta,
    Ok,
    Par,
    Grupo,
}

impl Cor {
    pub fn nome(self) -> &'static str {
        match self {
            Cor::Erro => "erro",
            Cor::Arrasta => "arrasta",
            Cor::Ok => "ok",
            Cor::Par => "par",
            Cor::Grupo => "grupo",
        }
    }
}

/// Linhas da tabela dos dias: (índice, cor, valores).
pub fn linhas_dias(linhas: &[Linha], so_mudou: bool) -> Vec<(usize, Cor, [String; 9])> {
    let mut saida = Vec::new();
    for (i, l) in linhas.iter().enumerate() {
        if so_mudou && !l.mudou {
            continue;
        }
        let (mut obs, cor) = if l.mudou {
            let ant = if i > 0 { linhas[i - 1].dif } else { 0.0 };
            let mut o = format!("DIVERGÊNCIA NOVA: {}", brl(round2(l.dif - ant)));
            if l.data.is_some() && l.sem_par == 0 && l.fora.abs() <= TOL {
                o += " (lançamentos casaram: ver data ou saldo)";
            }
            (o, Cor::Erro)
        } else if l.dif.abs() > TOL {
            ("diferença que vem de antes".to_string(), Cor::Arrasta)
        } else {
            ("ok".to_string(), Cor::Ok)
        };
        if l.agrupados > 0 {
            obs += &format!("  |  {} pagamento(s) de várias NFs juntas", l.agrupados);
        }
        if l.fora.abs() > TOL {
            obs += &format!(
                "  |  banco: saldo mudou {} sem lançamento no extrato (bloqueio?)",
                brl(l.fora)
            );
        }
        let (data, mov_e, mov_r, qtd) = match l.data {
            None => (
                "Saldo anterior".to_string(),
                String::new(),
                String::new(),
                String::new(),
            ),
            Some(d) => (
                data_br(d),
                brl(l.mov_ext),
                brl(l.mov_raz),
                format!("{}/{}", l.n_ext, l.n_raz),
            ),
        };
        let sem_par = if l.sem_par > 0 {
            l.sem_par.to_string()
        } else {
            String::new()
        };
        saida.push((
            i,
            cor,
            [
                data,
                brl(l.ext),
                brl(l.raz),
                brl(l.dif),
                mov_e,
                mov_r,
                qtd,
                sem_par,
                obs,
            ],
        ));
    }
    saida
}

/// Uma linha das tabelas de um dia: cor e (valor, doc., histórico, observação).
pub type LinhaLado = (Cor, [String; 4]);

/// O que aparece ao clicar num dia: (texto, linhas do extrato, linhas do razão).
pub fn detalhe_dia(
    l: &Linha,
    ext_dia: &PorDia,
    raz_dia: &PorDia,
    conhecidos: &[Value],
) -> (String, Vec<LinhaLado>, Vec<LinhaLado>) {
    let Some(d) = l.data else {
        return (
            format!(
                "Saldo anterior: extrato {}, razão {}. Se diferem, o problema é do mês anterior (ou o saldo de abertura do razão).",
                brl(l.ext),
                brl(l.raz)
            ),
            Vec::new(),
            Vec::new(),
        );
    };
    let vazio = Vec::new();
    let e = ext_dia.get(&d).unwrap_or(&vazio);
    let r = raz_dia.get(&d).unwrap_or(&vazio);
    let (se, sr, grupos) = casar(e, r);
    let soma_e = se.iter().fold(0.0, |t, i| t + e[*i].valor);
    let soma_r = sr.iter().fold(0.0, |t, i| t + r[*i].valor);
    let agr = if grupos.is_empty() {
        String::new()
    } else {
        format!(
            "  |  {} pagamento(s) de várias NFs juntas (azul)",
            grupos.len()
        )
    };
    let texto = format!(
        "{}: {} do extrato e {} do razão sem par  |  sem par no razão - sem par no extrato = {}{agr}",
        data_br(d),
        se.len(),
        sr.len(),
        brl(round2(soma_r - soma_e))
    );
    // agrupados: no extrato, a lista das NFs; no razão, o valor pago junto
    let mut junto_e: HashMap<usize, String> = HashMap::new();
    let mut junto_r: HashMap<usize, String> = HashMap::new();
    for (i, js) in &grupos {
        junto_e.insert(
            *i,
            format!("= {} do razão: {}", js.len(), descrever_grupo(r, js)),
        );
        for j in js {
            junto_r.insert(*j, format!("pago junto: {} no extrato", brl(e[*i].valor)));
        }
    }
    let lado = |movs: &[Mov], sobra: &[usize], junto: &HashMap<usize, String>, outro: &PorDia| {
        let mut ordem: Vec<usize> = (0..movs.len()).collect();
        // sem par, agrupados, resto
        ordem.sort_by_key(|i| (!sobra.contains(i), !junto.contains_key(i), *i));
        ordem
            .into_iter()
            .map(|i| {
                let m = &movs[i];
                let mut obs = junto.get(&i).cloned().unwrap_or_default();
                if sobra.contains(&i) {
                    let dias: Vec<String> = onde_mais(centavos(m.valor), d, outro)
                        .into_iter()
                        .map(dia_mes)
                        .collect();
                    obs = [dias.join(", "), explicar(&m.historico, conhecidos)]
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                        .join("  |  ");
                }
                let cor = if sobra.contains(&i) {
                    Cor::Erro
                } else if junto.contains_key(&i) {
                    Cor::Grupo
                } else {
                    Cor::Par
                };
                (cor, [brl(m.valor), m.doc.clone(), m.historico.clone(), obs])
            })
            .collect::<Vec<_>>()
    };
    let lado_e = lado(e, &se, &junto_e, raz_dia);
    let lado_r = lado(r, &sr, &junto_r, ext_dia);
    (texto, lado_e, lado_r)
}

/// As linhas do "Exportar CSV": os dias, os sem par nos dias divergentes e os pagamentos agrupados.
pub fn linhas_csv(
    rotulo_ext: &str,
    rotulo_raz: &str,
    nome_conta: &str,
    linhas: &[Linha],
    ext_dia: &PorDia,
    raz_dia: &PorDia,
    conhecidos: &[Value],
) -> Vec<Vec<String>> {
    let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut w = vec![
        v(&["OFX", rotulo_ext]),
        v(&["Razão", rotulo_raz, nome_conta]),
        Vec::new(),
        v(&[
            "Data",
            "Saldo extrato",
            "Saldo razão",
            "Diferença",
            "Mov. extrato",
            "Mov. razão",
            "Divergência nova",
            "Saldo do banco mudou sem lançamento",
        ]),
    ];
    for (i, l) in linhas.iter().enumerate() {
        let ant = if i > 0 { linhas[i - 1].dif } else { 0.0 };
        w.push(vec![
            l.data.map_or("Saldo anterior".into(), data_br),
            brl(l.ext),
            brl(l.raz),
            brl(l.dif),
            brl(l.mov_ext),
            brl(l.mov_raz),
            if l.mudou {
                brl(round2(l.dif - ant))
            } else {
                String::new()
            },
            if l.fora.abs() > TOL {
                brl(l.fora)
            } else {
                String::new()
            },
        ]);
    }
    w.push(Vec::new());
    w.push(v(&["Lançamentos sem par nos dias com divergência nova"]));
    w.push(v(&[
        "Data",
        "Lado",
        "Valor",
        "Doc.",
        "Histórico",
        "Mesmo valor do outro lado em",
        "Histórico conhecido",
    ]));
    let vazio = Vec::new();
    for l in linhas {
        let (true, Some(d)) = (l.mudou, l.data) else {
            continue;
        };
        let e = ext_dia.get(&d).unwrap_or(&vazio);
        let r = raz_dia.get(&d).unwrap_or(&vazio);
        let (se, sr, _) = casar(e, r);
        for (lado, movs, idx, outro) in [("Extrato", e, &se, raz_dia), ("Razão", r, &sr, ext_dia)]
        {
            for i in idx {
                let m = &movs[*i];
                let dias: Vec<String> = onde_mais(centavos(m.valor), d, outro)
                    .into_iter()
                    .map(dia_mes)
                    .collect();
                w.push(vec![
                    data_br(d),
                    lado.into(),
                    brl(m.valor),
                    m.doc.clone(),
                    m.historico.clone(),
                    dias.join(", "),
                    explicar(&m.historico, conhecidos),
                ]);
            }
        }
    }
    w.push(Vec::new());
    w.push(v(&[
        "Pagamentos de várias NFs juntas (um lançamento do extrato = soma de vários do razão)",
    ]));
    w.push(v(&[
        "Data",
        "Valor no extrato",
        "Histórico do extrato",
        "Valor no razão",
        "Lote",
        "Histórico do razão",
    ]));
    for (d, e) in ext_dia {
        let r = raz_dia.get(d).unwrap_or(&vazio);
        for (i, js) in casar(e, r).2 {
            for (k, j) in js.iter().enumerate() {
                w.push(vec![
                    data_br(*d),
                    if k == 0 {
                        brl(e[i].valor)
                    } else {
                        String::new()
                    },
                    if k == 0 {
                        e[i].historico.clone()
                    } else {
                        String::new()
                    },
                    brl(r[*j].valor),
                    r[*j].doc.clone(),
                    r[*j].historico.clone(),
                ]);
            }
        }
    }
    w
}

/// O CSV como o `csv.writer(delimiter=";")` do Python grava (aspas só quando precisa, CRLF), em utf-8-sig.
pub fn gravar_csv(arq: &str, linhas: &[Vec<String>]) -> Result<(), Erro> {
    let mut t = String::from("\u{feff}");
    for l in linhas {
        let campos: Vec<String> = l
            .iter()
            .map(|c| {
                if c.contains([';', '"', '\r', '\n']) {
                    format!("\"{}\"", c.replace('"', "\"\""))
                } else {
                    c.clone()
                }
            })
            .collect();
        t.push_str(&campos.join(";"));
        t.push_str("\r\n");
    }
    nucleo::arquivo::gravar(arq, t).map_err(|e| Erro(format!("Não consegui gravar:\n{arq}\n{e}")))
}

/// A configuração da empresa pedida pela Central (`cadastro.da_automacao`): pasta, bancos e históricos
/// conhecidos; `None` se ela não estiver no cadastro com a conciliação ligada.
pub fn config_da_empresa(base: &Path, pedida: &str) -> Result<Option<Value>, String> {
    let Some(raiz) = base.ancestors().find(|p| nucleo::raiz::e_raiz(p)) else {
        return Ok(None);
    };
    let cad = Cadastro::da_raiz(raiz);
    let (todas, erros) = cad.empresas();
    if let Some((arq, e)) = erros.first() {
        return Err(format!("{}: {e}", arq.display()));
    }
    let Some(emp) = cadastro::achar(&todas, pedida) else {
        return Ok(None);
    };
    if !emp.automacoes.iter().any(|a| a == "conciliacao_bancaria") {
        return Ok(None);
    }
    match cad.adaptar(emp, "conciliacao_bancaria", &mut Vec::new()) {
        Some(Ok(v)) => Ok(Some(v)),
        Some(Err(e)) => Err(e.to_string()),
        None => Ok(None),
    }
}

/// A competência padrão da tela: o mês anterior ao de hoje.
pub fn competencia_padrao(hoje: NaiveDate) -> String {
    if hoje.month() == 1 {
        format!("12/{}", hoje.year() - 1)
    } else {
        format!("{:02}/{}", hoje.month() - 1, hoje.year())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("conciliacao-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copia_convertida_muda_quando_o_xls_muda() {
        let d = pasta("chave");
        let xls = d.join("Razao Banco.xls");
        std::fs::write(&xls, b"um").unwrap();
        let p = xls.display().to_string();
        let a = copia_convertida(&p);
        assert_eq!(a, copia_convertida(&p), "o mesmo .xls usa a mesma cópia");
        let nome = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(nome.starts_with("conciliacao_Razao Banco_") && nome.ends_with(".xlsx"));
        std::fs::write(&xls, b"exportado de novo").unwrap();
        assert_ne!(a, copia_convertida(&p), "o .xls mudou: converte de novo");
        let outro = d.join("outra pasta");
        std::fs::create_dir_all(&outro).unwrap();
        std::fs::copy(&xls, outro.join("Razao Banco.xls")).unwrap();
        assert_ne!(
            copia_convertida(&p),
            copia_convertida(&outro.join("Razao Banco.xls").display().to_string()),
            "mesmo nome em outra pasta é outro arquivo"
        );
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Com a cópia já convertida no TEMP, o Excel não é chamado (no Linux nem existe: se fosse, daria erro).
    #[test]
    fn xls_ja_convertido_nao_chama_o_excel() {
        let d = pasta("cache");
        let xls = d.join("razao_cache_teste.xls");
        std::fs::write(&xls, b"nao abre direto").unwrap();
        let p = xls.display().to_string();
        let copia = copia_convertida(&p);
        std::fs::write(&copia, b"xlsx").unwrap();
        assert_eq!(
            converter_pelo_excel(&p).unwrap(),
            copia.display().to_string()
        );
        // cópia antiga de outro conteúdo do mesmo .xls some quando uma nova é guardada
        let antiga = copia.with_file_name(format!("{}0123456789abcdef.xlsx", prefixo_da_copia(&p)));
        std::fs::write(&antiga, b"velha").unwrap();
        apagar_copias_antigas(&p, &copia);
        assert!(!antiga.exists() && copia.exists());
        std::fs::remove_file(copia).unwrap();
        std::fs::remove_dir_all(d).unwrap();
    }
}
