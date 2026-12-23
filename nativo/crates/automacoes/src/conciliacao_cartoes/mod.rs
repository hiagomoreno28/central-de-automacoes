//! Vendas em cartão × recebimento no banco. Lê o relatório de vendas/recebimentos em
//! cartão do mês (o do sistema da loja, ex.: "Contas a Receber Baixadas" do RP One, ou o da adquirente: Stone,
//! ZOOP, Cielo...) e os extratos dos bancos da empresa (os mesmos arquivos e o mesmo leitor da Conciliação
//! Bancária) e confere, bandeira por bandeira e dia a dia, se o líquido que o relatório diz que caiu no banco
//! caiu mesmo:
//! - dia que bate;
//! - data trocada (a diferença volta em poucos dias);
//! - diferença no dia (estorno, chargeback, taxa diferente, venda baixada sem crédito);
//! - só no relatório (baixa sem crédito no banco) e só no banco (crédito de cartão sem baixa).
//!
//! Com o razão do mês na pasta (o mesmo da Conciliação Bancária em lote), aponta também as contas de cartão a
//! receber do Domínio com saldo parado (ex.: ZOOP sem movimento), que é o que sobra no balancete quando a baixa
//! do recebimento não foi lançada.
//!
//! Os modelos de leitura dos relatórios e os grupos de bandeiras ficam em `cadastro/geral/conciliacao_cartoes.json`
//! (dados, não código): adquirente nova ou bandeira nova vale sem gerar o programa. Só existe em Rust: os testes
//! ficam em `testes.rs`.

pub mod tela;
#[cfg(test)]
mod testes;

use crate::caminho;
use crate::comum::round2;
use crate::conciliacao::{centavos, norm, so_digitos, Celula, Extrato, Razao};
use chrono::NaiveDate;
use nucleo::cadastro::{self, Cadastro};
use nucleo::py::texto_ou_vazio;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const AUTOMACAO: &str = "conciliacao_cartoes";
pub const HISTORICO: &str = "conciliacao_cartoes_historico.json";

/// Campos que um modelo de relatório pode ler.
pub const CAMPOS: [&str; 6] = ["data", "bandeira", "bruto", "taxa", "liquido", "conta"];

// ---------------------------------------------------------------- cadastro

/// Como ler um relatório: textos antes do cabeçalho e os títulos aceitos para cada campo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Modelo {
    pub id: String,
    pub nome: String,
    pub assinatura: Vec<String>,
    pub colunas: BTreeMap<String, Vec<String>>,
}

/// Bandeiras do relatório que caem juntas num histórico do extrato.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Grupo {
    pub id: String,
    pub nome: String,
    pub relatorio: Vec<String>,
    pub extrato: Vec<String>,
}

/// Um banco do `bancos.json` da empresa.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BancoCfg {
    pub nome: String,
    pub conta: String,
    /// padrão do extrato na pasta do mês (o mesmo da Conciliação Bancária)
    pub arquivo: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Config {
    pub empresa: String,
    pub pasta: String,
    pub arquivo: Vec<String>,
    pub modelos: Vec<Modelo>,
    pub grupos: Vec<Grupo>,
    pub bancos: Vec<BancoCfg>,
    pub dias_troca: i64,
    pub contas_razao: Vec<String>,
    pub nomes_razao: Vec<String>,
}

fn lista(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| texto_ou_vazio(Some(x)).trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        _ => Vec::new(),
    }
}

fn normas(l: Vec<String>) -> Vec<String> {
    l.iter().map(|s| norm(s)).collect()
}

/// As regras já juntadas (geral → perfil → empresa) no formato da automação.
pub fn config_de(r: &Value) -> Config {
    let objetos = |k: &str| {
        r.get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let modelos = objetos("modelos")
        .iter()
        .filter(|m| m.is_object())
        .map(|m| Modelo {
            id: texto_ou_vazio(m.get("id")),
            nome: texto_ou_vazio(m.get("nome")),
            assinatura: normas(lista(m.get("assinatura"))),
            colunas: CAMPOS
                .iter()
                .map(|c| {
                    (
                        c.to_string(),
                        normas(lista(m.get("colunas").and_then(|x| x.get(*c)))),
                    )
                })
                .filter(|(_, l)| !l.is_empty())
                .collect(),
        })
        .collect();
    let grupos = objetos("grupos")
        .iter()
        .filter(|g| g.is_object())
        .map(|g| {
            let id = texto_ou_vazio(g.get("id"));
            let nome = texto_ou_vazio(g.get("nome"));
            Grupo {
                nome: if nome.is_empty() { id.clone() } else { nome },
                id,
                relatorio: normas(lista(g.get("relatorio"))),
                extrato: normas(lista(g.get("extrato"))),
            }
        })
        .collect();
    Config {
        arquivo: lista(r.get("arquivo")),
        modelos,
        grupos,
        dias_troca: r.get("dias_troca").and_then(Value::as_i64).unwrap_or(3),
        contas_razao: lista(r.get("contas_razao")),
        nomes_razao: normas(lista(r.get("nomes_razao"))),
        ..Config::default()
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
            "Vendas em cartão × banco não está ligada no cadastro da {}.",
            emp.nome
        ));
    }
    let r = cad.regras(emp, AUTOMACAO).map_err(|e| e.to_string())?;
    let bancos = cadastro::bancos(emp)
        .map_err(|e| e.to_string())?
        .iter()
        .map(|b| BancoCfg {
            nome: format!(
                "{} {}",
                texto_ou_vazio(b.get("banco")),
                texto_ou_vazio(b.get("conta"))
            )
            .trim()
            .to_string(),
            conta: texto_ou_vazio(b.get("conta")),
            arquivo: texto_ou_vazio(b.get("arquivo")),
        })
        .collect();
    Ok(Config {
        empresa: emp.nome.clone(),
        pasta: emp.pasta.clone(),
        bancos,
        ..config_de(&r)
    })
}

/// Pasta do mês: `{pasta}\AAAA\MM-AAAA`.
pub fn pasta_do_mes(cfg: &Config, comp: &str) -> String {
    let (m, a) = (&comp[..2], &comp[3..]);
    caminho::juntar(&cfg.pasta, &[a, &format!("{m}-{a}")])
}

/// `*` vale qualquer texto; sem diferenciar maiúsculas e acentos.
pub fn casa_padrao(nome: &str, padrao: &str) -> bool {
    let (n, p) = (norm(nome), norm(padrao));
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

fn planilha_ou_csv(nome: &str) -> bool {
    let n = nome.to_lowercase();
    n.ends_with(".xls") || n.ends_with(".xlsx") || n.ends_with(".csv")
}

/// Os relatórios de cartão na pasta do mês (e subpastas): todos os que casam com algum padrão, em ordem.
pub fn achar_relatorios(cfg: &Config, comp: &str) -> Vec<String> {
    let pasta = pasta_do_mes(cfg, comp);
    let mut todos = Vec::new();
    crate::comum::arquivos(Path::new(&pasta), "", &mut todos);
    let mut achados: Vec<String> = todos
        .into_iter()
        .filter(|(_, rel)| {
            let nome = caminho::nome(rel);
            !nome.starts_with("~$")
                && planilha_ou_csv(&nome)
                && cfg.arquivo.iter().any(|p| casa_padrao(&nome, p))
        })
        .map(|(p, _)| p)
        .collect();
    achados.sort();
    achados.dedup();
    achados
}

// ---------------------------------------------------------------- relatório

/// Uma linha do relatório: o que a venda (ou a parcela) deixou no banco.
#[derive(Debug, Clone, PartialEq)]
pub struct Venda {
    /// dia do crédito no banco (baixa / pagamento)
    pub data: NaiveDate,
    pub bandeira: String,
    pub bruto: f64,
    pub taxa: f64,
    pub liquido: f64,
    /// conta de destino, como está no relatório (vazia se o relatório não tem)
    pub conta: String,
}

/// Um relatório lido.
#[derive(Debug, Clone, PartialEq)]
pub struct Relatorio {
    pub arquivo: String,
    pub modelo: String,
    pub vendas: Vec<Venda>,
}

/// As linhas de um CSV (`;` ou `,`, o que aparecer mais no cabeçalho), como células de texto.
pub fn ler_csv(p: &str) -> Result<Vec<Vec<Celula>>, String> {
    let bytes = std::fs::read(p).map_err(|e| format!("Não consegui ler {p}: {e}"))?;
    let texto =
        crate::rj::decodificar(&bytes).ok_or_else(|| format!("Não consegui ler o texto de {p}"))?;
    let primeira = texto.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let sep = if primeira.matches(',').count() > primeira.matches(';').count() {
        ','
    } else {
        ';'
    };
    Ok(crate::rj::registros_csv_com(&texto, sep)
        .into_iter()
        .map(|r| r.into_iter().map(Celula::Texto).collect())
        .collect())
}

/// Planilha (`.xls`/`.xlsx`, 1ª aba) ou CSV.
pub fn ler_arquivo(p: &str) -> Result<Vec<Vec<Celula>>, String> {
    if p.to_lowercase().ends_with(".csv") {
        ler_csv(p)
    } else {
        crate::conciliacao::ler_planilha(p).map_err(|e| e.0)
    }
}

/// Número da célula: número, "1.234,56", "R$ 1.234,56" ou "1234.56".
fn numero(c: &Celula) -> Option<f64> {
    match c {
        Celula::Int(i) => Some(*i as f64),
        Celula::Num(f) => Some(*f),
        Celula::Texto(t) => {
            let mut s: String = t
                .trim()
                .trim_start_matches("R$")
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            if s.is_empty() {
                return None;
            }
            let negativo = s.starts_with('-') || (s.starts_with('(') && s.ends_with(')'));
            s = s.trim_matches(['-', '(', ')']).to_string();
            if s.contains(',') {
                s = s.replace('.', "").replace(',', ".");
            }
            let v: f64 = s.parse().ok()?;
            Some(if negativo { -v } else { v })
        }
        _ => None,
    }
}

/// Data da célula: data, "dd/mm/aaaa", "dd/mm/aa" ou "aaaa-mm-dd" (com ou sem hora depois).
fn data(c: &Celula) -> Option<NaiveDate> {
    match c {
        Celula::Data(d) => Some(*d),
        Celula::Texto(t) => {
            let t = t.split_whitespace().next()?;
            for f in ["%d/%m/%Y", "%d/%m/%y", "%Y-%m-%d"] {
                if let Ok(d) = NaiveDate::parse_from_str(t, f) {
                    return Some(d);
                }
            }
            None
        }
        _ => None,
    }
}

/// (linha do cabeçalho, coluna de cada campo) do modelo, procurando nas primeiras linhas.
fn cabecalho_do_modelo(
    linhas: &[Vec<Celula>],
    m: &Modelo,
) -> Option<(usize, BTreeMap<String, usize>)> {
    let mut visto = String::new();
    for (i, l) in linhas.iter().enumerate().take(60) {
        let titulos: Vec<String> = l.iter().map(|c| norm(&c.texto())).collect();
        let mut cols = BTreeMap::new();
        for (campo, nomes) in &m.colunas {
            // o primeiro título aceito que existir; na linha, a primeira coluna com ele
            if let Some(k) = nomes
                .iter()
                .find_map(|n| titulos.iter().position(|t| t == n))
            {
                cols.insert(campo.clone(), k);
            }
        }
        let assinou = m.assinatura.iter().all(|a| visto.contains(a.as_str()));
        let tem = |c: &str| cols.contains_key(c);
        if assinou && tem("data") && tem("bandeira") && (tem("liquido") || tem("bruto")) {
            return Some((i, cols));
        }
        visto.push_str(&titulos.join(" "));
        visto.push(' ');
    }
    None
}

/// As vendas de um relatório, pelo primeiro modelo que reconhecer o cabeçalho. Linhas sem data ou sem valor
/// (subtotais, rodapé) ficam de fora.
pub fn ler_relatorio(
    linhas: &[Vec<Celula>],
    modelos: &[Modelo],
) -> Result<(String, Vec<Venda>), String> {
    let Some((m, cab, cols)) = modelos
        .iter()
        .find_map(|m| cabecalho_do_modelo(linhas, m).map(|(i, c)| (m, i, c)))
    else {
        return Err(format!(
            "Não reconheci o relatório (nenhum modelo de cadastro/geral/{AUTOMACAO}.json casou: {}).",
            modelos
                .iter()
                .map(|m| m.nome.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        ));
    };
    let pega = |l: &[Celula], c: &str| cols.get(c).and_then(|k| l.get(*k)).cloned();
    let mut vendas = Vec::new();
    for l in &linhas[cab + 1..] {
        let Some(d) = pega(l, "data").and_then(|c| data(&c)) else {
            continue;
        };
        let bandeira = pega(l, "bandeira").map_or(String::new(), |c| c.texto().trim().to_string());
        if bandeira.is_empty() {
            continue;
        }
        let bruto = pega(l, "bruto").and_then(|c| numero(&c));
        let taxa = pega(l, "taxa").and_then(|c| numero(&c)).map(f64::abs);
        let liquido = pega(l, "liquido").and_then(|c| numero(&c));
        let (bruto, taxa, liquido) = match (bruto, taxa, liquido) {
            (Some(b), Some(t), Some(q)) => (b, t, q),
            (Some(b), Some(t), None) => (b, t, round2(b - t)),
            (Some(b), None, Some(q)) => (b, round2(b - q), q),
            (None, t, Some(q)) => (round2(q + t.unwrap_or(0.0)), t.unwrap_or(0.0), q),
            (Some(b), None, None) => (b, 0.0, b),
            (None, _, None) => continue,
        };
        vendas.push(Venda {
            data: d,
            bandeira,
            bruto,
            taxa,
            liquido,
            conta: pega(l, "conta").map_or(String::new(), |c| c.texto().trim().to_string()),
        });
    }
    Ok((m.nome.clone(), vendas))
}

/// O grupo da bandeira do relatório (nome igual, sem acento).
pub fn grupo_da_bandeira(bandeira: &str, grupos: &[Grupo]) -> Option<usize> {
    let b = norm(bandeira);
    grupos.iter().position(|g| g.relatorio.contains(&b))
}

/// O grupo do histórico do extrato: o começo mais comprido que casar.
pub fn grupo_do_historico(historico: &str, grupos: &[Grupo]) -> Option<usize> {
    let h = norm(historico);
    grupos
        .iter()
        .enumerate()
        .flat_map(|(i, g)| g.extrato.iter().map(move |e| (i, e)))
        .filter(|(_, e)| !e.is_empty() && h.starts_with(e.as_str()))
        .max_by_key(|(_, e)| e.len())
        .map(|(i, _)| i)
}

/// O banco (posição em `bancos`) da conta de destino do relatório, pelo número da conta.
pub fn banco_da_conta(conta: &str, bancos: &[BancoCfg]) -> Option<usize> {
    let d = so_digitos(conta);
    if d.is_empty() {
        return None;
    }
    bancos.iter().position(|b| {
        let n = so_digitos(&b.conta);
        !n.is_empty() && d.contains(&n)
    })
}

// ---------------------------------------------------------------- conferência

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

#[derive(Debug, Clone, PartialEq)]
pub enum Situacao {
    Bate,
    /// a diferença volta neste outro dia
    DataTrocada(NaiveDate),
    Diferenca,
    SoRelatorio,
    SoBanco,
}

impl Situacao {
    pub fn texto(&self) -> String {
        match self {
            Situacao::Bate => "Bate".into(),
            Situacao::DataTrocada(d) => format!("Data trocada (volta em {})", d.format("%d/%m")),
            Situacao::Diferenca => "Diferença".into(),
            Situacao::SoRelatorio => "Sem crédito no banco".into(),
            Situacao::SoBanco => "Crédito sem baixa no relatório".into(),
        }
    }
}

/// Um dia de um grupo: o líquido do relatório e os créditos do banco.
#[derive(Debug, Clone, PartialEq)]
pub struct Dia {
    pub grupo: usize,
    pub data: NaiveDate,
    pub relatorio: f64,
    pub banco: f64,
    pub vendas: usize,
    pub creditos: usize,
    pub situacao: Situacao,
}

impl Dia {
    pub fn dif(&self) -> f64 {
        round2(self.banco - self.relatorio)
    }
}

/// O mês de um grupo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResumoGrupo {
    pub nome: String,
    pub vendas: usize,
    pub bruto: f64,
    pub taxa: f64,
    pub liquido: f64,
    pub banco: f64,
    pub dias: usize,
    pub dias_div: usize,
}

impl ResumoGrupo {
    pub fn dif(&self) -> f64 {
        round2(self.banco - self.liquido)
    }
}

/// Bandeiras e baixas que ficaram fora da conferência (com o motivo).
#[derive(Debug, Clone, PartialEq)]
pub struct Fora {
    pub bandeira: String,
    pub motivo: String,
    pub vendas: usize,
    pub bruto: f64,
    pub liquido: f64,
}

/// Uma conta de cartão a receber no razão do Domínio.
#[derive(Debug, Clone, PartialEq)]
pub struct ContaCartao {
    pub conta: String,
    pub nome: String,
    pub saldo_anterior: f64,
    pub debitos: f64,
    pub creditos: f64,
    pub saldo_final: f64,
    pub nivel: Option<Nivel>,
    pub situacao: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Apontamento {
    pub nivel: Nivel,
    pub tipo: String,
    pub onde: String,
    pub data: Option<NaiveDate>,
    pub valor: f64,
    pub texto: String,
}

/// Um extrato lido (ou o motivo de não ter).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtratoBanco {
    pub banco: BancoCfg,
    pub arquivos: Vec<String>,
    pub extrato: Result<Extrato, String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Resultado {
    pub relatorios: Vec<(String, String, usize)>,
    pub bancos: Vec<(String, String)>,
    pub dias: Vec<Dia>,
    pub grupos: Vec<ResumoGrupo>,
    pub fora: Vec<Fora>,
    pub contas: Vec<ContaCartao>,
    pub apontamentos: Vec<Apontamento>,
    pub avisos: Vec<String>,
}

impl Resultado {
    pub fn conta(&self, n: Nivel) -> usize {
        self.apontamentos.iter().filter(|a| a.nivel == n).count()
    }
}

fn data_br(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn dinheiro(v: f64) -> String {
    crate::conciliacao::brl(v)
}

/// Primeiro e último dia da competência "MM/AAAA".
pub fn periodo(comp: &str) -> Option<(NaiveDate, NaiveDate)> {
    let fim = crate::conciliacao::lote::fim_do_mes(comp)?;
    let m: u32 = comp.get(..2)?.parse().ok()?;
    let a: i32 = comp.get(3..)?.parse().ok()?;
    Some((NaiveDate::from_ymd_opt(a, m, 1)?, fim))
}

/// Confere os relatórios lidos com os extratos dos bancos (e, com o razão, as contas de cartão).
pub fn analisar(
    cfg: &Config,
    comp: &str,
    relatorios: &[Relatorio],
    extratos: &[ExtratoBanco],
    razao: Option<&Razao>,
) -> Result<Resultado, String> {
    let Some((ini, fim)) = periodo(comp) else {
        return Err(format!("Competência inválida: {comp} (use MM/AAAA)."));
    };
    let no_mes = |d: NaiveDate| d >= ini && d <= fim;
    let mut res = Resultado::default();
    let ng = cfg.grupos.len();
    // os bancos que têm extrato
    let lidos: Vec<usize> = extratos
        .iter()
        .enumerate()
        .filter(|(_, e)| e.extrato.is_ok())
        .map(|(i, _)| i)
        .collect();
    for e in extratos {
        res.bancos.push((
            e.banco.nome.clone(),
            match &e.extrato {
                Ok(x) => format!("{} lançamento(s)", x.movs.len()),
                Err(m) => m.clone(),
            },
        ));
        if let Err(m) = &e.extrato {
            res.avisos.push(format!("{}: {m}", e.banco.nome));
        }
    }

    // relatório: por (grupo, dia)
    let mut rel: BTreeMap<(usize, NaiveDate), (i64, usize)> = BTreeMap::new();
    let mut fora: BTreeMap<(String, String), Fora> = BTreeMap::new();
    let mut resumo: Vec<ResumoGrupo> = cfg
        .grupos
        .iter()
        .map(|g| ResumoGrupo {
            nome: g.nome.clone(),
            ..Default::default()
        })
        .collect();
    let mut fora_do_mes = 0;
    for r in relatorios {
        res.relatorios
            .push((r.arquivo.clone(), r.modelo.clone(), r.vendas.len()));
        for v in &r.vendas {
            if !no_mes(v.data) {
                fora_do_mes += 1;
                continue;
            }
            let mut sai = |motivo: &str| {
                let f = fora
                    .entry((v.bandeira.clone(), motivo.to_string()))
                    .or_insert_with(|| Fora {
                        bandeira: v.bandeira.clone(),
                        motivo: motivo.to_string(),
                        vendas: 0,
                        bruto: 0.0,
                        liquido: 0.0,
                    });
                f.vendas += 1;
                f.bruto += v.bruto;
                f.liquido += v.liquido;
            };
            let Some(g) = grupo_da_bandeira(&v.bandeira, &cfg.grupos) else {
                sai("bandeira fora dos grupos");
                continue;
            };
            if !v.conta.is_empty() {
                match banco_da_conta(&v.conta, &cfg.bancos) {
                    None => {
                        sai(&format!("baixada em {}", v.conta));
                        continue;
                    }
                    Some(b) if !extratos.iter().any(|e| e.banco == cfg.bancos[b]) => {
                        sai(&format!("{}: sem extrato", cfg.bancos[b].nome));
                        continue;
                    }
                    Some(b) if !lidos.iter().any(|i| extratos[*i].banco == cfg.bancos[b]) => {
                        sai(&format!("{}: extrato não lido", cfg.bancos[b].nome));
                        continue;
                    }
                    _ => {}
                }
            }
            let e = rel.entry((g, v.data)).or_insert((0, 0));
            e.0 += centavos(v.liquido);
            e.1 += 1;
            let s = &mut resumo[g];
            s.vendas += 1;
            s.bruto += v.bruto;
            s.taxa += v.taxa;
            s.liquido += v.liquido;
        }
    }
    if fora_do_mes > 0 {
        res.avisos.push(format!(
            "{fora_do_mes} linha(s) do relatório com data fora de {comp} ficaram de fora."
        ));
    }

    // banco: créditos de cartão por (grupo, dia)
    let mut ban: BTreeMap<(usize, NaiveDate), (i64, usize)> = BTreeMap::new();
    for i in &lidos {
        let Ok(x) = &extratos[*i].extrato else {
            continue;
        };
        for m in x.movs.iter().filter(|m| m.valor > 0.0 && no_mes(m.data)) {
            if let Some(g) = grupo_do_historico(&m.historico, &cfg.grupos) {
                let e = ban.entry((g, m.data)).or_insert((0, 0));
                e.0 += centavos(m.valor);
                e.1 += 1;
                resumo[g].banco += m.valor;
            }
        }
    }

    // dia a dia
    let chaves: BTreeSet<(usize, NaiveDate)> = rel.keys().chain(ban.keys()).copied().collect();
    let mut dias: Vec<Dia> = chaves
        .iter()
        .map(|k| {
            let (r, nv) = rel.get(k).copied().unwrap_or((0, 0));
            let (b, nc) = ban.get(k).copied().unwrap_or((0, 0));
            let situacao = if r == b {
                Situacao::Bate
            } else if nc == 0 {
                Situacao::SoRelatorio
            } else if nv == 0 {
                Situacao::SoBanco
            } else {
                Situacao::Diferenca
            };
            Dia {
                grupo: k.0,
                data: k.1,
                relatorio: r as f64 / 100.0,
                banco: b as f64 / 100.0,
                vendas: nv,
                creditos: nc,
                situacao,
            }
        })
        .collect();
    // data trocada: a diferença de um dia volta (com o sinal trocado) noutro dia perto, no mesmo grupo
    let cent = |d: &Dia| centavos(d.banco) - centavos(d.relatorio);
    for i in 0..dias.len() {
        if dias[i].situacao == Situacao::Bate
            || matches!(dias[i].situacao, Situacao::DataTrocada(_))
        {
            continue;
        }
        let par = (0..dias.len()).find(|&j| {
            j != i
                && dias[j].grupo == dias[i].grupo
                && !matches!(dias[j].situacao, Situacao::Bate | Situacao::DataTrocada(_))
                && (dias[j].data - dias[i].data).num_days().abs() <= cfg.dias_troca
                && cent(&dias[j]) == -cent(&dias[i])
        });
        if let Some(j) = par {
            let (di, dj) = (dias[i].data, dias[j].data);
            dias[i].situacao = Situacao::DataTrocada(dj);
            dias[j].situacao = Situacao::DataTrocada(di);
        }
    }
    for d in &dias {
        let s = &mut resumo[d.grupo];
        s.dias += 1;
        if d.situacao != Situacao::Bate {
            s.dias_div += 1;
        }
        let onde = cfg.grupos[d.grupo].nome.clone();
        let (nivel, tipo, texto) = match &d.situacao {
            Situacao::Bate => continue,
            Situacao::DataTrocada(outro) => (
                Nivel::Atencao,
                "Data trocada",
                format!(
                    "O relatório e o banco diferem em {} neste dia e o contrário em {}: a baixa foi lançada com a data trocada (conferir o dia do crédito).",
                    dinheiro(d.dif()),
                    data_br(*outro)
                ),
            ),
            Situacao::Diferenca => (
                Nivel::Erro,
                "Diferença no dia",
                format!(
                    "Relatório {} ({} venda(s)) e banco {} ({} crédito(s)): diferença de {}. Ver estorno, cancelamento, chargeback ou taxa diferente da cadastrada.",
                    dinheiro(d.relatorio),
                    d.vendas,
                    dinheiro(d.banco),
                    d.creditos,
                    dinheiro(d.dif())
                ),
            ),
            Situacao::SoRelatorio => (
                Nivel::Erro,
                "Sem crédito no banco",
                format!(
                    "O relatório baixou {} ({} venda(s)) e não caiu nenhum crédito desta bandeira no banco neste dia.",
                    dinheiro(d.relatorio),
                    d.vendas
                ),
            ),
            Situacao::SoBanco => (
                Nivel::Atencao,
                "Crédito sem baixa",
                format!(
                    "Caiu {} ({} crédito(s)) no banco e o relatório não baixou nada desta bandeira neste dia (venda de outro mês, antecipação ou baixa que falta).",
                    dinheiro(d.banco),
                    d.creditos
                ),
            ),
        };
        res.apontamentos.push(Apontamento {
            nivel,
            tipo: tipo.into(),
            onde,
            data: Some(d.data),
            valor: d.dif(),
            texto,
        });
    }
    for s in &mut resumo {
        s.bruto = round2(s.bruto);
        s.taxa = round2(s.taxa);
        s.liquido = round2(s.liquido);
        s.banco = round2(s.banco);
    }
    res.grupos = resumo.into_iter().filter(|s| s.dias > 0).collect();
    res.dias = dias;
    res.fora = fora
        .into_values()
        .map(|mut f| {
            f.bruto = round2(f.bruto);
            f.liquido = round2(f.liquido);
            f
        })
        .collect();
    res.fora.sort_by(|a, b| {
        b.liquido
            .total_cmp(&a.liquido)
            .then(a.bandeira.cmp(&b.bandeira))
    });
    if relatorios.iter().all(|r| r.vendas.is_empty()) && !relatorios.is_empty() {
        res.avisos
            .push("O relatório não tem nenhuma linha com data e valor.".into());
    }
    if ng == 0 {
        res.avisos.push(format!(
            "Nenhum grupo de bandeiras em cadastro/geral/{AUTOMACAO}.json."
        ));
    }
    if let Some(rz) = razao {
        contas_do_razao(cfg, rz, &mut res);
    }
    res.apontamentos
        .sort_by(|a, b| a.nivel.cmp(&b.nivel).then(a.data.cmp(&b.data)));
    Ok(res)
}

/// A conta do razão é de cartão a receber: código listado na empresa ou trecho do nome no geral.
pub fn e_conta_de_cartao(nome: &str, cfg: &Config) -> bool {
    let cod = crate::conciliacao_fornecedores::codigo(nome);
    if !cod.is_empty() && cfg.contas_razao.contains(&cod) {
        return true;
    }
    let n = norm(&crate::conciliacao_fornecedores::descricao(nome));
    cfg.nomes_razao.iter().any(|t| n.contains(t.as_str()))
}

fn contas_do_razao(cfg: &Config, rz: &Razao, res: &mut Resultado) {
    for c in rz.contas.iter().filter(|c| e_conta_de_cartao(&c.nome, cfg)) {
        let deb: f64 = c
            .movs
            .iter()
            .filter(|m| m.valor > 0.0)
            .map(|m| m.valor)
            .sum();
        let cred: f64 = -c
            .movs
            .iter()
            .filter(|m| m.valor < 0.0)
            .map(|m| m.valor)
            .sum::<f64>();
        let saldo = round2(c.saldo_anterior + deb - cred);
        let (nivel, situacao, texto) = if centavos(saldo) == 0 {
            (None, "Zerada".to_string(), None)
        } else if c.movs.is_empty() {
            (
                Some(Nivel::Atencao),
                "Saldo parado".to_string(),
                Some(format!(
                    "Saldo de {} sem nenhum movimento no mês: recebimento sem baixa lançada ou taxa da adquirente que não foi para a despesa. Conferir no relatório da adquirente e lançar a baixa (D banco / D despesa com taxa / C esta conta).",
                    dinheiro(saldo)
                )),
            )
        } else if saldo < 0.0 {
            (
                Some(Nivel::Erro),
                "Saldo credor".to_string(),
                Some(format!(
                    "Saldo credor de {}: recebeu mais do que vendeu nesta conta (baixa em duplicidade ou venda lançada em outra bandeira).",
                    dinheiro(-saldo)
                )),
            )
        } else if cred == 0.0 {
            (
                Some(Nivel::Atencao),
                "Sem baixa no mês".to_string(),
                Some(format!(
                    "Teve vendas ({}) e nenhuma baixa no mês: os recebimentos desta conta não estão sendo lançados.",
                    dinheiro(deb)
                )),
            )
        } else {
            (Some(Nivel::Info), "A receber".to_string(), None)
        };
        let conta = crate::conciliacao_fornecedores::codigo(&c.nome);
        let nome = crate::conciliacao_fornecedores::descricao(&c.nome);
        if let (Some(n), Some(t)) = (nivel, texto) {
            res.apontamentos.push(Apontamento {
                nivel: n,
                tipo: situacao.clone(),
                onde: format!("{conta} {nome}").trim().to_string(),
                data: None,
                valor: saldo,
                texto: t,
            });
        }
        res.contas.push(ContaCartao {
            conta,
            nome,
            saldo_anterior: round2(c.saldo_anterior),
            debitos: round2(deb),
            creditos: round2(cred),
            saldo_final: saldo,
            nivel,
            situacao,
        });
    }
}

// ---------------------------------------------------------------- leitura do mês (a tarefa em segundo plano)

/// Tudo o que a tela precisa depois da leitura (a empresa e a competência lidas vão junto).
#[derive(Debug, Clone)]
pub struct Leitura {
    pub empresa: String,
    pub comp: String,
    pub relatorios: Vec<String>,
    pub razoes: Vec<String>,
    pub resultado: Result<Resultado, String>,
}

/// Os arquivos do extrato do banco no mês (vários OFX valem; Excel, só um), como a Conciliação em lote.
fn extrato_do_banco(pasta: &str, comp: &str, padrao: &str) -> Result<Vec<String>, String> {
    if padrao.trim().is_empty() {
        return Err("sem 'arquivo' do extrato no bancos.json".into());
    }
    let ps = crate::conciliacao::arquivos_do_mes(pasta, comp, padrao).map_err(|e| e.0)?;
    let todos_ofx = ps.iter().all(|p| p.to_lowercase().ends_with(".ofx"));
    if ps.is_empty() || (ps.len() > 1 && !todos_ofx) {
        return crate::conciliacao::extrato_do_mes(pasta, comp, padrao)
            .map(|p| vec![p])
            .map_err(|e| e.0.replace('\n', " "));
    }
    Ok(ps)
}

/// Acha e lê tudo do mês: relatórios (os escolhidos ou os da pasta), extratos dos bancos e o razão (opcional).
pub fn ler_mes(cfg: &Config, comp: &str, escolhidos: &[String]) -> Leitura {
    let relatorios = if escolhidos.is_empty() {
        achar_relatorios(cfg, comp)
    } else {
        escolhidos.to_vec()
    };
    let mut leitura = Leitura {
        empresa: cfg.empresa.clone(),
        comp: comp.to_string(),
        relatorios: relatorios.clone(),
        razoes: Vec::new(),
        resultado: Err(String::new()),
    };
    if relatorios.is_empty() {
        leitura.resultado = Err(format!(
            "Nenhum relatório de vendas em cartão em {} ({}). Use Escolher...",
            pasta_do_mes(cfg, comp),
            cfg.arquivo.join(", ")
        ));
        return leitura;
    }
    let mut avisos = Vec::new();
    let mut lidos = Vec::new();
    for p in &relatorios {
        match ler_arquivo(p).and_then(|l| ler_relatorio(&l, &cfg.modelos)) {
            Ok((modelo, vendas)) => lidos.push(Relatorio {
                arquivo: p.clone(),
                modelo,
                vendas,
            }),
            Err(e) => avisos.push(format!("{}: {e}", caminho::nome(p))),
        }
    }
    if lidos.is_empty() {
        leitura.resultado = Err(avisos.join("\n"));
        return leitura;
    }
    let extratos: Vec<ExtratoBanco> = cfg
        .bancos
        .iter()
        .map(|b| match extrato_do_banco(&cfg.pasta, comp, &b.arquivo) {
            Err(e) => ExtratoBanco {
                banco: b.clone(),
                arquivos: Vec::new(),
                extrato: Err(e),
            },
            Ok(ps) => ExtratoBanco {
                banco: b.clone(),
                extrato: crate::conciliacao::ler_extrato(&ps)
                    .map_err(|e| format!("não consegui ler o extrato: {e}")),
                arquivos: ps,
            },
        })
        .collect();
    let razoes = crate::conciliacao::lote::razoes_do_mes(&cfg.pasta, comp).unwrap_or_default();
    let mut lidas = Vec::new();
    for p in &razoes {
        match crate::conciliacao::ler_razao(p) {
            Ok(r) => lidas.push(r),
            Err(e) => avisos.push(format!("{}: {e}", caminho::nome(p))),
        }
    }
    leitura.razoes = razoes;
    let razao = (!lidas.is_empty()).then(|| crate::conciliacao::lote::juntar_razoes(lidas));
    leitura.resultado = analisar(cfg, comp, &lidos, &extratos, razao.as_ref()).map(|mut r| {
        avisos.append(&mut r.avisos);
        r.avisos = avisos;
        r
    });
    leitura
}

// ---------------------------------------------------------------- textos da tela

pub fn resumo(res: &Resultado) -> String {
    let dias = res.dias.len();
    let batem = res
        .dias
        .iter()
        .filter(|d| d.situacao == Situacao::Bate)
        .count();
    let (e, a) = (res.conta(Nivel::Erro), res.conta(Nivel::Atencao));
    let mut t = format!(
        "{} grupo(s) de bandeira, {dias} dia(s): {batem} batendo, {e} erro(s), {a} atenção.",
        res.grupos.len()
    );
    if !res.contas.is_empty() {
        let paradas = res
            .contas
            .iter()
            .filter(|c| c.situacao == "Saldo parado")
            .count();
        t.push_str(&format!(
            " Razão: {} conta(s) de cartão, {paradas} com saldo parado.",
            res.contas.len()
        ));
    }
    t
}

pub fn linha_grupo(g: &ResumoGrupo) -> [String; 9] {
    let pct = if g.bruto.abs() > 0.004 {
        format!("{:.2}%", g.taxa / g.bruto * 100.0).replace('.', ",")
    } else {
        String::new()
    };
    [
        g.nome.clone(),
        g.vendas.to_string(),
        dinheiro(g.bruto),
        dinheiro(g.taxa),
        pct,
        dinheiro(g.liquido),
        dinheiro(g.banco),
        dinheiro(g.dif()),
        if g.dias_div == 0 {
            "batendo".to_string()
        } else {
            format!("{} dia(s) com diferença", g.dias_div)
        },
    ]
}

pub fn linha_dia(d: &Dia, grupos: &[Grupo]) -> [String; 6] {
    [
        data_br(d.data),
        grupos
            .get(d.grupo)
            .map_or(String::new(), |g| g.nome.clone()),
        dinheiro(d.relatorio),
        dinheiro(d.banco),
        dinheiro(d.dif()),
        d.situacao.texto(),
    ]
}

pub fn linha_apontamento(a: &Apontamento) -> [String; 6] {
    [
        a.nivel.texto().into(),
        a.tipo.clone(),
        a.onde.clone(),
        a.data.map_or(String::new(), data_br),
        dinheiro(a.valor),
        a.texto.clone(),
    ]
}

pub fn linha_fora(f: &Fora) -> [String; 5] {
    [
        f.bandeira.clone(),
        f.motivo.clone(),
        f.vendas.to_string(),
        dinheiro(f.bruto),
        dinheiro(f.liquido),
    ]
}

pub fn linha_conta(c: &ContaCartao) -> [String; 7] {
    [
        c.conta.clone(),
        c.nome.clone(),
        dinheiro(c.saldo_anterior),
        dinheiro(c.debitos),
        dinheiro(c.creditos),
        dinheiro(c.saldo_final),
        c.situacao.clone(),
    ]
}

/// O CSV dos apontamentos, dos grupos e dos dias.
pub fn linhas_csv(res: &Resultado, cfg: &Config, empresa: &str, comp: &str) -> Vec<Vec<String>> {
    let mut l = vec![
        vec![format!("Vendas em cartão × banco - {empresa} - {comp}")],
        vec![resumo(res)],
        vec![],
        vec![
            "Nível".into(),
            "Tipo".into(),
            "Onde".into(),
            "Data".into(),
            "Valor".into(),
            "Apontamento".into(),
        ],
    ];
    l.extend(
        res.apontamentos
            .iter()
            .map(|a| linha_apontamento(a).to_vec()),
    );
    l.push(vec![]);
    l.push(
        [
            "Grupo",
            "Vendas",
            "Bruto",
            "Taxa",
            "% taxa",
            "Líquido",
            "Banco",
            "Diferença",
            "Situação",
        ]
        .map(String::from)
        .to_vec(),
    );
    l.extend(res.grupos.iter().map(|g| linha_grupo(g).to_vec()));
    l.push(vec![]);
    l.push(
        [
            "Data",
            "Grupo",
            "Relatório",
            "Banco",
            "Diferença",
            "Situação",
        ]
        .map(String::from)
        .to_vec(),
    );
    l.extend(res.dias.iter().map(|d| linha_dia(d, &cfg.grupos).to_vec()));
    if !res.contas.is_empty() {
        l.push(vec![]);
        l.push(
            [
                "Conta",
                "Nome",
                "Saldo anterior",
                "Débitos",
                "Créditos",
                "Saldo final",
                "Situação",
            ]
            .map(String::from)
            .to_vec(),
        );
        l.extend(res.contas.iter().map(|c| linha_conta(c).to_vec()));
    }
    l
}

/// O que o histórico guarda da competência (o "feito" do Mês).
pub fn registro_historico(leitura: &Leitura, res: &Resultado, agora: &str) -> Value {
    let mut m = Map::new();
    m.insert(
        "relatorios".into(),
        json!(leitura
            .relatorios
            .iter()
            .map(|p| caminho::normal(p))
            .collect::<Vec<_>>()),
    );
    m.insert("dias".into(), json!(res.dias.len()));
    m.insert("erros".into(), json!(res.conta(Nivel::Erro)));
    m.insert("atencao".into(), json!(res.conta(Nivel::Atencao)));
    m.insert("em".into(), json!(agora));
    Value::Object(m)
}

pub fn gravar_historico(arq: &Path, hist: &Value) -> Result<(), String> {
    nucleo::json::gravar(arq, hist).map_err(|e| format!("{}: {e}", arq.display()))
}

/// O caminho do histórico na pasta da automação.
pub fn arq_historico(base: &Path) -> PathBuf {
    base.join(HISTORICO)
}
