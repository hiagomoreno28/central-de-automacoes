//! Leitura do relatório de notas do Domínio (entradas e saídas do mês). Como o desenho do relatório muda com o
//! modelo escolhido no Domínio, a leitura não conta colunas fixas:
//! - Excel (`.xls`/`.xlsx`) e CSV: acha a linha do cabeçalho pelos nomes das colunas (`colunas` em
//!   `cadastro/geral/conferencia_xml.json`: para cada campo, os nomes possíveis) e lê as linhas de baixo;
//! - PDF: cada linha passa pelos modelos (`modelos_pdf`, regex com grupos de nome); linha com a chave de acesso
//!   impressa vale sempre, mesmo sem modelo.
//!
//! Entrada ou saída: pelo título do relatório ou pelo nome do arquivo ("ENTRADAS", "SAÍDAS"), e por uma linha de
//! seção no meio ("Saídas") quando o mesmo arquivo traz as duas.

use super::Lado;
use crate::conciliacao::{centavos, norm, Celula};
use chrono::NaiveDate;
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

/// Uma nota escriturada, lida do relatório.
#[derive(Debug, Clone, PartialEq)]
pub struct Lancamento {
    /// `None`: o relatório não diz (vale para entrada e saída)
    pub lado: Option<Lado>,
    /// chave de acesso, quando o relatório traz
    pub chave: String,
    pub numero: u64,
    pub serie: Option<u32>,
    /// 55, 65; 0 = outra espécie (CT-e, NFS-e...); `None` = o relatório não diz
    pub modelo: Option<u32>,
    /// CNPJ/CPF do participante (fornecedor na entrada, cliente na saída)
    pub cnpj: String,
    pub nome: String,
    pub data: Option<NaiveDate>,
    /// valor contábil em centavos
    pub valor: i64,
    pub cancelada: bool,
    /// "arquivo, linha N"
    pub origem: String,
}

/// Campos que o relatório pode ter, na ordem em que as colunas são procuradas.
pub const CAMPOS: [&str; 9] = [
    "chave", "numero", "serie", "especie", "data", "cnpj", "nome", "valor", "situacao",
];

/// Nomes de coluna de cada campo, quando o `conferencia_xml.json` não diz (já sem acento e em minúsculas).
pub fn colunas_padrao(campo: &str) -> &'static [&'static str] {
    match campo {
        "chave" => &["chave de acesso", "chave nfe", "chave nf e", "chave"],
        "numero" => &[
            "numero documento",
            "numero nota",
            "numero da nota",
            "no documento",
            "no nota",
            "n documento",
            "numero",
            "documento",
            "nota",
            "no",
        ],
        "serie" => &["serie", "ser"],
        "especie" => &["especie", "modelo", "esp", "mod"],
        "data" => &[
            "data emissao",
            "emissao",
            "data documento",
            "data doc",
            "data entrada",
            "data saida",
            "data",
        ],
        "cnpj" => &["cnpj cpf", "cpf cnpj", "cnpj", "cpf", "inscricao"],
        "nome" => &[
            "fornecedor",
            "cliente",
            "razao social",
            "nome",
            "participante",
            "emitente",
            "destinatario",
        ],
        "valor" => &[
            "valor contabil",
            "vlr contabil",
            "valor total",
            "total nota",
            "valor documento",
            "valor",
            "total",
        ],
        "situacao" => &["situacao", "status", "sit"],
        _ => &[],
    }
}

/// Um modelo de linha do relatório em PDF.
#[derive(Debug, Clone)]
pub struct ModeloPdf {
    pub nome: String,
    pub linha: Regex,
}

/// Como ler o relatório (do `conferencia_xml.json`).
#[derive(Debug, Clone)]
pub struct Leitura {
    /// (campo, nomes de coluna já normalizados)
    pub colunas: Vec<(String, Vec<String>)>,
    pub modelos_pdf: Vec<ModeloPdf>,
    /// códigos de espécie do Domínio -> modelo (55, 65; 0 = de fora), do `especies` do JSON
    pub especies: Vec<(String, u32)>,
}

/// `{V}` = valor com vírgula ("1.234,56").
pub const V: &str = r"-?\d{1,3}(?:\.\d{3})*,\d{2}";

/// Modelo de PDF quando o `conferencia_xml.json` não traz nenhum: data, espécie, série, número e o primeiro valor
/// depois dele (o valor contábil nos livros e acompanhamentos do Domínio). Conferir com o relatório real.
pub const MODELO_PDF_PADRAO: &str = r"^(?:\d+\s+)?(?P<data>\d\d/\d\d/\d{4})\s+(?P<especie>[A-Za-z][A-Za-z\-]{0,5})\s+(?:(?P<serie>\d{1,3})\s+)?(?P<numero>\d{1,9})\s+.*?(?P<valor>{V})(?:\s|$)";

impl Default for Leitura {
    fn default() -> Self {
        Leitura::de(&Value::Null).0
    }
}

impl Leitura {
    /// Do `conferencia_xml.json` juntado; devolve também os erros dos modelos (regex inválida).
    pub fn de(r: &Value) -> (Leitura, Vec<String>) {
        let mut erros = Vec::new();
        let cols = r.get("colunas");
        let colunas = CAMPOS
            .iter()
            .map(|c| {
                let doj: Vec<String> = cols
                    .and_then(|m| m.get(*c))
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(cabecalho)
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let v = if doj.is_empty() {
                    colunas_padrao(c).iter().map(|s| s.to_string()).collect()
                } else {
                    doj
                };
                (c.to_string(), v)
            })
            .collect();
        let especies: Vec<(String, u32)> = r
            .get("especies")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter(|(k, _)| !k.starts_with('_'))
                    .filter_map(|(k, v)| Some((especie_norm(k), v.as_u64()? as u32)))
                    .collect()
            })
            .unwrap_or_default();
        let mut modelos_pdf = Vec::new();
        let lista: Vec<(String, String)> = match r.get("modelos_pdf").and_then(Value::as_array) {
            Some(a) if !a.is_empty() => a
                .iter()
                .map(|m| {
                    (
                        m.get("nome")
                            .and_then(Value::as_str)
                            .unwrap_or("sem nome")
                            .to_string(),
                        m.get("linha")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    )
                })
                .collect(),
            _ => vec![("padrão".into(), MODELO_PDF_PADRAO.into())],
        };
        for (nome, linha) in lista {
            match Regex::new(&linha.replace("{V}", V)) {
                Ok(re) => modelos_pdf.push(ModeloPdf { nome, linha: re }),
                Err(e) => erros.push(format!("modelo de PDF \"{nome}\" com erro: {e}")),
            }
        }
        (
            Leitura {
                colunas,
                modelos_pdf,
                especies,
            },
            erros,
        )
    }
}

/// O que a leitura de um relatório devolve.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lido {
    pub lancamentos: Vec<Lancamento>,
    /// linhas de outra espécie (CT-e, NFS-e...) que ficaram de fora
    pub outras_especies: usize,
    /// quantas linhas de cada espécie ficaram de fora (o texto da espécie como está no relatório)
    pub especies_fora: std::collections::BTreeMap<String, usize>,
    /// como foi lido ("cabeçalho na linha 5: Número, Série, Valor contábil", "modelo padrão")
    pub como: String,
}

/// Nome de coluna normalizado: sem acento, minúsculas, só letras e números separados por um espaço.
pub fn cabecalho(t: &str) -> String {
    norm(t)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn re_chave() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:\d{4}[ .]?){10}\d{4}").unwrap())
}

fn re_valor() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(V).unwrap())
}

/// Chave de acesso dentro de um texto (com ou sem os espaços de 4 em 4).
pub fn chave_no_texto(t: &str) -> Option<String> {
    re_chave().find_iter(t).find_map(|m| {
        let d: String = m.as_str().chars().filter(char::is_ascii_digit).collect();
        (d.len() == 44).then_some(d)
    })
}

/// "1.234,56" ou "1234.56" -> centavos.
pub fn valor_texto(t: &str) -> Option<i64> {
    let t = t.trim().replace("R$", "").replace(' ', "");
    if t.is_empty() {
        return None;
    }
    let v: f64 = if t.contains(',') {
        crate::comum::valor_br(&t)?
    } else {
        t.parse().ok()?
    };
    Some(centavos(v))
}

/// Número da nota: o primeiro grupo de dígitos ("000123" -> 123; "123.0" do Excel -> 123).
pub fn numero_texto(t: &str) -> Option<u64> {
    let t = t.trim();
    if let Ok(f) = t.parse::<f64>() {
        if f.fract() == 0.0 && f > 0.0 {
            return Some(f as u64);
        }
    }
    let d: String = t
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    d.parse().ok().filter(|&n| n > 0)
}

/// Espécie do Domínio -> modelo: 55 (NF-e), 65 (NFC-e), 0 (outra), `None` (vazia).
pub fn modelo_da_especie(t: &str) -> Option<u32> {
    modelo_da_especie_em(t, &[])
}

/// Espécie como chave: sem acento, só letras e números ("36.0" do Excel vira "36").
pub fn especie_norm(t: &str) -> String {
    let t = t.trim();
    let t = match t.parse::<f64>() {
        Ok(f) if f.fract() == 0.0 && f >= 0.0 => format!("{}", f as u64),
        _ => t.to_string(),
    };
    norm(&t).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Espécie -> modelo, primeiro pela tabela de códigos do Domínio (`especies` do JSON: "36" -> 55), depois pelo
/// texto ("NF-e", "NFC-e", "55", "65").
pub fn modelo_da_especie_em(t: &str, tabela: &[(String, u32)]) -> Option<u32> {
    let c = especie_norm(t);
    if c.is_empty() {
        return None;
    }
    if let Some((_, m)) = tabela.iter().find(|(k, _)| *k == c) {
        return Some(*m);
    }
    // "NFC-e", "NFCE", "65", "65 - NFC-e"; "NF-e", "NFE", "55", "NF-e 55" (o Domínio muda a grafia)
    Some(if c.contains("nfce") || c.starts_with("65") {
        65
    } else if c.contains("nfe") || c.starts_with("55") {
        55
    } else {
        0
    })
}

/// "05/11/2026" -> data.
pub fn data_texto(t: &str) -> Option<NaiveDate> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"(\d\d)/(\d\d)/(\d{4})").unwrap());
    let c = r.captures(t)?;
    NaiveDate::from_ymd_opt(c[3].parse().ok()?, c[2].parse().ok()?, c[1].parse().ok()?)
}

fn so_digitos(t: &str) -> String {
    t.chars().filter(char::is_ascii_digit).collect()
}

/// Entrada ou saída por um texto (título, nome do arquivo, linha de seção).
pub fn lado_do_texto(t: &str) -> Option<Lado> {
    let n = norm(t);
    let (e, s) = (n.contains("entrada"), n.contains("saida"));
    match (e, s) {
        (true, false) => Some(Lado::Entrada),
        (false, true) => Some(Lado::Saida),
        _ => None,
    }
}

/// Uma célula: o texto e, se for, o número e a data.
#[derive(Debug, Clone, Default)]
pub struct Cel {
    pub texto: String,
    pub num: Option<f64>,
    pub data: Option<NaiveDate>,
}

impl Cel {
    pub fn de_texto(t: &str) -> Cel {
        Cel {
            texto: t.trim().to_string(),
            ..Cel::default()
        }
    }
    fn de_celula(c: &Celula) -> Cel {
        match c {
            Celula::Int(i) => Cel {
                texto: i.to_string(),
                num: Some(*i as f64),
                data: None,
            },
            Celula::Num(f) => Cel {
                texto: crate::conciliacao::repr_float(*f),
                num: Some(*f),
                data: None,
            },
            Celula::Data(d) => Cel {
                texto: d.format("%d/%m/%Y").to_string(),
                num: None,
                data: Some(*d),
            },
            c => Cel::de_texto(&c.texto()),
        }
    }
}

/// Acha as colunas na linha do cabeçalho: (campo, índice da coluna). Primeiro o nome exato, depois o nome dentro
/// do título da coluna ("Valor contábil R$").
pub fn achar_colunas(linha: &[Cel], leitura: &Leitura) -> Vec<(String, usize)> {
    let cab: Vec<String> = linha.iter().map(|c| cabecalho(&c.texto)).collect();
    let mut achadas: Vec<(String, usize)> = Vec::new();
    let livre = |achadas: &[(String, usize)], i: usize| achadas.iter().all(|(_, j)| *j != i);
    for passo in 0..2 {
        for (campo, nomes) in &leitura.colunas {
            if achadas.iter().any(|(c, _)| c == campo) {
                continue;
            }
            'nomes: for n in nomes {
                for (i, h) in cab.iter().enumerate() {
                    if h.is_empty() || !livre(&achadas, i) {
                        continue;
                    }
                    let casa = if passo == 0 {
                        h == n
                    } else {
                        format!(" {h} ").contains(&format!(" {n} "))
                    };
                    if casa {
                        achadas.push((campo.clone(), i));
                        break 'nomes;
                    }
                }
            }
        }
    }
    achadas
}

/// Lê as linhas de uma planilha (já em células). `nome` = nome do arquivo (para o lado e a origem).
pub fn ler_linhas(linhas: &[Vec<Cel>], nome: &str, leitura: &Leitura) -> Result<Lido, String> {
    let tem = |cols: &[(String, usize)], c: &str| cols.iter().any(|(k, _)| k == c);
    let Some((ic, cols)) = linhas.iter().take(40).enumerate().find_map(|(i, l)| {
        let cols = achar_colunas(l, leitura);
        ((tem(&cols, "numero") || tem(&cols, "chave")) && tem(&cols, "valor")).then_some((i, cols))
    }) else {
        return Err(format!(
            "{nome}: não achei o cabeçalho (uma linha com as colunas do número da nota e do valor)."
        ));
    };
    let col = |c: &str| cols.iter().find(|(k, _)| k == c).map(|(_, i)| *i);
    let titulo: String = linhas[..ic]
        .iter()
        .flatten()
        .map(|c| c.texto.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut lado = lado_do_texto(&titulo).or_else(|| lado_do_texto(nome));
    let mut lido = Lido {
        como: format!(
            "cabeçalho na linha {}: {}",
            ic + 1,
            cols.iter()
                .map(|(_, i)| linhas[ic][*i].texto.clone())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ..Lido::default()
    };
    let vazio = Cel::default();
    for (k, l) in linhas.iter().enumerate().skip(ic + 1) {
        let cel = |c: &str| col(c).and_then(|i| l.get(i)).unwrap_or(&vazio);
        let chave = chave_no_texto(&cel("chave").texto)
            .or_else(|| l.iter().find_map(|c| chave_no_texto(&c.texto)))
            .unwrap_or_default();
        let c_num = cel("numero");
        let mut numero = c_num
            .num
            .filter(|f| f.fract() == 0.0 && *f > 0.0)
            .map(|f| f as u64)
            .or_else(|| numero_texto(&c_num.texto))
            .unwrap_or(0);
        let c_val = cel("valor");
        let valor = c_val
            .num
            .map(centavos)
            .or_else(|| valor_texto(&c_val.texto));
        let partes = super::xml::partes_da_chave(&chave);
        if numero == 0 {
            numero = partes.as_ref().map_or(0, |p| p.3);
        }
        let (Some(valor), true) = (valor, numero > 0) else {
            // linha de seção ("Saídas") muda o lado das linhas de baixo
            let textos: Vec<&str> = l
                .iter()
                .map(|c| c.texto.as_str())
                .filter(|t| !t.is_empty())
                .collect();
            if textos.len() <= 2 {
                if let Some(x) = lado_do_texto(&textos.join(" ")) {
                    lado = Some(x);
                }
            }
            continue;
        };
        let modelo = modelo_da_especie_em(&cel("especie").texto, &leitura.especies)
            .or(partes.as_ref().map(|p| p.1));
        if modelo == Some(0) {
            lido.outras_especies += 1;
            *lido
                .especies_fora
                .entry(especie_norm(&cel("especie").texto).to_uppercase())
                .or_default() += 1;
            continue;
        }
        let c_sit = cel("situacao");
        let cancelada = if col("situacao").is_some() {
            norm(&c_sit.texto).contains("cancel")
        } else {
            l.iter().any(|c| norm(&c.texto).contains("cancelad"))
        };
        let c_data = cel("data");
        lido.lancamentos.push(Lancamento {
            lado,
            chave,
            numero,
            serie: numero_texto(&cel("serie").texto)
                .map(|n| n as u32)
                .or(partes.as_ref().map(|p| p.2)),
            modelo,
            cnpj: so_digitos(&cel("cnpj").texto),
            nome: cel("nome").texto.clone(),
            data: c_data.data.or_else(|| data_texto(&c_data.texto)),
            valor,
            cancelada,
            origem: format!("{nome}, linha {}", k + 1),
        });
    }
    Ok(lido)
}

/// Lê um PDF já em texto (linhas).
pub fn ler_texto_pdf(texto: &str, nome: &str, leitura: &Leitura) -> Lido {
    let mut lado = lado_do_texto(nome);
    let mut lido = Lido::default();
    let mut usados: Vec<&str> = Vec::new();
    for (k, linha) in crate::comum::linhas_py(texto).into_iter().enumerate() {
        let l = linha.trim();
        if l.is_empty() {
            continue;
        }
        let origem = format!("{nome}, linha {}", k + 1);
        let cancelada = norm(l).contains("cancel");
        // linha com a chave impressa: vale sempre
        if let Some(chave) = chave_no_texto(l) {
            let p = super::xml::partes_da_chave(&chave).unwrap();
            let sem_chave = re_chave().replace_all(l, " ");
            if let Some(m) = re_valor().find_iter(&sem_chave).last() {
                if !usados.contains(&"chave impressa") {
                    usados.push("chave impressa");
                }
                lido.lancamentos.push(Lancamento {
                    lado,
                    numero: p.3,
                    serie: Some(p.2),
                    modelo: Some(p.1),
                    cnpj: String::new(),
                    nome: String::new(),
                    data: data_texto(l),
                    valor: valor_texto(m.as_str()).unwrap_or(0),
                    cancelada,
                    origem,
                    chave,
                });
                continue;
            }
        }
        let mut achou = false;
        for m in &leitura.modelos_pdf {
            let Some(c) = m.linha.captures(l) else {
                continue;
            };
            let g = |n: &str| c.name(n).map_or("", |x| x.as_str());
            let (Some(numero), Some(valor)) = (numero_texto(g("numero")), valor_texto(g("valor")))
            else {
                continue;
            };
            let modelo = modelo_da_especie_em(g("especie"), &leitura.especies);
            achou = true;
            if modelo == Some(0) {
                lido.outras_especies += 1;
                *lido
                    .especies_fora
                    .entry(especie_norm(g("especie")).to_uppercase())
                    .or_default() += 1;
                break;
            }
            if !usados.contains(&m.nome.as_str()) {
                usados.push(m.nome.as_str());
            }
            lido.lancamentos.push(Lancamento {
                lado,
                chave: chave_no_texto(g("chave")).unwrap_or_default(),
                numero,
                serie: numero_texto(g("serie")).map(|n| n as u32),
                modelo,
                cnpj: so_digitos(g("cnpj")),
                nome: g("nome").trim().to_string(),
                data: data_texto(g("data")),
                valor,
                cancelada: cancelada || norm(g("situacao")).contains("cancel"),
                origem,
            });
            break;
        }
        if !achou {
            if let Some(x) = lado_do_texto(l) {
                // título ou seção: uma linha curta com "Entradas" ou "Saídas"
                if l.split_whitespace().count() <= 8 {
                    lado = Some(x);
                }
            }
        }
    }
    lido.como = if usados.is_empty() {
        "nenhuma linha reconhecida".into()
    } else {
        format!("PDF pelo modelo {}", usados.join(", "))
    };
    lido
}

/// CSV do Domínio ou do Excel: `;` (ou `,`, `\t`), aspas, UTF-8 ou cp1252.
pub fn linhas_csv(bytes: &[u8]) -> Vec<Vec<Cel>> {
    let t = super::xml::texto_xml(bytes);
    // o separador que mais aparece numa linha das primeiras (a primeira pode ser o título, sem nenhum); no
    // empate, o `;` do Domínio e do Excel em português
    let sep = [';', '\t', ',']
        .into_iter()
        .rev()
        .max_by_key(|s| {
            t.lines()
                .take(20)
                .map(|l| l.matches(*s).count())
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(';');
    let mut linhas = Vec::new();
    let (mut linha, mut campo, mut aspas) = (Vec::new(), String::new(), false);
    let mut cs = t.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '"' if aspas && cs.peek() == Some(&'"') => {
                cs.next();
                campo.push('"');
            }
            '"' => aspas = !aspas,
            c if c == sep && !aspas => linha.push(Cel::de_texto(&std::mem::take(&mut campo))),
            '\r' if !aspas => {}
            '\n' if !aspas => {
                linha.push(Cel::de_texto(&std::mem::take(&mut campo)));
                linhas.push(std::mem::take(&mut linha));
            }
            c => campo.push(c),
        }
    }
    if !campo.is_empty() || !linha.is_empty() {
        linha.push(Cel::de_texto(&campo));
        linhas.push(linha);
    }
    linhas
}

/// Lê um relatório do disco pelo tipo do arquivo.
pub fn ler(caminho: &str, leitura: &Leitura) -> Result<Lido, String> {
    let nome = crate::caminho::nome(caminho);
    let ext = std::path::Path::new(caminho)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "xls" | "xlsx" => {
            let ls =
                crate::conciliacao::ler_planilha(caminho).map_err(|e| format!("{nome}: {e}"))?;
            let cels: Vec<Vec<Cel>> = ls
                .iter()
                .map(|l| l.iter().map(Cel::de_celula).collect())
                .collect();
            ler_linhas(&cels, &nome, leitura)
        }
        "csv" | "txt" => {
            let b = std::fs::read(caminho).map_err(|e| format!("{nome}: {e}"))?;
            ler_linhas(&linhas_csv(&b), &nome, leitura)
        }
        "pdf" => {
            let t = leitura::pdf::texto_como_pdfplumber(std::path::Path::new(caminho), true, false)
                .map_err(|e| format!("{nome}: {e}"))?;
            Ok(ler_texto_pdf(&t, &nome, leitura))
        }
        _ => Err(format!(
            "{nome}: tipo de arquivo que não sei ler (use Excel, CSV ou PDF)."
        )),
    }
}
