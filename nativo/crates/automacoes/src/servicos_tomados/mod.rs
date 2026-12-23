//! Conferência dos SERVIÇOS TOMADOS, como o `conferencia_servicos.py`: as notas de serviço (NFS-e em PDF) da
//! pasta do mês x a relação emitida em PDF pelo Domínio (Acompanhamento de Entradas). Cada PDF é lido pelo
//! modelo da estrutura dele ([`modelos`]); a relação, pelo modelo do relatório (por nota, lido na ordem do PDF,
//! ou resumido por fornecedor). Todo arquivo da pasta sai com a situação; as linhas da relação sem arquivo,
//! como SEM ARQUIVO.

pub mod modelos;
pub mod tela;

use crate::comum::{round2, soma_py};
use modelos::{compacto, digitos, valor, Nota, Regras};
use nucleo::cadastro::{self, Cadastro};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const TOL: f64 = 0.01;
pub const CONFERIDA: &str = "CONFERIDA";
pub const DIVERGENTE: &str = "DIVERGENTE";
pub const NAO_LANCADA: &str = "NÃO LANÇADA";
pub const DUPLICADA: &str = "DUPLICADA";
pub const NAO_CONFERIDA: &str = "NÃO CONFERIDA";
pub const IGNORADO: &str = "IGNORADO";
pub const SEM_ARQUIVO: &str = "SEM ARQUIVO";
pub const ORDEM: [&str; 7] = [
    DIVERGENTE,
    NAO_LANCADA,
    SEM_ARQUIVO,
    NAO_CONFERIDA,
    DUPLICADA,
    CONFERIDA,
    IGNORADO,
];

pub fn brl(v: Option<f64>) -> String {
    crate::balancete::brl(v)
}

fn brl_v(v: f64) -> String {
    brl(Some(v))
}

pub fn fmt_cnpj(c: &str) -> String {
    let c: Vec<char> = digitos(c).chars().collect();
    let p = |a: usize, b: usize| c[a..b].iter().collect::<String>();
    match c.len() {
        14 => format!(
            "{}.{}.{}/{}-{}",
            p(0, 2),
            p(2, 5),
            p(5, 8),
            p(8, 12),
            p(12, 14)
        ),
        11 => format!("{}.{}.{}-{}", p(0, 3), p(3, 6), p(6, 9), p(9, 11)),
        _ => c.iter().collect(),
    }
}

/// `"; ".join(x for x in partes if x)`
fn juntar<S: AsRef<str>>(partes: &[S]) -> String {
    partes
        .iter()
        .map(AsRef::as_ref)
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

/// `Path.suffix` do Python ("" sem extensão; ".bashrc" não tem).
pub fn sufixo(nome: &str) -> &str {
    match nome.rfind('.') {
        Some(i) if i > 0 && i + 1 < nome.len() => &nome[i..],
        _ => "",
    }
}

/// `Path.stem` do Python.
pub fn tronco(nome: &str) -> &str {
    &nome[..nome.len() - sufixo(nome).len()]
}

fn nome_arquivo(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- notas da pasta

/// Um arquivo da pasta: a situação (`None` = ainda falta conferir com a relação), a nota lida, a observação e a
/// linha da relação em que ela foi achada.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub arquivo: PathBuf,
    pub situacao: Option<&'static str>,
    pub nota: Option<Nota>,
    pub obs: String,
    pub dominio: Option<usize>,
}

impl Item {
    pub fn nome(&self) -> String {
        nome_arquivo(&self.arquivo)
    }

    fn por(&mut self, situacao: &'static str, obs: String) {
        self.situacao = Some(situacao);
        self.obs = obs;
    }
}

/// Um arquivo da pasta, lido. `ler(caminho)`: o texto do PDF (o pdfium, sem o filtro do cinza; o teste troca).
pub fn ler_arquivo(
    caminho: &Path,
    tomador: &str,
    regras: &Regras,
    ler: &dyn Fn(&Path) -> Result<String, String>,
) -> Item {
    let mut item = Item {
        arquivo: caminho.to_path_buf(),
        situacao: None,
        nota: None,
        obs: String::new(),
        dominio: None,
    };
    let suf = sufixo(&nome_arquivo(caminho)).to_lowercase();
    if suf != ".pdf" {
        let ext = if suf.is_empty() {
            "sem extensão"
        } else {
            &suf
        };
        item.por(
            NAO_CONFERIDA,
            format!("arquivo {ext}: não é PDF, conferir manualmente"),
        );
        return item;
    }
    let texto = match ler(caminho) {
        Ok(t) => t,
        Err(e) => {
            let obs = if e.contains("Password") || e.contains("password") || e.contains("senha") {
                "PDF protegido por senha: conferir manualmente".to_string()
            } else {
                format!("não consegui ler o PDF ({e})")
            };
            item.por(NAO_CONFERIDA, obs);
            return item;
        }
    };
    if modelos::strip(&texto).chars().count() < 30 {
        item.por(
            NAO_CONFERIDA,
            "PDF sem texto (imagem escaneada): conferir manualmente".into(),
        );
        return item;
    }
    if let Some(motivo) = modelos::nao_servico(&texto, regras) {
        item.por(IGNORADO, motivo);
        return item;
    }
    if !tomador.is_empty() && !digitos(&texto).contains(tomador) {
        let outro = modelos::cnpj_apos(&modelos::linhas_com_texto(&texto), "TOMADOR", "", 5);
        let qual = if outro.is_empty() {
            "CNPJ da empresa não aparece".to_string()
        } else {
            fmt_cnpj(&outro)
        };
        item.por(IGNORADO, format!("nota de outro tomador ({qual})"));
        return item;
    }
    let nota = modelos::ler_nota(&texto, tomador, regras);
    if nota.prestador_cnpj.is_empty() || nota.numero.is_empty() || nota.valor_servico.is_none() {
        item.por(NAO_CONFERIDA, nota.avisos.join("; "));
    } else if !nota.avisos.is_empty() {
        item.obs = nota.avisos.join("; ");
    }
    item.nota = Some(nota);
    item
}

/// O texto de uma nota de prestador (o cinza claro é texto de verdade: sem o filtro).
pub fn ler_pdf(caminho: &Path) -> Result<String, String> {
    leitura::pdf::texto_como_pdfplumber(caminho, false, false)
}

/// Os arquivos da pasta (sem o desktop.ini), na ordem do nome sem caixa.
pub fn arquivos_da_pasta(pasta: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta)
        .map(|it| {
            it.flatten()
                .map(|d| d.path())
                .filter(|p| p.is_file() && nome_arquivo(p).to_lowercase() != "desktop.ini")
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|p| nome_arquivo(p).to_lowercase());
    v
}

pub fn ler_pasta(
    pasta: &Path,
    tomador: &str,
    avisar: &dyn Fn(String),
    regras: &Regras,
    ler: &dyn Fn(&Path) -> Result<String, String>,
) -> Vec<Item> {
    let arquivos = arquivos_da_pasta(pasta);
    let n = arquivos.len();
    arquivos
        .iter()
        .enumerate()
        .map(|(i, p)| {
            avisar(format!("Lendo {}/{n}: {}", i + 1, nome_arquivo(p)));
            ler_arquivo(p, tomador, regras, ler)
        })
        .collect()
}

// ---------------------------------------------------------------- relação do Domínio

const V: &str = r"[\d.]*\d,\d+";

/// Uma linha da relação do Domínio (uma nota, ou um fornecedor no resumo).
#[derive(Debug, Clone, PartialEq)]
pub struct Entrada {
    pub nome: String,
    pub numero: String,
    pub data: String,
    pub valor: Option<f64>,
    pub lancamento: String,
    pub codigo_fornecedor: String,
    pub iss_base: f64,
    pub iss: f64,
    pub irrf_base: f64,
    pub irrf: f64,
    pub crf_base: f64,
    pub crf: f64,
    pub inss_base: f64,
    pub inss: f64,
    /// "talvez ARQUIVO (não lido)" das que ficam sem arquivo
    pub obs: Option<String>,
}

impl Entrada {
    fn nova(
        nome: &str,
        numero: &str,
        data: &str,
        valor: Option<f64>,
        lancamento: &str,
        codigo: &str,
    ) -> Entrada {
        Entrada {
            nome: nome.into(),
            numero: numero.into(),
            data: data.into(),
            valor,
            lancamento: lancamento.into(),
            codigo_fornecedor: codigo.into(),
            iss_base: 0.0,
            iss: 0.0,
            irrf_base: 0.0,
            irrf: 0.0,
            crf_base: 0.0,
            crf: 0.0,
            inss_base: 0.0,
            inss: 0.0,
            obs: None,
        }
    }

    /// O valor retido do imposto ("iss", "irrf", "crf", "inss").
    pub fn imposto(&self, imposto: &str) -> f64 {
        match imposto {
            "iss" => self.iss,
            "irrf" => self.irrf,
            "crf" => self.crf,
            "inss" => self.inss,
            _ => 0.0,
        }
    }

    fn imposto_mut(&mut self, imposto: &str) -> Option<(&mut f64, &mut f64)> {
        Some(match imposto {
            "iss" => (&mut self.iss_base, &mut self.iss),
            "irrf" => (&mut self.irrf_base, &mut self.irrf),
            "crf" => (&mut self.crf_base, &mut self.crf),
            "inss" => (&mut self.inss_base, &mut self.inss),
            _ => return None,
        })
    }

    /// Valor contábil (as linhas sem ele ficam fora da relação).
    pub fn contabil(&self) -> f64 {
        self.valor.unwrap_or(0.0)
    }

    /// Para o teste de paridade: o dicionário do `.py`.
    pub fn json(&self) -> Value {
        let mut d = json!({"nome": self.nome, "numero": self.numero, "data": self.data, "valor": self.valor,
               "lancamento": self.lancamento, "codigo_fornecedor": self.codigo_fornecedor,
               "iss_base": self.iss_base, "iss": self.iss, "irrf_base": self.irrf_base, "irrf": self.irrf,
               "crf_base": self.crf_base, "crf": self.crf, "inss_base": self.inss_base, "inss": self.inss});
        if let Some(o) = &self.obs {
            d["obs"] = json!(o);
        }
        d
    }
}

/// Os grupos com nome de uma ocorrência (`groupdict()`), só os que participaram.
fn grupos<'t>(re: &Regex, m: &regex::Captures<'t>) -> HashMap<&'static str, &'t str> {
    const NOMES: [&str; 11] = [
        "nome",
        "numero",
        "data",
        "valor",
        "lancamento",
        "codigo_fornecedor",
        "imposto",
        "contabil",
        "base",
        "retido",
        "fim",
    ];
    let mut g = HashMap::new();
    for n in NOMES {
        if re.capture_names().flatten().any(|x| x == n) {
            if let Some(x) = m.name(n) {
                g.insert(n, x.as_str());
            }
        }
    }
    g
}

/// Linhas do relatório do Domínio pelo `modelo` (cadastro/geral/modelos_servicos_tomados.json, "relacoes"):
/// "inicio" abre uma nota (ou fornecedor), "imposto" põe base e valor retido de cada imposto (ISS, IRRF, CRF =
/// PIS/COFINS/CSLL, INSS) e "fim" encerra (Total). Sem valor contábil fica de fora.
pub fn ler_relacao(texto: &str, modelo: &Map<String, Value>) -> Result<Vec<Entrada>, String> {
    let rx = |k: &str| -> Result<Option<Regex>, String> {
        match modelo.get(k).and_then(Value::as_str) {
            Some(p) if !p.is_empty() => Regex::new(&p.replace("{V}", V))
                .map(Some)
                .map_err(|e| format!("expressão inválida em '{k}' da relação: {e}")),
            _ => Ok(None),
        }
    };
    let (inicio, imposto, fim) = (rx("inicio")?, rx("imposto")?, rx("fim")?);
    let inicio = inicio.ok_or("modelo da relação sem 'inicio'")?;
    let mut linhas: Vec<Entrada> = Vec::new();
    let mut atual: Option<usize> = None;
    for linha in crate::comum::linhas_py(texto) {
        let linha = modelos::strip(linha);
        if fim.as_ref().is_some_and(|f| f.is_match(linha)) {
            atual = None;
            continue;
        }
        let g = if let Some(m) = inicio.captures(linha) {
            let g = grupos(&inicio, &m);
            let s = |k: &str| g.get(k).copied().unwrap_or_default();
            linhas.push(Entrada::nova(
                modelos::strip(s("nome")),
                s("numero"),
                s("data"),
                valor(g.get("valor").copied()),
                s("lancamento"),
                s("codigo_fornecedor"),
            ));
            atual = Some(linhas.len() - 1);
            g
        } else if let (Some(_), Some(re)) = (atual, &imposto) {
            match re.captures(linha) {
                Some(m) => grupos(re, &m),
                None => continue,
            }
        } else {
            continue;
        };
        let Some(i) = atual else { continue };
        if let Some(imp) = g.get("imposto").filter(|x| !x.is_empty()) {
            let e = &mut linhas[i];
            if let Some(c) = g.get("contabil").filter(|x| !x.is_empty()) {
                if e.valor.is_none() {
                    e.valor = valor(Some(c));
                }
            }
            let (base, ret) = (
                valor(g.get("base").copied()).unwrap_or(0.0),
                valor(g.get("retido").copied()).unwrap_or(0.0),
            );
            if let Some((b, r)) = e.imposto_mut(&imp.to_lowercase()) {
                *b = base;
                *r = ret;
            }
        }
    }
    Ok(linhas.into_iter().filter(|l| l.valor.is_some()).collect())
}

/// Relação do Domínio: o primeiro modelo de `regras.relacoes` que acha alguma linha. Modelo com leitura "fluxo"
/// lê o PDF na ordem em que ele escreve. `ler(caminho, fluxo)`: o texto do PDF (o teste troca).
pub fn ler_relacao_pdf(
    caminho: &Path,
    regras: &Regras,
    ler: &dyn Fn(&Path, bool) -> Result<String, String>,
) -> Result<Vec<Entrada>, String> {
    for modelo in &regras.relacoes {
        let fluxo = modelo.get("leitura").and_then(Value::as_str) == Some("fluxo");
        let linhas = ler_relacao(&ler(caminho, fluxo)?, modelo)?;
        if !linhas.is_empty() {
            return Ok(linhas);
        }
    }
    Ok(Vec::new())
}

/// O texto da relação pelo pdfium (com o filtro do cinza).
pub fn ler_pdf_relacao(caminho: &Path, fluxo: bool) -> Result<String, String> {
    leitura::pdf::texto_como_pdfplumber(caminho, true, fluxo)
}

// ---------------------------------------------------------------- conferência

const SUFIXOS: [&str; 8] = [
    "SOCIEDADEUNIPESSOAL",
    "EIRELI",
    "LTDA",
    "EPP",
    "ME",
    "SA",
    "SS",
    "MEI",
];

/// Nome sem acento, espaço, pontuação, números (CNPJ do MEI, CPF) e o tipo da empresa no fim (LTDA, EIRELI, ME...).
pub fn chave_nome(nome: &str) -> String {
    static EMAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+@\S+").unwrap());
    static NAO_LETRA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^A-Z]").unwrap());
    let s = EMAIL.replace_all(nome, "");
    let mut s = NAO_LETRA.replace_all(&compacto(&s), "").into_owned();
    let mut mudou = true;
    while mudou {
        mudou = false;
        for suf in SUFIXOS {
            if s.ends_with(suf) && s.len() > suf.len() + 4 {
                s.truncate(s.len() - suf.len());
                mudou = true;
            }
        }
    }
    s
}

/// `difflib.SequenceMatcher(None, a, b).ratio()` do Python (com o "autojunk").
#[allow(clippy::needless_range_loop)] // os índices são os do difflib
pub fn razao(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let total = a.len() + b.len();
    if total == 0 {
        return 1.0;
    }
    let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
    for (j, c) in b.iter().enumerate() {
        b2j.entry(*c).or_default().push(j);
    }
    if b.len() >= 200 {
        let ntest = b.len() / 100 + 1;
        b2j.retain(|_, v| v.len() <= ntest);
    }
    let maior = |alo: usize, ahi: usize, blo: usize, bhi: usize| -> (usize, usize, usize) {
        let (mut bi, mut bj, mut bk) = (alo, blo, 0);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut novo = HashMap::new();
            if let Some(js) = b2j.get(&a[i]) {
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = j
                        .checked_sub(1)
                        .and_then(|x| j2len.get(&x))
                        .copied()
                        .unwrap_or(0)
                        + 1;
                    novo.insert(j, k);
                    if k > bk {
                        (bi, bj, bk) = (i + 1 - k, j + 1 - k, k);
                    }
                }
            }
            j2len = novo;
        }
        while bi > alo && bj > blo && a[bi - 1] == b[bj - 1] {
            (bi, bj, bk) = (bi - 1, bj - 1, bk + 1);
        }
        while bi + bk < ahi && bj + bk < bhi && a[bi + bk] == b[bj + bk] {
            bk += 1;
        }
        (bi, bj, bk)
    };
    let mut fila = vec![(0, a.len(), 0, b.len())];
    let mut iguais = 0;
    while let Some((alo, ahi, blo, bhi)) = fila.pop() {
        let (i, j, k) = maior(alo, ahi, blo, bhi);
        if k > 0 {
            iguais += k;
            if alo < i && blo < j {
                fila.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                fila.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    2.0 * iguais as f64 / total as f64
}

/// 0 a 1: o quanto dois nomes de fornecedor (já em chave_nome) são o mesmo.
pub fn parecido(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let (curto, longo) = if b.chars().count() < a.chars().count() {
        (b, a)
    } else {
        (a, b)
    };
    if curto.chars().count() >= 8 && longo.starts_with(curto) {
        return 0.95;
    }
    let r = razao(a, b);
    let quinze = |s: &str| s.chars().take(15).collect::<String>();
    let extra = if curto.chars().count() >= 15 && quinze(a) == quinze(b) {
        0.9
    } else {
        0.0
    };
    r.max(extra)
}

/// O retido da nota em cada imposto da relação.
fn retido(nota: &Nota, imposto: &str) -> f64 {
    match imposto {
        "iss" => {
            if nota.iss_retido == Some(true) {
                nota.iss.unwrap_or(0.0)
            } else {
                0.0
            }
        }
        "crf" => {
            if nota.csrf.is_some_and(|x| x != 0.0) {
                nota.csrf.unwrap_or(0.0)
            } else {
                round2(soma_py(
                    [nota.pis, nota.cofins, nota.csll].map(|v| v.unwrap_or(0.0)),
                ))
            }
        }
        "irrf" => nota.irrf.unwrap_or(0.0),
        "inss" => nota.inss.unwrap_or(0.0),
        _ => 0.0,
    }
}

fn valor_nota(it: &Item) -> f64 {
    it.nota
        .as_ref()
        .and_then(|n| n.valor_servico)
        .unwrap_or(0.0)
}

/// Notas do fornecedor cuja soma dá o valor do Domínio (as outras ficam de fora): as combinações na ordem do
/// `itertools.combinations`; com mais de `limite` notas não procura.
fn subconjunto(
    itens: &[Item],
    livres: &[usize],
    alvo: f64,
    tol: f64,
    limite: usize,
) -> Option<Vec<usize>> {
    let soma = |idx: &[usize]| soma_py(idx.iter().map(|&i| valor_nota(&itens[i])));
    if (soma(livres) - alvo).abs() <= tol {
        return Some(livres.to_vec());
    }
    if livres.len() > limite {
        return None;
    }
    let n = livres.len();
    for k in (1..n).rev() {
        let mut idx: Vec<usize> = (0..k).collect();
        loop {
            let comb: Vec<usize> = idx.iter().map(|&i| livres[i]).collect();
            if (soma(&comb) - alvo).abs() <= tol {
                return Some(comb);
            }
            // próxima combinação (a mesma ordem do itertools)
            let Some(i) = (0..k).rev().find(|&i| idx[i] != i + n - k) else {
                break;
            };
            idx[i] += 1;
            for j in i + 1..k {
                idx[j] = idx[j - 1] + 1;
            }
        }
    }
    None
}

const IMPOSTOS: [(&str, &str); 4] = [
    ("iss", "ISS retido"),
    ("irrf", "IRRF"),
    ("crf", "PIS/COFINS/CSLL retidos"),
    ("inss", "INSS"),
];

/// Notas cuja soma bate com o valor contábil do fornecedor: confere as retenções e marca.
fn marcar(itens: &mut [Item], usadas: &[usize], relacao: &[Entrada], f: usize, tol: f64) {
    let e = &relacao[f];
    let mut dif = Vec::new();
    for (imposto, nome) in IMPOSTOS {
        let nas_notas =
            round2(soma_py(usadas.iter().map(|&i| {
                itens[i].nota.as_ref().map_or(0.0, |n| retido(n, imposto))
            })));
        if (nas_notas - e.imposto(imposto)).abs() > tol {
            dif.push(format!(
                "{nome}: nota {} x Domínio {}",
                brl_v(nas_notas),
                brl_v(e.imposto(imposto))
            ));
        }
    }
    let extra = if usadas.len() > 1 {
        format!("soma das {} notas = Domínio", usadas.len())
    } else {
        String::new()
    };
    for &i in usadas {
        let it = &mut itens[i];
        it.dominio = Some(f);
        it.situacao = Some(if dif.is_empty() {
            CONFERIDA
        } else {
            DIVERGENTE
        });
        let mut partes = dif.clone();
        partes.push(extra.clone());
        partes.push(it.obs.clone());
        it.obs = juntar(&partes);
    }
}

pub fn sem_zeros(numero: &str) -> String {
    digitos(numero).trim_start_matches('0').to_string()
}

/// `apelidos` do cadastro com o nome do Domínio em `chave_nome` (o valor: nome ou CNPJ na nota).
fn chave_apelidos(apelidos: Option<&Value>) -> HashMap<String, String> {
    let mut r = HashMap::new();
    if let Some(m) = apelidos.and_then(Value::as_object) {
        for (k, v) in m {
            r.insert(chave_nome(k), v.as_str().unwrap_or_default().to_string());
        }
    }
    r
}

fn pelo_apelido(ap: Option<&String>, nota: &Nota) -> bool {
    ap.is_some_and(|ap| {
        !ap.is_empty()
            && (digitos(ap) == nota.prestador_cnpj
                || chave_nome(ap) == chave_nome(&nota.prestador_nome))
    })
}

/// O fornecedor `f` da relação é o prestador da nota? Pelo nome (parecido >= 0,8) ou pelo apelido do cadastro.
fn mesmo_fornecedor(f: &Entrada, nota: &Nota, apelidos: &HashMap<String, String>) -> bool {
    let k = chave_nome(&f.nome);
    pelo_apelido(apelidos.get(&k), nota) || parecido(&k, &chave_nome(&nota.prestador_nome)) >= 0.8
}

/// Marca as notas repetidas (mesmo prestador e número) e devolve as que faltam conferir.
fn tirar_duplicadas(itens: &mut [Item]) -> Vec<usize> {
    let mut vistos: HashMap<(String, String), String> = HashMap::new();
    let mut pendentes = Vec::new();
    for (i, it) in itens.iter_mut().enumerate() {
        let Some(n) = &it.nota else { continue };
        if it.situacao.is_some() {
            continue;
        }
        let chave = (n.prestador_cnpj.clone(), n.numero.clone());
        if let Some(outro) = vistos.get(&chave) {
            let obs = format!("mesma nota de {outro}");
            it.por(DUPLICADA, obs);
            continue;
        }
        vistos.insert(chave, it.nome());
        pendentes.push(i);
    }
    pendentes
}

/// Nota achada na linha `f` da relação: compara valor e retenções.
fn comparar(
    itens: &mut [Item],
    i: usize,
    relacao: &[Entrada],
    f: usize,
    tol: f64,
    dif_numero: &str,
) {
    let mut difs = Vec::new();
    if !dif_numero.is_empty() {
        difs.push(dif_numero.to_string());
    }
    let vs = itens[i].nota.as_ref().and_then(|n| n.valor_servico);
    if (vs.unwrap_or(0.0) - relacao[f].contabil()).abs() > tol {
        difs.push(format!(
            "valor: nota {} x Domínio {}",
            brl(vs),
            brl(relacao[f].valor)
        ));
    }
    let mut partes = difs.clone();
    partes.push(itens[i].obs.clone());
    itens[i].obs = juntar(&partes);
    marcar(itens, &[i], relacao, f, tol);
    if !difs.is_empty() {
        itens[i].situacao = Some(DIVERGENTE);
    }
}

fn nota_de(itens: &[Item], i: usize) -> &Nota {
    itens[i].nota.as_ref().expect("item pendente tem nota")
}

/// Relação com o número da nota (ver o `.py`): pelo número e fornecedor, pelo número só no fim, e por fim pelo
/// mesmo fornecedor e valor (número digitado errado).
fn conferir_por_nota(
    itens: &mut [Item],
    pendentes: Vec<usize>,
    relacao: &mut [Entrada],
    tol: f64,
    apelidos: &HashMap<String, String>,
) -> Vec<usize> {
    let mut livres = pendentes;
    let mut sobras = Vec::new();
    for f in 0..relacao.len() {
        let num = sem_zeros(&relacao[f].numero);
        let mut achou = None;
        'busca: for prioridade in [1, 2] {
            for &it in &livres {
                let n = nota_de(itens, it);
                let nn = sem_zeros(&n.numero);
                let ok = if prioridade == 1 {
                    nn == num
                        && (mesmo_fornecedor(&relacao[f], n, apelidos)
                            || (n.valor_servico.unwrap_or(0.0) - relacao[f].contabil()).abs()
                                <= tol)
                } else {
                    !num.is_empty()
                        && nn != num
                        && (nn.ends_with(&num) || num.ends_with(&nn))
                        && mesmo_fornecedor(&relacao[f], n, apelidos)
                };
                if ok {
                    achou = Some(it);
                    break 'busca;
                }
            }
        }
        match achou {
            Some(it) => {
                livres.retain(|&x| x != it);
                comparar(itens, it, relacao, f, tol, "");
            }
            None => sobras.push(f),
        }
    }
    for f in sobras.clone() {
        // número diferente (digitado errado), mas mesmo fornecedor e mesmo valor
        let achou = livres.iter().copied().find(|&it| {
            let n = nota_de(itens, it);
            mesmo_fornecedor(&relacao[f], n, apelidos)
                && (n.valor_servico.unwrap_or(0.0) - relacao[f].contabil()).abs() <= tol
        });
        if let Some(it) = achou {
            livres.retain(|&x| x != it);
            sobras.retain(|&x| x != f);
            let msg = format!(
                "número: nota {} x Domínio {}",
                nota_de(itens, it).numero,
                relacao[f].numero
            );
            comparar(itens, it, relacao, f, tol, &msg);
        }
    }
    for &it in &livres {
        let outras: Vec<&str> = sobras
            .iter()
            .filter(|&&f| mesmo_fornecedor(&relacao[f], nota_de(itens, it), apelidos))
            .map(|&f| relacao[f].numero.as_str())
            .collect();
        let dica = if outras.is_empty() {
            "não está na relação do Domínio".to_string()
        } else {
            format!(
                "o Domínio tem deste fornecedor a nota {}, que não está na pasta",
                outras.join(", ")
            )
        };
        let obs = juntar(&[dica, itens[it].obs.clone()]);
        itens[it].por(NAO_LANCADA, obs);
    }
    static NUMEROS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());
    let sem_leitura: Vec<String> = itens
        .iter()
        .filter(|it| it.situacao == Some(NAO_CONFERIDA))
        .map(Item::nome)
        .collect();
    for &f in &sobras {
        // a nota pode ser um arquivo que não deu para ler (escaneado, .jpeg): pelo número no nome
        let num = sem_zeros(&relacao[f].numero);
        let talvez: Vec<&str> = sem_leitura
            .iter()
            .filter(|nome| {
                num.chars().count() >= 2
                    && NUMEROS
                        .find_iter(tronco(nome))
                        .any(|x| x.as_str().trim_start_matches('0') == num)
            })
            .map(String::as_str)
            .collect();
        if !talvez.is_empty() {
            relacao[f].obs = Some(format!("talvez {} (não lido)", talvez.join(", ")));
        }
    }
    sobras
}

/// Põe a situação em cada item e devolve (os índices de) as linhas da relação sem nenhum arquivo.
/// `apelidos`: {nome no Domínio: nome (ou CNPJ) na nota}. Relação por nota (com "numero"): pelo número;
/// resumo por fornecedor: pelo nome e pela soma.
pub fn conferir(
    itens: &mut [Item],
    relacao: &mut [Entrada],
    tol: f64,
    apelidos: Option<&Value>,
) -> Vec<usize> {
    let apelidos = chave_apelidos(apelidos);
    let pendentes = tirar_duplicadas(itens);
    if !relacao.is_empty() && relacao.iter().all(|f| !f.numero.is_empty()) {
        return conferir_por_nota(itens, pendentes, relacao, tol, &apelidos);
    }

    // cada nota vai para o fornecedor da relação de nome mais parecido (o Domínio pode ter o mesmo fornecedor
    // em mais de um bloco: aí as notas são divididas pelo valor)
    let mut nomes: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, f) in relacao.iter().enumerate() {
        let k = chave_nome(&f.nome);
        match nomes.iter_mut().find(|(nk, _)| *nk == k) {
            Some((_, idx)) => idx.push(i),
            None => nomes.push((k, vec![i])),
        }
    }
    let mut grupos: HashMap<usize, Vec<usize>> = HashMap::new();
    for it in pendentes {
        let n = nota_de(itens, it);
        let (mut melhor, mut nota_melhor) = (None, 0.0);
        for (g, (k, _)) in nomes.iter().enumerate() {
            if pelo_apelido(apelidos.get(k), n) {
                (melhor, nota_melhor) = (Some(g), 1.0);
                break;
            }
            let p = parecido(k, &chave_nome(&n.prestador_nome));
            if p > nota_melhor {
                (melhor, nota_melhor) = (Some(g), p);
            }
        }
        match melhor {
            Some(g) if nota_melhor >= 0.8 => grupos.entry(g).or_default().push(it),
            _ => {
                let obs = juntar(&[
                    "fornecedor não está na relação do Domínio".to_string(),
                    itens[it].obs.clone(),
                ]);
                itens[it].por(NAO_LANCADA, obs);
            }
        }
    }

    let mut sobras = Vec::new();
    for (g, (_, idx)) in nomes.iter().enumerate() {
        let mut livres = grupos.get(&g).cloned().unwrap_or_default();
        for &i in idx {
            if livres.is_empty() {
                sobras.push(i);
                continue;
            }
            let alvo = relacao[i].contabil();
            if let Some(usadas) = subconjunto(itens, &livres, alvo, tol, 16) {
                livres.retain(|x| !usadas.contains(x));
                marcar(itens, &usadas, relacao, i, tol);
            } else if Some(&i) == idx.last() {
                // nenhuma combinação dá o valor do Domínio
                let total = round2(soma_py(livres.iter().map(|&x| valor_nota(&itens[x]))));
                let msg = if livres.len() > 1 {
                    format!(
                        "valor: soma das {} notas de {} {} x Domínio {}",
                        livres.len(),
                        relacao[i].nome,
                        brl_v(total),
                        brl(relacao[i].valor)
                    )
                } else {
                    format!(
                        "valor: nota {} x Domínio {}",
                        brl_v(total),
                        brl(relacao[i].valor)
                    )
                };
                for &x in &livres {
                    itens[x].dominio = Some(i);
                    let obs = juntar(&[msg.clone(), itens[x].obs.clone()]);
                    itens[x].por(DIVERGENTE, obs);
                }
                livres.clear();
            } else {
                sobras.push(i);
            }
        }
        for &x in &livres {
            // sobraram notas do fornecedor fora dos valores do Domínio
            let obs = juntar(&[
                format!(
                    "{} está na relação, mas o valor do Domínio bate sem esta nota",
                    relacao[idx[0]].nome
                ),
                itens[x].obs.clone(),
            ]);
            itens[x].por(NAO_LANCADA, obs);
        }
    }
    sobras
}

fn posicao(situacao: Option<&str>) -> usize {
    situacao
        .and_then(|s| ORDEM.iter().position(|x| *x == s))
        .unwrap_or(usize::MAX)
}

pub fn resumo(itens: &[Item], sobras: &[usize]) -> String {
    ORDEM
        .iter()
        .map(|s| {
            let n = if *s == SEM_ARQUIVO {
                sobras.len()
            } else {
                itens.iter().filter(|it| it.situacao == Some(*s)).count()
            };
            (s, n)
        })
        .filter(|(_, n)| *n > 0)
        .map(|(s, n)| format!("{s}: {n}"))
        .collect::<Vec<_>>()
        .join("   ")
}

pub fn texto_resumo(itens: &[Item], sobras: &[usize]) -> String {
    format!("{} arquivos.   {}", itens.len(), resumo(itens, sobras))
}

/// Conferência sem a relação do Domínio: só a leitura das notas.
pub fn sem_relacao(itens: &mut [Item]) -> Vec<usize> {
    for it in itens.iter_mut() {
        if it.situacao.is_none() {
            it.situacao = Some(NAO_CONFERIDA);
            it.obs = juntar(&["sem a relação do Domínio".to_string(), it.obs.clone()]);
        }
    }
    Vec::new()
}

/// Os índices dos arquivos na ordem da tela e do CSV: pela situação (ORDEM) e pelo nome.
pub fn ordenados(itens: &[Item]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..itens.len()).collect();
    idx.sort_by_key(|&i| (posicao(itens[i].situacao), itens[i].nome().to_lowercase()));
    idx
}

/// Uma linha da tabela da tela: o arquivo (`Some(i)` de `itens`) ou a linha da relação sem arquivo
/// (`None`, com o índice em `sobra`), a situação e os valores das colunas.
#[derive(Debug, Clone, PartialEq)]
pub struct LinhaTabela {
    pub item: Option<usize>,
    pub sobra: Option<usize>,
    pub situacao: &'static str,
    pub valores: [String; 10],
}

impl LinhaTabela {
    /// O id da linha no Treeview do `.py` ("a3", "s0").
    pub fn id(&self) -> String {
        match (self.item, self.sobra) {
            (Some(i), _) => format!("a{i}"),
            (_, Some(j)) => format!("s{j}"),
            _ => String::new(),
        }
    }
}

fn sem_arquivo_obs(e: &Entrada) -> String {
    e.obs
        .clone()
        .filter(|o| !o.is_empty())
        .unwrap_or_else(|| "na relação do Domínio sem arquivo na pasta".into())
}

/// O que a tabela da tela mostra, com o filtro ("Todas" ou uma situação).
pub fn linhas_tabela(
    itens: &[Item],
    sobras: &[usize],
    relacao: &[Entrada],
    filtro: &str,
) -> Vec<LinhaTabela> {
    let mut linhas = Vec::new();
    for i in ordenados(itens) {
        let it = &itens[i];
        let situacao = it.situacao.unwrap_or_default();
        if filtro != "Todas" && filtro != situacao {
            continue;
        }
        let n = it.nota.as_ref();
        let d = it.dominio.and_then(|f| relacao[f].valor);
        let fed = n.map(Nota::retencoes_federais).unwrap_or(0.0);
        linhas.push(LinhaTabela {
            item: Some(i),
            sobra: None,
            situacao,
            valores: [
                it.nome(),
                situacao.to_string(),
                n.map(|n| {
                    if n.prestador_nome.is_empty() {
                        fmt_cnpj(&n.prestador_cnpj)
                    } else {
                        n.prestador_nome.clone()
                    }
                })
                .unwrap_or_default(),
                n.map(|n| n.numero.clone()).unwrap_or_default(),
                n.map(|n| n.emissao.clone()).unwrap_or_default(),
                n.map(|n| brl(n.valor_servico)).unwrap_or_default(),
                n.filter(|n| n.iss_retido == Some(true))
                    .map(|n| brl(n.iss))
                    .unwrap_or_default(),
                if n.is_some() && fed != 0.0 {
                    brl_v(fed)
                } else {
                    String::new()
                },
                brl(d),
                it.obs.clone(),
            ],
        });
    }
    if filtro == "Todas" || filtro == SEM_ARQUIVO {
        for (j, &f) in sobras.iter().enumerate() {
            let r = &relacao[f];
            linhas.push(LinhaTabela {
                item: None,
                sobra: Some(j),
                situacao: SEM_ARQUIVO,
                valores: [
                    String::new(),
                    SEM_ARQUIVO.to_string(),
                    r.nome.clone(),
                    r.numero.clone(),
                    r.data.clone(),
                    String::new(),
                    String::new(),
                    String::new(),
                    brl(r.valor),
                    sem_arquivo_obs(r),
                ],
            });
        }
    }
    linhas
}

/// As linhas do CSV ("Exportar CSV"), com o cabeçalho.
pub fn linhas_csv(itens: &[Item], sobras: &[usize], relacao: &[Entrada]) -> Vec<Vec<String>> {
    let mut w: Vec<Vec<String>> = vec![[
        "Arquivo",
        "Situação",
        "Modelo",
        "Prestador",
        "CNPJ prestador",
        "Número",
        "Emissão",
        "Valor serviço",
        "ISS",
        "ISS retido",
        "Retenções federais",
        "Valor Domínio",
        "Observação",
    ]
    .map(String::from)
    .to_vec()];
    for i in ordenados(itens) {
        let it = &itens[i];
        let d = it.dominio.and_then(|f| relacao[f].valor);
        let mut l = vec![it.nome(), it.situacao.unwrap_or_default().to_string()];
        match &it.nota {
            Some(n) => l.extend([
                n.modelo.clone(),
                n.prestador_nome.clone(),
                fmt_cnpj(&n.prestador_cnpj),
                n.numero.clone(),
                n.emissao.clone(),
                brl(n.valor_servico),
                brl(n.iss),
                if n.iss_retido == Some(true) {
                    "Sim"
                } else {
                    "Não"
                }
                .to_string(),
                brl_v(n.retencoes_federais()),
            ]),
            None => l.extend(std::iter::repeat_n(String::new(), 9)),
        }
        l.push(brl(d));
        l.push(it.obs.clone());
        w.push(l);
    }
    for &f in sobras {
        let r = &relacao[f];
        w.push(vec![
            String::new(),
            SEM_ARQUIVO.to_string(),
            String::new(),
            r.nome.clone(),
            String::new(),
            r.numero.clone(),
            r.data.clone(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            brl(r.valor),
            sem_arquivo_obs(r),
        ]);
    }
    w
}

pub fn exportar_csv(
    arq: &str,
    itens: &[Item],
    sobras: &[usize],
    relacao: &[Entrada],
) -> Result<(), String> {
    crate::balancete::gravar_csv(arq, &linhas_csv(itens, sobras, relacao))
}

pub fn nome_csv(mes: &str) -> String {
    format!("Conferência serviços tomados {}.csv", mes.replace('/', "-"))
}

/// O que vai antes do texto do PDF no "Ver texto da nota".
pub fn cabecalho_texto(nota: Option<&Nota>) -> String {
    nota.map(|n| format!("Modelo: {}\n{}\n", n.modelo, "=".repeat(80)))
        .unwrap_or_default()
}

/// `fnmatch` do Python (o `glob` de um nome): `*`, `?` e `[...]`; no Windows sem caixa.
fn casa(padrao: &str, nome: &str) -> bool {
    fn rec(p: &[char], n: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') => (0..=n.len()).any(|k| rec(&p[1..], &n[k..])),
            Some('?') => !n.is_empty() && rec(&p[1..], &n[1..]),
            Some('[') => {
                let Some(fim) = p.iter().skip(2).position(|c| *c == ']').map(|x| x + 2) else {
                    return !n.is_empty() && n[0] == '[' && rec(&p[1..], &n[1..]);
                };
                if n.is_empty() {
                    return false;
                }
                let mut classe = &p[1..fim];
                let negar = classe.first() == Some(&'!');
                if negar {
                    classe = &classe[1..];
                }
                let mut dentro = false;
                let mut i = 0;
                while i < classe.len() {
                    if i + 2 < classe.len() && classe[i + 1] == '-' {
                        dentro |= classe[i] <= n[0] && n[0] <= classe[i + 2];
                        i += 3;
                    } else {
                        dentro |= classe[i] == n[0];
                        i += 1;
                    }
                }
                dentro != negar && rec(&p[fim + 1..], &n[1..])
            }
            Some(c) => !n.is_empty() && n[0] == *c && rec(&p[1..], &n[1..]),
        }
    }
    let (p, n) = if cfg!(windows) {
        (padrao.to_lowercase(), nome.to_lowercase())
    } else {
        (padrao.to_string(), nome.to_string())
    };
    let p: Vec<char> = p.chars().collect();
    let n: Vec<char> = n.chars().collect();
    rec(&p, &n)
}

/// `str(Path(a) / b)` do Python.
fn juntar_caminho(base: &str, rel: &str) -> PathBuf {
    PathBuf::from(crate::caminho::juntar(base, &[rel]))
}

/// (pasta das notas, PDF da relação) do mês "mm/aaaa" pelo cadastro (o que não existe sai `None`); mês
/// inválido = `None`.
pub fn pastas_do_mes(
    pasta_empresa: &str,
    cfg: &Value,
    mes: &str,
) -> Option<(Option<PathBuf>, Option<PathBuf>)> {
    static MES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(\d{1,2})/(\d{4})\s*$").unwrap());
    let m = MES.captures(mes)?;
    let mm = format!("{:02}", m[1].parse::<u32>().ok()?);
    let aaaa = &m[2];
    let caminho = |modelo: &str| {
        juntar_caminho(
            pasta_empresa,
            &modelo.replace("{mm}", &mm).replace("{aaaa}", aaaa),
        )
    };
    let notas = caminho(
        cfg.get("pasta_notas")
            .and_then(Value::as_str)
            .unwrap_or("{aaaa}/{mm}-{aaaa}/NF"),
    );
    let mut rel = None;
    for modelo in cfg
        .get("relacao")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let modelo = modelo.as_str().unwrap_or_default();
        let (pai, nome) = match modelo.rfind(['/', '\\']) {
            Some(i) => (&modelo[..i], &modelo[i + 1..]),
            None => (".", modelo),
        };
        let pasta = caminho(pai);
        if !pasta.is_dir() {
            continue;
        }
        let mut achados: Vec<PathBuf> = std::fs::read_dir(&pasta)
            .map(|it| {
                it.flatten()
                    .filter(|d| casa(nome, &d.file_name().to_string_lossy()))
                    .map(|d| d.path())
                    .collect()
            })
            .unwrap_or_default();
        // no Windows o pathlib compara caminhos sem caixa
        achados.sort_by_key(|p| {
            let t = p.display().to_string();
            if cfg!(windows) {
                t.to_lowercase()
            } else {
                t
            }
        });
        if let Some(p) = achados.into_iter().next() {
            rel = Some(p);
            break;
        }
    }
    Some((notas.is_dir().then_some(notas), rel))
}

/// A configuração da empresa pedida pela Central (`cadastro.da_automacao`): pasta, CNPJs, pasta das notas,
/// relação, tolerância e apelidos; `None` se ela não estiver no cadastro com a automação ligada.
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
    if !emp.automacoes.iter().any(|a| a == "servicos_tomados") {
        return Ok(None);
    }
    match cad.adaptar(emp, "servicos_tomados", &mut Vec::new()) {
        Some(Ok(v)) => Ok(Some(v)),
        Some(Err(e)) => Err(e.to_string()),
        None => Ok(None),
    }
}
