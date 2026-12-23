//! Leitura das notas de serviço (NFS-e em PDF), como o `modelos_nfse.py`: os modelos de cada estrutura de nota
//! (prefeitura ou padrão nacional) ficam em `cadastro/geral/modelos_servicos_tomados.json`, que vale para todas
//! as empresas. `ler_nota(texto)` usa o primeiro modelo que reconhece a nota; sem nenhum, o "generico" (com aviso).
//! As expressões do JSON são as do `re` do Python (`fancy_regex`, que aceita o que olha em volta).

use crate::comum::{round2, soma_py};
use fancy_regex::Regex;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::LazyLock;

pub const ARQUIVO: &str = "modelos_servicos_tomados.json";

/// Uma nota lida (o `Nota` do `.py`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Nota {
    pub modelo: String,
    /// só os dígitos
    pub prestador_cnpj: String,
    pub prestador_nome: String,
    /// sem zeros à esquerda
    pub numero: String,
    /// dd/mm/aaaa
    pub emissao: String,
    /// mm/aaaa
    pub competencia: String,
    pub valor_servico: Option<f64>,
    pub deducoes: Option<f64>,
    pub base_iss: Option<f64>,
    pub aliquota: Option<f64>,
    pub iss: Option<f64>,
    pub iss_retido: Option<bool>,
    pub irrf: Option<f64>,
    pub inss: Option<f64>,
    pub pis: Option<f64>,
    pub cofins: Option<f64>,
    pub csll: Option<f64>,
    /// PIS/COFINS/CSLL retidos num valor só (quando a nota não separa)
    pub csrf: Option<f64>,
    pub valor_liquido: Option<f64>,
    pub avisos: Vec<String>,
}

/// `x or 0` do Python.
fn ou0(v: Option<f64>) -> f64 {
    v.unwrap_or(0.0)
}

/// Valor "verdadeiro" do Python (existe e não é zero).
fn sim(v: Option<f64>) -> bool {
    v.is_some_and(|x| x != 0.0)
}

impl Nota {
    /// IRRF + INSS + PIS/COFINS/CSLL retidos (o total "Contribuições Sociais - Retidas", se a nota traz; senão a soma).
    pub fn retencoes_federais(&self) -> f64 {
        let contrib = if sim(self.csrf) {
            ou0(self.csrf)
        } else {
            soma_py([self.pis, self.cofins, self.csll].map(ou0))
        };
        round2(ou0(self.irrf) + ou0(self.inss) + contrib)
    }

    /// O campo numérico de nome `campo` (os de valor da nota).
    fn numero_mut(&mut self, campo: &str) -> Option<&mut Option<f64>> {
        Some(match campo {
            "valor_servico" => &mut self.valor_servico,
            "deducoes" => &mut self.deducoes,
            "base_iss" => &mut self.base_iss,
            "aliquota" => &mut self.aliquota,
            "iss" => &mut self.iss,
            "irrf" => &mut self.irrf,
            "inss" => &mut self.inss,
            "pis" => &mut self.pis,
            "cofins" => &mut self.cofins,
            "csll" => &mut self.csll,
            "csrf" => &mut self.csrf,
            "valor_liquido" => &mut self.valor_liquido,
            _ => return None,
        })
    }

    /// A nota como o `dataclasses.asdict` do Python, mais as retenções federais (para o teste de paridade).
    pub fn json(&self) -> Value {
        json!({"modelo": self.modelo, "prestador_cnpj": self.prestador_cnpj, "prestador_nome": self.prestador_nome,
               "numero": self.numero, "emissao": self.emissao, "competencia": self.competencia,
               "valor_servico": self.valor_servico, "deducoes": self.deducoes, "base_iss": self.base_iss,
               "aliquota": self.aliquota, "iss": self.iss, "iss_retido": self.iss_retido, "irrf": self.irrf,
               "inss": self.inss, "pis": self.pis, "cofins": self.cofins, "csll": self.csll, "csrf": self.csrf,
               "valor_liquido": self.valor_liquido, "avisos": self.avisos,
               "retencoes_federais": self.retencoes_federais()})
    }
}

// ---------------------------------------------------------------- utilidades

fn rx(padrao: &str) -> Regex {
    Regex::new(padrao).expect("expressão fixa")
}

/// Espaço do `str.strip()`/`str.isspace()` do Python (inclui os separadores 0x1c a 0x1f).
pub fn espaco(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// `str.strip()` do Python.
pub fn strip(s: &str) -> &str {
    s.trim_matches(espaco)
}

/// Os `n` primeiros caracteres (`texto[:n]`).
fn inicio(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// Sem espaços, sem acento e em maiúsculas: alguns PDFs saem com as palavras grudadas ("NÚMERODANFS-e").
pub fn compacto(s: &str) -> String {
    use unicode_normalization::char::canonical_combining_class;
    use unicode_normalization::UnicodeNormalization;
    s.nfkd()
        .filter(|c| canonical_combining_class(*c) == 0 && !espaco(*c))
        .collect::<String>()
        .to_uppercase()
}

static NAO_DIGITO: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"\D").unwrap());

pub fn digitos(s: &str) -> String {
    NAO_DIGITO.replace_all(s, "").into_owned()
}

/// `str(int(d))` de um texto só de dígitos: sem os zeros à esquerda ("0" se for só zero).
fn sem_zeros_int(d: &str) -> String {
    let t = d.trim_start_matches('0');
    if t.is_empty() { "0" } else { t }.to_string()
}

/// `float(s)` do Python (aceita `_` entre dígitos, "inf", "nan"); `None` se não for número.
fn float_py(s: &str) -> Option<f64> {
    let s = strip(s);
    let t = if s.contains('_') {
        let cs: Vec<char> = s.chars().collect();
        for (i, c) in cs.iter().enumerate() {
            if *c == '_'
                && !(i > 0
                    && cs[i - 1].is_ascii_digit()
                    && cs.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
            {
                return None;
            }
        }
        s.replace('_', "")
    } else {
        s.to_string()
    };
    t.parse().ok()
}

/// 'R$ 1.234,56' / '1.234,56' / '5.000000' -> número; '-', '*****' ou vazio -> None.
pub fn valor(s: Option<&str>) -> Option<f64> {
    let s = s?.replace("R$", "").replace('%', "");
    let s = strip(&s);
    if s.chars().all(|c| c == '-' || c == '*') {
        return None;
    }
    if s.contains(',') {
        float_py(&s.replace('.', "").replace(',', "."))
    } else {
        float_py(s)
    }
}

pub static RE_CNPJ: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"(?<![\d.])(?:\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}|\d{3}\.\d{3}\.\d{3}-\d{2}|\d{14})(?!\d)")
});
static RE_CNPJ_INTEIRO: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"\A(?:(?<![\d.])(?:\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}|\d{3}\.\d{3}\.\d{3}-\d{2}|\d{14})(?!\d))\z",
    )
});
static RE_DATA: LazyLock<Regex> = LazyLock::new(|| rx(r"\d{2}/\d{2}/\d{4}"));
const RE_DINHEIRO: &str = r"(?:R\$\s?)?-?[\d.]*\d,\d{2}";
/// valores de uma linha de quadro: dinheiro, percentual, retido/não retido, sim/não, "-" ou "****" (campo vazio)
static RE_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"(?i)R\$\s?-?[\d.]*\d,\d{2}|-?[\d.]*\d,\d{2,6}\s?%?|\d+\.\d{4,6}(?!\d)|N[ÃA]O\s?RETIDO|RETIDO(?:\s?PEL[OA]\s?\w+)?|(?<!\S)(?:SIM|N[ÃA]O|-+|\*+)(?!\S)",
    )
});
/// chave nacional da NFS-e (50 dígitos): município (7) + ambiente (1) + tipo de inscrição (1) + CNPJ/CPF (14)
/// + número (13) + AAMM (4) + código (10)
static RE_CHAVE: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?<!\d)(\d{7}[12][12]\d{14}\d{13}\d{4}\d{10})(?!\d)"));
static RE_COMPETENCIA: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(\d{2}/\d{4})(?!\d)|\d{2}/(\d{2}/\d{4})"));

/// Todas as ocorrências (o `findall` sem grupos).
fn todas<'t>(re: &Regex, t: &'t str) -> Vec<&'t str> {
    re.find_iter(t).flatten().map(|m| m.as_str()).collect()
}

pub fn tokens(linha: &str) -> Vec<String> {
    todas(&RE_TOKEN, linha)
        .into_iter()
        .map(|t| strip(t).to_string())
        .collect()
}

/// 'Retido', 'Retido Pelo Tomador', 'Sim' -> true; 'Não Retido', 'Não' -> false; outra coisa -> None.
pub fn retido(t: &str) -> Option<bool> {
    let t = compacto(t);
    if t.starts_with("NAO") {
        Some(false)
    } else if t.starts_with("RETIDO") || t == "SIM" {
        Some(true)
    } else {
        None
    }
}

/// Índice da primeira linha (a partir de `inicio`) cujo texto compacto contém o rótulo (compacto).
pub fn achar(linhas: &[&str], rotulo: &str, inicio: usize) -> Option<usize> {
    let alvo = compacto(rotulo);
    (inicio..linhas.len()).find(|&i| compacto(linhas[i]).contains(&alvo))
}

/// Prestador e número pela chave nacional, que não depende do desenho da nota: (cnpj, número, aamm).
pub fn chave_nacional(texto: &str) -> Option<(String, String, String)> {
    let m = RE_CHAVE.captures(texto).ok()??;
    let c: Vec<char> = m.get(1)?.as_str().chars().collect();
    let pedaco = |a: usize, b: usize| c[a..b].iter().collect::<String>();
    let insc = if c[8] == '2' {
        pedaco(9, 23)
    } else {
        pedaco(12, 23)
    };
    Some((insc, sem_zeros_int(&pedaco(23, 36)), pedaco(36, 40)))
}

/// Primeiro CNPJ/CPF (diferente do tomador) da linha do rótulo em diante.
pub fn cnpj_apos(linhas: &[&str], rotulo: &str, tomador: &str, alcance: usize) -> String {
    let Some(i) = achar(linhas, rotulo, 0) else {
        return String::new();
    };
    for linha in &linhas[i..(i + alcance).min(linhas.len())] {
        for c in todas(&RE_CNPJ, linha) {
            if digitos(c) != tomador {
                return digitos(c);
            }
        }
    }
    String::new()
}

static RE_ROTULO_NOME: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"(?i)(?:Nome\s*/\s*Raz[ãa]o(?:\s*Social)?|Nome\s*/\s*Nome\s*Empresarial|Raz[ãa]o\s*Social|Nome\s*/\s*Raz[ãa]o)\s*(:)?\s*(.*)",
    )
});
static RE_FIM_NOME: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"\s+(?:CPF|CNPJ|Inscr|E-?mail|Munic|Nome\s*Fantasia)|\s+\S+@\S+|\s+\S+\s?/\s?[A-Z]{2}\b|\s+\S+\s*-\s*[A-Z]{2}\b|\s+\d{2}\.\d{3}\.\d{3}/|\s{2,}",
    )
});

/// Nome do prestador: o texto depois de "Razão Social:" ou a linha abaixo do rótulo "Nome / Nome Empresarial",
/// dentro do bloco do prestador.
pub fn nome_apos(linhas: &[&str], rotulos: &[String], alcance: usize) -> String {
    for rotulo in rotulos {
        let Some(i) = achar(linhas, rotulo, 0) else {
            continue;
        };
        for j in i..(i + alcance).min(linhas.len()) {
            let Ok(Some(m)) = RE_ROTULO_NOME.captures(linhas[j]) else {
                continue;
            };
            let nome = if m.get(1).is_some() {
                m.get(2).map_or("", |g| g.as_str())
            } else if j + 1 < linhas.len() {
                linhas[j + 1]
            } else {
                continue;
            };
            let t = format!(" {}", strip(nome));
            let corte = RE_FIM_NOME
                .find(&t)
                .ok()
                .flatten()
                .map_or(t.len(), |m| m.start());
            let nome = t[..corte].trim_matches([' ', ':', '-']);
            if !nome.is_empty() && !RE_CNPJ_INTEIRO.is_match(nome).unwrap_or(false) {
                return nome.to_string();
            }
        }
    }
    String::new()
}

// ---------------------------------------------------------------- modelos

/// Os campos que um modelo pode ler (`CAMPOS` do `.py`).
pub const CAMPOS: &[&str] = &[
    "modelo",
    "prestador_cnpj",
    "prestador_nome",
    "numero",
    "emissao",
    "competencia",
    "valor_servico",
    "deducoes",
    "base_iss",
    "aliquota",
    "iss",
    "iss_retido",
    "irrf",
    "inss",
    "pis",
    "cofins",
    "csll",
    "csrf",
    "valor_liquido",
    "avisos",
    "iss_retido_valor",
];

/// Uma regra "linhas": a linha depois do rótulo `apos`, pela expressão, um campo por grupo.
#[derive(Debug, Clone)]
pub struct RegraLinha {
    pub apos: String,
    pub regex: Regex,
    pub campos: Vec<Option<String>>,
}

#[derive(Debug, Clone)]
pub struct Modelo {
    pub nome: String,
    pub assinatura: Vec<String>,
    pub prestador: Vec<String>,
    /// [(rótulo da linha, [campo de cada valor da linha de baixo; None pula])]
    pub quadros: Vec<(String, Vec<Option<String>>)>,
    /// campo -> expressão (grupo 1), procurada no texto todo (maiúsculas ou não, `^`/`$` em cada linha)
    pub rotulos: Vec<(String, Regex)>,
    pub linhas: Vec<RegraLinha>,
    /// campo -> expressão: verdadeiro se achar no texto
    pub marcas: Vec<(String, Regex)>,
    pub aviso: String,
}

fn textos(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|x| x.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn campos(v: &Value) -> Vec<Option<String>> {
    v.as_array()
        .map(|a| a.iter().map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// A expressão do JSON com `{DINHEIRO}` trocado e as opções do Python na frente.
fn expressao(padrao: &str, opcoes: &str) -> Result<Regex, String> {
    let p = padrao.replace("{DINHEIRO}", &format!("({RE_DINHEIRO})"));
    Regex::new(&format!("{opcoes}{p}")).map_err(|e| format!("expressão inválida {padrao:?}: {e}"))
}

fn mapa_regex(v: &Value) -> Result<Vec<(String, Regex)>, String> {
    let mut r = Vec::new();
    if let Some(m) = v.as_object() {
        for (k, x) in m {
            r.push((
                k.clone(),
                expressao(x.as_str().unwrap_or_default(), "(?im)")?,
            ));
        }
    }
    Ok(r)
}

impl Modelo {
    pub fn de_json(d: &Value) -> Result<Modelo, String> {
        let nome = d
            .get("nome")
            .and_then(Value::as_str)
            .ok_or("modelo sem 'nome'")?;
        let mut linhas = Vec::new();
        for x in d
            .get("linhas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let regex = x.get("regex").and_then(Value::as_str).unwrap_or_default();
            // re.match: só no começo da linha
            let p = regex.replace("{DINHEIRO}", &format!("({RE_DINHEIRO})"));
            linhas.push(RegraLinha {
                apos: x
                    .get("apos")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                regex: Regex::new(&format!(r"\A(?:{p})"))
                    .map_err(|e| format!("expressão inválida {regex:?}: {e}"))?,
                campos: campos(&x["campos"]),
            });
        }
        Ok(Modelo {
            nome: nome.to_string(),
            assinatura: textos(&d["assinatura"]),
            prestador: d
                .get("prestador")
                .map(textos)
                .unwrap_or_else(|| vec!["PRESTADOR".to_string()]),
            quadros: d
                .get("quadros")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|q| (q[0].as_str().unwrap_or_default().to_string(), campos(&q[1])))
                .collect(),
            rotulos: mapa_regex(&d["rotulos"])?,
            linhas,
            marcas: mapa_regex(&d["marcas"])?,
            aviso: d
                .get("aviso")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        })
    }

    pub fn reconhece(&self, texto: &str) -> bool {
        let c = compacto(inicio(texto, 4000));
        !self.assinatura.is_empty() && self.assinatura.iter().all(|a| c.contains(&compacto(a)))
    }

    pub fn ler(&self, linhas: &[&str], nota: &mut Nota, tomador: &str) {
        let texto = linhas.join("\n");
        for rotulo in &self.prestador {
            nota.prestador_cnpj = cnpj_apos(linhas, rotulo, tomador, 5);
            if !nota.prestador_cnpj.is_empty() {
                break;
            }
        }
        nota.prestador_nome = nome_apos(linhas, &self.prestador, 8);
        for (rotulo, cs) in &self.quadros {
            let Some(i) = achar(linhas, rotulo, 0) else {
                continue;
            };
            if i + 1 >= linhas.len() {
                continue;
            }
            for (campo, t) in cs.iter().zip(tokens(linhas[i + 1])) {
                if let Some(campo) = campo {
                    guardar(nota, campo, &t);
                }
            }
        }
        for (campo, re) in &self.rotulos {
            if let Ok(Some(m)) = re.captures(&texto) {
                if let Some(g) = m.get(1) {
                    guardar(nota, campo, g.as_str());
                }
            }
        }
        for regra in &self.linhas {
            let m = achar(linhas, &regra.apos, 0)
                .filter(|i| i + 1 < linhas.len())
                .and_then(|i| regra.regex.captures(linhas[i + 1]).ok().flatten());
            if let Some(m) = m {
                for (k, campo) in regra.campos.iter().enumerate() {
                    if let (Some(campo), Some(t)) = (campo, m.get(k + 1)) {
                        if !t.as_str().is_empty() {
                            guardar(nota, campo, t.as_str());
                        }
                    }
                }
            }
        }
        for (campo, re) in &self.marcas {
            let achou = re.is_match(&texto).unwrap_or(false);
            if campo == "iss_retido" {
                nota.iss_retido = Some(achou);
            } else if let Some(v) = nota.numero_mut(campo) {
                *v = Some(if achou { 1.0 } else { 0.0 });
            }
        }
        if !self.aviso.is_empty() {
            nota.avisos.push(self.aviso.clone());
        }
    }
}

/// Põe o texto lido no campo da nota, convertido; não apaga o que já foi lido por outro quadro.
pub fn guardar(nota: &mut Nota, campo: &str, t: &str) {
    let t = strip(t);
    match campo {
        "iss_retido" => {
            if let Some(r) = retido(t) {
                nota.iss_retido = Some(r);
            }
        }
        "iss_retido_valor" => {
            if let Some(v) = valor(Some(t)) {
                nota.iss_retido = Some(v > 0.0);
            }
        }
        "numero" => {
            let d = digitos(if t.contains('.') {
                t.rsplit('.').next().unwrap_or_default()
            } else {
                t
            });
            nota.numero = if d.is_empty() {
                String::new()
            } else {
                sem_zeros_int(&d)
            };
        }
        "emissao" => {
            if let Ok(Some(m)) = RE_DATA.find(t) {
                nota.emissao = m.as_str().to_string();
            }
        }
        "competencia" => {
            if let Ok(Some(m)) = RE_COMPETENCIA.captures(t) {
                if let Some(g) = m.get(1).or_else(|| m.get(2)) {
                    nota.competencia = g.as_str().to_string();
                }
            }
        }
        "prestador_nome" => nota.prestador_nome = t.to_string(),
        _ => {
            if let (Some(v), Some(c)) = (valor(Some(t)), nota.numero_mut(campo)) {
                *c = Some(v);
            }
        }
    }
}

/// Os modelos de `cadastro/geral/modelos_servicos_tomados.json`.
#[derive(Debug, Clone)]
pub struct Regras {
    pub notas: Vec<Modelo>,
    pub generico: Modelo,
    /// (texto, motivo) dos documentos que não são NFS-e
    pub nao_servico: Vec<(String, String)>,
    /// os modelos do relatório do Domínio, na ordem
    pub relacoes: Vec<Map<String, Value>>,
}

impl Regras {
    pub fn de_json(d: &Value) -> Result<Regras, String> {
        let mut notas = Vec::new();
        for x in d
            .get("notas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            notas.push(Modelo::de_json(x)?);
        }
        Ok(Regras {
            notas,
            generico: Modelo::de_json(d.get("generico").ok_or("falta o 'generico'")?)?,
            nao_servico: d
                .get("nao_servico")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|x| {
                    let t = textos(x);
                    (
                        t.first().cloned().unwrap_or_default(),
                        t.get(1).cloned().unwrap_or_default(),
                    )
                })
                .collect(),
            relacoes: d
                .pointer("/relacoes/modelos")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_object().cloned())
                .collect(),
        })
    }
}

/// As regras do arquivo em cadastro/geral (procurado de `base` para cima, como o cadastro).
pub fn carregar(base: &Path) -> Result<Regras, String> {
    let Some(raiz) = base.ancestors().find(|p| nucleo::raiz::e_raiz(p)) else {
        return Err(format!(
            "não achei a pasta cadastro/geral (com o {ARQUIVO}) a partir de {}",
            base.display()
        ));
    };
    let arq = raiz.join("cadastro").join("geral").join(ARQUIVO);
    if !arq.exists() {
        return Err(format!(
            "falta o {}: são os modelos de leitura das notas e da relação do Domínio",
            arq.display()
        ));
    }
    let d = nucleo::cadastro::ler(&arq, json!({})).map_err(|e| e.to_string())?;
    Regras::de_json(&d)
}

/// O motivo, se o documento não é uma NFS-e; senão None.
pub fn nao_servico(texto: &str, regras: &Regras) -> Option<String> {
    let c = compacto(inicio(texto, 2000));
    if c.contains("NFS-E") || c.contains("NFSE") {
        return None;
    }
    regras
        .nao_servico
        .iter()
        .find(|(marca, _)| c.contains(&compacto(marca)))
        .map(|(_, motivo)| motivo.clone())
}

pub fn identificar<'r>(texto: &str, regras: &'r Regras) -> &'r Modelo {
    regras
        .notas
        .iter()
        .find(|m| m.reconhece(texto))
        .unwrap_or(&regras.generico)
}

/// As linhas com texto (`[l for l in texto.splitlines() if l.strip()]`).
pub fn linhas_com_texto(texto: &str) -> Vec<&str> {
    crate::comum::linhas_py(texto)
        .into_iter()
        .filter(|l| !strip(l).is_empty())
        .collect()
}

/// Nota lida do texto do PDF, com o modelo da estrutura dela. `tomador`: CNPJ da empresa (para não confundir).
pub fn ler_nota(texto: &str, tomador: &str, regras: &Regras) -> Nota {
    let tomador = digitos(tomador);
    let modelo = identificar(texto, regras);
    let mut nota = Nota {
        modelo: modelo.nome.clone(),
        ..Nota::default()
    };
    let linhas = linhas_com_texto(texto);
    modelo.ler(&linhas, &mut nota, &tomador);
    if let Some((cnpj, numero, _)) = chave_nacional(texto) {
        // a chave não depende do desenho: completa ou corrige prestador e número
        if cnpj != tomador {
            if nota.numero.is_empty() {
                nota.numero = numero;
            }
            nota.prestador_cnpj = cnpj;
        }
    }
    if nota.valor_liquido.is_none() {
        if let Some(v) = nota.valor_servico {
            let iss = if nota.iss_retido == Some(true) {
                ou0(nota.iss)
            } else {
                0.0
            };
            nota.valor_liquido = Some(round2(v - nota.retencoes_federais() - iss));
        }
    }
    if nota.valor_servico.is_none() {
        nota.avisos.push("valor do serviço não encontrado".into());
    }
    if nota.prestador_cnpj.is_empty() {
        nota.avisos.push("CNPJ do prestador não encontrado".into());
    }
    if nota.numero.is_empty() {
        nota.avisos.push("número da nota não encontrado".into());
    }
    nota
}
