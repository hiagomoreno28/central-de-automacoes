//! Fechamento do mês: as tarefas de cada empresa numa competência, a situação de cada uma e os prazos dos
//! departamentos (pedido do escritório, 04/12/2026; ver o plano de UX e o canvas no `nativo/LEIAME.md`).
//!
//! - Uma tarefa é uma automação ligada para a empresa (`central::Empresa::automacoes`) ou um checklist feito à
//!   mão (Depreciação, Parcelamentos, DCTFWeb...), do `fechamento/modelo.json` (sem ele, os de `modelo_padrao`).
//! - A situação vem do que a pessoa marcou (`fechamento/MM-AAAA.json`) e, sem marcação, do que a Central vê
//!   nos arquivos (frente 5, 05/12/2026; ver `Visto`): o TXT gerado ainda na pasta, a revisão sem erro (com
//!   erro = Erro), o PDF da tarefa na pasta do mês; senão, o `central_historico.json` (aberta no mês = em
//!   andamento). Marcação Feita ou Erro feita à mão nunca é trocada; o que a Central viu não é gravado.
//! - Prazos, sempre no mês seguinte à competência e iguais para todas as empresas: Folha meta dia 5 e limite
//!   dia 10; Balancete no 5º dia útil; Fiscal meta dia 15 e limite dia 25; Impostos sem data (dependem da
//!   apuração, que o escritório confere nos sites da Receita). Feriados nacionais e de São Paulo não são dias úteis;
//!   prazo que cai em dia não útil vai para o dia útil anterior.

use crate::central::{self, sem_acento, Empresa};
use crate::json;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Weekday};
use serde_json::{json, Map, Value};
use std::io;
use std::path::{Path, PathBuf};

/// Departamentos, na ordem em que fecham.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Depto {
    Folha,
    Balancete,
    Fiscal,
    Impostos,
}

impl Depto {
    pub const TODOS: [Depto; 4] = [
        Depto::Folha,
        Depto::Balancete,
        Depto::Fiscal,
        Depto::Impostos,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Depto::Folha => "Folha",
            Depto::Balancete => "Balancete",
            Depto::Fiscal => "Fiscal",
            Depto::Impostos => "Impostos",
        }
    }

    pub fn do_nome(nome: &str) -> Option<Depto> {
        Depto::TODOS
            .into_iter()
            .find(|d| sem_acento(d.nome()) == sem_acento(nome.trim()))
    }
}

/// Situação de uma tarefa, na ordem das colunas do quadro.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Situacao {
    AFazer,
    Andamento,
    Aguardando,
    Erro,
    Feita,
}

impl Situacao {
    pub const TODAS: [Situacao; 5] = [
        Situacao::AFazer,
        Situacao::Andamento,
        Situacao::Aguardando,
        Situacao::Erro,
        Situacao::Feita,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Situacao::AFazer => "A fazer",
            Situacao::Andamento => "Em andamento",
            Situacao::Aguardando => "Aguardando",
            Situacao::Erro => "Com erro",
            Situacao::Feita => "Feita",
        }
    }

    /// Como fica gravada no `fechamento/MM-AAAA.json`.
    pub fn chave(self) -> &'static str {
        match self {
            Situacao::AFazer => "a_fazer",
            Situacao::Andamento => "andamento",
            Situacao::Aguardando => "aguardando",
            Situacao::Erro => "erro",
            Situacao::Feita => "feita",
        }
    }

    pub fn da_chave(chave: &str) -> Option<Situacao> {
        Situacao::TODAS.into_iter().find(|s| s.chave() == chave)
    }
}

// ---------------------------------------------------------------- dias úteis e prazos

/// Domingo de Páscoa (algoritmo de Meeus/Jones/Butcher, calendário gregoriano).
pub fn pascoa(ano: i32) -> NaiveDate {
    let a = ano % 19;
    let b = ano / 100;
    let c = ano % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let mes = (h + l - 7 * m + 114) / 31;
    let dia = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(ano, mes as u32, dia as u32).expect("data da Páscoa")
}

/// Feriados do ano que não são dias úteis: nacionais, do estado de São Paulo (9 de julho) e da cidade de São
/// Paulo (25 de janeiro e Corpus Christi) e o Carnaval (segunda e terça), que o escritório pediu para contar
/// como feriado em 04/12/2026.
pub fn feriados(ano: i32) -> Vec<NaiveDate> {
    let fixo = |m: u32, d: u32| NaiveDate::from_ymd_opt(ano, m, d).expect("feriado fixo");
    let p = pascoa(ano);
    let mut lista = vec![
        fixo(1, 1),             // Confraternização Universal
        fixo(1, 25),            // aniversário de São Paulo
        p - Duration::days(48), // segunda de Carnaval
        p - Duration::days(47), // terça de Carnaval
        p - Duration::days(2),  // Sexta-feira Santa
        fixo(4, 21),            // Tiradentes
        fixo(5, 1),             // Dia do Trabalho
        p + Duration::days(60), // Corpus Christi (cidade de São Paulo)
        fixo(7, 9),             // Revolução Constitucionalista (estado de São Paulo)
        fixo(9, 7),             // Independência
        fixo(10, 12),           // Nossa Senhora Aparecida
        fixo(11, 2),            // Finados
        fixo(11, 15),           // Proclamação da República
        fixo(11, 20),           // Consciência Negra (nacional desde 2024)
        fixo(12, 25),           // Natal
    ];
    lista.sort();
    lista
}

pub fn dia_util(dia: NaiveDate) -> bool {
    !matches!(dia.weekday(), Weekday::Sat | Weekday::Sun) && !feriados(dia.year()).contains(&dia)
}

/// O próprio dia, se for útil; senão o dia útil anterior.
pub fn util_ou_anterior(mut dia: NaiveDate) -> NaiveDate {
    while !dia_util(dia) {
        dia -= Duration::days(1);
    }
    dia
}

/// O `n`-ésimo dia útil do mês (n >= 1).
pub fn dia_util_do_mes(ano: i32, mes: u32, n: u32) -> NaiveDate {
    let mut dia = NaiveDate::from_ymd_opt(ano, mes, 1).expect("mês válido");
    let mut conta = 0;
    loop {
        if dia_util(dia) {
            conta += 1;
            if conta == n {
                return dia;
            }
        }
        dia += Duration::days(1);
    }
}

/// "11/2026" -> (2026, 11).
pub fn ano_mes(comp: &str) -> Option<(i32, u32)> {
    let mes: u32 = comp.get(..2)?.parse().ok()?;
    let ano: i32 = comp.get(3..)?.parse().ok()?;
    (1..=12).contains(&mes).then_some((ano, mes))
}

/// Mês em que a competência fecha (o seguinte).
pub fn mes_do_fechamento(comp: &str) -> Option<(i32, u32)> {
    let (ano, mes) = ano_mes(comp)?;
    Some(if mes == 12 {
        (ano + 1, 1)
    } else {
        (ano, mes + 1)
    })
}

/// Meta e limite do departamento para a competência. Balancete: os dois são o 5º dia útil. Impostos: sem data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Prazo {
    pub meta: Option<NaiveDate>,
    pub limite: Option<NaiveDate>,
}

pub fn prazo(depto: Depto, comp: &str) -> Prazo {
    let Some((ano, mes)) = mes_do_fechamento(comp) else {
        return Prazo {
            meta: None,
            limite: None,
        };
    };
    let dia =
        |d: u32| util_ou_anterior(NaiveDate::from_ymd_opt(ano, mes, d).expect("dia do prazo"));
    match depto {
        Depto::Folha => Prazo {
            meta: Some(dia(5)),
            limite: Some(dia(10)),
        },
        Depto::Balancete => {
            let d = dia_util_do_mes(ano, mes, 5);
            Prazo {
                meta: Some(d),
                limite: Some(d),
            }
        }
        Depto::Fiscal => Prazo {
            meta: Some(dia(15)),
            limite: Some(dia(25)),
        },
        Depto::Impostos => Prazo {
            meta: None,
            limite: None,
        },
    }
}

// ---------------------------------------------------------------- modelo (checklists e departamentos)

/// Tarefa feita à mão, com os passos marcados um a um.
#[derive(Clone, Debug, PartialEq)]
pub struct Checklist {
    pub id: String,
    pub nome: String,
    pub depto: Depto,
    pub itens: Vec<String>,
    /// `None` = todas as empresas
    pub empresas: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Modelo {
    pub checklists: Vec<Checklist>,
    /// departamento de cada automação que não segue `depto_padrao`
    pub departamentos: Map<String, Value>,
    /// `{id da tarefa: [trechos do nome]}`: PDF na pasta do mês com um desses trechos = tarefa feita
    pub pdf: Map<String, Value>,
}

/// O que vale sem o `fechamento/modelo.json`: as tarefas que o escritório disse serem só checklist.
pub fn modelo_padrao() -> Value {
    json!({
        "checklists": [
            {"id": "depreciacao", "nome": "Depreciação", "departamento": "Balancete", "itens": [
                "Conferir compras de imobilizado do mês",
                "Conferir baixas e vendas de bens",
                "Calcular no módulo Patrimônio do Domínio",
                "Conferir o lançamento contábil",
                "Salvar o relatório na pasta da empresa"
            ]},
            {"id": "parcelamentos", "nome": "Parcelamentos", "departamento": "Impostos", "itens": [
                "Conferir os parcelamentos ativos",
                "Emitir as guias do mês",
                "Lançar as parcelas",
                "Salvar as guias na pasta da empresa"
            ]},
            {"id": "apuracao", "nome": "Apuração na Receita", "departamento": "Impostos", "itens": [
                "Ver nos sites da Receita se a apuração saiu",
                "Conferir os valores com o Fiscal",
                "Salvar as guias na pasta da empresa"
            ]},
            {"id": "dctfweb", "nome": "DCTFWeb", "departamento": "Impostos", "itens": [
                "Conferir o fechamento da folha no eSocial",
                "Conferir a EFD-Reinf, se houver retenções",
                "Conferir os débitos na DCTFWeb",
                "Transmitir a declaração",
                "Emitir o DARF",
                "Salvar recibo e DARF na pasta da empresa"
            ]}
        ],
        "departamentos": {},
        "pdf": {
            "depreciacao": ["DEPRECIACAO"],
            "parcelamentos": ["PARCELAMENTO"],
            "dctfweb": ["DCTFWEB"]
        }
    })
}

/// Monta o modelo de um JSON (o do arquivo ou o padrão). Itens sem id, nome ou departamento válido são
/// ignorados, com o motivo em `erros`.
pub fn modelo_de(v: &Value) -> (Modelo, Vec<String>) {
    let mut m = Modelo::default();
    let mut erros = Vec::new();
    for (i, c) in v
        .get("checklists")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let texto = |k: &str| {
            c.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
        };
        let (id, nome) = (texto("id"), texto("nome"));
        let depto = Depto::do_nome(texto("departamento"));
        match (id.is_empty() || nome.is_empty(), depto) {
            (false, Some(depto)) => m.checklists.push(Checklist {
                id: id.into(),
                nome: nome.into(),
                depto,
                itens: c
                    .get("itens")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                empresas: c.get("empresas").and_then(Value::as_array).map(|l| {
                    l.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                }),
            }),
            _ => erros.push(format!(
                "checklist {}: precisa de id, nome e departamento (Folha, Balancete, Fiscal ou Impostos)",
                i + 1
            )),
        }
    }
    if let Some(d) = v.get("departamentos").and_then(Value::as_object) {
        m.departamentos = d.clone();
    }
    if let Some(d) = v.get("pdf").and_then(Value::as_object) {
        m.pdf = d.clone();
    }
    (m, erros)
}

pub fn arquivo_modelo(base: &Path) -> PathBuf {
    base.join("fechamento").join("modelo.json")
}

/// O `fechamento/modelo.json` ou, sem ele, o padrão.
pub fn ler_modelo(base: &Path) -> (Modelo, Vec<String>) {
    let arq = arquivo_modelo(base);
    if !arq.exists() {
        return modelo_de(&modelo_padrao());
    }
    match json::ler(&arq) {
        Ok(v) => modelo_de(&v),
        Err(e) => {
            let (m, mut erros) = modelo_de(&modelo_padrao());
            erros.insert(
                0,
                format!("{}: {e:?} (usei o modelo padrão)", arq.display()),
            );
            (m, erros)
        }
    }
}

/// Departamento de uma automação do catálogo pelo que ela fecha (a `area` do catálogo é outra divisão:
/// Revisão tem Folha e Balancete juntos).
pub fn depto_padrao(aut_id: &str, area: &str) -> Depto {
    match aut_id {
        "folha" | "conferencia_folha" => Depto::Folha,
        "revisao_balancete"
        | "conciliacao_bancaria"
        | "conciliacao_cartoes"
        | "estoque"
        | "rj"
        | "importacao_extrato" => Depto::Balancete,
        "efd_icms" | "efd_contribuicoes" | "servicos_tomados" | "conferencia_xml" => Depto::Fiscal,
        _ => match area {
            "Folha" => Depto::Folha,
            "Fiscal" => Depto::Fiscal,
            _ => Depto::Balancete,
        },
    }
}

// ---------------------------------------------------------------- tarefas

#[derive(Clone, Debug, PartialEq)]
pub enum Tipo {
    /// id da automação no catálogo
    Automacao(String),
    Checklist,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tarefa {
    /// "empresa|id": a chave no `fechamento/MM-AAAA.json`
    pub chave: String,
    pub empresa: String,
    pub id: String,
    pub nome: String,
    pub depto: Depto,
    pub tipo: Tipo,
    pub situacao: Situacao,
    /// a situação veio do que a Central viu (arquivos, histórico, abertura), não de uma marcação
    pub automatica: bool,
    /// o que a Central viu nos arquivos ("TXT gerado em 03/12 14:20"), mesmo quando vale a marcação
    pub visto: String,
    /// quando aconteceu o que a Central viu (a data da feita sem marcação, para os prazos)
    pub visto_em: Option<NaiveDateTime>,
    /// por que está aguardando ou com erro
    pub motivo: String,
    /// passos do checklist e se estão marcados
    pub itens: Vec<(String, bool)>,
    /// última mudança marcada ("AAAA-MM-DD HH:MM")
    pub quando: String,
    /// cada mudança marcada, na ordem (base da análise de prazos e gargalos)
    pub eventos: Vec<(NaiveDateTime, Situacao)>,
}

pub fn chave(empresa: &str, id: &str) -> String {
    format!("{empresa}|{id}")
}

/// `fechamento/11-2026.json` para "11/2026".
pub fn arquivo_mes(base: &Path, comp: &str) -> PathBuf {
    base.join("fechamento")
        .join(format!("{}.json", comp.replace('/', "-")))
}

/// As marcações gravadas da competência (`{"tarefas": {chave: {...}}}`); arquivo ausente ou quebrado = nenhuma.
pub fn marcacoes(base: &Path, comp: &str) -> Map<String, Value> {
    match json::ler(&arquivo_mes(base, comp)) {
        Ok(Value::Object(mut m)) => match m.remove("tarefas") {
            Some(Value::Object(t)) => t,
            _ => Map::new(),
        },
        _ => Map::new(),
    }
}

/// As marcações para gravar em cima: como [`marcacoes`], mas arquivo que existe e não dá para ler é erro, porque
/// gravar por cima apagaria as marcações de todas as empresas no mês.
fn marcacoes_para_gravar(base: &Path, comp: &str) -> io::Result<Map<String, Value>> {
    let arq = arquivo_mes(base, comp);
    let erro = |e: String| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "O arquivo do mês está danificado, e gravar agora apagaria as marcações dele:\n{}: {e}\n\n\
                 Volte uma cópia boa desse arquivo ou mude o nome dele para começar o mês de novo.",
                arq.display()
            ),
        )
    };
    match json::ler(&arq) {
        Ok(Value::Object(mut m)) => match m.remove("tarefas") {
            Some(Value::Object(t)) => Ok(t),
            None => Ok(Map::new()),
            Some(_) => Err(erro("\"tarefas\" não é uma lista de marcações".into())),
        },
        Ok(_) => Err(erro("não é um arquivo do mês".into())),
        Err(json::Erro::Arquivo(e)) if e.kind() == io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(erro(e.to_string())),
    }
}

/// Tudo o que a tela precisa para montar as tarefas de uma competência.
pub struct Fontes<'a> {
    pub empresas: &'a [Empresa],
    pub cat: &'a Map<String, Value>,
    pub modelo: &'a Modelo,
    pub comp: &'a str,
    /// `central::registros` do `central_historico.json`
    pub regs: &'a [Map<String, Value>],
    /// `{id da automação: central::historico_da}`
    pub historicos: &'a Map<String, Value>,
    pub marcacoes: &'a Map<String, Value>,
}

/// Os registros da competência no histórico da automação (`{nome: {"MM/AAAA": {...}}}`); o Estoque grava um
/// por inventário ("{empresa} - {inventário}"), por isso todos os que começam com o nome da empresa.
fn registros<'b>(f: &'b Fontes, emp: &Empresa, aut_id: &str) -> Vec<&'b Value> {
    let nome = sem_acento(emp.nome_para(aut_id));
    f.historicos
        .get(aut_id)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(k, _)| sem_acento(k).starts_with(&nome))
        .filter_map(|(_, v)| v.as_object()?.get(f.comp))
        .collect()
}

fn aberta_no_mes(f: &Fontes, emp: &Empresa, aut_id: &str) -> bool {
    f.regs.iter().any(|r| {
        r["automacao"].as_str() == Some(aut_id)
            && r["empresa"].as_str() == Some(emp.nome.as_str())
            && r["quando"]
                .as_str()
                .and_then(|q| NaiveDateTime::parse_from_str(q, "%Y-%m-%d %H:%M").ok())
                .is_some_and(|d| central::competencia_do_dia(d.date()) == f.comp)
    })
}

// ---------------------------------------------------------------- o que a Central vê nos arquivos

/// A situação real de uma tarefa pelos arquivos (frente 5 do plano, 05/12/2026).
#[derive(Clone, Debug, PartialEq)]
pub struct Visto {
    pub situacao: Situacao,
    pub texto: String,
    pub quando: Option<NaiveDateTime>,
}

/// Data gravada pelas automações ("03/12/2026 14:20") ou pelo fechamento ("2026-12-03 14:20").
fn data_gravada(t: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(t.trim(), "%d/%m/%Y %H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(t.trim(), "%Y-%m-%d %H:%M"))
        .ok()
}

/// Junta, de um registro e do que tiver dentro (a Importação de Extrato grava um por banco), os TXT
/// (`"txt"`, texto ou lista), as datas (`gerado_em`, `revisado_em`, `em`) e as contagens `erros`/`atencao`.
fn colher(
    v: &Value,
    txts: &mut Vec<String>,
    datas: &mut Vec<NaiveDateTime>,
    erros: &mut Option<u64>,
    atencao: &mut u64,
) {
    let Some(m) = v.as_object() else {
        return;
    };
    for (k, x) in m {
        match (k.as_str(), x) {
            ("txt", Value::String(t)) if !t.trim().is_empty() => txts.push(t.clone()),
            ("txt", Value::Array(l)) => txts.extend(
                l.iter()
                    .filter_map(Value::as_str)
                    .filter(|t| !t.trim().is_empty())
                    .map(str::to_owned),
            ),
            ("gerado_em" | "revisado_em" | "em", Value::String(t)) => {
                datas.extend(data_gravada(t));
            }
            ("erros", n) if n.is_u64() => {
                *erros = Some(erros.unwrap_or(0) + n.as_u64().unwrap_or(0))
            }
            ("atencao", n) if n.is_u64() => *atencao += n.as_u64().unwrap_or(0),
            (_, Value::Object(_)) => colher(x, txts, datas, erros, atencao),
            _ => {}
        }
    }
}

fn dia_hora(d: Option<NaiveDateTime>) -> String {
    d.map(|d| format!(" em {}", d.format("%d/%m %H:%M")))
        .unwrap_or_default()
}

fn plural(n: u64, um: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {um}")
    } else {
        format!("{n} {varios}")
    }
}

/// O que os registros da competência dizem: revisão com erro = Erro; revisão sem erro = Feita; TXT gerado
/// e ainda na pasta = Feita; TXT que sumiu da pasta = Aguardando; rodou sem TXT nem revisão = Feita.
/// `existe` confere o TXT no disco (o teste troca).
pub fn ver_registros(regs: &[&Value], existe: &dyn Fn(&str) -> bool) -> Option<Visto> {
    if regs.is_empty() {
        return None;
    }
    let (mut txts, mut datas, mut erros, mut atencao) = (Vec::new(), Vec::new(), None, 0);
    for r in regs {
        colher(r, &mut txts, &mut datas, &mut erros, &mut atencao);
    }
    let quando = datas.into_iter().max();
    if let Some(n) = erros {
        let (situacao, texto) = if n > 0 {
            (
                Situacao::Erro,
                format!(
                    "Revisão{} com {}",
                    dia_hora(quando),
                    plural(n, "erro", "erros")
                ),
            )
        } else if atencao > 0 {
            (
                Situacao::Feita,
                format!(
                    "Revisão{} sem erro ({} de atenção)",
                    dia_hora(quando),
                    atencao
                ),
            )
        } else {
            (
                Situacao::Feita,
                format!("Revisão{} sem erro", dia_hora(quando)),
            )
        };
        return Some(Visto {
            situacao,
            texto,
            quando,
        });
    }
    if !txts.is_empty() {
        txts.sort();
        txts.dedup();
        let faltam: Vec<&String> = txts.iter().filter(|t| !existe(t)).collect();
        let nome = |t: &str| t.rsplit(['/', '\\']).next().unwrap_or(t).to_string();
        return Some(if let Some(t) = faltam.first() {
            Visto {
                situacao: Situacao::Aguardando,
                texto: format!(
                    "TXT gerado{} não está mais na pasta: {}{}",
                    dia_hora(quando),
                    nome(t),
                    if faltam.len() > 1 {
                        format!(" e mais {}", faltam.len() - 1)
                    } else {
                        String::new()
                    }
                ),
                quando,
            }
        } else {
            Visto {
                situacao: Situacao::Feita,
                texto: if txts.len() == 1 {
                    format!("TXT gerado{}: {}", dia_hora(quando), nome(&txts[0]))
                } else {
                    format!("{} TXT gerados, o último{}", txts.len(), dia_hora(quando))
                },
                quando,
            }
        });
    }
    Some(Visto {
        situacao: Situacao::Feita,
        texto: format!("Rodou nesta competência{}", dia_hora(quando)),
        quando,
    })
}

/// `{pasta da empresa}/AAAA/MM-AAAA`, a pasta do mês das automações.
pub fn pasta_do_mes(pasta: &str, comp: &str) -> Option<PathBuf> {
    let (ano, mes) = ano_mes(comp)?;
    if pasta.trim().is_empty() {
        return None;
    }
    Some(
        PathBuf::from(pasta.replace('\\', std::path::MAIN_SEPARATOR_STR))
            .join(ano.to_string())
            .join(format!("{mes:02}-{ano}")),
    )
}

/// Os arquivos da pasta do mês e de até duas subpastas abaixo (`IMPORTAÇÃO`, `Impostos\\Guias`...): nome e
/// data de modificação.
pub fn arquivos_do_mes(pasta_mes: &Path) -> Vec<(String, Option<NaiveDateTime>)> {
    let mut achados = Vec::new();
    let mut pastas = vec![(pasta_mes.to_path_buf(), 0)];
    while let Some((p, nivel)) = pastas.pop() {
        let Ok(itens) = std::fs::read_dir(&p) else {
            continue;
        };
        for d in itens.flatten() {
            let caminho = d.path();
            if caminho.is_dir() {
                if nivel < 2 {
                    pastas.push((caminho, nivel + 1));
                }
                continue;
            }
            let quando = d
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .map(|t| chrono::DateTime::<chrono::Local>::from(t).naive_local());
            achados.push((d.file_name().to_string_lossy().into_owned(), quando));
        }
    }
    achados
}

/// O PDF mais recente da lista com um dos trechos no nome (sem acento, sem diferenciar maiúsculas).
pub fn pdf_com_nome(
    arquivos: &[(String, Option<NaiveDateTime>)],
    trechos: &[String],
) -> Option<(String, Option<NaiveDateTime>)> {
    let trechos: Vec<String> = trechos
        .iter()
        .map(|t| sem_acento(t).to_uppercase())
        .filter(|t| !t.is_empty())
        .collect();
    arquivos
        .iter()
        .filter(|(nome, _)| {
            let n = sem_acento(nome).to_uppercase();
            n.ends_with(".PDF") && trechos.iter().any(|t| n.contains(t.as_str()))
        })
        .max_by_key(|(nome, q)| (*q, nome.clone()))
        .cloned()
}

fn ver_pdf<'a>(
    f: &Fontes,
    id: &str,
    do_mes: &dyn Fn() -> &'a [(String, Option<NaiveDateTime>)],
) -> Option<Visto> {
    let trechos: Vec<String> = f
        .modelo
        .pdf
        .get(id)?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if trechos.is_empty() {
        return None;
    }
    let (nome, quando) = pdf_com_nome(do_mes(), &trechos)?;
    Some(Visto {
        situacao: Situacao::Feita,
        texto: format!("PDF na pasta do mês: {nome}"),
        quando,
    })
}

/// As tarefas da competência, empresa por empresa, na ordem dos departamentos.
pub fn tarefas(f: &Fontes) -> Vec<Tarefa> {
    let mut lista = Vec::new();
    for emp in f.empresas {
        // a pasta do mês só é lida se alguma tarefa precisar, e uma vez por empresa
        let cache = std::cell::OnceCell::new();
        let do_mes = || {
            cache
                .get_or_init(|| {
                    pasta_do_mes(&emp.pasta, f.comp)
                        .map(|p| arquivos_do_mes(&p))
                        .unwrap_or_default()
                })
                .as_slice()
        };
        // o TXT no caminho gravado ou, com o mesmo nome, na pasta do mês (os históricos de antes de
        // 09/11/2026 guardam o caminho da pasta antiga)
        let existe = |t: &str| {
            let nome = t.rsplit(['/', '\\']).next().unwrap_or(t).to_lowercase();
            Path::new(&t.replace('\\', std::path::MAIN_SEPARATOR_STR)).is_file()
                || do_mes().iter().any(|(n, _)| n.to_lowercase() == nome)
        };
        for aut_id in &emp.automacoes {
            let Some(aut) = f.cat.get(aut_id) else {
                continue;
            };
            let area = aut.get("area").and_then(Value::as_str).unwrap_or("");
            let depto = f
                .modelo
                .departamentos
                .get(aut_id)
                .and_then(Value::as_str)
                .and_then(Depto::do_nome)
                .unwrap_or_else(|| depto_padrao(aut_id, area));
            let nome = aut.get("nome").and_then(Value::as_str).unwrap_or(aut_id);
            // o histórico da automação e, para as revisões sem histórico próprio, o resultado que elas
            // deixam no fechamento (`registrar_resultado`)
            let mut regs = registros(f, emp, aut_id);
            let resultado = f
                .marcacoes
                .get(&chave(&emp.nome, aut_id))
                .and_then(|m| m.get("resultado"));
            regs.extend(resultado);
            let visto = ver_registros(&regs, &existe).or_else(|| ver_pdf(f, aut_id, &do_mes));
            let aberta = aberta_no_mes(f, emp, aut_id);
            lista.push(montar(
                f,
                emp,
                aut_id,
                nome,
                depto,
                Tipo::Automacao(aut_id.clone()),
                &[],
                visto,
                aberta,
            ));
        }
        for c in &f.modelo.checklists {
            let vale = c
                .empresas
                .as_ref()
                .is_none_or(|l| l.iter().any(|n| sem_acento(n) == sem_acento(&emp.nome)));
            if vale {
                let visto = ver_pdf(f, &c.id, &do_mes);
                lista.push(montar(
                    f,
                    emp,
                    &c.id,
                    &c.nome,
                    c.depto,
                    Tipo::Checklist,
                    &c.itens,
                    visto,
                    false,
                ));
            }
        }
    }
    lista.sort_by_key(|t| t.depto);
    lista
}

#[allow(clippy::too_many_arguments)]
fn montar(
    f: &Fontes,
    emp: &Empresa,
    id: &str,
    nome: &str,
    depto: Depto,
    tipo: Tipo,
    itens: &[String],
    visto: Option<Visto>,
    aberta: bool,
) -> Tarefa {
    let chave = chave(&emp.nome, id);
    let marc = f.marcacoes.get(&chave).and_then(Value::as_object);
    let texto = |k: &str| {
        marc.and_then(|m| m.get(k))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let marcados: Vec<bool> = marc
        .and_then(|m| m.get("itens"))
        .and_then(Value::as_array)
        .map(|l| l.iter().map(|v| v.as_bool().unwrap_or(false)).collect())
        .unwrap_or_default();
    let itens: Vec<(String, bool)> = itens
        .iter()
        .enumerate()
        .map(|(i, t)| (t.clone(), marcados.get(i).copied().unwrap_or(false)))
        .collect();
    let marcada = Situacao::da_chave(&texto("situacao"));
    let auto = match &visto {
        Some(v) => v.situacao,
        None if aberta => Situacao::Andamento,
        None => Situacao::AFazer,
    };
    // feita ou com erro pelos arquivos vale mais que uma marcação de andamento, aguardando ou a fazer (o
    // trabalho aconteceu depois); Feita e Erro marcadas à mão nunca são trocadas
    let forte = matches!(auto, Situacao::Feita | Situacao::Erro);
    let (situacao, automatica) = match marcada {
        Some(m @ (Situacao::Erro | Situacao::Feita)) => (m, false),
        Some(m) if !forte => (m, false),
        Some(_) => (auto, true),
        None if !forte && tipo == Tipo::Checklist && itens.iter().any(|(_, m)| *m) => {
            (Situacao::Andamento, false)
        }
        None => (auto, auto != Situacao::AFazer),
    };
    let (visto, visto_em) = visto.map(|v| (v.texto, v.quando)).unwrap_or_default();
    Tarefa {
        chave,
        empresa: emp.nome.clone(),
        id: id.into(),
        nome: nome.into(),
        depto,
        tipo,
        situacao,
        automatica,
        visto,
        visto_em,
        motivo: texto("motivo"),
        itens,
        quando: texto("quando"),
        eventos: marc
            .and_then(|m| m.get("eventos"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let q = NaiveDateTime::parse_from_str(e.get("quando")?.as_str()?, "%Y-%m-%d %H:%M")
                    .ok()?;
                Some((q, Situacao::da_chave(e.get("situacao")?.as_str()?)?))
            })
            .collect(),
    }
}

/// Grava a situação (e o motivo) de uma tarefa no `fechamento/MM-AAAA.json`, guardando cada mudança em
/// `eventos` (base para os gargalos: quanto tempo cada tarefa ficou em cada situação).
pub fn marcar(
    base: &Path,
    comp: &str,
    tarefa: &Tarefa,
    situacao: Situacao,
    motivo: &str,
    quando: NaiveDateTime,
) -> io::Result<()> {
    alterar(base, comp, &tarefa.chave, quando, |m| {
        m.insert("situacao".into(), situacao.chave().into());
        m.insert("motivo".into(), motivo.trim().into());
        Some(situacao)
    })
}

/// Marca ou desmarca o passo `i` do checklist; com todos marcados a tarefa fica feita, com algum, em andamento.
pub fn marcar_item(
    base: &Path,
    comp: &str,
    tarefa: &Tarefa,
    i: usize,
    marcado: bool,
    quando: NaiveDateTime,
) -> io::Result<()> {
    let mut itens: Vec<bool> = tarefa.itens.iter().map(|(_, m)| *m).collect();
    if let Some(m) = itens.get_mut(i) {
        *m = marcado;
    }
    let nova = if itens.iter().all(|m| *m) && !itens.is_empty() {
        Situacao::Feita
    } else if itens.iter().any(|m| *m) {
        Situacao::Andamento
    } else {
        Situacao::AFazer
    };
    let muda = nova != tarefa.situacao && tarefa.situacao != Situacao::Aguardando
        || nova == Situacao::Feita;
    alterar(base, comp, &tarefa.chave, quando, |m| {
        m.insert(
            "itens".into(),
            Value::Array(itens.iter().map(|b| Value::Bool(*b)).collect()),
        );
        if muda {
            m.insert("situacao".into(), nova.chave().into());
            Some(nova)
        } else {
            None
        }
    })
}

/// O resultado de uma revisão que não tem histórico próprio (Revisão do Balancete, Conferência da Folha):
/// fica em `"resultado"` da tarefa no `fechamento/MM-AAAA.json`, sem mexer na situação marcada nem nos
/// eventos; o Mês mostra Erro (com erros) ou Feita (sem) pelo `ver_registros`.
#[allow(clippy::too_many_arguments)]
pub fn registrar_resultado(
    base: &Path,
    comp: &str,
    empresa: &str,
    aut_id: &str,
    erros: usize,
    atencao: usize,
    arquivo: &str,
    quando: NaiveDateTime,
) -> io::Result<()> {
    let arq = arquivo_mes(base, comp);
    let mut tarefas = marcacoes_para_gravar(base, comp)?;
    let chave = chave(empresa, aut_id);
    let mut m = match tarefas.remove(&chave) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    m.insert(
        "resultado".into(),
        json!({
            "erros": erros,
            "atencao": atencao,
            "arquivo": arquivo,
            "em": quando.format("%Y-%m-%d %H:%M").to_string(),
        }),
    );
    tarefas.insert(chave, Value::Object(m));
    if let Some(pasta) = arq.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    json::gravar(&arq, &json!({ "competencia": comp, "tarefas": tarefas }))
}

/// "MM/AAAA" do mês e ano lidos de um relatório (o balancete); `None` se não for um mês válido.
pub fn competencia_de(mes: i64, ano: i64) -> Option<String> {
    ((1..=12).contains(&mes) && (2000..=2100).contains(&ano)).then(|| format!("{mes:02}/{ano}"))
}

fn alterar(
    base: &Path,
    comp: &str,
    chave: &str,
    quando: NaiveDateTime,
    mudar: impl FnOnce(&mut Map<String, Value>) -> Option<Situacao>,
) -> io::Result<()> {
    let arq = arquivo_mes(base, comp);
    let mut tarefas = marcacoes_para_gravar(base, comp)?;
    let quando = quando.format("%Y-%m-%d %H:%M").to_string();
    let mut m = tarefas
        .remove(chave)
        .and_then(|v| match v {
            Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default();
    if let Some(s) = mudar(&mut m) {
        let mut eventos = match m.remove("eventos") {
            Some(Value::Array(l)) => l,
            _ => Vec::new(),
        };
        eventos.push(json!({"quando": quando, "situacao": s.chave()}));
        m.insert("eventos".into(), Value::Array(eventos));
    }
    m.insert("quando".into(), quando.into());
    tarefas.insert(chave.into(), Value::Object(m));
    if let Some(pasta) = arq.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    json::gravar(&arq, &json!({ "competencia": comp, "tarefas": tarefas }))
}

/// O que está gravado de uma tarefa no `fechamento/MM-AAAA.json`, para o Desfazer guardar antes de uma mudança.
pub fn guardada(base: &Path, comp: &str, chave: &str) -> Option<Value> {
    marcacoes(base, comp).get(chave).cloned()
}

/// Desfaz uma mudança: a tarefa volta a ser `antes` (`None` = não tinha nada gravado), com os eventos de antes.
/// Só se ela ainda está como a mudança deixou (`depois`); se outra coisa gravou nela, devolve `false` e não mexe.
pub fn restaurar(
    base: &Path,
    comp: &str,
    chave: &str,
    antes: Option<Value>,
    depois: Option<&Value>,
) -> io::Result<bool> {
    let mut tarefas = marcacoes_para_gravar(base, comp)?;
    if tarefas.get(chave) != depois {
        return Ok(false);
    }
    match antes {
        Some(v) => {
            tarefas.insert(chave.into(), v);
        }
        None => {
            tarefas.shift_remove(chave);
        }
    }
    json::gravar(
        &arquivo_mes(base, comp),
        &json!({ "competencia": comp, "tarefas": tarefas }),
    )?;
    Ok(true)
}

// ---------------------------------------------------------------- resumo por departamento

/// Feitas e total de um departamento.
pub fn contagem(tarefas: &[Tarefa], depto: Option<Depto>) -> (usize, usize) {
    let doas: Vec<&Tarefa> = tarefas
        .iter()
        .filter(|t| depto.is_none_or(|d| t.depto == d))
        .collect();
    let feitas = doas
        .iter()
        .filter(|t| t.situacao == Situacao::Feita)
        .count();
    (feitas, doas.len())
}

// ---------------------------------------------------------------- análise: prazos e gargalos

/// Dias úteis depois de `de` até `ate`, contando `ate` (0 se `ate` <= `de`).
pub fn dias_uteis_entre(de: NaiveDate, ate: NaiveDate) -> i64 {
    let mut n = 0;
    let mut d = de + Duration::days(1);
    while d <= ate {
        if dia_util(d) {
            n += 1;
        }
        d += Duration::days(1);
    }
    n
}

/// O dia útil `n` dias úteis depois de `de` (`n` = 0: o próprio dia, se útil, senão o próximo útil).
pub fn somar_dias_uteis(de: NaiveDate, n: i64) -> NaiveDate {
    let mut d = de;
    while !dia_util(d) {
        d += Duration::days(1);
    }
    let mut falta = n;
    while falta > 0 {
        d += Duration::days(1);
        if dia_util(d) {
            falta -= 1;
        }
    }
    d
}

/// Quando a tarefa ficou feita pela última vez: a marcação de Feita ou, na feita pelos arquivos, a data do
/// que a Central viu (TXT gerado, revisão, PDF); sem nenhuma das duas, sem data.
pub fn feita_em(t: &Tarefa) -> Option<NaiveDate> {
    if t.situacao != Situacao::Feita {
        return None;
    }
    t.eventos
        .iter()
        .rev()
        .find(|(_, s)| *s == Situacao::Feita)
        .map(|(q, _)| q.date())
        .or_else(|| t.automatica.then_some(t.visto_em?.date()))
}

/// Como o departamento fica pela previsão.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rumo {
    /// tudo feito
    Feito,
    /// previsão até a meta
    NaMeta,
    /// depois da meta, até o limite
    DepoisDaMeta,
    /// depois do limite, por tantos dias úteis
    Atrasa(i64),
    /// nenhuma tarefa feita no mês ainda: sem ritmo para prever
    SemRitmo,
    /// Impostos: depende da apuração
    SemData,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Previsao {
    pub depto: Depto,
    pub feitas: usize,
    pub total: usize,
    pub data: Option<NaiveDate>,
    pub prazo: Prazo,
    pub rumo: Rumo,
}

/// Ritmo (tarefas feitas por dia útil desde o 1º dia do mês do fechamento até hoje) e a previsão de cada
/// departamento: as tarefas abertas são feitas nesse ritmo, na ordem dos prazos (Folha, Balancete, Fiscal),
/// a partir de hoje. Impostos ficam sem data.
pub fn previsao(tarefas: &[Tarefa], comp: &str, hoje: NaiveDate) -> (f64, Vec<Previsao>) {
    let Some((ano, mes)) = mes_do_fechamento(comp) else {
        return (0.0, Vec::new());
    };
    let inicio = NaiveDate::from_ymd_opt(ano, mes, 1).expect("1º do mês") - Duration::days(1);
    let passados = dias_uteis_entre(inicio, hoje).max(1);
    let feitas_no_mes = tarefas
        .iter()
        .filter(|t| feita_em(t).is_some_and(|d| d > inicio))
        .count();
    let ritmo = feitas_no_mes as f64 / passados as f64;
    let mut acumulado = 0usize;
    let mut lista = Vec::new();
    for depto in Depto::TODOS {
        let (feitas, total) = contagem(tarefas, Some(depto));
        if total == 0 {
            continue;
        }
        let prazo = prazo(depto, comp);
        let (data, rumo) = if feitas == total {
            let ultima = tarefas
                .iter()
                .filter(|t| t.depto == depto)
                .filter_map(feita_em)
                .max();
            (ultima, Rumo::Feito)
        } else if depto == Depto::Impostos {
            (None, Rumo::SemData)
        } else if ritmo <= 0.0 {
            acumulado += total - feitas;
            (None, Rumo::SemRitmo)
        } else {
            acumulado += total - feitas;
            let dias = (acumulado as f64 / ritmo).ceil() as i64;
            let data = somar_dias_uteis(hoje, dias);
            let rumo = match (prazo.meta, prazo.limite) {
                (Some(m), _) if data <= m => Rumo::NaMeta,
                (_, Some(l)) if data <= l => Rumo::DepoisDaMeta,
                (_, Some(l)) => Rumo::Atrasa(dias_uteis_entre(l, data)),
                _ => Rumo::SemData,
            };
            (Some(data), rumo)
        };
        lista.push(Previsao {
            depto,
            feitas,
            total,
            data,
            prazo,
            rumo,
        });
    }
    (ritmo, lista)
}

/// Tarefas abertas no fim de cada dia, do 1º do mês do fechamento até `ate` (as feitas sem data contam
/// como feitas antes do mês).
pub fn queima(tarefas: &[Tarefa], comp: &str, ate: NaiveDate) -> Vec<(NaiveDate, usize)> {
    let Some((ano, mes)) = mes_do_fechamento(comp) else {
        return Vec::new();
    };
    let mut d = NaiveDate::from_ymd_opt(ano, mes, 1).expect("1º do mês");
    let mut lista = Vec::new();
    while d <= ate {
        let abertas = tarefas
            .iter()
            .filter(|t| match t.situacao {
                Situacao::Feita => feita_em(t).is_some_and(|f| f > d),
                _ => true,
            })
            .count();
        lista.push((d, abertas));
        d += Duration::days(1);
    }
    lista
}

/// Dias (corridos, com fração) que a tarefa passou em cada situação marcada, até `agora` para a atual.
pub fn tempo_por_situacao(t: &Tarefa, agora: NaiveDateTime) -> Vec<(Situacao, f64)> {
    let mut lista = Vec::new();
    for (i, (q, s)) in t.eventos.iter().enumerate() {
        let fim = t.eventos.get(i + 1).map(|(q, _)| *q).unwrap_or(agora);
        let dias = (fim - *q).num_minutes().max(0) as f64 / (60.0 * 24.0);
        if *s != Situacao::Feita {
            lista.push((*s, dias));
        }
    }
    lista
}

/// Há quantos dias (corridos) a tarefa está aguardando; None se não está.
pub fn esperando_ha(t: &Tarefa, agora: NaiveDateTime) -> Option<f64> {
    if t.situacao != Situacao::Aguardando {
        return None;
    }
    let desde = t
        .eventos
        .iter()
        .rev()
        .find(|(_, s)| *s == Situacao::Aguardando)
        .map(|(q, _)| *q)?;
    Some((agora - desde).num_minutes().max(0) as f64 / (60.0 * 24.0))
}

/// Dia em que tudo da lista ficou feito (o da última marcada), se tudo está feito e alguma tem data.
pub fn dia_de_fechar(tarefas: &[&Tarefa]) -> Option<NaiveDate> {
    if tarefas.is_empty() || tarefas.iter().any(|t| t.situacao != Situacao::Feita) {
        return None;
    }
    tarefas.iter().filter_map(|t| feita_em(t)).max()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn d(a: i32, m: u32, dia: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, dia).unwrap()
    }

    #[test]
    fn pascoa_conhecida() {
        assert_eq!(pascoa(2026), d(2026, 4, 5));
        assert_eq!(pascoa(2027), d(2027, 3, 28));
        assert_eq!(pascoa(2024), d(2024, 3, 31));
    }

    #[test]
    fn prazos_de_novembro_2026() {
        // dezembro/2026: dia 5 é sábado, 25 é Natal
        let f = prazo(Depto::Folha, "11/2026");
        assert_eq!(f.meta, Some(d(2026, 12, 4)));
        assert_eq!(f.limite, Some(d(2026, 12, 10)));
        assert_eq!(
            prazo(Depto::Balancete, "11/2026").limite,
            Some(d(2026, 12, 7))
        );
        let fi = prazo(Depto::Fiscal, "11/2026");
        assert_eq!(fi.meta, Some(d(2026, 12, 15)));
        assert_eq!(fi.limite, Some(d(2026, 12, 24)));
        assert_eq!(prazo(Depto::Impostos, "11/2026").limite, None);
    }

    #[test]
    fn virada_do_ano_e_feriados() {
        // competência 12/2026 fecha em janeiro/2027: 1º é feriado, 2 e 3 fim de semana
        assert_eq!(
            prazo(Depto::Balancete, "12/2026").limite,
            Some(d(2027, 1, 8))
        );
        // abril/2026: Sexta Santa 03/04, Tiradentes 21/04 (terça)
        assert!(!dia_util(d(2026, 4, 3)));
        assert!(!dia_util(d(2026, 4, 21)));
        // Corpus Christi 2026 = 04/06; 9 de julho
        assert!(!dia_util(d(2026, 6, 4)));
        assert!(!dia_util(d(2026, 7, 9)));
        assert!(dia_util(d(2026, 12, 4)));
        // Carnaval: 16 e 17/02/2026, 08 e 09/02/2027; a quarta de cinzas é dia útil
        assert!(!dia_util(d(2026, 2, 16)));
        assert!(!dia_util(d(2026, 2, 17)));
        assert!(dia_util(d(2026, 2, 18)));
        assert!(!dia_util(d(2027, 2, 8)));
        assert!(!dia_util(d(2027, 2, 9)));
    }

    #[test]
    fn modelo_padrao_valido() {
        let (m, erros) = modelo_de(&modelo_padrao());
        assert!(erros.is_empty(), "{erros:?}");
        assert_eq!(m.checklists.len(), 4);
        let (_, erros) =
            modelo_de(&json!({"checklists": [{"id": "x", "nome": "X", "departamento": "Outro"}]}));
        assert_eq!(erros.len(), 1);
    }

    fn empresa(nome: &str, auts: &[&str]) -> Empresa {
        Empresa {
            nome: nome.into(),
            pasta: String::new(),
            automacoes: auts.iter().map(|s| s.to_string()).collect(),
            nomes: Map::new(),
            cadastro: None,
        }
    }

    #[test]
    fn tarefas_e_marcacoes() {
        let pasta = std::env::temp_dir().join(format!("fechamento_teste_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let cat = central::padrao().clone();
        let empresas = vec![empresa("Cd Produtos", &["estoque", "folha", "inexistente"])];
        let (modelo, _) = modelo_de(&modelo_padrao());
        let historicos: Map<String, Value> = [(
            "estoque".to_string(),
            json!({"CD PRODUTOS": {"11/2026": {}}}),
        )]
        .into_iter()
        .collect();
        let regs = vec![
            json!({"automacao": "folha", "empresa": "Cd Produtos", "quando": "2026-12-02 09:10"})
                .as_object()
                .unwrap()
                .clone(),
        ];
        let ler = |marc: &Map<String, Value>| {
            tarefas(&Fontes {
                empresas: &empresas,
                cat: &cat,
                modelo: &modelo,
                comp: "11/2026",
                regs: &regs,
                historicos: &historicos,
                marcacoes: marc,
            })
        };
        let lista = ler(&Map::new());
        assert_eq!(lista.len(), 2 + 4);
        let t = |l: &[Tarefa], id: &str| l.iter().find(|t| t.id == id).unwrap().clone();
        assert_eq!(t(&lista, "estoque").situacao, Situacao::Feita);
        assert_eq!(t(&lista, "estoque").depto, Depto::Balancete);
        assert_eq!(t(&lista, "folha").situacao, Situacao::Andamento);
        assert_eq!(t(&lista, "dctfweb").situacao, Situacao::AFazer);
        assert_eq!(lista[0].depto, Depto::Folha);

        let quando = d(2026, 12, 4).and_hms_opt(10, 0, 0).unwrap();
        marcar(
            &pasta,
            "11/2026",
            &t(&lista, "folha"),
            Situacao::Aguardando,
            "falta o PDF",
            quando,
        )
        .unwrap();
        let dct = t(&lista, "depreciacao");
        marcar_item(&pasta, "11/2026", &dct, 0, true, quando).unwrap();
        let lista = ler(&marcacoes(&pasta, "11/2026"));
        assert_eq!(t(&lista, "folha").situacao, Situacao::Aguardando);
        assert_eq!(t(&lista, "folha").motivo, "falta o PDF");
        let dct = t(&lista, "depreciacao");
        assert_eq!(dct.situacao, Situacao::Andamento);
        assert!(dct.itens[0].1 && !dct.itens[1].1);
        for i in 1..dct.itens.len() {
            let atual = t(&ler(&marcacoes(&pasta, "11/2026")), "depreciacao");
            marcar_item(&pasta, "11/2026", &atual, i, true, quando).unwrap();
        }
        let lista = ler(&marcacoes(&pasta, "11/2026"));
        assert_eq!(t(&lista, "depreciacao").situacao, Situacao::Feita);
        assert_eq!(contagem(&lista, Some(Depto::Balancete)), (2, 2));
        let gravado = json::ler(&arquivo_mes(&pasta, "11/2026")).unwrap();
        assert_eq!(
            gravado["tarefas"]["Cd Produtos|folha"]["eventos"][0]["situacao"],
            "aguardando"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn ver_registros_txt_e_revisao() {
        let existe = |t: &str| t.ends_with("ok.txt");
        assert_eq!(ver_registros(&[], &existe), None);
        let txt = json!({"txt": "C:\\X\\IMPORTAÇÃO\\1 - EFD ICMS - 202611 ok.txt", "gerado_em": "03/12/2026 14:20"});
        let v = ver_registros(&[&txt], &existe).unwrap();
        assert_eq!(v.situacao, Situacao::Feita);
        assert_eq!(
            v.texto,
            "TXT gerado em 03/12 14:20: 1 - EFD ICMS - 202611 ok.txt"
        );
        assert_eq!(v.quando, data_gravada("2026-12-03 14:20"));
        let sumiu = json!({"txt": "/x/Estoque.txt", "gerado_em": "04/12/2026 09:00"});
        let v = ver_registros(&[&txt, &sumiu], &existe).unwrap();
        assert_eq!(v.situacao, Situacao::Aguardando);
        assert_eq!(
            v.texto,
            "TXT gerado em 04/12 09:00 não está mais na pasta: Estoque.txt"
        );
        // Importação de Extrato: um registro por banco, TXT em lista
        let banco = json!({"ITAU": {"txt": ["/a/1 ok.txt", "/a/2 ok.txt"], "gerado_em": "05/12/2026 10:00"}});
        let v = ver_registros(&[&banco], &existe).unwrap();
        assert_eq!(v.situacao, Situacao::Feita);
        assert_eq!(v.texto, "2 TXT gerados, o último em 05/12 10:00");
        // revisões
        let com_erro = json!({"erros": 2, "atencao": 1, "revisado_em": "04/12/2026 16:00"});
        let v = ver_registros(&[&com_erro], &existe).unwrap();
        assert_eq!(
            (v.situacao, v.texto.as_str()),
            (Situacao::Erro, "Revisão em 04/12 16:00 com 2 erros")
        );
        let limpa = json!({"erros": 0, "atencao": 3, "em": "2026-12-04 16:00"});
        let v = ver_registros(&[&limpa], &existe).unwrap();
        assert_eq!(v.situacao, Situacao::Feita);
        assert_eq!(v.texto, "Revisão em 04/12 16:00 sem erro (3 de atenção)");
        let v = ver_registros(&[&json!({})], &existe).unwrap();
        assert_eq!(
            (v.situacao, v.texto.as_str()),
            (Situacao::Feita, "Rodou nesta competência")
        );
    }

    #[test]
    fn situacao_real_respeita_a_marcacao() {
        let pasta = std::env::temp_dir().join(format!("fechamento_real_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let pasta_emp = pasta.join("empresa");
        let mes = pasta_emp.join("2026").join("11-2026");
        std::fs::create_dir_all(mes.join("IMPORTAÇÃO")).unwrap();
        std::fs::create_dir_all(mes.join("Impostos")).unwrap();
        let txt = mes.join("IMPORTAÇÃO").join("10 - EFD ICMS - 202611.txt");
        std::fs::write(&txt, "x").unwrap();
        std::fs::write(mes.join("Impostos").join("Recibo DCTFWeb 11-2026.pdf"), "x").unwrap();
        let cat = central::padrao().clone();
        std::fs::write(
            mes.join("IMPORTAÇÃO")
                .join("10 - EFD Contribuições - 202611.txt"),
            "x",
        )
        .unwrap();
        let mut emp = empresa(
            "Cd Produtos",
            &[
                "efd_icms",
                "efd_contribuicoes",
                "estoque",
                "revisao_fiscal",
                "revisao_balancete",
            ],
        );
        emp.pasta = pasta_emp.display().to_string();
        let empresas = vec![emp];
        let (modelo, _) = modelo_de(&modelo_padrao());
        let historicos: Map<String, Value> = [
            ("efd_icms".to_string(), json!({"Cd Produtos": {"11/2026": {"txt": txt.display().to_string(), "gerado_em": "03/12/2026 14:20"}}})),
            // caminho da pasta antiga: vale o TXT de mesmo nome na pasta do mês
            ("efd_contribuicoes".to_string(), json!({"Cd Produtos": {"11/2026": {"txt": "C:\\Antiga\\2026\\11-2026\\IMPORTAÇÃO\\10 - EFD Contribuições - 202611.txt", "gerado_em": "03/12/2026 15:00"}}})),
            ("estoque".to_string(), json!({"Cd Produtos - Estoque": {"11/2026": {"txt": pasta.join("sumiu.txt").display().to_string(), "gerado_em": "02/12/2026 08:00"}}})),
            ("revisao_fiscal".to_string(), json!({"Cd Produtos": {"11/2026": {"erros": 1, "atencao": 0, "info": 0, "revisado_em": "04/12/2026 11:00"}}})),
        ]
        .into_iter()
        .collect();
        let ler = |marc: &Map<String, Value>| {
            tarefas(&Fontes {
                empresas: &empresas,
                cat: &cat,
                modelo: &modelo,
                comp: "11/2026",
                regs: &[],
                historicos: &historicos,
                marcacoes: marc,
            })
        };
        let t = |l: &[Tarefa], id: &str| l.iter().find(|t| t.id == id).unwrap().clone();
        let lista = ler(&Map::new());
        let icms = t(&lista, "efd_icms");
        assert_eq!((icms.situacao, icms.automatica), (Situacao::Feita, true));
        assert_eq!(
            icms.visto,
            "TXT gerado em 03/12 14:20: 10 - EFD ICMS - 202611.txt"
        );
        assert_eq!(feita_em(&icms), Some(d(2026, 12, 3)));
        assert_eq!(t(&lista, "efd_contribuicoes").situacao, Situacao::Feita);
        assert_eq!(t(&lista, "estoque").situacao, Situacao::Aguardando);
        assert_eq!(t(&lista, "revisao_fiscal").situacao, Situacao::Erro);
        assert_eq!(t(&lista, "revisao_balancete").situacao, Situacao::AFazer);
        let dctf = t(&lista, "dctfweb");
        assert_eq!((dctf.situacao, dctf.automatica), (Situacao::Feita, true));
        assert_eq!(
            dctf.visto,
            "PDF na pasta do mês: Recibo DCTFWeb 11-2026.pdf"
        );
        assert_eq!(t(&lista, "depreciacao").situacao, Situacao::AFazer);

        // marcações à mão: Feita e Erro ficam; andamento perde para o que a Central viu
        let quando = d(2026, 12, 4).and_hms_opt(12, 0, 0).unwrap();
        marcar(
            &pasta,
            "11/2026",
            &t(&lista, "revisao_fiscal"),
            Situacao::Feita,
            "",
            quando,
        )
        .unwrap();
        marcar(
            &pasta,
            "11/2026",
            &t(&lista, "estoque"),
            Situacao::Erro,
            "conta errada",
            quando,
        )
        .unwrap();
        marcar(&pasta, "11/2026", &icms, Situacao::Andamento, "", quando).unwrap();
        // a Revisão do Balancete deixa o resultado no fechamento
        registrar_resultado(
            &pasta,
            "11/2026",
            "Cd Produtos",
            "revisao_balancete",
            0,
            2,
            "bal.pdf",
            quando,
        )
        .unwrap();
        let lista = ler(&marcacoes(&pasta, "11/2026"));
        let rf = t(&lista, "revisao_fiscal");
        assert_eq!((rf.situacao, rf.automatica), (Situacao::Feita, false));
        assert_eq!(rf.visto, "Revisão em 04/12 11:00 com 1 erro");
        assert_eq!(t(&lista, "estoque").situacao, Situacao::Erro);
        assert_eq!(t(&lista, "efd_icms").situacao, Situacao::Feita);
        let rb = t(&lista, "revisao_balancete");
        assert_eq!(rb.situacao, Situacao::Feita);
        assert_eq!(rb.visto, "Revisão em 04/12 12:00 sem erro (2 de atenção)");
        // o resultado não mexe na marcação: depois de uma revisão com erro, marcar à mão continua valendo
        let gravado = json::ler(&arquivo_mes(&pasta, "11/2026")).unwrap();
        assert!(gravado["tarefas"]["Cd Produtos|revisao_balancete"]
            .get("situacao")
            .is_none());
        assert_eq!(competencia_de(11, 2026).as_deref(), Some("11/2026"));
        assert_eq!(competencia_de(13, 2026), None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    fn tarefa(depto: Depto, s: Situacao, eventos: &[(&str, Situacao)]) -> Tarefa {
        Tarefa {
            chave: String::new(),
            empresa: "X".into(),
            id: String::new(),
            nome: String::new(),
            depto,
            tipo: Tipo::Checklist,
            situacao: s,
            automatica: false,
            visto: String::new(),
            visto_em: None,
            motivo: String::new(),
            itens: Vec::new(),
            quando: String::new(),
            eventos: eventos
                .iter()
                .map(|(q, s)| {
                    (
                        NaiveDateTime::parse_from_str(q, "%Y-%m-%d %H:%M").unwrap(),
                        *s,
                    )
                })
                .collect(),
        }
    }

    #[test]
    fn dias_uteis() {
        assert_eq!(dias_uteis_entre(d(2026, 12, 4), d(2026, 12, 8)), 2);
        assert_eq!(somar_dias_uteis(d(2026, 12, 4), 1), d(2026, 12, 7));
        assert_eq!(somar_dias_uteis(d(2026, 12, 5), 0), d(2026, 12, 7));
    }

    #[test]
    fn previsao_e_queima() {
        use Situacao::*;
        let mut l = vec![
            tarefa(Depto::Folha, Feita, &[("2026-12-01 10:00", Feita)]),
            tarefa(Depto::Folha, Feita, &[("2026-12-02 10:00", Feita)]),
            tarefa(Depto::Folha, AFazer, &[]),
            tarefa(Depto::Balancete, AFazer, &[]),
            tarefa(Depto::Balancete, AFazer, &[]),
            tarefa(Depto::Balancete, AFazer, &[]),
            tarefa(Depto::Fiscal, Feita, &[]),
            tarefa(Depto::Impostos, AFazer, &[]),
        ];
        // hoje 04/12 (sexta): 4 dias úteis, 2 feitas no mês -> 0,5 por dia
        let (ritmo, p) = previsao(&l, "11/2026", d(2026, 12, 4));
        assert!((ritmo - 0.5).abs() < 1e-9);
        assert_eq!(p[0].data, Some(d(2026, 12, 8)));
        assert_eq!(p[0].rumo, Rumo::DepoisDaMeta);
        // Balancete: 1 + 3 abertas = 8 dias úteis -> 16/12, limite 07/12
        assert_eq!(p[1].data, Some(d(2026, 12, 16)));
        assert_eq!(p[1].rumo, Rumo::Atrasa(7));
        assert_eq!(p[2].rumo, Rumo::Feito);
        assert_eq!(p[3].rumo, Rumo::SemData);
        let q = queima(&l, "11/2026", d(2026, 12, 3));
        assert_eq!(q.iter().map(|(_, n)| *n).collect::<Vec<_>>(), vec![6, 5, 5]);
        l.truncate(3);
        let refs: Vec<&Tarefa> = l.iter().collect();
        assert_eq!(dia_de_fechar(&refs), None);
        assert_eq!(dia_de_fechar(&refs[..2]), Some(d(2026, 12, 2)));
    }

    #[test]
    fn tempos() {
        use Situacao::*;
        let t = tarefa(
            Depto::Fiscal,
            Aguardando,
            &[
                ("2026-12-01 10:00", Andamento),
                ("2026-12-02 10:00", Aguardando),
            ],
        );
        let agora = d(2026, 12, 4).and_hms_opt(10, 0, 0).unwrap();
        assert_eq!(
            tempo_por_situacao(&t, agora),
            vec![(Andamento, 1.0), (Aguardando, 2.0)]
        );
        assert_eq!(esperando_ha(&t, agora), Some(2.0));
    }

    #[test]
    fn restaurar_desfaz_so_o_que_ninguem_mexeu_depois() {
        let base = std::env::temp_dir().join(format!("central_restaurar_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("fechamento")).unwrap();
        let (comp, k) = ("11/2026", "Tecmobil|efd_icms");
        let grava = |v: &Value| {
            json::gravar(
                &arquivo_mes(&base, comp),
                &json!({ "competencia": comp, "tarefas": { k: v } }),
            )
            .unwrap()
        };
        let (a, b, c) = (
            json!({ "situacao": "andamento" }),
            json!({ "situacao": "feita" }),
            json!({ "situacao": "erro" }),
        );
        grava(&b);
        assert!(restaurar(&base, comp, k, Some(a.clone()), Some(&b)).unwrap());
        assert_eq!(guardada(&base, comp, k), Some(a.clone()));
        // outra gravação no meio: não mexe
        grava(&c);
        assert!(!restaurar(&base, comp, k, Some(a), Some(&b)).unwrap());
        assert_eq!(guardada(&base, comp, k), Some(c.clone()));
        // antes não havia nada gravado: a tarefa sai do arquivo
        assert!(restaurar(&base, comp, k, None, Some(&c)).unwrap());
        assert_eq!(guardada(&base, comp, k), None);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Arquivo do mês cortado no meio: nenhuma gravação passa por cima dele.
    #[test]
    fn mes_danificado_nao_e_regravado() {
        let base = std::env::temp_dir().join(format!("fech_danificado_{}", std::process::id()));
        let comp = "11/2026";
        let arq = arquivo_mes(&base, comp);
        std::fs::create_dir_all(arq.parent().unwrap()).unwrap();
        let quando = NaiveDate::from_ymd_opt(2026, 11, 30)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        let registra = |e: &str| {
            registrar_resultado(&base, comp, e, "revisao_balancete", 0, 0, "b.pdf", quando)
        };
        registra("Tecmobil").unwrap();
        registra("Gabardine").unwrap();
        assert_eq!(marcacoes(&base, comp).len(), 2);
        let inteiro = std::fs::read_to_string(&arq).unwrap();
        for ruim in [&inteiro[..inteiro.len() - 4], "", "[]", "{\"tarefas\": []}"] {
            std::fs::write(&arq, ruim).unwrap();
            assert!(registra("Perrone Móveis").is_err(), "{ruim}");
            assert!(alterar(&base, comp, "x|y", quando, |_| None).is_err());
            assert!(restaurar(&base, comp, "x|y", None, None).is_err());
            assert_eq!(std::fs::read_to_string(&arq).unwrap(), ruim);
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
}
