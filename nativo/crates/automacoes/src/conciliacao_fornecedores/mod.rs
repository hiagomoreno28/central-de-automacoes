//! Conciliação de fornecedores e adiantamentos pelo razão do Domínio (aprovada pelo escritório em
//! 05/12/2026). Lê o razão das contas de fornecedores (o mesmo `.xls`/`.xlsx` da Conciliação Bancária, com várias
//! contas) e, em cada fornecedor, casa as notas (créditos) com os pagamentos (débitos): pelo número da NF no
//! histórico, pelo valor, pela soma (um pagamento de várias notas, ou várias parcelas de uma) e, no que sobra, pela
//! ordem (a nota mais antiga primeiro). O que fica aberto vira apontamento:
//! - saldo devedor (pagamento a mais, nota não lançada, adiantamento lançado direto no fornecedor ou pagamento sem
//!   nota, que vai para o fundo fixo ou para a conta de "sem NF");
//! - pagamento em duplicidade (a mesma NF paga duas vezes, ou o mesmo valor pago duas vezes perto um do outro sem
//!   duas notas desse valor);
//! - nota antiga em aberto;
//! - adiantamento sem baixa (D fornecedor / C adiantamento no mês da NF), com a nota provável;
//! - fornecedor com duas contas analíticas;
//! - pagamento antes da NF lançado direto no fornecedor (o procedimento é o adiantamento).
//!
//! As contas de adiantamento, juros e "sem NF" mudam de empresa para empresa: ficam no cadastro
//! (`cadastro/empresas/{id}/conciliacao_fornecedores.json`, gravado pela própria tela), nunca no código.
//! Só existe em Rust: os testes ficam em `testes.rs`.

pub mod tela;
#[cfg(test)]
mod testes;

use crate::caminho;
use crate::comum::round2;
use crate::conciliacao::{centavos, subconjunto, Razao};
use chrono::{Datelike, NaiveDate};
use nucleo::cadastro::{self, Cadastro};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const AUTOMACAO: &str = "conciliacao_fornecedores";
pub const HISTORICO: &str = "conciliacao_fornecedores_historico.json";

// ---------------------------------------------------------------- cadastro

/// As contas que têm papel na conferência (códigos do Domínio, da empresa).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Papeis {
    /// adiantamento a fornecedores (pagamento antes da NF)
    pub adiantamento: Vec<String>,
    /// juros / diferença pequena paga a mais
    pub juros: Vec<String>,
    /// pagamento sem NF: fundo fixo e a conta própria de "sem NF"
    pub sem_nf: Vec<String>,
    /// contas do razão que ficam fora da conferência
    pub ignorar: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub empresa: String,
    pub pasta: String,
    /// arquivo da empresa no cadastro (a tela grava as contas aqui)
    pub arq_empresa: PathBuf,
    /// padrões do nome do razão na pasta do mês (com `*`), o primeiro que achar
    pub arquivo: Vec<String>,
    pub papeis: Papeis,
    /// contas que são o mesmo fornecedor, além das que têm o mesmo nome
    pub mesmo_fornecedor: Vec<Vec<String>>,
    pub dias_nota_antiga: i64,
    pub dias_adiantamento: i64,
    pub dias_duplicidade: i64,
    /// saldo devedor até este valor: diferença pequena (juros)
    pub diferenca_pequena: f64,
    /// pagamento de várias notas: até quantas notas na soma
    pub itens_soma: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            empresa: String::new(),
            pasta: String::new(),
            arq_empresa: PathBuf::new(),
            arquivo: vec!["*RAZ*FORNEC*.xls*".into()],
            papeis: Papeis::default(),
            mesmo_fornecedor: Vec::new(),
            dias_nota_antiga: 90,
            dias_adiantamento: 60,
            dias_duplicidade: 45,
            diferenca_pequena: 10.0,
            itens_soma: 20,
        }
    }
}

/// Lista de textos de uma chave: `"527"`, `527`, `["6", "12171"]`.
fn lista(v: Option<&Value>) -> Vec<String> {
    let um = |x: &Value| match x {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    match v {
        Some(Value::Array(a)) => a.iter().map(um).filter(|s| !s.is_empty()).collect(),
        Some(x) => Some(um(x)).filter(|s| !s.is_empty()).into_iter().collect(),
        None => Vec::new(),
    }
}

fn inteiro(r: &Value, k: &str, padrao: i64) -> i64 {
    r.get(k).and_then(Value::as_i64).unwrap_or(padrao)
}

/// As regras já juntadas (geral → perfil → empresa) no formato da automação.
pub fn config_de(r: &Value) -> Config {
    let p = Config::default();
    let contas = r.get("contas").cloned().unwrap_or(json!({}));
    let arquivo = lista(r.get("arquivo"));
    Config {
        arquivo: if arquivo.is_empty() {
            p.arquivo
        } else {
            arquivo
        },
        papeis: Papeis {
            adiantamento: lista(contas.get("adiantamento")),
            juros: lista(contas.get("juros")),
            sem_nf: lista(contas.get("sem_nf")),
            ignorar: lista(contas.get("ignorar")),
        },
        mesmo_fornecedor: r
            .get("mesmo_fornecedor")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|g| lista(Some(g)))
            .filter(|g| g.len() > 1)
            .collect(),
        dias_nota_antiga: inteiro(r, "dias_nota_antiga", p.dias_nota_antiga),
        dias_adiantamento: inteiro(r, "dias_adiantamento", p.dias_adiantamento),
        dias_duplicidade: inteiro(r, "dias_duplicidade", p.dias_duplicidade),
        diferenca_pequena: r
            .get("diferenca_pequena")
            .and_then(Value::as_f64)
            .unwrap_or(p.diferenca_pequena),
        itens_soma: r
            .get("itens_soma")
            .and_then(Value::as_u64)
            .map_or(p.itens_soma, |n| n as usize),
        ..p
    }
}

/// A configuração da empresa aberta pela Central (precisa estar no cadastro com a automação ligada).
pub fn empresa_do_cadastro(base: &Path, pedida: &str) -> Result<Config, String> {
    let Some(raiz) = base.ancestors().find(|p| nucleo::raiz::e_raiz(p)) else {
        return Err("Não achei a pasta cadastro/ acima desta automação.".into());
    };
    let cad = Cadastro::da_raiz(raiz);
    let (todas, erros) = cad.empresas();
    if let Some((arq, e)) = erros.first() {
        return Err(format!("Erro no cadastro/:\n{}: {e}", arq.display()));
    }
    let Some(emp) = cadastro::achar(&todas, pedida) else {
        return Err(format!("A empresa \"{pedida}\" não está no cadastro."));
    };
    if !emp.automacoes.iter().any(|a| a == AUTOMACAO) {
        return Err(format!(
            "A Conciliação de Fornecedores não está ligada no cadastro da {}.",
            emp.nome
        ));
    }
    let r = cad.regras(emp, AUTOMACAO).map_err(|e| e.to_string())?;
    Ok(Config {
        empresa: emp.nome.clone(),
        pasta: emp.pasta.clone(),
        arq_empresa: emp.pasta_cadastro.join(format!("{AUTOMACAO}.json")),
        ..config_de(&r)
    })
}

/// Grava as contas de um papel no arquivo da empresa (lista vazia tira a chave).
pub fn gravar_papel(arq: &Path, papel: &str, contas: &[String]) -> Result<(), String> {
    let mut d = cadastro::ler(arq, json!({})).map_err(|e| e.to_string())?;
    let Some(obj) = d.as_object_mut() else {
        return Err(format!("{}: deve ser um objeto {{ ... }}", arq.display()));
    };
    let c = obj.entry("contas").or_insert_with(|| json!({}));
    if !c.is_object() {
        *c = json!({});
    }
    let m = c.as_object_mut().unwrap();
    if contas.is_empty() {
        m.remove(papel);
    } else {
        m.insert(papel.to_string(), json!(contas));
    }
    if m.is_empty() {
        obj.remove("contas");
    }
    nucleo::json::gravar(arq, &d).map_err(|e| format!("{}: {e}", arq.display()))
}

/// "527, 528" / "527 528" -> ["527", "528"]
pub fn ler_lista(t: &str) -> Vec<String> {
    t.split([',', ';', ' ', '/'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// Pasta do mês: `{pasta}\AAAA\MM-AAAA`.
pub fn pasta_do_mes(cfg: &Config, comp: &str) -> String {
    let (m, a) = (&comp[..2], &comp[3..]);
    caminho::juntar(&cfg.pasta, &[a, &format!("{m}-{a}")])
}

/// `*` vale qualquer texto; sem diferenciar maiúsculas e acentos.
pub(crate) fn casa_padrao(nome: &str, padrao: &str) -> bool {
    let (n, p) = (
        crate::conciliacao::norm(nome),
        crate::conciliacao::norm(padrao),
    );
    let partes: Vec<&str> = p.split('*').collect();
    let mut resto = n.as_str();
    for (i, parte) in partes.iter().enumerate() {
        if i == 0 {
            if !resto.starts_with(parte) {
                return false;
            }
            resto = &resto[parte.len()..];
        } else if i == partes.len() - 1 {
            return resto.ends_with(parte);
        } else if let Some(k) = resto.find(parte) {
            resto = &resto[k + parte.len()..];
        } else {
            return false;
        }
    }
    resto.is_empty()
}

/// O razão de fornecedores na pasta do mês (e subpastas), pelo primeiro padrão que achar; o mais novo se houver
/// vários.
pub fn achar_razao(cfg: &Config, comp: &str) -> Option<String> {
    let pasta = pasta_do_mes(cfg, comp);
    let mut todos = Vec::new();
    crate::comum::arquivos(Path::new(&pasta), "", &mut todos);
    for padrao in &cfg.arquivo {
        let mut achados: Vec<&(String, String)> = todos
            .iter()
            .filter(|(_, rel)| {
                let nome = caminho::nome(rel);
                !nome.starts_with("~$") && casa_padrao(&nome, padrao)
            })
            .collect();
        achados.sort_by(|a, b| {
            crate::comum::mtime(Path::new(&b.0)).total_cmp(&crate::comum::mtime(Path::new(&a.0)))
        });
        if let Some(a) = achados.first() {
            return Some(a.0.clone());
        }
    }
    None
}

// ---------------------------------------------------------------- contas

fn re(p: &str) -> Regex {
    Regex::new(p).expect("regex da conciliação de fornecedores")
}

/// Código da conta no nome do razão ("527 - ADIANTAMENTO..." -> "527").
pub fn codigo(nome: &str) -> String {
    nome.split_whitespace()
        .next()
        .map(|t| t.trim_end_matches(['-', ':']))
        .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or("")
        .to_string()
}

/// Nome sem o código e sem a classificação ("527 - 1.1.2.01 - ADIANT" -> "ADIANT").
pub fn descricao(nome: &str) -> String {
    let mut ts: Vec<&str> = nome.split_whitespace().collect();
    while ts.first().is_some_and(|t| {
        t.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | ':'))
    }) {
        ts.remove(0);
    }
    let d = ts.join(" ");
    if d.is_empty() {
        nome.trim().to_string()
    } else {
        d
    }
}

/// Mesmo código, sem contar zeros à esquerda.
pub fn mesma_conta(a: &str, b: &str) -> bool {
    let (a, b) = (
        a.trim().trim_start_matches('0'),
        b.trim().trim_start_matches('0'),
    );
    !a.is_empty() && a == b
}

fn na_lista(c: &str, l: &[String]) -> bool {
    l.iter().any(|x| mesma_conta(c, x))
}

/// Nome do fornecedor para juntar contas: sem acento, sem pontuação e sem LTDA/ME/EPP/EIRELI/S.A. no fim.
pub fn chave_nome(nome: &str) -> String {
    const SUFIXOS: &[&str] = &[
        "ltda",
        "ltd",
        "me",
        "epp",
        "eireli",
        "sa",
        "s",
        "a",
        "cia",
        "mei",
        "ss",
        "em",
        "recuperacao",
        "judicial",
    ];
    let n = crate::conciliacao::norm(nome);
    let mut ts: Vec<&str> = n
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    while ts.len() > 1 && ts.last().is_some_and(|t| SUFIXOS.contains(t)) {
        ts.pop();
    }
    ts.join(" ")
}

/// Número da NF no histórico ("PAGTO FULANO NF 1234", "N.F. 55", "NFE 9", "NOTA FISCAL Nº 77").
pub fn nf(historico: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| {
        re(r"\b(?:nfs?-?e?\.?|n\.\s?f\.?|nota fiscal|nota|notas)\s*(?:n[o.º°]?\.?\s*|:\s*)?(\d+)")
    });
    r.captures(&crate::conciliacao::norm(historico))
        .map(|c| c[1].trim_start_matches('0').to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Papel {
    Fornecedor,
    Adiantamento,
    Juros,
    SemNf,
    Ignorada,
}

impl Papel {
    pub fn texto(self) -> &'static str {
        match self {
            Papel::Fornecedor => "Fornecedor",
            Papel::Adiantamento => "Adiantamento",
            Papel::Juros => "Juros",
            Papel::SemNf => "Sem NF",
            Papel::Ignorada => "Fora",
        }
    }
}

pub fn papel_da(cod: &str, p: &Papeis) -> Papel {
    if na_lista(cod, &p.ignorar) {
        Papel::Ignorada
    } else if na_lista(cod, &p.adiantamento) {
        Papel::Adiantamento
    } else if na_lista(cod, &p.juros) {
        Papel::Juros
    } else if na_lista(cod, &p.sem_nf) {
        Papel::SemNf
    } else {
        Papel::Fornecedor
    }
}

// ---------------------------------------------------------------- itens e casamento

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoItem {
    SaldoAnterior,
    Nota,
    Pagamento,
    BaixaAdiantamento,
    Juros,
    Adiantamento,
    Baixa,
}

impl TipoItem {
    pub fn texto(self) -> &'static str {
        match self {
            TipoItem::SaldoAnterior => "Saldo anterior",
            TipoItem::Nota => "Nota",
            TipoItem::Pagamento => "Pagamento",
            TipoItem::BaixaAdiantamento => "Baixa do adiantamento",
            TipoItem::Juros => "Juros / diferença",
            TipoItem::Adiantamento => "Adiantamento",
            TipoItem::Baixa => "Baixa (NF chegou)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Casado {
    Nao,
    PelaNota,
    PeloValor,
    PelaSoma,
    PorOrdem,
}

impl Casado {
    pub fn texto(self) -> &'static str {
        match self {
            Casado::Nao => "",
            Casado::PelaNota => "pela NF",
            Casado::PeloValor => "pelo valor",
            Casado::PelaSoma => "pela soma",
            Casado::PorOrdem => "pela ordem",
        }
    }
}

/// Um lançamento do razão (ou o saldo anterior) dentro de um fornecedor.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub conta: String,
    pub data: NaiveDate,
    /// débito − crédito, como no razão
    pub valor: f64,
    pub historico: String,
    pub doc: String,
    pub cpart: String,
    pub nf: String,
    pub tipo: TipoItem,
    /// do lado que cria o saldo (nota no fornecedor, adiantamento no adiantamento)
    pub divida: bool,
    /// centavos ainda sem par
    pub aberto: i64,
    pub casado: Casado,
    /// itens do outro lado com que casou
    pub pares: Vec<usize>,
}

impl Item {
    pub fn total(&self) -> i64 {
        centavos(self.valor.abs())
    }
    fn inteiro(&self) -> bool {
        self.aberto == self.total() && self.aberto > 0
    }
}

/// Um fornecedor (uma ou mais contas com o mesmo nome) ou uma conta de outro papel.
#[derive(Debug, Clone, PartialEq)]
pub struct Grupo {
    pub nome: String,
    pub contas: Vec<String>,
    pub papel: Papel,
    pub itens: Vec<Item>,
}

impl Grupo {
    /// Saldo do lado normal (fornecedor: credor positivo; adiantamento: devedor positivo), em centavos.
    pub fn saldo(&self) -> i64 {
        let s: i64 = self
            .itens
            .iter()
            .map(|i| if i.divida { i.total() } else { -i.total() })
            .sum();
        s
    }
}

fn consumir(itens: &mut [Item], b: usize, d: usize, como: Casado) -> i64 {
    let q = itens[b].aberto.min(itens[d].aberto);
    if q <= 0 {
        return 0;
    }
    itens[b].aberto -= q;
    itens[d].aberto -= q;
    for (x, y) in [(b, d), (d, b)] {
        if itens[x].casado == Casado::Nao {
            itens[x].casado = como;
        }
        if !itens[x].pares.contains(&y) {
            itens[x].pares.push(y);
        }
    }
    q
}

/// Casa as baixas com as dívidas: NF, valor, soma e ordem.
pub fn casar(itens: &mut [Item], itens_soma: usize) {
    let mut ordem: Vec<usize> = (0..itens.len()).collect();
    ordem.sort_by_key(|&i| (itens[i].data, i));
    let baixas: Vec<usize> = ordem
        .iter()
        .copied()
        .filter(|&i| !itens[i].divida)
        .collect();
    let dividas: Vec<usize> = ordem.iter().copied().filter(|&i| itens[i].divida).collect();

    // 1. pela NF do histórico
    for &b in &baixas {
        if itens[b].nf.is_empty() {
            continue;
        }
        for &d in &dividas {
            if itens[b].aberto == 0 {
                break;
            }
            if itens[d].nf == itens[b].nf && itens[d].aberto > 0 {
                consumir(itens, b, d, Casado::PelaNota);
            }
        }
    }
    // 2. pelo valor: a dívida inteira de mesmo valor mais perto antes; senão a primeira depois
    for &b in &baixas {
        if !itens[b].inteiro() {
            continue;
        }
        let alvo = itens[b].aberto;
        let iguais: Vec<usize> = dividas
            .iter()
            .copied()
            .filter(|&d| itens[d].inteiro() && itens[d].aberto == alvo)
            .collect();
        let antes = iguais
            .iter()
            .copied()
            .rfind(|&d| itens[d].data <= itens[b].data);
        if let Some(d) = antes.or_else(|| iguais.first().copied()) {
            consumir(itens, b, d, Casado::PeloValor);
        }
    }
    // 3. pela soma: um pagamento de várias notas; depois uma nota paga em parcelas
    for (lado, outro) in [(&baixas, &dividas), (&dividas, &baixas)] {
        for &x in lado.iter() {
            if !itens[x].inteiro() {
                continue;
            }
            let folga = itens[x].data + chrono::Duration::days(5);
            let cand: Vec<(usize, i64)> = outro
                .iter()
                .copied()
                .filter(|&y| itens[y].inteiro() && itens[y].aberto < itens[x].aberto)
                .filter(|&y| itens[x].divida || itens[y].data <= folga)
                .map(|y| (y, itens[y].aberto))
                .take(itens_soma)
                .collect();
            if cand.len() < 2 {
                continue;
            }
            if let Some(js) = subconjunto(&cand, itens[x].aberto, 200_000) {
                for y in js {
                    let (b, d) = if itens[x].divida { (y, x) } else { (x, y) };
                    consumir(itens, b, d, Casado::PelaSoma);
                }
            }
        }
    }
    // 4. pela ordem: o que sobrou de cada baixa abate as dívidas mais antigas
    for &b in &baixas {
        for &d in &dividas {
            if itens[b].aberto == 0 {
                break;
            }
            if itens[d].aberto > 0 {
                consumir(itens, b, d, Casado::PorOrdem);
            }
        }
    }
}

// ---------------------------------------------------------------- análise

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel {
    Erro,
    Atencao,
    Info,
}

impl Nivel {
    pub fn texto(self) -> &'static str {
        match self {
            Nivel::Erro => "ERRO",
            Nivel::Atencao => "ATENÇÃO",
            Nivel::Info => "INFO",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tipo {
    Duplicidade,
    SaldoDevedor,
    SemNota,
    DiferencaPequena,
    AdiantamentoAberto,
    BaixaFaltando,
    SaldoInvertido,
    NotaAntiga,
    DuasContas,
    AntesDaNota,
    SemNfDeFornecedor,
}

impl Tipo {
    pub fn texto(self) -> &'static str {
        match self {
            Tipo::Duplicidade => "Pagamento em duplicidade",
            Tipo::SaldoDevedor => "Saldo devedor",
            Tipo::SemNota => "Pagamento sem nota",
            Tipo::DiferencaPequena => "Diferença pequena",
            Tipo::AdiantamentoAberto => "Adiantamento sem baixa",
            Tipo::BaixaFaltando => "Baixa do adiantamento",
            Tipo::SaldoInvertido => "Saldo invertido",
            Tipo::NotaAntiga => "Nota antiga em aberto",
            Tipo::DuasContas => "Duas contas",
            Tipo::AntesDaNota => "Pago antes da NF",
            Tipo::SemNfDeFornecedor => "Sem NF de fornecedor",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Apontamento {
    pub nivel: Nivel,
    pub tipo: Tipo,
    pub grupo: usize,
    pub contas: String,
    pub fornecedor: String,
    pub data: Option<NaiveDate>,
    pub valor: f64,
    pub texto: String,
    pub sugestao: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResumoConta {
    pub codigo: String,
    pub nome: String,
    pub papel: Papel,
    pub grupo: usize,
    /// com sinal: positivo = devedor
    pub saldo_anterior: f64,
    pub debitos: f64,
    pub creditos: f64,
    pub saldo_final: f64,
    pub lancamentos: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resultado {
    pub fim: NaiveDate,
    pub grupos: Vec<Grupo>,
    pub contas: Vec<ResumoConta>,
    pub apontamentos: Vec<Apontamento>,
    pub avisos: Vec<String>,
}

fn data_br(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn reais(c: i64) -> f64 {
    c as f64 / 100.0
}

/// "R$ 1.234,56"
pub fn dinheiro(v: f64) -> String {
    crate::comum::moeda(v)
}

/// "1.234,56 C" / "1.234,56 D" / "0,00"
pub fn saldo_dc(v: f64) -> String {
    let t = crate::conciliacao::brl(v.abs());
    if centavos(v) == 0 {
        "0,00".into()
    } else if v > 0.0 {
        format!("{t} D")
    } else {
        format!("{t} C")
    }
}

fn primeira(l: &[String], padrao: &str) -> String {
    l.first().cloned().unwrap_or_else(|| padrao.to_string())
}

/// Último dia da competência ("MM/AAAA").
pub fn fim_da_competencia(comp: &str) -> Option<NaiveDate> {
    if !crate::comum::comp_valida(comp) {
        return None;
    }
    let m: u32 = comp[..2].parse().ok()?;
    let a: i32 = comp[3..].parse().ok()?;
    NaiveDate::from_ymd_opt(a, m, crate::comum::ultimo_dia(m, a))
}

/// Separa o razão em fornecedores (contas com o mesmo nome juntas) e contas de outros papéis, e cria os itens.
pub fn agrupar(razao: &Razao, cfg: &Config) -> (Vec<Grupo>, Vec<ResumoConta>) {
    let mut grupos: Vec<Grupo> = Vec::new();
    let mut resumos = Vec::new();
    let mut por_nome: HashMap<String, usize> = HashMap::new();
    for c in &razao.contas {
        let cod = codigo(&c.nome);
        let nome = descricao(&c.nome);
        let papel = papel_da(&cod, &cfg.papeis);
        // grupo: fornecedores pelo nome ou pelo "mesmo_fornecedor"; os outros, um por conta
        let chave = if papel == Papel::Fornecedor {
            let forcado = cfg
                .mesmo_fornecedor
                .iter()
                .position(|g| na_lista(&cod, g))
                .map(|k| format!("#{k}"));
            Some(forcado.unwrap_or_else(|| chave_nome(&nome)))
        } else {
            None
        };
        let g = match chave.as_ref().and_then(|k| por_nome.get(k)) {
            Some(&g) => {
                grupos[g].contas.push(cod.clone());
                g
            }
            None => {
                grupos.push(Grupo {
                    nome: nome.clone(),
                    contas: vec![cod.clone()],
                    papel,
                    itens: Vec::new(),
                });
                if let Some(k) = chave {
                    por_nome.insert(k, grupos.len() - 1);
                }
                grupos.len() - 1
            }
        };
        let adiant = papel == Papel::Adiantamento;
        if centavos(c.saldo_anterior) != 0 {
            let inicio = c
                .movs
                .first()
                .map(|m| m.data)
                .and_then(|d| d.with_day(1))
                .map(|d| d.pred_opt().unwrap_or(d))
                .unwrap_or_else(|| NaiveDate::from_ymd_opt(2000, 1, 1).unwrap());
            grupos[g].itens.push(Item {
                conta: cod.clone(),
                data: inicio,
                valor: c.saldo_anterior,
                historico: "Saldo anterior ao período do razão".into(),
                doc: String::new(),
                cpart: String::new(),
                nf: String::new(),
                tipo: TipoItem::SaldoAnterior,
                divida: if adiant {
                    c.saldo_anterior > 0.0
                } else {
                    c.saldo_anterior < 0.0
                },
                aberto: centavos(c.saldo_anterior.abs()),
                casado: Casado::Nao,
                pares: Vec::new(),
            });
        }
        let (mut deb, mut cred) = (0.0, 0.0);
        for m in &c.movs {
            if m.valor > 0.0 {
                deb += m.valor;
            } else {
                cred -= m.valor;
            }
            if centavos(m.valor) == 0 {
                continue;
            }
            let credito = m.valor < 0.0;
            let tipo = if adiant {
                if credito {
                    TipoItem::Baixa
                } else {
                    TipoItem::Adiantamento
                }
            } else if credito {
                if na_lista(&m.cpart, &cfg.papeis.juros) {
                    TipoItem::Juros
                } else {
                    TipoItem::Nota
                }
            } else if na_lista(&m.cpart, &cfg.papeis.adiantamento) {
                TipoItem::BaixaAdiantamento
            } else {
                TipoItem::Pagamento
            };
            grupos[g].itens.push(Item {
                conta: cod.clone(),
                data: m.data,
                valor: m.valor,
                historico: m.historico.clone(),
                doc: m.doc.clone(),
                cpart: m.cpart.clone(),
                nf: nf(&m.historico),
                tipo,
                divida: if adiant { !credito } else { credito },
                aberto: centavos(m.valor.abs()),
                casado: Casado::Nao,
                pares: Vec::new(),
            });
        }
        let saldo_final = round2(c.saldo_anterior + deb - cred);
        resumos.push(ResumoConta {
            codigo: cod,
            nome,
            papel,
            grupo: g,
            saldo_anterior: c.saldo_anterior,
            debitos: round2(deb),
            creditos: round2(cred),
            saldo_final,
            lancamentos: c.movs.len(),
        });
    }
    for g in &mut grupos {
        g.itens.sort_by_key(|i| i.data);
    }
    (grupos, resumos)
}

/// A conferência inteira do razão para a competência (o fim dela conta a idade das notas).
pub fn analisar(razao: &Razao, cfg: &Config, comp: &str) -> Result<Resultado, String> {
    let Some(fim) = fim_da_competencia(comp) else {
        return Err(format!("Competência inválida: {comp} (use MM/AAAA)."));
    };
    if razao.contas.is_empty() {
        return Err("O razão não tem nenhuma conta com lançamento ou saldo.".into());
    }
    let (mut grupos, contas) = agrupar(razao, cfg);
    for g in &mut grupos {
        if matches!(g.papel, Papel::Fornecedor | Papel::Adiantamento) {
            casar(&mut g.itens, cfg.itens_soma);
        }
    }
    let mut avisos = Vec::new();
    let depois = grupos
        .iter()
        .flat_map(|g| &g.itens)
        .filter(|i| i.data > fim)
        .count();
    if depois > 0 {
        avisos.push(format!(
            "{depois} lançamento(s) depois de {}: o razão vai além da competência.",
            data_br(fim)
        ));
    }
    if cfg.papeis.adiantamento.is_empty() {
        avisos.push(
            "Sem a conta de adiantamento a fornecedores no cadastro: os adiantamentos não são conferidos (preencha em Contas da empresa).".into(),
        );
    }
    let mut ap = Vec::new();
    for gi in 0..grupos.len() {
        match grupos[gi].papel {
            Papel::Fornecedor => fornecedor(&grupos, gi, &contas, cfg, fim, &mut ap),
            Papel::Adiantamento => adiantamento(&grupos, gi, cfg, fim, &mut ap),
            Papel::SemNf => sem_nf(&grupos, gi, &mut ap),
            _ => {}
        }
    }
    ap.sort_by(|a, b| {
        (a.nivel, a.tipo, &a.fornecedor, a.data).cmp(&(b.nivel, b.tipo, &b.fornecedor, b.data))
    });
    Ok(Resultado {
        fim,
        grupos,
        contas,
        apontamentos: ap,
        avisos,
    })
}

fn ref_nf(i: &Item) -> String {
    if i.tipo == TipoItem::SaldoAnterior {
        "Saldo anterior".into()
    } else if i.nf.is_empty() {
        format!("Lançamento de {}", data_br(i.data))
    } else {
        format!("NF {} de {}", i.nf, data_br(i.data))
    }
}

fn mes(d: NaiveDate) -> (i32, u32) {
    (d.year(), d.month())
}

fn fornecedor(
    grupos: &[Grupo],
    gi: usize,
    contas: &[ResumoConta],
    cfg: &Config,
    fim: NaiveDate,
    ap: &mut Vec<Apontamento>,
) {
    let g = &grupos[gi];
    let it = &g.itens;
    let conta = g.contas.join(" / ");
    let adiant = primeira(&cfg.papeis.adiantamento, "adiantamento a fornecedores");
    let juros = primeira(&cfg.papeis.juros, "juros");
    let sem_nf = if cfg.papeis.sem_nf.is_empty() {
        "fundo fixo / sem NF".to_string()
    } else {
        cfg.papeis.sem_nf.join(" ou ")
    };
    let novo = |nivel, tipo, data, valor, texto: String, sugestao: String| Apontamento {
        nivel,
        tipo,
        grupo: gi,
        contas: conta.clone(),
        fornecedor: g.nome.clone(),
        data,
        valor,
        texto,
        sugestao,
    };

    // duplicidade pela NF: mais pago que as notas daquela NF
    let mut por_nf: BTreeMap<&str, (i64, i64, usize, Option<NaiveDate>)> = BTreeMap::new();
    for i in it.iter().filter(|i| !i.nf.is_empty()) {
        let e = por_nf.entry(&i.nf).or_insert((0, 0, 0, None));
        if i.divida {
            e.0 += i.total();
        } else if i.tipo == TipoItem::Pagamento {
            e.1 += i.total();
            e.2 += 1;
            e.3 = Some(i.data);
        }
    }
    let mut nfs_duplicadas: Vec<&str> = Vec::new();
    for (n, (notas, pagos, qtd, data)) in &por_nf {
        if *qtd >= 2 && *notas > 0 && *pagos > *notas {
            nfs_duplicadas.push(n);
            ap.push(novo(
                Nivel::Erro,
                Tipo::Duplicidade,
                *data,
                reais(pagos - notas),
                format!(
                    "NF {n} paga mais de uma vez: nota(s) {}, {qtd} pagamentos somando {}.",
                    dinheiro(reais(*notas)),
                    dinheiro(reais(*pagos))
                ),
                "Conferir no banco; se pagou duas vezes, pedir a devolução ou abater da próxima nota.".into(),
            ));
        }
    }
    // duplicidade pelo valor: dois pagamentos iguais e perto, sem duas notas desse valor
    let pagos: Vec<&Item> = it
        .iter()
        .filter(|i| i.tipo == TipoItem::Pagamento && !nfs_duplicadas.contains(&i.nf.as_str()))
        .collect();
    let mut por_valor: BTreeMap<i64, Vec<&Item>> = BTreeMap::new();
    for p in &pagos {
        por_valor.entry(p.total()).or_default().push(p);
    }
    for (v, ps) in &por_valor {
        if ps.len() < 2 {
            continue;
        }
        let notas = it.iter().filter(|i| i.divida && i.total() == *v).count();
        if notas >= ps.len() {
            continue;
        }
        for w in ps.windows(2) {
            let (a, b) = (w[0], w[1]);
            let dias = (b.data - a.data).num_days();
            let nfs_diferentes = !a.nf.is_empty() && !b.nf.is_empty() && a.nf != b.nf;
            // parcelas e pagamentos de várias notas casam inteiros pela NF ou pela soma
            let sobrou =
                |p: &Item| p.aberto > 0 || matches!(p.casado, Casado::Nao | Casado::PorOrdem);
            if dias <= cfg.dias_duplicidade && !nfs_diferentes && (sobrou(a) || sobrou(b)) {
                ap.push(novo(
                    Nivel::Atencao,
                    Tipo::Duplicidade,
                    Some(b.data),
                    reais(*v),
                    format!(
                        "Dois pagamentos de {} ({} e {}) e {} nota(s) desse valor.",
                        dinheiro(reais(*v)),
                        data_br(a.data),
                        data_br(b.data),
                        notas
                    ),
                    "Conferir se o segundo pagamento é de outra nota (lançar a nota) ou se foi pago em duplicidade.".into(),
                ));
            }
        }
    }

    // saldo devedor
    let saldo = g.saldo();
    if saldo < 0 {
        let dev = reais(-saldo);
        let ultima = it
            .iter()
            .filter(|i| !i.divida && i.aberto > 0)
            .map(|i| i.data)
            .max();
        let tem_nota = it.iter().any(|i| i.divida);
        let alvo = g.contas.last().cloned().unwrap_or_default();
        if dev <= cfg.diferenca_pequena + 0.001 {
            ap.push(novo(
                Nivel::Atencao,
                Tipo::DiferencaPequena,
                ultima,
                dev,
                format!("Saldo devedor pequeno de {} (pago a mais).", dinheiro(dev)),
                format!(
                    "Se foi juros ou diferença paga a mais: D {juros} / C {alvo} {}.",
                    crate::conciliacao::brl(dev)
                ),
            ));
        } else if !tem_nota {
            ap.push(novo(
                Nivel::Atencao,
                Tipo::SemNota,
                ultima,
                dev,
                format!(
                    "Pagamento(s) de {} sem nenhuma nota no fornecedor.",
                    dinheiro(dev)
                ),
                format!(
                    "Sem NF: transferir para {sem_nf}. Se a NF vem depois: D {adiant} / C {alvo} agora e, no mês da NF, D {alvo} / C {adiant}."
                ),
            ));
        } else {
            ap.push(novo(
                Nivel::Atencao,
                Tipo::SaldoDevedor,
                ultima,
                dev,
                format!(
                    "Saldo devedor de {}: pagamento a mais, nota não lançada ou pagamento antes da NF lançado direto no fornecedor.",
                    dinheiro(dev)
                ),
                format!(
                    "Lançar a nota que falta; se a NF ainda não chegou: D {adiant} / C {alvo} {} (no mês da NF, D {alvo} / C {adiant}).",
                    crate::conciliacao::brl(dev)
                ),
            ));
        }
    }

    // notas antigas em aberto
    for i in it.iter().filter(|i| i.divida && i.aberto > 0) {
        let dias = (fim - i.data).num_days();
        if dias <= cfg.dias_nota_antiga {
            continue;
        }
        let (texto, sug) = if i.tipo == TipoItem::SaldoAnterior {
            (
                format!(
                    "Saldo anterior de {} ainda sem baixa no período do razão.",
                    dinheiro(reais(i.aberto))
                ),
                "Exportar o razão desde uma data anterior para ver de quais notas é o saldo."
                    .to_string(),
            )
        } else {
            let parte = if i.aberto < i.total() {
                format!(
                    " (resta {} de {})",
                    dinheiro(reais(i.aberto)),
                    dinheiro(reais(i.total()))
                )
            } else {
                String::new()
            };
            (
                format!("{} em aberto há {dias} dias{parte}.", ref_nf(i)),
                "Conferir se foi paga (pagamento lançado em outro fornecedor ou no fundo fixo) ou se a nota é devida.".to_string(),
            )
        };
        ap.push(novo(
            Nivel::Atencao,
            Tipo::NotaAntiga,
            Some(i.data),
            reais(i.aberto),
            texto,
            sug,
        ));
    }

    // pagamento antes da NF, de outro mês, direto no fornecedor
    for b in it.iter().filter(|i| i.tipo == TipoItem::Pagamento) {
        let Some(d) = b
            .pares
            .iter()
            .map(|&k| &it[k])
            .filter(|d| d.tipo == TipoItem::Nota && mes(d.data) > mes(b.data))
            .min_by_key(|d| d.data)
        else {
            continue;
        };
        ap.push(novo(
            Nivel::Info,
            Tipo::AntesDaNota,
            Some(b.data),
            b.valor.abs(),
            format!(
                "Pagamento de {} em {} antes da {} (outro mês), lançado direto no fornecedor.",
                dinheiro(b.valor.abs()),
                data_br(b.data),
                ref_nf(d)
            ),
            format!("O procedimento é D {adiant} / C banco no pagamento e D fornecedor / C {adiant} no mês da NF."),
        ));
    }

    // duas contas analíticas
    if g.contas.len() > 1 {
        let saldos: Vec<(&str, f64)> = g
            .contas
            .iter()
            .filter_map(|c| {
                contas
                    .iter()
                    .find(|r| r.grupo == gi && &r.codigo == c)
                    .map(|r| (c.as_str(), r.saldo_final))
            })
            .collect();
        let texto = saldos
            .iter()
            .map(|(c, s)| format!("{c}: {}", saldo_dc(*s)))
            .collect::<Vec<_>>()
            .join(" · ");
        let devedora = saldos.iter().find(|(_, s)| centavos(*s) > 0);
        let credora = saldos.iter().find(|(_, s)| centavos(*s) < 0);
        match (devedora, credora) {
            (Some((cd, sd)), Some((cc, sc))) => {
                let v = sd.min(-sc);
                ap.push(novo(
                    Nivel::Atencao,
                    Tipo::DuasContas,
                    None,
                    v,
                    format!(
                        "Fornecedor com {} contas, uma devedora e outra credora ({texto}).",
                        g.contas.len()
                    ),
                    format!(
                        "Acertar entre as contas: D {cc} / C {cd} {} e usar uma conta só.",
                        crate::conciliacao::brl(v)
                    ),
                ));
            }
            _ => ap.push(novo(
                Nivel::Info,
                Tipo::DuasContas,
                None,
                0.0,
                format!(
                    "Fornecedor com {} contas analíticas ({texto}).",
                    g.contas.len()
                ),
                "Conferir se é o mesmo fornecedor; se for, transferir o saldo e usar uma conta só."
                    .into(),
            )),
        }
    }
}

fn adiantamento(
    grupos: &[Grupo],
    gi: usize,
    cfg: &Config,
    fim: NaiveDate,
    ap: &mut Vec<Apontamento>,
) {
    let g = &grupos[gi];
    let conta = g.contas.join(" / ");
    let novo = |nivel, tipo, data, valor, texto: String, sugestao: String| Apontamento {
        nivel,
        tipo,
        grupo: gi,
        contas: conta.clone(),
        fornecedor: g.nome.clone(),
        data,
        valor,
        texto,
        sugestao,
    };
    if g.saldo() < 0 {
        let v = reais(-g.saldo());
        ap.push(novo(
            Nivel::Atencao,
            Tipo::SaldoInvertido,
            None,
            v,
            format!(
                "Adiantamento com saldo credor de {}: baixou mais do que foi adiantado.",
                dinheiro(v)
            ),
            "Conferir as baixas (D fornecedor / C adiantamento) do período.".into(),
        ));
    }
    for i in g.itens.iter().filter(|i| i.divida && i.aberto > 0) {
        let dias = (fim - i.data).num_days();
        // nota provável: em aberto num fornecedor, mesmo valor, depois do adiantamento
        let hist = crate::conciliacao::norm(&i.historico);
        let mut provaveis: Vec<(bool, &Grupo, &Item)> = grupos
            .iter()
            .filter(|f| f.papel == Papel::Fornecedor)
            .flat_map(|f| f.itens.iter().map(move |n| (f, n)))
            .filter(|(_, n)| {
                n.tipo == TipoItem::Nota && n.inteiro() && n.aberto == i.aberto && n.data >= i.data
            })
            .map(|(f, n)| {
                let k = chave_nome(&f.nome);
                (k.len() >= 4 && hist.contains(&k), f, n)
            })
            .collect();
        provaveis.sort_by_key(|(nome, _, n)| (!nome, n.data));
        if let Some((_, f, n)) = provaveis.first() {
            ap.push(novo(
                Nivel::Atencao,
                Tipo::BaixaFaltando,
                Some(i.data),
                reais(i.aberto),
                format!(
                    "Adiantamento de {} em {} sem baixa; {} de {} ({}) tem o mesmo valor e está em aberto.",
                    dinheiro(reais(i.aberto)),
                    data_br(i.data),
                    ref_nf(n),
                    f.nome,
                    n.conta
                ),
                format!(
                    "Baixar no mês da NF: D {} / C {} {}.",
                    n.conta,
                    i.conta,
                    crate::conciliacao::brl(reais(i.aberto))
                ),
            ));
        } else if dias > cfg.dias_adiantamento {
            ap.push(novo(
                Nivel::Atencao,
                Tipo::AdiantamentoAberto,
                Some(i.data),
                reais(i.aberto),
                if i.tipo == TipoItem::SaldoAnterior {
                    format!("Saldo anterior de {} do adiantamento sem baixa no período.", dinheiro(reais(i.aberto)))
                } else {
                    format!(
                        "Adiantamento de {} em {} sem baixa há {dias} dias ({}).",
                        dinheiro(reais(i.aberto)),
                        data_br(i.data),
                        i.historico
                    )
                },
                format!(
                    "A NF já chegou? Baixar com D fornecedor / C {} no mês da NF; se não vai ter NF, transferir para {}.",
                    i.conta,
                    if cfg.papeis.sem_nf.is_empty() { "o fundo fixo / sem NF".to_string() } else { cfg.papeis.sem_nf.join(" ou ") }
                ),
            ));
        }
    }
}

fn sem_nf(grupos: &[Grupo], gi: usize, ap: &mut Vec<Apontamento>) {
    let g = &grupos[gi];
    let nomes: Vec<(String, &Grupo)> = grupos
        .iter()
        .filter(|f| {
            f.papel == Papel::Fornecedor && f.itens.iter().any(|i| i.tipo == TipoItem::Nota)
        })
        .map(|f| (chave_nome(&f.nome), f))
        .filter(|(k, _)| k.len() >= 8)
        .collect();
    for i in g.itens.iter().filter(|i| i.valor > 0.0) {
        let h = crate::conciliacao::norm(&i.historico);
        let h: String = h
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if let Some((_, f)) = nomes
            .iter()
            .find(|(k, _)| format!(" {h} ").contains(&format!(" {k} ")))
        {
            ap.push(Apontamento {
                nivel: Nivel::Info,
                tipo: Tipo::SemNfDeFornecedor,
                grupo: gi,
                contas: g.contas.join(" / "),
                fornecedor: g.nome.clone(),
                data: Some(i.data),
                valor: i.valor,
                texto: format!(
                    "Pagamento sem NF de {} em {}, mas {} tem conta própria ({}) com notas.",
                    dinheiro(i.valor),
                    data_br(i.data),
                    f.nome,
                    f.contas.join(" / ")
                ),
                sugestao: "Se a NF chegou, lançar no fornecedor em vez do fundo fixo / sem NF."
                    .into(),
            });
        }
    }
}

// ---------------------------------------------------------------- textos da tela

/// Linha da tabela de apontamentos.
pub fn linha_apontamento(a: &Apontamento) -> [String; 7] {
    [
        a.nivel.texto().into(),
        a.tipo.texto().into(),
        a.fornecedor.clone(),
        a.contas.clone(),
        a.data.map(data_br).unwrap_or_default(),
        if centavos(a.valor) == 0 {
            String::new()
        } else {
            crate::conciliacao::brl(a.valor)
        },
        a.texto.clone(),
    ]
}

/// Linha da tabela de contas.
pub fn linha_conta(r: &ResumoConta, res: &Resultado) -> [String; 8] {
    let n = res
        .apontamentos
        .iter()
        .filter(|a| a.grupo == r.grupo && a.nivel != Nivel::Info)
        .count();
    [
        r.codigo.clone(),
        r.nome.clone(),
        r.papel.texto().into(),
        saldo_dc(r.saldo_anterior),
        crate::conciliacao::brl(r.debitos),
        crate::conciliacao::brl(r.creditos),
        saldo_dc(r.saldo_final),
        if n == 0 { String::new() } else { n.to_string() },
    ]
}

/// Linha dos lançamentos de um grupo (com o casamento).
pub fn linha_item(i: &Item, fim: NaiveDate) -> [String; 8] {
    let situacao = if i.aberto == 0 {
        format!("casado {}", i.casado.texto())
    } else if i.aberto < i.total() {
        format!("resta {}", crate::conciliacao::brl(reais(i.aberto)))
    } else {
        "em aberto".into()
    };
    let dias = if i.aberto > 0 && i.divida {
        (fim - i.data).num_days().max(0).to_string()
    } else {
        String::new()
    };
    [
        data_br(i.data),
        i.conta.clone(),
        i.tipo.texto().into(),
        i.nf.clone(),
        i.historico.clone(),
        saldo_dc(i.valor),
        situacao,
        dias,
    ]
}

/// Itens em aberto (do lado da dívida) de todos os fornecedores e adiantamentos, do mais antigo.
pub fn em_aberto(res: &Resultado) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = res
        .grupos
        .iter()
        .enumerate()
        .filter(|(_, g)| matches!(g.papel, Papel::Fornecedor | Papel::Adiantamento))
        .flat_map(|(gi, g)| {
            g.itens
                .iter()
                .enumerate()
                .filter(|(_, i)| i.aberto > 0)
                .map(move |(k, _)| (gi, k))
        })
        .collect();
    v.sort_by_key(|&(g, k)| (res.grupos[g].itens[k].data, g, k));
    v
}

/// Linha da tabela "Em aberto".
pub fn linha_aberto(res: &Resultado, gi: usize, k: usize) -> [String; 8] {
    let g = &res.grupos[gi];
    let i = &g.itens[k];
    [
        data_br(i.data),
        g.nome.clone(),
        i.conta.clone(),
        i.tipo.texto().into(),
        i.nf.clone(),
        crate::conciliacao::brl(reais(i.aberto)),
        (res.fim - i.data).num_days().max(0).to_string(),
        i.historico.clone(),
    ]
}

/// "N apontamentos (E erros, A atenções) · F fornecedores · saldo devedor em D"
pub fn resumo(res: &Resultado) -> String {
    let n = |nv| res.apontamentos.iter().filter(|a| a.nivel == nv).count();
    let forn = res
        .grupos
        .iter()
        .filter(|g| g.papel == Papel::Fornecedor)
        .count();
    let dev = res
        .grupos
        .iter()
        .filter(|g| g.papel == Papel::Fornecedor && g.saldo() < 0)
        .count();
    if n(Nivel::Erro) + n(Nivel::Atencao) == 0 {
        format!("Tudo certo: {forn} fornecedor(es) sem apontamento.")
    } else {
        format!(
            "{} erro(s) · {} atenção · {} informação · {forn} fornecedor(es), {dev} com saldo devedor",
            n(Nivel::Erro),
            n(Nivel::Atencao),
            n(Nivel::Info)
        )
    }
}

/// O CSV exportado: apontamentos, depois as contas.
pub fn linhas_csv(res: &Resultado, empresa: &str, comp: &str) -> Vec<Vec<String>> {
    let mut l = vec![
        vec![format!("Conciliação de fornecedores - {empresa} - {comp}")],
        vec![],
        [
            "Nível",
            "Tipo",
            "Fornecedor",
            "Conta",
            "Data",
            "Valor",
            "Apontamento",
            "Sugestão",
        ]
        .map(String::from)
        .to_vec(),
    ];
    for a in &res.apontamentos {
        let mut v = linha_apontamento(a).to_vec();
        v.push(a.sugestao.clone());
        l.push(v);
    }
    l.push(vec![]);
    l.push(
        [
            "Conta",
            "Nome",
            "Papel",
            "Saldo anterior",
            "Débitos",
            "Créditos",
            "Saldo final",
            "Apontamentos",
        ]
        .map(String::from)
        .to_vec(),
    );
    for r in &res.contas {
        l.push(linha_conta(r, res).to_vec());
    }
    l
}

/// O que o histórico guarda da competência (o "feito" do Mês).
pub fn registro_historico(res: &Resultado, razao: &str, agora: &str) -> Value {
    let n = |nv| res.apontamentos.iter().filter(|a| a.nivel == nv).count();
    let mut m = Map::new();
    m.insert("razao".into(), json!(caminho::normal(razao)));
    m.insert("contas".into(), json!(res.contas.len()));
    m.insert("erros".into(), json!(n(Nivel::Erro)));
    m.insert("atencao".into(), json!(n(Nivel::Atencao)));
    m.insert("em".into(), json!(agora));
    Value::Object(m)
}

pub fn gravar_historico(arq: &Path, hist: &Value) -> Result<(), String> {
    nucleo::json::gravar(arq, hist).map_err(|e| format!("{}: {e}", arq.display()))
}
