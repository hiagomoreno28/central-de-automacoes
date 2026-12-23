//! Conferência dos XMLs de NF-e e NFC-e com a escrituração do Domínio (o maior risco
//! fiscal do supermercado). Lê os XMLs do mês (pasta do mês ou a escolhida; `.xml` e `.zip`, com os eventos de
//! cancelamento) e o relatório das notas de entrada e saída exportado do Domínio (Excel, CSV ou PDF), casa cada
//! nota pela chave de acesso ou, sem ela, pelo número (com série, espécie, participante e valor para desempatar) e
//! aponta:
//! - nota autorizada que não foi escriturada (na entrada emitida nos últimos dias do mês, só atenção: pode entrar
//!   no mês seguinte);
//! - nota cancelada ou denegada que foi escriturada;
//! - valor contábil diferente do `vNF` do XML;
//! - nota escriturada duas vezes;
//! - nota cancelada no Domínio com o XML autorizado (falta o XML do cancelamento?);
//! - nota escriturada sem XML na pasta.
//!
//! Entrada ou saída sai do CNPJ: emitente da empresa = saída (ou entrada própria, `tpNF` 0); destinatário da
//! empresa = entrada. Os CNPJs são os dos estabelecimentos do cadastro. O desenho do relatório do Domínio fica
//! em `cadastro/geral/conferencia_xml.json` (nomes das colunas e modelos de linha do PDF), nunca no código.
//! Só existe em Rust: os testes ficam em `testes.rs`.

pub mod relatorio;
pub mod tela;
#[cfg(test)]
mod testes;
pub mod xml;

use crate::caminho;
use chrono::{Datelike, NaiveDate};
use nucleo::cadastro::{self, Cadastro};
use relatorio::{Lancamento, Leitura};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use xml::{Doc, NotaXml, SitXml};

pub const AUTOMACAO: &str = "conferencia_xml";
pub const HISTORICO: &str = "conferencia_xml_historico.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Lado {
    Entrada,
    Saida,
}

impl Lado {
    pub fn texto(self) -> &'static str {
        match self {
            Lado::Entrada => "Entrada",
            Lado::Saida => "Saída",
        }
    }
}

// ---------------------------------------------------------------- cadastro

#[derive(Debug, Clone)]
pub struct Config {
    pub empresa: String,
    pub pasta: String,
    /// CNPJs dos estabelecimentos (só dígitos): separam entrada de saída
    pub cnpjs: Vec<String>,
    /// padrões do nome do relatório do Domínio na pasta do mês (com `*`); todos os que casarem entram
    pub relatorio: Vec<String>,
    pub leitura: Leitura,
    /// erros do `conferencia_xml.json` (modelo de PDF com regex inválida)
    pub erros: Vec<String>,
    /// diferença de valor tolerada, em centavos
    pub tolerancia: i64,
    /// entrada não escriturada emitida nestes últimos dias do mês: só atenção
    pub dias_fim_mes: i64,
}

impl Default for Config {
    fn default() -> Self {
        config_de(&Value::Null)
    }
}

fn lista(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        _ => Vec::new(),
    }
}

/// As regras já juntadas (geral → perfil → empresa) no formato da automação.
pub fn config_de(r: &Value) -> Config {
    let relatorio = lista(r.get("relatorio"));
    let (leitura, erros) = Leitura::de(r);
    Config {
        empresa: String::new(),
        pasta: String::new(),
        cnpjs: Vec::new(),
        relatorio: if relatorio.is_empty() {
            vec!["*ENTRADA*".into(), "*SAIDA*".into()]
        } else {
            relatorio
        },
        leitura,
        erros,
        tolerancia: crate::conciliacao::centavos(
            r.get("tolerancia").and_then(Value::as_f64).unwrap_or(0.01),
        ),
        dias_fim_mes: r.get("dias_fim_mes").and_then(Value::as_i64).unwrap_or(3),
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
            "A conferência XML × escrituração não está ligada no cadastro da {}.",
            emp.nome
        ));
    }
    let r = cad.regras(emp, AUTOMACAO).map_err(|e| e.to_string())?;
    let cnpjs: Vec<String> = nucleo::py::lista(&emp.dados, "estabelecimentos")
        .iter()
        .filter_map(|e| e.get("cnpj").and_then(Value::as_str))
        .map(|c| c.chars().filter(char::is_ascii_digit).collect::<String>())
        .filter(|c| !c.is_empty())
        .collect();
    if cnpjs.is_empty() {
        return Err(format!(
            "Falta o CNPJ dos estabelecimentos no cadastro da {} (separa entrada de saída nos XMLs).",
            emp.nome
        ));
    }
    Ok(Config {
        empresa: emp.nome.clone(),
        pasta: emp.pasta.clone(),
        cnpjs,
        ..config_de(&r)
    })
}

// ---------------------------------------------------------------- arquivos do mês

/// Pasta do mês: `{pasta}\AAAA\MM-AAAA`.
pub fn pasta_do_mes(cfg: &Config, comp: &str) -> String {
    let (m, a) = (&comp[..2], &comp[3..]);
    caminho::juntar(&cfg.pasta, &[a, &format!("{m}-{a}")])
}

fn extensao(p: &str) -> String {
    Path::new(p)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Os relatórios do Domínio na pasta do mês (e subpastas): Excel, CSV ou PDF com o nome num dos padrões.
pub fn achar_relatorios(cfg: &Config, comp: &str) -> Vec<String> {
    let mut todos = Vec::new();
    crate::comum::arquivos(Path::new(&pasta_do_mes(cfg, comp)), "", &mut todos);
    todos
        .into_iter()
        .filter(|(c, rel)| {
            let nome = caminho::nome(rel);
            !nome.starts_with("~$")
                && matches!(extensao(c).as_str(), "xls" | "xlsx" | "csv" | "pdf")
                && cfg
                    .relatorio
                    .iter()
                    .any(|p| crate::conciliacao_fornecedores::casa_padrao(&nome, p))
        })
        .map(|(c, _)| c)
        .collect()
}

/// Um arquivo da pasta dos XMLs que ficou de fora (ou deu erro), com o motivo.
#[derive(Debug, Clone, PartialEq)]
pub struct Ignorado {
    pub arquivo: String,
    pub motivo: String,
}

/// Os XMLs da pasta (e subpastas; `.xml` e `.zip`): (origem, documento) e os que ficaram de fora.
pub fn ler_xmls(pasta: &str) -> (Vec<(String, Doc)>, Vec<Ignorado>, usize) {
    let mut todos = Vec::new();
    crate::comum::arquivos(Path::new(pasta), "", &mut todos);
    let (mut docs, mut fora, mut arquivos) = (Vec::new(), Vec::new(), 0);
    for (c, rel) in todos {
        if !matches!(extensao(&c).as_str(), "xml" | "zip") {
            continue;
        }
        arquivos += 1;
        match xml::ler_arquivo(Path::new(&c)) {
            Ok(v) => {
                for (dentro, d) in v {
                    let origem = if dentro.is_empty() {
                        rel.clone()
                    } else {
                        format!("{rel} › {dentro}")
                    };
                    match d {
                        Doc::Outro(m) => fora.push(Ignorado {
                            arquivo: origem,
                            motivo: m,
                        }),
                        d => docs.push((origem, d)),
                    }
                }
            }
            Err(e) => fora.push(Ignorado {
                arquivo: rel,
                motivo: e,
            }),
        }
    }
    (docs, fora, arquivos)
}

// ---------------------------------------------------------------- conferência

/// Como a nota ficou na conferência.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conf {
    Ok,
    /// cancelada ou denegada e fora da escrituração: certo
    CanceladaOk,
    NaoEscriturada,
    ValorDiferente,
    CanceladaEscriturada,
    Duplicidade,
    CanceladaSoNoDominio,
    /// emitida fora da competência e não escriturada neste mês
    ForaDoMes,
    /// o relatório não traz esse lado / espécie
    SemRelatorio,
}

impl Conf {
    pub fn texto(self) -> &'static str {
        match self {
            Conf::Ok => "escriturada",
            Conf::CanceladaOk => "cancelada, fora da escrituração",
            Conf::NaoEscriturada => "não escriturada",
            Conf::ValorDiferente => "valor diferente",
            Conf::CanceladaEscriturada => "cancelada e escriturada",
            Conf::Duplicidade => "escriturada duas vezes",
            Conf::CanceladaSoNoDominio => "cancelada só no Domínio",
            Conf::ForaDoMes => "fora da competência",
            Conf::SemRelatorio => "sem relatório",
        }
    }
}

/// Uma nota dos XMLs, com o que a conferência achou.
#[derive(Debug, Clone, PartialEq)]
pub struct NotaConf {
    pub xml: NotaXml,
    pub lado: Lado,
    /// arquivo (e nome dentro do zip) de onde veio
    pub origem: String,
    /// lançamentos do relatório casados com ela
    pub lancs: Vec<usize>,
    pub conf: Conf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel {
    Erro,
    Atencao,
}

impl Nivel {
    pub fn texto(self) -> &'static str {
        match self {
            Nivel::Erro => "ERRO",
            Nivel::Atencao => "ATENÇÃO",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tipo {
    NaoEscriturada,
    CanceladaEscriturada,
    ValorDiferente,
    Duplicidade,
    CanceladaSoNoDominio,
    SemXml,
}

impl Tipo {
    pub fn texto(self) -> &'static str {
        match self {
            Tipo::NaoEscriturada => "Não escriturada",
            Tipo::CanceladaEscriturada => "Cancelada escriturada",
            Tipo::ValorDiferente => "Valor diferente",
            Tipo::Duplicidade => "Escriturada duas vezes",
            Tipo::CanceladaSoNoDominio => "Cancelada só no Domínio",
            Tipo::SemXml => "Escriturada sem XML",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Apontamento {
    pub nivel: Nivel,
    pub tipo: Tipo,
    pub lado: Option<Lado>,
    pub nota: Option<usize>,
    /// o lançamento do relatório (o primeiro, se forem vários)
    pub lanc: Option<usize>,
    pub texto: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resultado {
    pub ini: NaiveDate,
    pub fim: NaiveDate,
    pub notas: Vec<NotaConf>,
    pub lancamentos: Vec<Lancamento>,
    /// a nota de cada lançamento
    pub lanc_nota: Vec<Option<usize>>,
    pub apontamentos: Vec<Apontamento>,
    /// XMLs de outro CNPJ (nem emitente nem destinatário é da empresa)
    pub outro_cnpj: Vec<Ignorado>,
    pub avisos: Vec<String>,
}

/// Primeiro e último dia da competência ("MM/AAAA").
pub fn periodo(comp: &str) -> Option<(NaiveDate, NaiveDate)> {
    let fim = crate::conciliacao_fornecedores::fim_da_competencia(comp)?;
    Some((fim.with_day(1)?, fim))
}

/// Junta notas e cancelamentos pela chave (o mesmo XML repetido, o cancelamento que veio sem a nota).
fn juntar(docs: Vec<(String, Doc)>) -> Vec<(String, NotaXml)> {
    let mut idx: HashMap<String, usize> = HashMap::new();
    let mut v: Vec<(String, NotaXml, bool)> = Vec::new(); // (origem, nota, só do cancelamento)
    let mut canceladas: Vec<String> = Vec::new();
    for (origem, d) in docs {
        match d {
            Doc::Nota(n) => match idx.get(&n.chave) {
                Some(&i) => {
                    let (o, atual, so_evento) = &mut v[i];
                    if *so_evento || atual.situacao == SitXml::SemProtocolo {
                        let manter = atual.situacao == SitXml::Cancelada;
                        *atual = NotaXml {
                            situacao: if manter {
                                SitXml::Cancelada
                            } else {
                                n.situacao
                            },
                            ..n
                        };
                        *o = origem;
                        *so_evento = false;
                    } else if !n.situacao.vale() {
                        atual.situacao = n.situacao;
                    }
                }
                None => {
                    idx.insert(n.chave.clone(), v.len());
                    v.push((origem, n, false));
                }
            },
            Doc::Cancelamento { chave, .. } => {
                if !idx.contains_key(&chave) {
                    let (cnpj, modelo, serie, numero) = xml::partes_da_chave(&chave).unwrap();
                    idx.insert(chave.clone(), v.len());
                    v.push((
                        origem,
                        NotaXml {
                            chave: chave.clone(),
                            modelo,
                            serie,
                            numero,
                            emit_cnpj: cnpj,
                            emit_nome: String::new(),
                            dest_doc: String::new(),
                            dest_nome: String::new(),
                            data: None,
                            tp_nf: 1,
                            valor: None,
                            situacao: SitXml::Cancelada,
                        },
                        true,
                    ));
                }
                canceladas.push(chave);
            }
            Doc::Outro(_) => {}
        }
    }
    for c in canceladas {
        v[idx[&c]].1.situacao = SitXml::Cancelada;
    }
    v.into_iter().map(|(o, n, _)| (o, n)).collect()
}

/// Nomes parecidos (o Domínio corta o nome do fornecedor no relatório).
fn nomes_parecidos(a: &str, b: &str) -> bool {
    let (a, b) = (
        crate::conciliacao_fornecedores::chave_nome(a),
        crate::conciliacao_fornecedores::chave_nome(b),
    );
    if a.is_empty() || b.is_empty() {
        return true;
    }
    a.starts_with(&b) || b.starts_with(&a) || a.chars().take(12).eq(b.chars().take(12))
}

/// O lançamento pode ser desta nota? (sem a chave: lado, série, espécie e participante)
fn combina(l: &Lancamento, n: &NotaConf) -> bool {
    if l.lado.is_some_and(|x| x != n.lado)
        || l.serie.is_some_and(|s| s != n.xml.serie)
        || l.modelo.is_some_and(|m| m != n.xml.modelo)
    {
        return false;
    }
    if l.cnpj.len() >= 11 {
        let docs = [&n.xml.emit_cnpj, &n.xml.dest_doc];
        if docs.iter().any(|d| !d.is_empty()) && n.lado == Lado::Entrada {
            return docs.iter().any(|d| **d == l.cnpj);
        }
        if !n.xml.dest_doc.is_empty() {
            return n.xml.dest_doc == l.cnpj || n.xml.emit_cnpj == l.cnpj;
        }
        return true;
    }
    if n.lado == Lado::Entrada && !l.nome.is_empty() && !n.xml.emit_nome.is_empty() {
        return nomes_parecidos(&l.nome, &n.xml.emit_nome);
    }
    true
}

/// "NF-e 1/123", "NFC-e 2/4567"
pub fn nome_doc(modelo: Option<u32>, serie: Option<u32>, numero: u64) -> String {
    let esp = match modelo {
        Some(65) => "NFC-e ",
        Some(55) => "NF-e ",
        _ => "",
    };
    match serie {
        Some(s) => format!("{esp}{s}/{numero}"),
        None => format!("{esp}{numero}"),
    }
}

fn nome_da_nota(n: &NotaXml) -> String {
    nome_doc(Some(n.modelo), Some(n.serie), n.numero)
}

fn nome_do_lanc(l: &Lancamento) -> String {
    nome_doc(l.modelo, l.serie, l.numero)
}

/// "R$ 1.234,56" de centavos.
pub fn reais(c: i64) -> String {
    crate::comum::moeda(c as f64 / 100.0)
}

/// Quem está do outro lado da nota: o fornecedor na entrada, o cliente na saída.
pub fn participante(n: &NotaConf) -> String {
    let (nome, doc) = if n.lado == Lado::Entrada && n.xml.tp_nf != 0 {
        (&n.xml.emit_nome, &n.xml.emit_cnpj)
    } else {
        (&n.xml.dest_nome, &n.xml.dest_doc)
    };
    if !nome.is_empty() {
        nome.clone()
    } else if !doc.is_empty() {
        doc.clone()
    } else if n.xml.modelo == 65 {
        "consumidor".into()
    } else {
        String::new()
    }
}

/// Confere os XMLs com os lançamentos do relatório.
pub fn conferir(
    docs: Vec<(String, Doc)>,
    lancamentos: Vec<Lancamento>,
    cfg: &Config,
    comp: &str,
) -> Result<Resultado, String> {
    let Some((ini, fim)) = periodo(comp) else {
        return Err(format!("competência inválida: {comp} (use MM/AAAA)."));
    };
    if cfg.cnpjs.is_empty() {
        return Err("Falta o CNPJ dos estabelecimentos no cadastro.".into());
    }
    let da_empresa = |c: &str| !c.is_empty() && cfg.cnpjs.iter().any(|x| x == c);
    let mut notas: Vec<NotaConf> = Vec::new();
    let mut outro_cnpj = Vec::new();
    for (origem, x) in juntar(docs) {
        let lado = if da_empresa(&x.emit_cnpj) {
            if x.tp_nf == 0 {
                Lado::Entrada
            } else {
                Lado::Saida
            }
        } else if x.dest_doc.is_empty() || da_empresa(&x.dest_doc) {
            Lado::Entrada
        } else {
            outro_cnpj.push(Ignorado {
                arquivo: origem,
                motivo: format!(
                    "{} de outro CNPJ (emitente {}, destinatário {})",
                    nome_da_nota(&x),
                    x.emit_cnpj,
                    x.dest_doc
                ),
            });
            continue;
        };
        notas.push(NotaConf {
            xml: x,
            lado,
            origem,
            lancs: Vec::new(),
            conf: Conf::Ok,
        });
    }
    notas.sort_by(|a, b| {
        (
            a.lado,
            a.xml.modelo,
            a.xml.serie,
            a.xml.numero,
            &a.xml.emit_cnpj,
        )
            .cmp(&(
                b.lado,
                b.xml.modelo,
                b.xml.serie,
                b.xml.numero,
                &b.xml.emit_cnpj,
            ))
    });
    let por_chave: HashMap<String, usize> = notas
        .iter()
        .enumerate()
        .map(|(i, n)| (n.xml.chave.clone(), i))
        .collect();
    let mut por_numero: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, n) in notas.iter().enumerate() {
        por_numero.entry(n.xml.numero).or_default().push(i);
    }

    // casar cada lançamento com uma nota
    let mut lanc_nota: Vec<Option<usize>> = vec![None; lancamentos.len()];
    let mut ativos: Vec<usize> = vec![0; notas.len()];
    for (k, l) in lancamentos.iter().enumerate() {
        let achada = if !l.chave.is_empty() {
            por_chave.get(l.chave.as_str()).copied()
        } else {
            por_numero.get(&l.numero).and_then(|cands| {
                cands
                    .iter()
                    .copied()
                    .filter(|&i| combina(l, &notas[i]))
                    .min_by_key(|&i| {
                        let n = &notas[i];
                        let dif_data = match (l.data, n.xml.data) {
                            (Some(a), Some(b)) => (a - b).num_days().abs(),
                            _ => 9999,
                        };
                        (ativos[i] > 0, n.xml.valor != Some(l.valor), dif_data)
                    })
            })
        };
        if let Some(i) = achada {
            lanc_nota[k] = Some(i);
            notas[i].lancs.push(k);
            if !l.cancelada {
                ativos[i] += 1;
            }
        }
    }

    // o relatório cobre este lado e espécie? (senão, a falta não é apontada uma a uma) e há XMLs dele?
    // (`None` no relatório vale para todos; conjuntos, para não comparar cada nota com todos os lançamentos)
    let no_relatorio: HashSet<(Option<Lado>, Option<u32>)> =
        lancamentos.iter().map(|l| (l.lado, l.modelo)).collect();
    let cobre = |lado: Lado, modelo: u32| {
        [Some(lado), None].iter().any(|x| {
            [Some(modelo), None]
                .iter()
                .any(|m| no_relatorio.contains(&(*x, *m)))
        })
    };
    let nos_xmls: HashSet<(Lado, u32)> = notas.iter().map(|n| (n.lado, n.xml.modelo)).collect();
    let tem_xml = |l: &Lancamento| {
        nos_xmls.iter().any(|(lado, modelo)| {
            l.lado.is_none_or(|x| x == *lado) && l.modelo.is_none_or(|m| m == *modelo)
        })
    };

    let mut ap: Vec<Apontamento> = Vec::new();
    let mut sem_relatorio: HashMap<(Lado, u32), usize> = HashMap::new();
    let mut confs: Vec<Conf> = Vec::with_capacity(notas.len());
    for (i, n) in notas.iter().enumerate() {
        let ativos_n: Vec<usize> = n
            .lancs
            .iter()
            .copied()
            .filter(|&k| !lancamentos[k].cancelada)
            .collect();
        let tem_cancelado = n.lancs.iter().any(|&k| lancamentos[k].cancelada);
        let nome = nome_da_nota(&n.xml);
        let quem = participante(n);
        let de_quem = if quem.is_empty() {
            String::new()
        } else {
            format!(" ({quem})")
        };
        let mut aponta = |nivel, tipo, lanc: Option<usize>, texto: String| {
            ap.push(Apontamento {
                nivel,
                tipo,
                lado: Some(n.lado),
                nota: Some(i),
                lanc,
                texto,
            })
        };
        let conf = if !n.xml.situacao.vale() {
            if let Some(&k) = ativos_n.first() {
                aponta(
                    Nivel::Erro,
                    Tipo::CanceladaEscriturada,
                    Some(k),
                    format!(
                        "{nome}{de_quem} está {} na SEFAZ e foi escriturada ({}, {}). Tirar do Domínio ou mudar a situação para {}.",
                        n.xml.situacao.texto(),
                        lancamentos[k].origem,
                        reais(lancamentos[k].valor),
                        n.xml.situacao.texto()
                    ),
                );
                Conf::CanceladaEscriturada
            } else {
                Conf::CanceladaOk
            }
        } else if ativos_n.len() > 1 {
            let onde: Vec<String> = ativos_n
                .iter()
                .map(|&k| lancamentos[k].origem.clone())
                .collect();
            aponta(
                Nivel::Erro,
                Tipo::Duplicidade,
                Some(ativos_n[0]),
                format!(
                    "{nome}{de_quem} foi escriturada {} vezes: {}.",
                    ativos_n.len(),
                    onde.join("; ")
                ),
            );
            Conf::Duplicidade
        } else if let Some(&k) = ativos_n.first() {
            let l = &lancamentos[k];
            match n.xml.valor {
                Some(v) if (v - l.valor).abs() > cfg.tolerancia => {
                    aponta(
                        Nivel::Erro,
                        Tipo::ValorDiferente,
                        Some(k),
                        format!(
                            "{nome}{de_quem}: XML {} e Domínio {} (diferença de {}; {}).",
                            reais(v),
                            reais(l.valor),
                            reais(l.valor - v),
                            l.origem
                        ),
                    );
                    Conf::ValorDiferente
                }
                _ => Conf::Ok,
            }
        } else if tem_cancelado {
            aponta(
                Nivel::Atencao,
                Tipo::CanceladaSoNoDominio,
                n.lancs.first().copied(),
                format!(
                    "{nome}{de_quem} está cancelada no Domínio, mas o XML está autorizado e não há o XML do cancelamento na pasta. Conferir na SEFAZ."
                ),
            );
            Conf::CanceladaSoNoDominio
        } else if n.xml.data.is_none_or(|d| d < ini || d > fim) {
            Conf::ForaDoMes
        } else if !cobre(n.lado, n.xml.modelo) {
            *sem_relatorio.entry((n.lado, n.xml.modelo)).or_default() += 1;
            Conf::SemRelatorio
        } else {
            let d = n.xml.data.unwrap();
            let valor = n.xml.valor.map(reais).unwrap_or_default();
            if n.lado == Lado::Entrada && (fim - d).num_days() < cfg.dias_fim_mes {
                aponta(
                    Nivel::Atencao,
                    Tipo::NaoEscriturada,
                    None,
                    format!(
                        "{nome}{de_quem}, {valor}, emitida em {}: não está no relatório. Pode entrar no mês seguinte; conferir.",
                        d.format("%d/%m/%Y")
                    ),
                );
            } else {
                aponta(
                    Nivel::Erro,
                    Tipo::NaoEscriturada,
                    None,
                    format!(
                        "{nome}{de_quem}, {valor}, emitida em {}: autorizada na SEFAZ e não escriturada.",
                        d.format("%d/%m/%Y")
                    ),
                );
            }
            Conf::NaoEscriturada
        };
        confs.push(conf);
    }
    for (n, c) in notas.iter_mut().zip(confs) {
        n.conf = c;
    }

    // lançamentos sem XML
    let mut sem_xml_agrupado: HashMap<(Option<Lado>, Option<u32>), usize> = HashMap::new();
    for (k, l) in lancamentos.iter().enumerate() {
        if lanc_nota[k].is_some() || l.cancelada {
            continue;
        }
        if !tem_xml(l) {
            *sem_xml_agrupado.entry((l.lado, l.modelo)).or_default() += 1;
            continue;
        }
        let quem = if l.nome.is_empty() {
            String::new()
        } else {
            format!(" ({})", l.nome)
        };
        ap.push(Apontamento {
            nivel: Nivel::Atencao,
            tipo: Tipo::SemXml,
            lado: l.lado,
            nota: None,
            lanc: Some(k),
            texto: format!(
                "{}{quem}, {}: escriturada sem o XML na pasta ({}). Pedir o XML ou conferir se a nota existe.",
                nome_do_lanc(l),
                reais(l.valor),
                l.origem
            ),
        });
    }

    let mut avisos: Vec<String> = cfg.erros.clone();
    let mut sr: Vec<_> = sem_relatorio.into_iter().collect();
    sr.sort();
    for ((lado, modelo), q) in sr {
        avisos.push(format!(
            "{q} {} de {} com XML na pasta, mas o relatório não traz {} de {}: exporte o relatório que falta.",
            if lado == Lado::Entrada { "entrada(s)" } else { "saída(s)" },
            if modelo == 65 { "NFC-e" } else { "NF-e" },
            if lado == Lado::Entrada { "entradas" } else { "saídas" },
            if modelo == 65 { "NFC-e" } else { "NF-e" },
        ));
    }
    let mut sx: Vec<_> = sem_xml_agrupado.into_iter().collect();
    sx.sort();
    for ((lado, modelo), q) in sx {
        let o_que = match lado {
            Some(Lado::Entrada) => "de entrada",
            Some(Lado::Saida) => "de saída",
            None => "",
        };
        let esp = match modelo {
            Some(65) => " de NFC-e",
            Some(55) => " de NF-e",
            _ => "",
        };
        avisos.push(
            format!(
                "{q} nota(s) {o_que}{esp} no relatório, mas nenhum XML {o_que}{esp} na pasta: ficaram sem conferir."
            )
            .replace("  ", " "),
        );
    }
    if lancamentos.is_empty() {
        avisos.push("Nenhuma nota lida do relatório do Domínio.".into());
    }
    if notas.is_empty() {
        avisos.push("Nenhuma NF-e ou NFC-e da empresa nos XMLs.".into());
    }

    ap.sort_by(|a, b| {
        let num = |x: &Apontamento| {
            x.nota.map_or_else(
                || x.lanc.map_or(0, |k| lancamentos[k].numero),
                |i| notas[i].xml.numero,
            )
        };
        (a.nivel, a.tipo, a.lado, num(a)).cmp(&(b.nivel, b.tipo, b.lado, num(b)))
    });
    Ok(Resultado {
        ini,
        fim,
        notas,
        lancamentos,
        lanc_nota,
        apontamentos: ap,
        outro_cnpj,
        avisos,
    })
}

// ---------------------------------------------------------------- leitura completa (em segundo plano)

/// O que a tela manda ler.
#[derive(Debug, Clone)]
pub struct Pedido {
    pub cfg: Config,
    pub comp: String,
    pub pasta_xml: String,
    pub relatorios: Vec<String>,
}

/// O que volta da leitura.
#[derive(Debug, Clone)]
pub struct Lido {
    pub empresa: String,
    pub comp: String,
    pub pasta_xml: String,
    pub relatorios: Vec<String>,
    /// arquivos .xml/.zip lidos
    pub arquivos_xml: usize,
    pub ignorados: Vec<Ignorado>,
    /// (relatório, como foi lido ou o erro, quantas notas)
    pub leitura_relatorios: Vec<(String, String, usize)>,
    pub res: Result<Resultado, String>,
}

/// Lê os XMLs e os relatórios e confere (roda fora da tela).
pub fn rodar(p: &Pedido) -> Lido {
    let (docs, ignorados, arquivos_xml) = ler_xmls(&p.pasta_xml);
    let mut lancs = Vec::new();
    let mut leitura_relatorios = Vec::new();
    for r in &p.relatorios {
        match relatorio::ler(r, &p.cfg.leitura) {
            Ok(l) => {
                let mut como = l.como.clone();
                if l.outras_especies > 0 {
                    let quais: Vec<String> = l
                        .especies_fora
                        .iter()
                        .map(|(e, q)| format!("{e}: {q}"))
                        .collect();
                    como.push_str(&format!(
                        "; {} linha(s) de outra espécie de fora ({}). Se alguma for NF-e ou NFC-e, me avise",
                        l.outras_especies,
                        quais.join(", ")
                    ));
                }
                leitura_relatorios.push((r.clone(), como, l.lancamentos.len()));
                lancs.extend(l.lancamentos);
            }
            Err(e) => leitura_relatorios.push((r.clone(), format!("ERRO: {e}"), 0)),
        }
    }
    Lido {
        empresa: p.cfg.empresa.clone(),
        comp: p.comp.clone(),
        pasta_xml: p.pasta_xml.clone(),
        relatorios: p.relatorios.clone(),
        arquivos_xml,
        ignorados,
        leitura_relatorios,
        res: conferir(docs, lancs, &p.cfg, &p.comp),
    }
}

// ---------------------------------------------------------------- textos da tela

fn data_br(d: Option<NaiveDate>) -> String {
    d.map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_default()
}

fn valor_curto(c: Option<i64>) -> String {
    c.map(|c| crate::conciliacao::brl(c as f64 / 100.0))
        .unwrap_or_default()
}

/// Linha da tabela de apontamentos.
pub fn linha_apontamento(a: &Apontamento, res: &Resultado) -> [String; 8] {
    let n = a.nota.map(|i| &res.notas[i]);
    let l = a.lanc.map(|k| &res.lancamentos[k]);
    let nota = n.map_or_else(
        || l.map(nome_do_lanc).unwrap_or_default(),
        |n| nome_da_nota(&n.xml),
    );
    let quem = n.map_or_else(
        || l.map(|l| l.nome.clone()).unwrap_or_default(),
        participante,
    );
    let data = n
        .and_then(|n| n.xml.data)
        .or_else(|| l.and_then(|l| l.data));
    [
        a.nivel.texto().into(),
        a.tipo.texto().into(),
        a.lado.map(Lado::texto).unwrap_or("").into(),
        nota,
        quem,
        data_br(data),
        valor_curto(n.and_then(|n| n.xml.valor)),
        valor_curto(
            l.filter(|_| a.tipo != Tipo::NaoEscriturada)
                .map(|l| l.valor),
        ),
    ]
}

/// Linha da tabela das notas (XML).
pub fn linha_nota(n: &NotaConf, res: &Resultado) -> [String; 9] {
    let dom: Vec<String> = n
        .lancs
        .iter()
        .map(|&k| {
            let l = &res.lancamentos[k];
            let v = crate::conciliacao::brl(l.valor as f64 / 100.0);
            if l.cancelada {
                format!("{v} (cancelada)")
            } else {
                v
            }
        })
        .collect();
    [
        n.conf.texto().into(),
        n.lado.texto().into(),
        nome_da_nota(&n.xml),
        data_br(n.xml.data),
        participante(n),
        valor_curto(n.xml.valor),
        dom.join(" + "),
        n.xml.situacao.texto().into(),
        n.origem.clone(),
    ]
}

/// Linha da tabela do relatório do Domínio.
pub fn linha_lanc(k: usize, res: &Resultado) -> [String; 7] {
    let l = &res.lancamentos[k];
    let sit = match res.lanc_nota[k] {
        Some(i) => res.notas[i].conf.texto().to_string(),
        None if l.cancelada => "cancelada, sem XML".into(),
        None => "sem XML".into(),
    };
    [
        sit,
        l.lado.map(Lado::texto).unwrap_or("").into(),
        nome_do_lanc(l),
        data_br(l.data),
        l.nome.clone(),
        crate::conciliacao::brl(l.valor as f64 / 100.0),
        l.origem.clone(),
    ]
}

/// Houve conferência? (notas dos dois lados: XML e relatório)
pub fn conferiu(res: &Resultado) -> bool {
    !res.notas.is_empty() && !res.lancamentos.is_empty()
}

/// Quantos apontamentos de cada nível: (erros, atenções).
pub fn contagem(res: &Resultado) -> (usize, usize) {
    let n = |nv| res.apontamentos.iter().filter(|a| a.nivel == nv).count();
    (n(Nivel::Erro), n(Nivel::Atencao))
}

/// "N notas nos XMLs (E entradas, S saídas) · L no relatório · erros e atenções"
pub fn resumo(res: &Resultado) -> String {
    let (e, a) = contagem(res);
    let ent = res.notas.iter().filter(|n| n.lado == Lado::Entrada).count();
    let canc = res.notas.iter().filter(|n| !n.xml.situacao.vale()).count();
    let base = format!(
        "{} nota(s) nos XMLs ({ent} entrada(s), {} saída(s), {canc} cancelada(s) ou denegada(s)) · {} no relatório",
        res.notas.len(),
        res.notas.len() - ent,
        res.lancamentos.len()
    );
    if !conferiu(res) {
        // sem um dos lados não houve conferência: nunca "tudo certo"
        format!("Nada conferido: {base}.")
    } else if e + a == 0 {
        format!("Tudo certo: {base}.")
    } else {
        format!("{e} erro(s) · {a} atenção · {base}")
    }
}

/// O CSV exportado: os apontamentos, depois as notas com problema.
pub fn linhas_csv(res: &Resultado, empresa: &str, comp: &str) -> Vec<Vec<String>> {
    let mut l = vec![
        vec![format!(
            "Conferência XML × escrituração - {empresa} - {comp}"
        )],
        vec![],
        [
            "Nível",
            "Tipo",
            "Lado",
            "Nota",
            "Participante",
            "Data",
            "Valor XML",
            "Valor Domínio",
            "Chave",
            "Apontamento",
        ]
        .map(String::from)
        .to_vec(),
    ];
    for a in &res.apontamentos {
        let mut v = linha_apontamento(a, res).to_vec();
        let chave = a
            .nota
            .map(|i| res.notas[i].xml.chave.clone())
            .or_else(|| a.lanc.map(|k| res.lancamentos[k].chave.clone()))
            .unwrap_or_default();
        // a chave vai como texto para o Excel não virar número com expoente
        v.push(if chave.is_empty() {
            chave
        } else {
            format!("=\"{chave}\"")
        });
        v.push(a.texto.clone());
        l.push(v);
    }
    l
}

/// O que o histórico guarda da competência (o "feito" do Mês).
pub fn registro_historico(lido: &Lido, res: &Resultado, agora: &str) -> Value {
    let (e, a) = contagem(res);
    let mut m = Map::new();
    m.insert("xmls".into(), json!(caminho::normal(&lido.pasta_xml)));
    m.insert(
        "relatorios".into(),
        json!(lido
            .relatorios
            .iter()
            .map(|r| caminho::normal(r))
            .collect::<Vec<_>>()),
    );
    m.insert("notas".into(), json!(res.notas.len()));
    m.insert("lancamentos".into(), json!(res.lancamentos.len()));
    m.insert("erros".into(), json!(e));
    m.insert("atencao".into(), json!(a));
    m.insert("em".into(), json!(agora));
    Value::Object(m)
}

pub fn gravar_historico(arq: &Path, hist: &Value) -> Result<(), String> {
    nucleo::json::gravar(arq, hist).map_err(|e| format!("{}: {e}", arq.display()))
}
