//! Importação de Extrato: o "Lançamentos BANCOS" (exportação detalhada do sistema da empresa) vira o TXT de
//! importação do Domínio, conferido lançamento por lançamento com o OFX do banco. Porta das planilhas
//! "Gera TXT - Gabardine - Itaú/Santander" (macros do módulo ModTecmobil), com a conciliação refeita a pedido do
//! escritório (03/12/2026): o que está no sistema e no OFX fica conciliado; o que só o OFX tem vira lançamento.
//!
//! Só existe em Rust (nasceu depois da etapa 4): não tem `.py` nem teste de paridade. As regras ficam no
//! cadastro (`cadastro/geral/importacao_extrato.json` e o arquivo da empresa); os bancos no `bancos.json`.

pub mod caixas_bancos;
mod profrotas;
pub mod sisplan;
pub mod stone;
pub mod tela;
pub mod vendas;

use crate::caminho;
use crate::conciliacao::{subconjunto, Celula};
use chrono::{Datelike, NaiveDate};
use nucleo::cadastro::{self, Cadastro};
use nucleo::empresas::Empresa;
use nucleo::py::texto_ou_vazio;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};

pub const AUTOMACAO: &str = "importacao_extrato";
/// Cadastro do desconto de duplicatas da empresa, à parte dos bancos: os `fundos` (com a conta de cada um) e as
/// `contas` dos clientes.
const DESCONTO: &str = "desconto_duplicatas.json";
/// Pasta, no cadastro da empresa, com as contas de cada banco (`"contas_por_banco": true`)
const POR_BANCO: &str = "contas_extrato";
pub const HISTORICO: &str = "importacao_extrato_historico.json";
/// Chave do histórico com as decisões da tela ("não lançar"), fora das empresas (a Home só olha as empresas).
pub const DECISOES: &str = "_decisoes";
pub const OBSERVACOES: &str = "_observacoes";

/// Situações de um lançamento (as mesmas da planilha).
pub const OK: &str = "OK";
pub const IGNORAR: &str = "IGNORAR";
pub const JA_LANCADO: &str = "JA LANCADO";
pub const FALTA_CONTA: &str = "FALTA CONTA";

#[derive(Debug, Clone, PartialEq)]
pub struct Erro(pub String);

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn erro<T>(msg: impl Into<String>) -> Result<T, Erro> {
    Err(Erro(msg.into()))
}

// ---------------------------------------------------------------- textos (as funções da macro)

/// `Norm` da macro: maiúsculas, sem acento, tab/quebra/";"/espaço duro viram espaço, travessão vira "-", o resto
/// fora do ASCII some; espaços repetidos viram um e as pontas saem.
pub fn norm(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        let k = match ch as u32 {
            9 | 10 | 13 | 59 | 160 => Some(' '),
            192..=197 | 224..=229 => Some('A'),
            199 | 231 => Some('C'),
            200..=203 | 232..=235 => Some('E'),
            204..=207 | 236..=239 => Some('I'),
            209 | 241 => Some('N'),
            210..=214 | 242..=246 => Some('O'),
            217..=220 | 249..=252 => Some('U'),
            8211 | 8212 => Some('-'),
            32..=126 => Some(ch.to_ascii_uppercase()),
            _ => None,
        };
        if let Some(k) = k {
            if !(k == ' ' && o.ends_with(' ')) {
                o.push(k);
            }
        }
    }
    o.trim_matches(' ').to_string()
}

fn so_digitos(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Tira a marca "[3-GAR] " do começo.
fn sem_marca(s: &str) -> String {
    match (s.starts_with('['), s.find(']')) {
        (true, Some(i)) => s[i + 1..].trim_matches(' ').to_string(),
        _ => s.to_string(),
    }
}

/// "3.3.04.0007 - JUROS ... (S)" -> "JUROS ...".
fn descricao(h: &str) -> String {
    let mut h = norm(h);
    let b = h.as_bytes();
    let classificacao = b.len() >= 14
        && [0, 2, 4, 5, 7, 8, 9, 10]
            .iter()
            .all(|i| b[*i].is_ascii_digit())
        && b[1] == b'.'
        && b[3] == b'.'
        && b[6] == b'.'
        && &h[11..14] == " - ";
    if classificacao {
        if let Some(i) = h.find(" - ") {
            h = h[i + 3..].to_string();
        }
    }
    h = sem_marca(&h);
    if let Some(r) = h.strip_prefix("RO - ") {
        h = r.to_string();
    }
    if let Some(r) = h.strip_suffix("(S)") {
        h = r.to_string();
    }
    h.trim_matches(' ').to_string()
}

fn esquerda(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// `TextoHist` da macro: o histórico do TXT.
pub fn texto_historico(
    hist: &str,
    nome: &str,
    contra: &str,
    obs: &str,
    doc: &str,
    credito: bool,
    prefixo: &str,
) -> String {
    let (h, n, ob) = (norm(hist), norm(nome), norm(obs));
    let mut d = norm(doc);
    let prefixo = norm(prefixo);
    if h.starts_with("TRANSFERENCIA") {
        let p = if prefixo.is_empty() {
            "VLR REF TRANSFERENCIA ENTRE BANCOS".to_string()
        } else {
            prefixo
        };
        return format!("{p} - {}", sem_marca(&norm(contra)))
            .trim_matches(' ')
            .to_string();
    }
    if n.is_empty() {
        let mut p = if prefixo.is_empty() {
            format!("VLR REF {}", descricao(hist))
        } else {
            prefixo.clone()
        };
        if !ob.is_empty() && ob != h && prefixo.is_empty() && !p.contains(&ob) {
            p = format!("{p} - {}", esquerda(&ob, 100));
        }
        return p.trim_matches(' ').to_string();
    }
    let p = if !prefixo.is_empty() {
        prefixo
    } else if h.starts_with("3.3.04.") || h.starts_with("4.1.04.") {
        format!("VLR REF {}", descricao(hist))
    } else if h.starts_with("ADIANTAMENTO") {
        "VLR REF ADIANTAMENTO".into()
    } else if credito {
        "VLR REF RECEBTO".into()
    } else {
        "VLR REF PAGTO".into()
    };
    if let Some(r) = d.strip_suffix(" NF") {
        d = r.trim_matches(' ').to_string();
    }
    let d = if d.is_empty() || d == "DESC_DOC" {
        String::new()
    } else if so_digitos(&d) {
        format!(" NF {d}")
    } else {
        format!(" DOC {d}")
    };
    format!("{p} {n}{d}")
}

/// Valor como o `Num` da macro: número da célula ou texto "1.234,56", arredondado em 2 casas.
fn num(c: &Celula) -> f64 {
    let v = match c {
        Celula::Int(i) => *i as f64,
        Celula::Num(f) => *f,
        Celula::Texto(t) => val(t),
        Celula::Bool(b) => f64::from(u8::from(*b)),
        _ => 0.0,
    };
    arred(v)
}

/// `Val` do VBA depois de trocar "1.234,56" por "1234.56": lê o começo que for número (espaços não contam).
fn val(t: &str) -> f64 {
    let mut s: String = t.trim().to_string();
    if s.contains(',') {
        s = s.replace('.', "").replace(',', ".");
    }
    let s: String = s.chars().filter(|c| *c != ' ').collect();
    let mut fim = 0;
    let (mut ponto, mut digito) = (false, false);
    for (i, c) in s.char_indices() {
        match c {
            '+' | '-' if i == 0 => {}
            '0'..='9' => digito = true,
            '.' if !ponto => ponto = true,
            _ => break,
        }
        fim = i + c.len_utf8();
    }
    if !digito {
        return 0.0;
    }
    s[..fim].parse().unwrap_or(0.0)
}

/// `WorksheetFunction.Round(v, 2)`: meio para longe do zero.
pub fn arred(v: f64) -> f64 {
    let c = (v * 100.0).abs();
    // corrige o erro binário (1.005 * 100 = 100.49999...) como o Excel faz com 15 algarismos
    let c: f64 = format!("{c:.9}").parse().unwrap_or(c);
    (c.round() / 100.0).copysign(v)
}

fn cents(v: f64) -> i64 {
    (arred(v) * 100.0).round() as i64
}

/// Texto da célula como o `CStr` do VBA (número inteiro sem ",0").
fn txt(c: &Celula) -> String {
    match c {
        Celula::Vazia => String::new(),
        Celula::Int(i) => i.to_string(),
        Celula::Num(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", *f as i64),
        Celula::Num(f) => f.to_string(),
        Celula::Texto(t) => t.clone(),
        Celula::Data(d) => d.format("%d/%m/%Y").to_string(),
        Celula::Bool(b) => if *b { "Verdadeiro" } else { "Falso" }.into(),
    }
}

/// Data da célula: data, texto "dd/mm/aaaa" ou número de série do Excel.
fn data(c: &Celula) -> Option<NaiveDate> {
    let serie = |n: f64| {
        (1.0..2_958_466.0).contains(&n).then(|| {
            NaiveDate::from_ymd_opt(1899, 12, 30).unwrap() + chrono::Duration::days(n as i64)
        })
    };
    match c {
        Celula::Int(i) => serie(*i as f64),
        Celula::Num(f) => serie(*f),
        outra => crate::conciliacao::como_data(outra),
    }
}

pub fn data_br(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// "1.234,56" (com sinal).
pub fn dinheiro(v: f64) -> String {
    crate::conciliacao::brl(arred(v))
}

// ---------------------------------------------------------------- cadastro

/// Uma conta bancária do `bancos.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct Banco {
    pub id: String,
    /// nome curto ("ITAÚ")
    pub banco: String,
    /// número da conta no OFX (ACCTID)
    pub conta_ofx: String,
    /// conta contábil do banco no Domínio
    pub contabil: String,
    /// nome do banco no sistema da empresa (coluna BANCO/CAIXA)
    pub sistema: String,
    /// nome no arquivo TXT ("ITAU")
    pub nome_txt: String,
    /// data de compensação (Santander) em vez da data de lançamento (Itaú)
    pub compensacao: bool,
    /// a data do CSV do Sisplan é a da coluna DtLanc (`"data_sisplan": "DtLanc"`), não a da DtCont
    pub dt_lanc: bool,
    /// o OFX do banco traz quem pagou ou recebeu no NAME, e só o tipo no MEMO (`"ofx_nome": true`, Sicoob): o texto do
    /// lançamento gerado e as regras usam os dois
    pub ofx_nome: bool,
    /// código da filial no Domínio para a última coluna do TXT (`"estabelecimento"` no `bancos.json`); vazio = o
    /// `codigo_dominio` da empresa
    pub filial: String,
    /// o extrato é a planilha da Stone (`"extrato": "stone"`), não o OFX
    pub stone: bool,
    /// a conta não tem extrato para conferir (`"extrato": "nenhum"`): cartões, que só existem no sistema
    pub sem_extrato: bool,
    /// a base é a planilha de vendas da operadora (`"vendas": "cielo"` ou `"stone"`), não o relatório do sistema
    pub vendas: Option<vendas::Operadora>,
    /// a taxa da planilha de vendas também entra (`"vendas_taxa": true`)
    pub vendas_taxa: bool,
    /// estabelecimento (Cielo) ou Stonecode do banco (`"vendas_codigo"`); vazio = todas as vendas da planilha
    pub vendas_codigo: String,
    /// `id` do banco onde o dinheiro das vendas cai (`"vendas_banco"`): a taxa que já está nele não entra de novo
    pub vendas_banco: String,
    /// a base são as planilhas do ProFrotas do mês (`"planilhas": "profrotas"`), não o relatório do sistema
    pub profrotas: bool,
    /// pasta das planilhas (`"pasta_planilhas"`, com `{aaaa}` e `{mm}`); vazio = a de extratos do mês
    pub pasta_planilhas: String,
    /// contas só deste banco (`"contas"` no `bancos.json`), antes das da empresa: o mesmo histórico e nome com
    /// contrapartida diferente em cada banco
    pub contas: Vec<Regra>,
    /// o cadastro de contas à parte deste banco (`"contas_por_banco": true` na empresa); `None` = usa o da empresa
    pub proprio: Option<Proprio>,
    /// é um fundo de desconto de duplicatas (`desconto_duplicatas.json`): usa só as contas desse arquivo, nunca as dos
    /// bancos, e os bancos nunca usam as dele
    pub desconto: bool,
}

/// O cadastro de contas de um banco só (`contas_extrato/{id}.json`): o que muda em um banco não chega nos outros, menos
/// as contas de fornecedor, que ficam no arquivo da empresa e valem para todos (pedido do escritório, 28/12/2026).
/// `Banco::contas` tem as duas juntas; na mesma chave, vale a do banco.
#[derive(Debug, Clone, PartialEq)]
pub struct Proprio {
    pub arquivo: PathBuf,
    /// regras do OFX: as gerais e as deste banco
    pub ofx: Vec<RegraOfx>,
    /// as chaves de `Banco::contas` que vêm do arquivo da empresa (fornecedores)
    comuns: HashSet<(String, String)>,
    /// o que o arquivo leva quando é criado: as contas (menos as de fornecedor) e as regras do OFX que a empresa tinha
    inicial: Value,
}

/// histórico + nome -> conta (aba Contas da planilha).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Regra {
    pub historico: String,
    pub nome: String,
    pub conta: String,
    pub prefixo: String,
    /// lado em que a conta foi cadastrada: crédito (entrada, `Some(true)`) ou débito (saída, `Some(false)`);
    /// `None` nas gravadas antes da v5.40
    pub lado: Option<bool>,
    /// quando a conta foi gravada pela tela (`AAAA-MM-DDTHH:MM:SS`); vazio nas gravadas antes da v5.40
    pub cadastrada: String,
}

impl Regra {
    /// A regra como fica no cadastro (só os campos preenchidos).
    fn para_json(&self) -> Value {
        let mut v = json!({"historico": self.historico, "nome": self.nome, "conta": self.conta});
        if !self.prefixo.is_empty() {
            v["prefixo"] = json!(self.prefixo);
        }
        if let Some(credito) = self.lado {
            v["lado"] = json!(if credito { "credito" } else { "debito" });
        }
        if !self.cadastrada.is_empty() {
            v["cadastrada"] = json!(self.cadastrada);
        }
        v
    }
}

/// Lançamento que só o OFX tem: pelo texto do OFX, o histórico com que ele entra (e que acha a conta nas regras).
#[derive(Debug, Clone, PartialEq)]
pub struct RegraOfx {
    pub textos: Vec<String>,
    pub chave: String,
    pub com_memo: bool,
    /// só entradas (`Some(true)`), só saídas (`Some(false)`) ou as duas (`None`): `"tipo"` no cadastro
    pub entrada: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub empresa: String,
    pub codigo_dominio: String,
    pub codigo_sistema: String,
    pub pasta: String,
    pub bancos: Vec<Banco>,
    pub contas: Vec<Regra>,
    /// códigos das contas de fornecedor (`"contas_fornecedores"`), que os bancos com cadastro à parte compartilham
    pub fornecedores: HashSet<String>,
    pub ofx: Vec<RegraOfx>,
    pub ofx_entrada: String,
    pub ofx_saida: String,
    pub folga: i64,
    pub extratos: String,
    pub arquivo_sistema: String,
    /// pasta do ano (`{pasta}\\AAAA\\...`) onde o Lançamentos BANCOS fica com o "MM-AAAA" no nome; vazio = na pasta
    /// de extratos do mês
    pub sistema_no_ano: String,
    /// subpasta do mês onde fica o relatório do sistema (Cd: `RELATORIOS`); vazio = a pasta de extratos do mês
    pub pasta_sistema: String,
    /// outra pasta com relatórios do Sisplan (a da empresa do grupo que os exporta), olhada antes da do mês; caminho
    /// completo, com `{aaaa}` e `{mm}`
    pub outra_pasta_sistema: String,
    /// o relatório do sistema é o PDF ou o CSV do Sisplan (`"sistema": "sisplan"`), também nas subpastas
    pub sisplan: bool,
    pub pasta_txt: String,
    pub colunas: BTreeMap<String, String>,
    /// Extrato de Caixas / Bancos: a chave da conta pelo texto do histórico (`regras_sistema`)
    pub regras_sistema: Vec<caixas_bancos::RegraTexto>,
    /// Extrato de Caixas / Bancos: razões sociais que nunca dão a conta sozinhas (`nomes_por_historico`)
    pub nomes_por_historico: Vec<String>,
    pub agrupado: String,
    pub rodape: String,
    /// código -> tipo ("A" analítica, "S" sintética, "" sem tipo); `None` sem plano_contas.csv
    pub plano: Option<HashMap<String, String>>,
    /// arquivo da empresa no cadastro, onde a tela grava as contas
    pub arquivo_empresa: PathBuf,
    /// contas do desconto de duplicatas (clientes e juros), só para os fundos
    pub contas_desconto: Vec<Regra>,
    /// arquivo da empresa onde a tela grava as contas do desconto de duplicatas
    pub arquivo_desconto: PathBuf,
}

impl Config {
    /// O arquivo do cadastro onde ficam as contas do banco ou do fundo escolhido.
    pub fn arquivo_de<'a>(&'a self, banco: &'a Banco) -> &'a Path {
        if banco.desconto {
            &self.arquivo_desconto
        } else if let Some(p) = &banco.proprio {
            &p.arquivo
        } else {
            &self.arquivo_empresa
        }
    }

    /// [`Config::arquivo_de`] pronto para gravar: o banco com cadastro à parte que ainda não tem arquivo ganha o dele,
    /// com as contas que valiam até ali.
    pub fn arquivo_para_gravar<'a>(&'a self, banco: &'a Banco) -> Result<&'a Path, Erro> {
        let arq = self.arquivo_de(banco);
        if let Some(p) = banco.proprio.as_ref().filter(|_| !arq.exists()) {
            let falha = |e: String| Erro(format!("{}: {e}", arq.display()));
            if let Some(pasta) = arq.parent() {
                std::fs::create_dir_all(pasta).map_err(|e| falha(e.to_string()))?;
            }
            nucleo::json::gravar(arq, &p.inicial).map_err(|e| falha(e.to_string()))?;
        }
        Ok(arq)
    }

    /// As contas que a tela "Contas cadastradas" mostra para o banco, em ordem.
    pub fn contas_cadastradas(&self, banco: &Banco) -> Result<Vec<Regra>, Erro> {
        if banco.proprio.is_some() {
            return Ok(em_ordem(banco.contas.clone()));
        }
        contas_da_empresa(self.arquivo_de(banco))
    }

    /// A conta gravada para esse nome é de fornecedor, e vale para todos os bancos? `marcado` é o que a pessoa escolheu
    /// na tela; sem escolha, vale a lista de contas de fornecedor da empresa. `None` = não se aplica: os bancos não têm
    /// cadastro à parte, a regra não é de um nome só ("*" ou vazio) ou a conta não é um código (IGNORAR).
    pub fn de_fornecedor(
        &self,
        banco: &Banco,
        nome: &str,
        conta: &str,
        marcado: Option<bool>,
    ) -> Option<bool> {
        let (nome, conta) = (norm(nome), norm(conta));
        if banco.proprio.is_none() || nome.is_empty() || nome == "*" || !so_digitos(&conta) {
            return None;
        }
        Some(marcado.unwrap_or_else(|| self.fornecedores.contains(conta.trim_start_matches('0'))))
    }

    /// Grava (ou apaga, com conta vazia) a conta de histórico + nome no lugar certo: a de fornecedor, no arquivo da
    /// empresa; as outras, no do banco. `lado` = crédito (entrada) ou débito (saída) do lançamento que pediu a conta;
    /// `None` mantém o que estava. Devolve se ela vale para todos os bancos.
    pub fn gravar(
        &self,
        banco: &Banco,
        historico: &str,
        nome: &str,
        conta: &str,
        marcado: Option<bool>,
        lado: Option<bool>,
    ) -> Result<bool, Erro> {
        let arq = self.arquivo_para_gravar(banco)?;
        let Some(p) = &banco.proprio else {
            gravar_conta(arq, historico, nome, conta, lado)?;
            return Ok(!banco.desconto);
        };
        // a conta pode mudar de arquivo (do banco para o da empresa): o lado vai junto
        let (h, n) = (norm(historico), norm(nome));
        let lado = lado.or_else(|| {
            let r = banco
                .contas
                .iter()
                .find(|r| r.historico == h && r.nome == n);
            r.and_then(|r| r.lado)
        });
        let comum = if norm(conta).is_empty() {
            p.comuns.contains(&(norm(historico), norm(nome)))
        } else {
            self.de_fornecedor(banco, nome, conta, marcado) == Some(true)
        };
        if !comum {
            gravar_conta(arq, historico, nome, conta, lado)?;
            return Ok(false);
        }
        self.guardar_fornecedor(conta)?;
        gravar_conta(&self.arquivo_empresa, historico, nome, conta, lado)?;
        // a do banco valeria antes da de todos
        gravar_conta(arq, historico, nome, "", None)?;
        Ok(true)
    }

    /// A conta marcada como de fornecedor na tela entra na lista da empresa, para não precisar marcar de novo.
    fn guardar_fornecedor(&self, conta: &str) -> Result<(), Erro> {
        let c = norm(conta).trim_start_matches('0').to_string();
        if c.is_empty() || self.fornecedores.contains(&c) {
            return Ok(());
        }
        let arq = &self.arquivo_empresa;
        let mut d = cadastro::ler(arq, json!({})).map_err(|e| Erro(e.to_string()))?;
        let Some(o) = d.as_object_mut() else {
            return erro(format!("{}: deve ser um objeto {{ ... }}", arq.display()));
        };
        let lista = o.entry("contas_fornecedores").or_insert_with(|| json!([]));
        if let Some(a) = lista.as_array_mut() {
            if !a.iter().any(|x| x.as_str() == Some(&c)) {
                a.push(json!(c));
            }
        }
        nucleo::json::gravar(arq, &d).map_err(|e| Erro(format!("{}: {e}", arq.display())))
    }

    /// A regra vem do arquivo da empresa e vale para todos os bancos, num banco com cadastro à parte?
    pub fn e_comum(banco: &Banco, r: &Regra) -> bool {
        let chave = (r.historico.clone(), r.nome.clone());
        banco
            .proprio
            .as_ref()
            .is_some_and(|p| p.comuns.contains(&chave))
    }

    /// As regras do OFX que valem para o banco.
    pub fn regras_ofx<'a>(&'a self, banco: &'a Banco) -> &'a [RegraOfx] {
        banco.proprio.as_ref().map_or(&self.ofx, |p| &p.ofx)
    }
}

fn texto_de(v: &Value, k: &str) -> String {
    texto_ou_vazio(v.get(k)).trim().to_string()
}

fn lista_textos(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|x| norm(&texto_ou_vazio(Some(x)))).collect(),
        Some(Value::String(s)) => vec![norm(s)],
        _ => Vec::new(),
    }
}

/// A `filial` do estabelecimento (pelo `id`) no `empresa.json`; vazio sem estabelecimento ou sem filial.
fn filial_do_estabelecimento(dados: &Value, id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    dados
        .get("estabelecimentos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|e| texto_de(e, "id") == id)
        .map(|e| texto_de(e, "filial"))
        .unwrap_or_default()
}

/// O lançamento é da empresa (coluna E): `codigo_sistema` é um código, uma lista ("1,2,3") ou "*" (todos: a
/// C D F lança as três filiais nos mesmos bancos, com as mesmas contas).
pub fn da_empresa(cfg: &Config, e: &str) -> bool {
    cfg.codigo_sistema == "*" || cfg.codigo_sistema.split(',').any(|c| c.trim() == e)
}

/// A lista `contas` (histórico + nome -> conta) de um objeto do cadastro.
fn ler_contas(v: &Value) -> Vec<Regra> {
    v.get("contas")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|c| Regra {
            historico: norm(&texto_de(c, "historico")),
            nome: norm(&texto_de(c, "nome")),
            conta: norm(&texto_de(c, "conta")),
            prefixo: norm(&texto_de(c, "prefixo")),
            lado: match norm(&texto_de(c, "lado")).as_str() {
                "CREDITO" => Some(true),
                "DEBITO" => Some(false),
                _ => None,
            },
            cadastrada: norm(&texto_de(c, "cadastrada")),
        })
        .filter(|c| !c.historico.is_empty())
        .collect()
}

/// O `"tipo"` da regra: só entradas (`Some(true)`), só saídas (`Some(false)`) ou as duas (`None`).
fn entrada_ou_saida(regra: &Value) -> Option<bool> {
    match norm(&texto_de(regra, "tipo")).as_str() {
        "ENTRADA" | "CREDITO" => Some(true),
        "SAIDA" | "DEBITO" => Some(false),
        _ => None,
    }
}

/// As regras do OFX (`regras`) de um objeto `ofx` do cadastro.
fn ler_regras_ofx(o: &Value) -> Vec<RegraOfx> {
    o.get("regras")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|x| RegraOfx {
            textos: lista_textos(x.get("texto")),
            chave: norm(&texto_de(x, "chave")),
            com_memo: x.get("com_memo") != Some(&Value::Bool(false)),
            entrada: entrada_ou_saida(x),
        })
        .filter(|x| !x.chave.is_empty() && !x.textos.is_empty())
        .collect()
}

/// Dá a cada banco o cadastro de contas dele (`contas_extrato/{id}.json`), junto com as de fornecedor da empresa.
/// Enquanto o arquivo não existe, valem todas as da empresa, com as que o banco já tinha no `bancos.json` por cima. Os fundos de desconto ficam como estão.
fn separar_por_banco(
    cad: &Cadastro,
    emp: &Empresa,
    contas: &[Regra],
    fornecedores: &HashSet<String>,
    bancos: &mut [Banco],
) -> Result<(), Erro> {
    let ler = |arq: &Path| cadastro::ler(arq, json!({})).map_err(|e| Erro(e.to_string()));
    let pasta = emp.pasta_cadastro.join(POR_BANCO);
    // as regras sem as da empresa: a pasta dos bancos não tem o arquivo da automação
    let sem_empresa = Empresa {
        pasta_cadastro: pasta.clone(),
        ..emp.clone()
    };
    let geral = cad
        .regras(&sem_empresa, AUTOMACAO)
        .map_err(|e| Erro(e.to_string()))?;
    let da_empresa = ler(&emp.pasta_cadastro.join(format!("{AUTOMACAO}.json")))?;
    let ofx_de = |v: &Value| v.get("ofx").cloned().unwrap_or(json!({}));
    let chave = |r: &Regra| (r.historico.clone(), r.nome.clone());
    let (de_todos, do_banco): (Vec<&Regra>, Vec<&Regra>) = contas.iter().partition(|r| {
        !r.nome.is_empty()
            && r.nome != "*"
            && fornecedores.contains(r.conta.trim_start_matches('0'))
    });
    let mut usados = HashSet::new();
    for b in bancos.iter_mut().filter(|b| !b.desconto) {
        let nome: String =
            b.id.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect();
        if nome.is_empty() || !usados.insert(nome.clone()) {
            return erro(format!(
                "bancos.json: com as contas separadas por banco, cada banco precisa de um \"id\" só dele ({}).",
                b.banco
            ));
        }
        let proprias = Regras::new(&b.contas);
        let iniciais: Vec<Value> = b
            .contas
            .iter()
            .chain(
                do_banco
                    .iter()
                    .copied()
                    .filter(|r| proprias.achar(&r.historico, &r.nome).is_none()),
            )
            .map(Regra::para_json)
            .collect();
        let inicial = json!({"contas": iniciais, "ofx": ofx_de(&da_empresa)});
        let arquivo = pasta.join(format!("{nome}.json"));
        let atual = if arquivo.exists() {
            ler(&arquivo)?
        } else {
            inicial.clone()
        };
        b.contas = ler_contas(&atual);
        let so_dele: HashSet<_> = b.contas.iter().map(chave).collect();
        let comuns: Vec<Regra> = de_todos
            .iter()
            .filter(|r| !so_dele.contains(&chave(r)))
            .map(|r| (*r).clone())
            .collect();
        b.proprio = Some(Proprio {
            arquivo,
            ofx: ler_regras_ofx(&cadastro::juntar(&ofx_de(&geral), &ofx_de(&atual))),
            comuns: comuns.iter().map(chave).collect(),
            inicial,
        });
        b.contas.extend(comuns);
    }
    Ok(())
}

/// As regras da automação para a empresa (geral -> perfil -> empresa), os bancos e o plano.
pub fn config(cad: &Cadastro, emp: &Empresa) -> Result<Config, Erro> {
    let r = cad
        .regras(emp, AUTOMACAO)
        .map_err(|e| Erro(e.to_string()))?;
    let arquivo_desconto = emp.pasta_cadastro.join(DESCONTO);
    let desconto = cadastro::ler(&arquivo_desconto, json!({})).map_err(|e| Erro(e.to_string()))?;
    let fundos = desconto.get("fundos").and_then(Value::as_array);
    let mut bancos: Vec<Banco> = cadastro::bancos(emp)
        .map_err(|e| Erro(e.to_string()))?
        .iter()
        .map(|b| (b, false))
        .chain(fundos.into_iter().flatten().map(|f| (f, true)))
        .map(|(b, desconto)| Banco {
            id: texto_de(b, "id"),
            banco: texto_de(b, "banco"),
            conta_ofx: texto_de(b, "conta"),
            contabil: texto_de(b, "contabil"),
            sistema: texto_de(b, "sistema"),
            nome_txt: texto_de(b, "nome_txt"),
            compensacao: norm(&texto_de(b, "data")) == "COMPENSACAO",
            dt_lanc: norm(&texto_de(b, "data_sisplan")) == "DTLANC",
            ofx_nome: b.get("ofx_nome") == Some(&Value::Bool(true)),
            filial: filial_do_estabelecimento(&emp.dados, &texto_de(b, "estabelecimento")),
            stone: norm(&texto_de(b, "extrato")) == "STONE",
            sem_extrato: desconto
                || norm(&texto_de(b, "extrato")) == "NENHUM"
                || norm(&texto_de(b, "planilhas")) == profrotas::TIPO,
            vendas: vendas::Operadora::do_cadastro(&texto_de(b, "vendas")),
            vendas_taxa: b.get("vendas_taxa") == Some(&Value::Bool(true)),
            vendas_codigo: texto_de(b, "vendas_codigo"),
            vendas_banco: texto_de(b, "vendas_banco"),
            profrotas: norm(&texto_de(b, "planilhas")) == profrotas::TIPO,
            pasta_planilhas: texto_de(b, "pasta_planilhas"),
            contas: ler_contas(b),
            proprio: None,
            desconto,
        })
        .collect();
    let contas = ler_contas(&r);
    let fornecedores: HashSet<String> = lista_textos(r.get("contas_fornecedores"))
        .iter()
        .map(|c| c.trim_start_matches('0').to_string())
        .collect();
    if r.get("contas_por_banco") == Some(&Value::Bool(true)) {
        separar_por_banco(cad, emp, &contas, &fornecedores, &mut bancos)?;
    }
    let o = r.get("ofx").cloned().unwrap_or(json!({}));
    let ofx = ler_regras_ofx(&o);
    let colunas = r
        .get("colunas")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), norm(&texto_ou_vazio(Some(v)))))
                .collect()
        })
        .unwrap_or_default();
    let plano = cadastro::plano(emp).map(|p| {
        p.into_iter()
            .map(|(cod, l)| {
                let tipo = norm(l.get("tipo").map(String::as_str).unwrap_or(""));
                (norm(&cod), esquerda(&tipo, 1))
            })
            .collect()
    });
    let ou = |k: &str, padrao: &str| {
        let t = texto_de(&r, k);
        if t.is_empty() {
            padrao.to_string()
        } else {
            t
        }
    };
    Ok(Config {
        empresa: emp.nome.clone(),
        codigo_dominio: texto_de(&emp.dados, "codigo_dominio"),
        codigo_sistema: {
            let c = norm(&texto_de(&r, "codigo_sistema"));
            if c.is_empty() {
                "1".into()
            } else {
                c
            }
        },
        pasta: emp.pasta.clone(),
        bancos,
        contas,
        fornecedores,
        ofx,
        ofx_entrada: norm(&texto_de(&o, "entrada")),
        ofx_saida: norm(&texto_de(&o, "saida")),
        folga: r.get("dias_de_folga").and_then(Value::as_i64).unwrap_or(5),
        extratos: ou("extratos", "EXTRATOS"),
        arquivo_sistema: norm(&ou("arquivo_sistema", "BANCOS")),
        sistema_no_ano: texto_de(&r, "sistema_no_ano"),
        pasta_sistema: texto_de(&r, "pasta_sistema"),
        outra_pasta_sistema: texto_de(&r, "outra_pasta_sistema"),
        sisplan: norm(&texto_de(&r, "sistema")) == sisplan::TIPO,
        pasta_txt: ou("pasta_txt", "IMPORTAÇÃO"),
        colunas,
        regras_sistema: caixas_bancos::ler_regras(&r),
        nomes_por_historico: lista_textos(r.get("nomes_por_historico")),
        agrupado: norm(&ou("agrupado", "D I V E R S O S")),
        rodape: norm(&ou("rodape", "SALDO INICIAL")),
        plano,
        arquivo_empresa: emp.pasta_cadastro.join(format!("{AUTOMACAO}.json")),
        contas_desconto: ler_contas(&desconto),
        arquivo_desconto,
    })
}

/// A empresa pedida pela Central no cadastro acima de `base`, se tiver a automação ligada.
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
            "A Importação de Extrato não está ligada no cadastro da {}.",
            emp.nome
        ));
    }
    config(&cad, emp).map_err(|e| e.0)
}

/// Grava (ou apaga, com conta vazia) a conta de histórico + nome no arquivo do cadastro (o da empresa, o do banco ou o
/// do desconto: [`Config::gravar`] escolhe), com a data de agora e o `lado` (`None` mantém o que estava).
pub fn gravar_conta(
    arq: &Path,
    historico: &str,
    nome: &str,
    conta: &str,
    lado: Option<bool>,
) -> Result<(), Erro> {
    let mut d = cadastro::ler(arq, json!({})).map_err(|e| Erro(e.to_string()))?;
    if !d.is_object() {
        return erro(format!("{}: deve ser um objeto {{ ... }}", arq.display()));
    }
    let (h, n, c) = (norm(historico), norm(nome), norm(conta));
    let lista = d
        .as_object_mut()
        .unwrap()
        .entry("contas")
        .or_insert_with(|| json!([]));
    if !lista.is_array() {
        *lista = json!([]);
    }
    let a = lista.as_array_mut().unwrap();
    let igual = |r: &Value| norm(&texto_de(r, "historico")) == h && norm(&texto_de(r, "nome")) == n;
    let antes = a.iter().find(|r| igual(r));
    let antes = antes.and_then(|r| r.get("lado").cloned());
    a.retain(|r| !igual(r));
    if !c.is_empty() {
        let mut nova = Regra {
            historico: h,
            nome: n,
            conta: c,
            lado,
            cadastrada: chrono::Local::now().format(QUANDO).to_string(),
            ..Default::default()
        }
        .para_json();
        if let (None, Some(l)) = (lado, antes) {
            nova["lado"] = l;
        }
        a.push(nova);
        a.sort_by(|x, y| {
            (texto_de(x, "historico"), texto_de(x, "nome"))
                .cmp(&(texto_de(y, "historico"), texto_de(y, "nome")))
        });
    }
    nucleo::json::gravar(arq, &d).map_err(|e| Erro(format!("{}: {e}", arq.display())))
}

/// As contas que estão no arquivo da empresa (histórico + nome -> conta), em ordem, para a tela "Contas
/// cadastradas" mudar ou apagar (pedido do escritório, 14/12/2026). As do cadastro geral ficam de fora: lá não se
/// grava pela tela.
pub fn contas_da_empresa(arq: &Path) -> Result<Vec<Regra>, Erro> {
    let d = cadastro::ler(arq, json!({})).map_err(|e| Erro(e.to_string()))?;
    Ok(em_ordem(ler_contas(&d)))
}

/// Como a data do cadastro da conta fica gravada.
const QUANDO: &str = "%Y-%m-%dT%H:%M:%S";

/// A data e a hora em que a conta foi gravada (`None` nas de antes da v5.40).
pub fn cadastrada_em(r: &Regra) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(&r.cadastrada, QUANDO).ok()
}

/// Da mais nova para a mais antiga; as sem data ficam no fim, na ordem em que estavam (histórico e nome).
pub fn mais_novas_primeiro(v: &mut [Regra]) {
    v.sort_by_key(|r| std::cmp::Reverse(cadastrada_em(r)));
}

/// A conta aparece em (crédito, débito)? Pelo lado gravado com ela, pela regra do extrato que leva ao histórico
/// (só entradas ou só saídas) e pelos lançamentos do mês aberto que usam essa conta. As duas falsas = ainda não se sabe.
pub fn lados(r: &Regra, ofx: &[RegraOfx], lancs: &[Lanc]) -> (bool, bool) {
    let chave = format!("{}|{}", r.historico, r.nome);
    let do_extrato = ofx.iter().filter(|o| o.chave == r.historico);
    let dos_lancs = lancs.iter().filter(|l| l.regra == chave);
    r.lado
        .into_iter()
        .chain(do_extrato.filter_map(|o| o.entrada))
        .chain(dos_lancs.map(|l| l.credito > 0.0))
        .fold((false, false), |(c, d), credito| {
            (c || credito, d || !credito)
        })
}

fn em_ordem(mut v: Vec<Regra>) -> Vec<Regra> {
    v.sort_by(|a, b| (&a.historico, &a.nome).cmp(&(&b.historico, &b.nome)));
    v
}

/// A conta digitada na tela "Contas cadastradas" pode ir para o cadastro? `None` = pode; senão o motivo.
pub fn conta_recusada(conta: &str, plano: Option<&HashMap<String, String>>) -> Option<String> {
    let sit = valida_conta(conta, plano);
    (sit != OK && sit != IGNORAR && sit != JA_LANCADO).then_some(sit)
}

/// Contrapartida de um lançamento que só o extrato tem, gravada no arquivo do cadastro: a regra do OFX (o texto do
/// extrato, só para entradas ou só para saídas, vira o histórico `historico`) e a conta desse histórico. Vale para
/// os próximos meses e para os bancos que usam esse arquivo. Devolve o histórico gravado.
pub fn gravar_regra_ofx(
    arq: &Path,
    texto: &str,
    entrada: bool,
    historico: &str,
    conta: &str,
) -> Result<String, Erro> {
    let (t, c) = (norm(texto), norm(conta));
    if t.is_empty() {
        return erro("Falta o texto do extrato.");
    }
    if c.is_empty() {
        return erro("Falta a conta.");
    }
    let h = {
        let h = norm(historico);
        if h.is_empty() {
            t.clone()
        } else {
            h
        }
    };
    let tipo = if entrada { "entrada" } else { "saida" };
    let id: String = format!("tela_{tipo}_{t}")
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    let mut d = cadastro::ler(arq, json!({})).map_err(|e| Erro(e.to_string()))?;
    if !d.is_object() {
        return erro(format!("{}: deve ser um objeto {{ ... }}", arq.display()));
    }
    let o = d
        .as_object_mut()
        .unwrap()
        .entry("ofx")
        .or_insert_with(|| json!({}));
    if !o.is_object() {
        *o = json!({});
    }
    let regras = o
        .as_object_mut()
        .unwrap()
        .entry("regras")
        .or_insert_with(|| json!([]));
    if !regras.is_array() {
        *regras = json!([]);
    }
    let a = regras.as_array_mut().unwrap();
    a.retain(|r| texto_de(r, "id") != id);
    a.push(json!({"id": id, "texto": [t], "tipo": tipo, "chave": h}));
    nucleo::json::gravar(arq, &d).map_err(|e| Erro(format!("{}: {e}", arq.display())))?;
    gravar_conta(arq, &h, "", &c, Some(entrada))?;
    Ok(h)
}

// ---------------------------------------------------------------- Lançamentos BANCOS

/// Uma linha do Lançamentos BANCOS.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LinhaSistema {
    pub banco: String,
    pub e: String,
    pub data: Option<NaiveDate>,
    pub tipo: String,
    pub interno: String,
    pub doc: String,
    pub credito: f64,
    pub debito: f64,
    pub historico: String,
    pub contra: String,
    pub obs: String,
    pub nome: String,
    /// nome que acha a conta: o NOME, ou a CONTRA PARTIDA na transferência; " (E=x)" se for de outra empresa
    pub chave_nome: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Importado {
    pub arquivo: String,
    pub linhas: Vec<LinhaSistema>,
    pub saldo_inicial: f64,
    pub saldo_final: f64,
    pub creditos: f64,
    pub debitos: f64,
    pub repetidos: usize,
    /// nome do banco no arquivo (1ª linha)
    pub banco: String,
    /// todos os bancos do arquivo (o relatório de contas pagas traz vários; o Lançamentos BANCOS, um)
    pub bancos: Vec<String>,
    /// avisos da leitura (ex.: juros e descontos do relatório de contas pagas)
    pub avisos: Vec<String>,
    /// veio do relatório de contas pagas (só saídas, sem saldo para conferir)
    pub so_pagamentos: bool,
    /// veio da planilha de vendas da operadora do cartão (sem saldo para conferir)
    pub vendas: bool,
}

/// `ImportarArquivo` da macro, sem gravar nada: confere as colunas, recusa o arquivo agrupado e o que não fecha o
/// saldo, e confere o banco escolhido. `banco = None` aceita o banco que vier (para achar o arquivo de cada banco).
pub fn importar(
    cfg: &Config,
    arquivo: &str,
    celulas: &[Vec<Celula>],
    banco: Option<&Banco>,
) -> Result<Importado, Erro> {
    if celulas.is_empty() {
        return erro("NÃO IMPORTADO: arquivo vazio.");
    }
    if e_pagar_baixadas(celulas) {
        return importar_pagar_baixadas(arquivo, celulas, banco);
    }
    if e_pagamentos_scom(celulas) {
        return importar_pagamentos_scom(arquivo, celulas, banco);
    }
    if caixas_bancos::e_relatorio(celulas) {
        return caixas_bancos::importar(cfg, arquivo, celulas, banco);
    }
    let mut col: HashMap<String, usize> = HashMap::new();
    for (c, cel) in celulas[0].iter().enumerate() {
        let t = norm(&txt(cel));
        if !t.is_empty() {
            col.entry(t).or_insert(c);
        }
    }
    let nome_col = |k: &str| cfg.colunas.get(k).cloned().unwrap_or_default();
    let obrig = [
        "banco",
        "empresa",
        "data",
        "tipo",
        "documento",
        "credito",
        "debito",
        "saldo",
        "historico",
        "contra",
        "obs",
        "nome",
        "interno",
    ];
    let mut idx: HashMap<&str, usize> = HashMap::new();
    for k in obrig {
        let nome = nome_col(k);
        match col.get(&nome) {
            Some(i) => {
                idx.insert(k, *i);
            }
            None => {
                return erro(format!(
                    "NÃO IMPORTADO: falta a coluna '{nome}'. Exporte a tela Lançamentos BANCOS com todas as colunas (ou, em outro sistema, o relatório \"Relação Das Contas a Pagar Baixadas\" do RP One)."
                ))
            }
        }
    }
    let i_comp = col.get(&nome_col("compensacao")).copied();
    let cel = |l: &Vec<Celula>, k: &str| l.get(idx[k]).cloned().unwrap_or(Celula::Vazia);
    for (r, l) in celulas.iter().enumerate().skip(1) {
        if l.iter()
            .any(|c| matches!(c, Celula::Texto(t) if norm(t) == cfg.agrupado))
        {
            return erro(format!(
                "NÃO IMPORTADO: este arquivo está agrupado (linha {} = {}). Use a exportação detalhada.",
                r + 1,
                cfg.agrupado
            ));
        }
    }
    let mut linhas = Vec::new();
    let (mut sc, mut sd, mut si, mut sf) = (0.0, 0.0, 0.0, 0.0);
    let mut rodape: Option<&Vec<Celula>> = None;
    let mut usados = HashSet::new();
    let mut repetidos = 0;
    let mut banco_arq = String::new();
    for l in celulas.iter().skip(1) {
        let t = norm(&txt(&cel(l, "banco")));
        if t.starts_with(&cfg.rodape) {
            rodape = Some(l);
            let depois = t.find(':').map(|i| &t[i + 1..]).unwrap_or("");
            si = arred(val(depois.trim()));
            sf = num(&Celula::Texto(txt(&cel(l, "saldo"))));
            continue;
        }
        if t.is_empty() {
            continue;
        }
        if banco_arq.is_empty() {
            banco_arq = t.clone();
        }
        if let Some(b) = banco {
            let esperado = norm(&b.sistema);
            if !esperado.is_empty() && t != esperado {
                return erro(format!(
                    "NÃO IMPORTADO: o banco escolhido é o {} ({}) e o arquivo tem o banco {t}.",
                    b.banco, b.sistema
                ));
            }
        }
        let (cr, db) = (num(&cel(l, "credito")), num(&cel(l, "debito")));
        let mut dt = data(&cel(l, "data"));
        if banco.is_some_and(|b| b.compensacao) {
            if let Some(d) = i_comp.and_then(|i| l.get(i)).and_then(data) {
                dt = Some(d);
            }
        }
        let e = norm(&txt(&cel(l, "empresa")));
        let historico = norm(&txt(&cel(l, "historico")));
        let contra = norm(&txt(&cel(l, "contra")));
        let nome = norm(&txt(&cel(l, "nome")));
        let mut chave_nome = if historico.starts_with("TRANSFERENCIA") {
            contra.clone()
        } else {
            nome.clone()
        };
        if !da_empresa(cfg, &e) {
            chave_nome = format!("{chave_nome} (E={e})")
                .trim_matches(' ')
                .to_string();
        }
        let interno = norm(&txt(&cel(l, "interno")));
        if !usados.insert(interno.clone()) {
            repetidos += 1;
        }
        sc += cr;
        sd += db;
        linhas.push(LinhaSistema {
            banco: txt(&cel(l, "banco")).trim().to_string(),
            e,
            data: dt,
            tipo: norm(&txt(&cel(l, "tipo"))),
            interno,
            doc: norm(&txt(&cel(l, "documento"))),
            credito: cr,
            debito: db,
            historico,
            contra,
            obs: norm(&txt(&cel(l, "obs"))),
            nome,
            chave_nome,
        });
    }
    if linhas.is_empty() {
        return erro("NÃO IMPORTADO: nenhum lançamento encontrado.");
    }
    let (sc, sd) = (arred(sc), arred(sd));
    let Some(rod) = rodape else {
        return erro(format!(
            "NÃO IMPORTADO: não achei a linha final '{}'. O arquivo pode estar cortado.",
            cfg.rodape
        ));
    };
    if (sc - num(&cel(rod, "credito"))).abs() > 0.004
        || (sd - num(&cel(rod, "debito"))).abs() > 0.004
        || (si + sc - sd - sf).abs() > 0.004
    {
        return erro(format!(
            "NÃO IMPORTADO: o saldo não fecha.\nCréditos {} / Débitos {} / Saldo calculado {} / Saldo do arquivo {}",
            dinheiro(sc),
            dinheiro(sd),
            dinheiro(si + sc - sd),
            dinheiro(sf)
        ));
    }
    Ok(Importado {
        arquivo: arquivo.to_string(),
        linhas,
        saldo_inicial: si,
        saldo_final: sf,
        creditos: sc,
        debitos: sd,
        repetidos,
        bancos: vec![banco_arq.clone()],
        banco: banco_arq,
        avisos: Vec::new(),
        so_pagamentos: false,
        vendas: false,
    })
}

// ---------------------------------------------------------------- Contas a Pagar Baixadas (RP One)

/// Título do relatório "Relação Das Contas a Pagar Baixadas" do RP One (sistema da Cd Produtos).
const TITULO_PAGAR: &str = "RELACAO DAS CONTAS A PAGAR BAIXADAS";

/// O arquivo é o relatório de contas pagas do RP One (o título numa das primeiras linhas).
pub fn e_pagar_baixadas(celulas: &[Vec<Celula>]) -> bool {
    celulas
        .iter()
        .take(15)
        .any(|l| l.iter().any(|c| norm(&txt(c)).starts_with(TITULO_PAGAR)))
}

/// Lê a "Relação Das Contas a Pagar Baixadas" do RP One (Cd Produtos, 09/12/2026): cada título baixado vira uma
/// saída do banco da coluna "Descrição Cta Baixa" (o `sistema` do `bancos.json`), na data da Baixa, pelo "Valor
/// Líquido" (o que saiu do banco: valor + juros + acréscimos − descontos − vinculadas). A conta é achada só pela
/// "Razão Social Entidade" (o histórico da regra, sem nome), que também vai no texto do TXT. Títulos de outros
/// bancos ficam de fora.
fn importar_pagar_baixadas(
    arquivo: &str,
    celulas: &[Vec<Celula>],
    banco: Option<&Banco>,
) -> Result<Importado, Erro> {
    let Some((h, cab)) = celulas.iter().enumerate().find(|(_, l)| {
        let t: Vec<String> = l.iter().map(|c| norm(&txt(c))).collect();
        t.iter().any(|x| x == "CTA BAIXA") && t.iter().any(|x| x == "RAZAO SOCIAL ENTIDADE")
    }) else {
        return erro("NÃO IMPORTADO: relatório de contas pagas sem o cabeçalho (falta a coluna 'Cta Baixa').");
    };
    let mut col: HashMap<String, usize> = HashMap::new();
    for (c, cel) in cab.iter().enumerate() {
        let t = norm(&txt(cel));
        if !t.is_empty() {
            col.entry(t).or_insert(c);
        }
    }
    let obrig = [
        "CONTA",
        "DESCRICAO CONTA",
        "RAZAO SOCIAL ENTIDADE",
        "ST",
        "NUMERO DCTO",
        "PARCELA",
        "VALOR",
        "JUROS",
        "ACRESCIMOS",
        "DESCONTOS",
        "VINCULADAS",
        "VALOR LIQUIDO",
        "BAIXA",
        "DESC. ESPECIE",
        "CTA BAIXA",
        "DESCRICAO CTA BAIXA",
    ];
    for k in obrig {
        if !col.contains_key(k) {
            return erro(format!(
                "NÃO IMPORTADO: falta a coluna '{k}' no relatório de contas pagas. Exporte com todas as colunas."
            ));
        }
    }
    let cel = |l: &Vec<Celula>, k: &str| l.get(col[k]).cloned().unwrap_or(Celula::Vazia);
    let esperado = banco.map(|b| norm(&b.sistema)).unwrap_or_default();
    // sem o `sistema` no cadastro, o banco é achado pelo número da conta dentro da "Descrição Cta Baixa"
    let digitos = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>();
    let conta_banco = banco
        .filter(|b| b.sistema.is_empty())
        .map(|b| digitos(&b.conta_ofx))
        .unwrap_or_default();
    let do_banco = |nome: &str| {
        if !esperado.is_empty() {
            nome == esperado
        } else if !conta_banco.is_empty() {
            digitos(nome).contains(&conta_banco)
        } else {
            true
        }
    };
    let mut achado = String::new();
    let mut linhas = Vec::new();
    let mut bancos: Vec<String> = Vec::new();
    let mut usados = HashSet::new();
    let (mut repetidos, mut outros, mut sem_banco) = (0, 0, 0);
    let (mut juros, mut descontos, mut vinculadas) = (0.0, 0.0, 0.0);
    for l in celulas.iter().skip(h + 1) {
        let conta = norm(&txt(&cel(l, "CONTA")));
        if norm(&txt(&cel(l, "ST"))) != "B" || !so_digitos(&conta) {
            continue;
        }
        let liquido = num(&cel(l, "VALOR LIQUIDO"));
        if liquido <= 0.0 {
            continue;
        }
        let nome_banco = norm(&txt(&cel(l, "DESCRICAO CTA BAIXA")));
        if nome_banco.is_empty() {
            sem_banco += 1;
            continue;
        }
        if !bancos.contains(&nome_banco) {
            bancos.push(nome_banco.clone());
        }
        if !do_banco(&nome_banco) {
            outros += 1;
            continue;
        }
        if achado.is_empty() {
            achado = nome_banco.clone();
        }
        // a contrapartida é pela razão social (pedido do escritório, 09/12/2026): ela é o histórico da regra, sem nome
        let mut nome = norm(&txt(&cel(l, "RAZAO SOCIAL ENTIDADE")));
        if nome.is_empty() {
            nome = norm(&txt(&cel(l, "DESCRICAO CONTA")));
        }
        let historico = nome.clone();
        let doc = norm(&txt(&cel(l, "NUMERO DCTO")));
        let parcela = norm(&txt(&cel(l, "PARCELA")));
        let interno = format!("{conta}|{doc}|{parcela}|{nome}");
        if !usados.insert(interno.clone()) {
            repetidos += 1;
        }
        juros += num(&cel(l, "JUROS")) + num(&cel(l, "ACRESCIMOS"));
        descontos += num(&cel(l, "DESCONTOS"));
        vinculadas += num(&cel(l, "VINCULADAS"));
        linhas.push(LinhaSistema {
            banco: txt(&cel(l, "DESCRICAO CTA BAIXA")).trim().to_string(),
            e: String::new(),
            data: data(&cel(l, "BAIXA")),
            tipo: String::new(),
            interno,
            doc,
            credito: 0.0,
            debito: liquido,
            historico,
            contra: String::new(),
            obs: norm(&txt(&cel(l, "DESC. ESPECIE"))),
            chave_nome: String::new(),
            nome,
        });
    }
    if linhas.is_empty() {
        return erro(if bancos.is_empty() {
            "NÃO IMPORTADO: nenhum título baixado encontrado.".to_string()
        } else {
            format!(
                "NÃO IMPORTADO: nenhum título baixado no {} (bancos no arquivo: {}).",
                banco.map(|b| b.banco.as_str()).unwrap_or(""),
                bancos.join(", ")
            )
        });
    }
    let sd = arred(linhas.iter().map(|l| l.debito).sum());
    let mut avisos = Vec::new();
    if outros > 0 {
        avisos.push(format!(
            "{outros} título(s) de outros bancos ficaram de fora."
        ));
    }
    if sem_banco > 0 {
        avisos.push(format!(
            "{sem_banco} título(s) sem conta de baixa (sem banco) ficaram de fora."
        ));
    }
    let (juros, descontos, vinculadas) = (arred(juros), arred(descontos), arred(vinculadas));
    if juros > 0.0 || descontos > 0.0 || vinculadas > 0.0 {
        avisos.push(format!(
            "Os pagamentos entram pelo que saiu do banco (Valor Líquido). Fora do TXT: juros e acréscimos {}, descontos {}, vinculadas {}.",
            dinheiro(juros),
            dinheiro(descontos),
            dinheiro(vinculadas)
        ));
    }
    Ok(Importado {
        arquivo: arquivo.to_string(),
        linhas,
        saldo_inicial: 0.0,
        saldo_final: -sd,
        creditos: 0.0,
        debitos: sd,
        repetidos,
        banco: if achado.is_empty() {
            bancos[0].clone()
        } else {
            achado
        },
        bancos,
        avisos,
        so_pagamentos: true,
        vendas: false,
    })
}

// ---------------------------------------------------------------- Pagamentos por Data de Pagamento (SCOM)

/// Título do relatório "Pagamentos por Data de Pagamento (Sintético)" do SCOM (NEC Sistemas), o sistema da filial
/// da Cd Produtos (Agrolar).
const TITULO_SCOM: &str = "PAGAMENTOS POR DATA DE PAGAMENTO";

/// O arquivo é o relatório de pagamentos do SCOM (o título numa das primeiras linhas).
pub fn e_pagamentos_scom(celulas: &[Vec<Celula>]) -> bool {
    celulas
        .iter()
        .take(15)
        .any(|l| l.iter().any(|c| norm(&txt(c)).starts_with(TITULO_SCOM)))
}

/// O banco do filtro do relatório: "[ 000391 - SICOOB-97 ] [ 000001 - CD PRODUT ] ..." -> "SICOOB-97".
fn banco_do_filtro_scom(celulas: &[Vec<Celula>]) -> Option<String> {
    celulas.iter().take(15).flatten().find_map(|c| {
        let t = norm(&txt(c));
        let r = t.strip_prefix('[')?;
        let dentro = &r[..r.find(']')?];
        let i = dentro.find(" - ")?;
        let nome = dentro[i + 3..].trim();
        (so_digitos(dentro[..i].trim()) && !nome.is_empty()).then(|| nome.to_string())
    })
}

/// Lê o "Pagamentos por Data de Pagamento (Sintético)" do SCOM (filial da Cd Produtos, banco Sicoob 97.345-7,
/// 14/12/2026): o relatório é de um banco só (o primeiro filtro do cabeçalho, que é o `sistema` do `bancos.json`) e
/// cada título vira uma saída na Dt.Pgto pelo "Desembolso" (o que saiu do banco: Vlr. Baixado − Outros, com Outros
/// = crédito, desdobramento, cartão e cheque). A conta é achada só pelo fornecedor sem o código ("31301 - NOME"),
/// como no RP One. Os valores do Excel não ficam sempre na coluna do título (o valor grande escorrega para a coluna
/// "Fil"), então os números depois da Duplicata são lidos na ordem: Fil, Vlr. Baixado, Outros, Desembolso. A soma
/// tem de bater com a linha TOTAL.
fn importar_pagamentos_scom(
    arquivo: &str,
    celulas: &[Vec<Celula>],
    banco: Option<&Banco>,
) -> Result<Importado, Erro> {
    let Some(nome_banco) = banco_do_filtro_scom(celulas) else {
        return erro("NÃO IMPORTADO: relatório de pagamentos sem o banco no filtro do cabeçalho ([ código - banco ]).");
    };
    if let Some(b) = banco {
        // com o `sistema` no cadastro, o nome do filtro; sem ele, o número do filtro ("SICOOB-97") é o começo da
        // conta do banco (97.345-7)
        let esperado = norm(&b.sistema);
        let digitos = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>();
        let (no_nome, da_conta) = (digitos(&nome_banco), digitos(&b.conta_ofx));
        let outro = if esperado.is_empty() {
            !da_conta.is_empty() && (no_nome.is_empty() || !da_conta.starts_with(&no_nome))
        } else {
            nome_banco != esperado
        };
        if outro {
            return erro(format!(
                "NÃO IMPORTADO: nenhum título baixado no {} (bancos no arquivo: {nome_banco}).",
                b.banco
            ));
        }
    }
    let Some(cab) = celulas.iter().find(|l| {
        let t: Vec<String> = l.iter().map(|c| norm(&txt(c))).collect();
        t.iter().any(|x| x == "FORNECEDOR") && t.iter().any(|x| x == "DT.PGTO")
    }) else {
        return erro(
            "NÃO IMPORTADO: relatório de pagamentos sem o cabeçalho (falta a coluna 'Dt.Pgto').",
        );
    };
    let pos = |k: &str| cab.iter().position(|c| norm(&txt(c)) == k);
    let (Some(i_forn), Some(i_port), Some(i_data), Some(i_dup)) = (
        pos("FORNECEDOR"),
        pos("PORTADOR"),
        pos("DT.PGTO"),
        pos("DUPLICATA"),
    ) else {
        return erro("NÃO IMPORTADO: relatório de pagamentos sem as colunas Fornecedor, Portador, Dt.Pgto e Duplicata.");
    };
    let cel = |l: &Vec<Celula>, i: usize| l.get(i).cloned().unwrap_or(Celula::Vazia);
    // os números depois da Duplicata, na ordem (célula vazia não conta; o zero conta)
    let numeros = |l: &Vec<Celula>| -> Vec<f64> {
        l.iter()
            .skip(i_dup + 1)
            .filter(|c| matches!(c, Celula::Int(_) | Celula::Num(_)) || !txt(c).trim().is_empty())
            .map(num)
            .collect()
    };
    let mut linhas = Vec::new();
    let mut usados = HashSet::new();
    let mut repetidos = 0;
    let (mut outros, mut so_outros, mut n_so_outros) = (0.0, 0.0, 0);
    let mut total: Option<f64> = None;
    for l in celulas {
        if l.iter().any(|c| norm(&txt(c)) == "TOTAL") {
            total = numeros(l).last().copied();
            continue;
        }
        let forn = txt(&cel(l, i_forn)).trim().to_string();
        let (Some(i), Some(dt)) = (forn.find(" - "), data(&cel(l, i_data))) else {
            continue;
        };
        if !so_digitos(forn[..i].trim()) {
            continue;
        }
        let v = numeros(l);
        if v.len() < 4 {
            return erro(format!(
                "NÃO IMPORTADO: linha de {forn} sem Vlr. Baixado, Outros e Desembolso."
            ));
        }
        let (baixado, out, desembolso) = (v[v.len() - 3], v[v.len() - 2], v[v.len() - 1]);
        outros += out;
        if desembolso <= 0.0 {
            n_so_outros += 1;
            so_outros += baixado;
            continue;
        }
        let nome = norm(&forn[i + 3..]);
        let dup = norm(&txt(&cel(l, i_dup)));
        let interno = format!("{}|{dup}", norm(&forn[..i]));
        if !usados.insert(interno.clone()) {
            repetidos += 1;
        }
        let nf = dup.split('/').next().unwrap_or("").trim_start_matches('0');
        linhas.push(LinhaSistema {
            banco: nome_banco.clone(),
            e: String::new(),
            data: Some(dt),
            tipo: String::new(),
            interno,
            doc: if nf.is_empty() {
                dup.clone()
            } else {
                nf.to_string()
            },
            credito: 0.0,
            debito: desembolso,
            historico: nome.clone(),
            contra: String::new(),
            obs: norm(&txt(&cel(l, i_port))),
            chave_nome: String::new(),
            nome,
        });
    }
    if linhas.is_empty() {
        return erro("NÃO IMPORTADO: nenhum pagamento encontrado.");
    }
    let sd = arred(linhas.iter().map(|l| l.debito).sum());
    let Some(total) = total else {
        return erro("NÃO IMPORTADO: não achei a linha TOTAL. O relatório pode estar cortado.");
    };
    if (sd - total).abs() > 0.004 {
        return erro(format!(
            "NÃO IMPORTADO: a soma dos pagamentos ({}) não bate com o TOTAL do relatório ({}).",
            dinheiro(sd),
            dinheiro(total)
        ));
    }
    let mut avisos = Vec::new();
    if n_so_outros > 0 {
        avisos.push(format!(
            "{n_so_outros} título(s) pagos sem sair do banco (crédito, desdobramento, cartão ou cheque: só Outros), total {}, ficaram de fora.",
            dinheiro(arred(so_outros))
        ));
    }
    let outros = arred(outros - so_outros);
    if outros > 0.0 {
        avisos.push(format!(
            "Os pagamentos entram pelo que saiu do banco (Desembolso). Fora do TXT: Outros {}.",
            dinheiro(outros)
        ));
    }
    Ok(Importado {
        arquivo: arquivo.to_string(),
        linhas,
        saldo_inicial: 0.0,
        saldo_final: -sd,
        creditos: 0.0,
        debitos: sd,
        repetidos,
        bancos: vec![nome_banco.clone()],
        banco: nome_banco,
        avisos,
        so_pagamentos: true,
        vendas: false,
    })
}

/// Lê o relatório (planilha, ou o PDF ou CSV do Sisplan) e importa.
pub fn importar_arquivo(
    cfg: &Config,
    arquivo: &str,
    banco: Option<&Banco>,
) -> Result<Importado, Erro> {
    if matches!(extensao(arquivo).as_str(), "pdf" | "csv") {
        return sisplan::importar(arquivo, banco);
    }
    if let Some(b) = banco.filter(|b| b.profrotas) {
        return profrotas::importar_da_pasta(cfg, arquivo, b);
    }
    let celulas = crate::conciliacao::ler_planilha(arquivo).map_err(|e| Erro(e.0))?;
    if let Some(b) = banco.filter(|b| b.vendas.is_some()) {
        let mut i = vendas::importar(arquivo, &celulas, b)?;
        vendas::conferir_com_o_banco(cfg, b, &mut i);
        return Ok(i);
    }
    importar(cfg, arquivo, &celulas, banco)
}

// ---------------------------------------------------------------- OFX

#[derive(Debug, Clone, PartialEq)]
pub struct LinhaOfx {
    pub fitid: String,
    pub data: NaiveDate,
    pub valor: f64,
    pub memo: String,
    /// o NAME do OFX, quando não é o próprio texto
    pub nome: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ofx {
    pub arquivo: String,
    pub conta: String,
    pub inicio: Option<NaiveDate>,
    pub fim: Option<NaiveDate>,
    pub linhas: Vec<LinhaOfx>,
    pub repetidos: usize,
}

/// `Tag` da macro: o texto depois de `<TAG>` até o próximo `<` ou quebra de linha.
fn tag(b: &str, t: &str) -> String {
    let alvo = format!("<{}>", t.to_ascii_uppercase());
    let Some(p) = b.to_ascii_uppercase().find(&alvo) else {
        return String::new();
    };
    let resto = &b[p + alvo.len()..];
    let fim = resto.find(['<', '\r', '\n']).unwrap_or(resto.len());
    resto[..fim].trim().to_string()
}

fn data_ofx(s: &str) -> Option<NaiveDate> {
    if s.len() < 8 {
        return None;
    }
    NaiveDate::from_ymd_opt(
        s[..4].parse().ok()?,
        s[4..6].parse().ok()?,
        s[6..8].parse().ok()?,
    )
}

/// `cp1252` com troca do que não for texto (os OFX dos bancos vêm em ANSI); UTF-8 válido é lido como UTF-8.
fn decodificar(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

/// `ImportarOfx` da macro: conta, período e os lançamentos (texto do MEMO, ou do NAME, sem acento).
pub fn ler_ofx(arquivo: &str, bytes: &[u8]) -> Result<Ofx, Erro> {
    let s = decodificar(bytes);
    let conta = tag(&s, "ACCTID");
    let maiusc = s.to_ascii_uppercase();
    if conta.is_empty() || !maiusc.contains("<STMTTRN>") {
        return erro("OFX NÃO IMPORTADO: arquivo sem conta ou sem lançamentos.");
    }
    let mut linhas = Vec::new();
    let mut ids = HashSet::new();
    let mut repetidos = 0;
    let mut pos = 0;
    let mut n = 0;
    while let Some(i) = maiusc[pos..].find("<STMTTRN>") {
        let ini = pos + i + "<STMTTRN>".len();
        let fim = maiusc[ini..]
            .find("<STMTTRN>")
            .map(|j| ini + j)
            .unwrap_or(s.len());
        let b = &s[ini..fim];
        pos = fim;
        n += 1;
        let Some(data) = data_ofx(&tag(b, "DTPOSTED")) else {
            return erro(format!("OFX NÃO IMPORTADO: lançamento {n} sem data."));
        };
        let valor = arred(val(&tag(b, "TRNAMT").replace(',', ".")));
        let (mut memo, mut nome) = (norm(&tag(b, "MEMO")), norm(&tag(b, "NAME")));
        if memo.is_empty() {
            memo = std::mem::take(&mut nome);
        }
        let mut fitid = tag(b, "FITID");
        if fitid.is_empty() {
            fitid = format!("{}#{n}", data.format("%Y%m%d"));
        }
        if !ids.insert(fitid.clone()) {
            repetidos += 1;
            fitid = format!("{fitid}#{n}");
        }
        linhas.push(LinhaOfx {
            fitid,
            data,
            valor,
            memo,
            nome,
        });
    }
    Ok(Ofx {
        arquivo: arquivo.to_string(),
        conta,
        inicio: data_ofx(&tag(&s, "DTSTART")),
        fim: data_ofx(&tag(&s, "DTEND")),
        linhas,
        repetidos,
    })
}

pub fn ler_ofx_arquivo(arquivo: &str) -> Result<Ofx, Erro> {
    let b = std::fs::read(arquivo).map_err(|e| Erro(format!("{arquivo}: {e}")))?;
    ler_ofx(arquivo, &b)
}

/// O extrato do banco: o OFX (`.ofx`/`.ofc`) ou a planilha da Stone (`.xlsx`/`.xls`).
pub fn ler_extrato_arquivo(arquivo: &str) -> Result<Ofx, Erro> {
    if matches!(extensao(arquivo).as_str(), "xls" | "xlsx") {
        return stone::ler_arquivo(arquivo).map(|s| s.ofx);
    }
    ler_ofx_arquivo(arquivo)
}

/// O banco só tem o extrato (Stone sem `sistema` no `bancos.json`): não procura relatório do sistema.
pub fn so_extrato(banco: &Banco) -> bool {
    banco.stone && banco.sistema.trim().is_empty()
}

/// Conta do OFX igual à do cadastro (só os dígitos, sem os zeros da frente).
pub fn mesma_conta(a: &str, b: &str) -> bool {
    let d = |s: &str| {
        s.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .trim_start_matches('0')
            .to_string()
    };
    !d(a).is_empty() && d(a) == d(b)
}

// ---------------------------------------------------------------- arquivos do mês

/// `{pasta}\AAAA\MM-AAAA`.
pub fn pasta_do_mes(cfg: &Config, comp: &str) -> String {
    let (m, a) = (&comp[..2], &comp[3..]);
    caminho::juntar(&cfg.pasta, &[a, &format!("{m}-{a}")])
}

/// A subpasta do mês; com `{aaaa}` ou `{mm}` no cadastro, o caminho a partir da pasta da empresa
/// (`EXTRATOS/{aaaa}/{mm}-{aaaa}`), para quem separa primeiro por assunto e depois por mês.
pub fn subpasta(pasta_empresa: &str, comp: &str, sub: &str) -> String {
    let (m, a) = (&comp[..2], &comp[3..]);
    if sub.contains("{aaaa}") || sub.contains("{mm}") {
        let sub = sub.replace("{aaaa}", a).replace("{mm}", m);
        return caminho::juntar(pasta_empresa, &[&sub]);
    }
    caminho::juntar(pasta_empresa, &[a, &format!("{m}-{a}"), sub])
}

pub fn pasta_extratos(cfg: &Config, comp: &str) -> String {
    subpasta(&cfg.pasta, comp, &cfg.extratos)
}

/// Onde ficam as planilhas do ProFrotas do mês.
pub fn pasta_planilhas(cfg: &Config, banco: &Banco, comp: &str) -> String {
    if banco.pasta_planilhas.is_empty() {
        pasta_extratos(cfg, comp)
    } else {
        subpasta(&cfg.pasta, comp, &banco.pasta_planilhas)
    }
}

pub fn pasta_txt(cfg: &Config, comp: &str) -> String {
    subpasta(&cfg.pasta, comp, &cfg.pasta_txt)
}

fn arquivos_da_pasta(pasta: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(pasta)
        .map(|it| {
            it.flatten()
                .filter(|d| d.path().is_file())
                .map(|d| d.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with("~$"))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

fn extensao(n: &str) -> String {
    n.rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default()
}

/// O que achou na pasta EXTRATOS do mês para o banco: o Lançamentos BANCOS e o OFX (caminhos), com avisos.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Achados {
    pub sistema: Option<String>,
    pub ofx: Option<String>,
    pub avisos: Vec<String>,
}

/// A pasta onde fica o Lançamentos BANCOS do mês: a de extratos do mês ou, com `sistema_no_ano`, a do ano.
pub fn pasta_sistema(cfg: &Config, comp: &str) -> String {
    if cfg.sistema_no_ano.is_empty() && !cfg.pasta_sistema.is_empty() {
        subpasta(&cfg.pasta, comp, &cfg.pasta_sistema)
    } else if cfg.sistema_no_ano.is_empty() {
        pasta_extratos(cfg, comp)
    } else {
        caminho::juntar(&cfg.pasta, &[&comp[3..], &cfg.sistema_no_ano])
    }
}

/// Os arquivos da pasta e das subpastas (o banco às vezes manda os extratos num .zip que vira subpasta), pelo
/// caminho relativo, em ordem de nome.
fn arquivos_e_subpastas(pasta: &str) -> Vec<(String, String)> {
    let mut v = Vec::new();
    crate::comum::arquivos(Path::new(pasta), "", &mut v);
    v.retain(|(_, rel)| {
        !rel.rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .starts_with("~$")
    });
    v
}

/// O relatório é do banco: pelo `sistema` do cadastro; sem ele, pelo número da conta (o "SICOOB-97" do SCOM é o
/// começo da 97.345-7; o "...973457..." do RP One a contém). Relatório sem número nenhum (ex.: "TESOURARI", o
/// pago em caixa) não é de banco sem `sistema` (15/12/2026: o 97.345-7 da Cd pegava o "Pago em caixa").
fn do_banco(banco: &Banco, esperado: &str, bancos: &[String]) -> bool {
    if !esperado.is_empty() {
        return bancos.iter().any(|b| b == esperado);
    }
    let conta = digitos(&banco.conta_ofx);
    if conta.is_empty() {
        return true;
    }
    bancos.iter().any(|b| numero_da_conta(b, &conta))
}

fn digitos(t: &str) -> String {
    t.chars().filter(char::is_ascii_digit).collect()
}

/// O nome do banco no relatório tem o número da conta (inteiro, ou o começo dela, como no SCOM).
fn numero_da_conta(nome: &str, conta: &str) -> bool {
    let n = digitos(nome);
    !n.is_empty() && (n.contains(conta) || conta.starts_with(&n))
}

/// O relatório do Sisplan do banco: qualquer CSV ou PDF da pasta e das subpastas ("RELATORIOS SISTEMA"), pela conta
/// e pelo mês que estão dentro dele. Com o CSV, os PDF nem são abertos. Os outros arquivos (extrato do banco, fatura)
/// são pulados sem aviso.
fn achar_sisplan(banco: &Banco, pasta: &str, comp: &str, r: &mut Achados) {
    let esperado = norm(&banco.sistema);
    let arquivos = arquivos_e_subpastas(pasta);
    let do_banco = |i: &Importado| {
        if esperado.is_empty() {
            do_banco(banco, &esperado, &i.bancos)
        } else {
            sisplan::mesma_conta(&i.banco, &esperado)
        }
    };
    for ext in ["csv", "pdf"] {
        let mut de_outro_mes = Vec::new();
        for (p, rel) in arquivos.iter().filter(|(_, rel)| extensao(rel) == ext) {
            match sisplan::ler_arquivo(p, banco.dt_lanc) {
                Some(Ok(i)) if do_banco(&i) => {
                    if !sisplan::do_mes(&i, comp) {
                        de_outro_mes.push(rel);
                    } else if r.sistema.is_none() {
                        r.sistema = Some(p.clone());
                    } else {
                        r.avisos.push(format!(
                            "Mais de um relatório do {} na pasta: usei o primeiro.",
                            banco.banco
                        ));
                    }
                }
                Some(Err(e)) => r.avisos.push(format!("{rel}: {}", e.0)),
                _ => {}
            }
        }
        if r.sistema.is_some() {
            return;
        }
        // na pasta com o ano inteiro, os outros meses são esperados
        if let [rel] = de_outro_mes[..] {
            r.avisos.push(format!(
                "{rel}: é do {}, mas não tem lançamento de {comp}.",
                banco.banco
            ));
        }
    }
}

/// A planilha de vendas da operadora na pasta de extratos do mês, também nas subpastas: a que tem mais vendas do banco
/// no mês.
fn achar_vendas(banco: &Banco, op: vendas::Operadora, pasta: &str, comp: &str, r: &mut Achados) {
    let (m, a) = (
        comp[..2].parse::<u32>().unwrap_or(0),
        comp[3..].parse::<i32>().unwrap_or(0),
    );
    let mut melhor: Option<(usize, String)> = None;
    for (p, rel) in arquivos_e_subpastas(pasta) {
        if !matches!(extensao(&rel).as_str(), "xls" | "xlsx") {
            continue;
        }
        match vendas::no_mes(&p, banco, m, a) {
            Ok(n) if n > melhor.as_ref().map_or(0, |x| x.0) => melhor = Some((n, p)),
            Ok(_) => {}
            // só a planilha da operadora chega a ter erro de leitura; a de outro assunto que não abre não é aviso
            Err(e) if norm(&rel).contains(op.nome()) => r.avisos.push(format!("{rel}: {}", e.0)),
            Err(_) => {}
        }
    }
    r.sistema = melhor.map(|(_, p)| p);
}

/// Procura o Lançamentos BANCOS do banco (pelo nome do banco dentro do arquivo; `arquivo_sistema` "*" = qualquer
/// planilha, e na pasta do ano só as com "MM-AAAA" no nome) e o OFX (`.ofx` ou `.ofc`, também nas subpastas; pela
/// conta, valendo o que tem mais lançamentos no mês; sem conta no cadastro, pelo nome do arquivo).
pub fn achar_arquivos(cfg: &Config, banco: &Banco, comp: &str) -> Achados {
    let pasta = pasta_extratos(cfg, comp);
    let mut r = Achados::default();
    if let Some(op) = banco.vendas {
        achar_vendas(banco, op, &pasta, comp, &mut r);
        return r;
    }
    if banco.profrotas {
        profrotas::achar(cfg, banco, comp, &mut r);
        return r;
    }
    let psis = pasta_sistema(cfg, comp);
    if !so_extrato(banco) && !Path::new(&psis).is_dir() {
        r.avisos.push(format!("Pasta não encontrada: {psis}"));
    }
    let do_mes = norm(comp).replace('/', "-");
    let esperado = norm(&banco.sistema);
    if cfg.sisplan {
        if !cfg.outra_pasta_sistema.is_empty() {
            let outra = cfg
                .outra_pasta_sistema
                .replace("{aaaa}", &comp[3..])
                .replace("{mm}", &comp[..2]);
            let mut a = Achados::default();
            achar_sisplan(banco, &outra, comp, &mut a);
            // o que não é deste banco na pasta da outra empresa não é aviso, a não ser que falte o relatório
            r.sistema = a.sistema;
        }
        if r.sistema.is_none() {
            achar_sisplan(banco, &psis, comp, &mut r);
        }
    }
    let planilhas = if so_extrato(banco) || cfg.sisplan {
        Vec::new()
    } else {
        arquivos_da_pasta(&psis)
    };
    for n in planilhas.iter().filter(|n| {
        matches!(extensao(n).as_str(), "xls" | "xlsx")
            && (cfg.arquivo_sistema == "*" || norm(n).contains(&cfg.arquivo_sistema))
            && (cfg.sistema_no_ano.is_empty() || norm(n).contains(&do_mes))
    }) {
        let p = caminho::juntar(&psis, &[n]);
        match importar_arquivo(cfg, &p, None) {
            Ok(i) if do_banco(banco, &esperado, &i.bancos) => {
                if r.sistema.is_none() {
                    r.sistema = Some(p);
                } else {
                    r.avisos.push(format!(
                        "Mais de um arquivo do {} na pasta: usei o primeiro.",
                        banco.banco
                    ));
                }
            }
            Ok(_) => {}
            // na pasta com qualquer planilha, a que não é Lançamentos BANCOS (sem as colunas) não é aviso
            Err(e) if cfg.arquivo_sistema == "*" && e.0.contains("falta a coluna") => {}
            Err(e) => r.avisos.push(format!("{n}: {}", e.0)),
        }
    }
    if banco.sem_extrato {
        return r;
    }
    if !Path::new(&pasta).is_dir() {
        if pasta != psis || so_extrato(banco) {
            r.avisos.push(format!("Pasta não encontrada: {pasta}"));
        }
        return r;
    }
    // o extrato da Stone é uma planilha; os outros bancos, OFX
    let ofxs: Vec<(String, String)> = arquivos_e_subpastas(&pasta)
        .into_iter()
        .filter(|(_, rel)| {
            if banco.stone {
                extensao(rel) == "xlsx"
            } else {
                matches!(extensao(rel).as_str(), "ofx" | "ofc")
            }
        })
        .collect();
    let (m, a) = (
        comp[..2].parse::<u32>().unwrap_or(0),
        comp[3..].parse::<i32>().unwrap_or(0),
    );
    let mut melhor: Option<(usize, String)> = None;
    for (p, _) in &ofxs {
        if let Ok(o) = ler_extrato_arquivo(p) {
            if mesma_conta(&o.conta, &banco.conta_ofx) {
                let no_mes = o
                    .linhas
                    .iter()
                    .filter(|l| l.data.month() == m && l.data.year() == a)
                    .count();
                if melhor.as_ref().is_none_or(|(n, _)| no_mes > *n) {
                    melhor = Some((no_mes, p.clone()));
                }
            }
        }
    }
    r.ofx = melhor.map(|(_, p)| p);
    if r.ofx.is_none() && banco.conta_ofx.is_empty() {
        let b = norm(&crate::comum::sem_acento(&banco.banco));
        if let Some((p, _)) = ofxs
            .iter()
            .find(|(_, rel)| norm(&crate::comum::sem_acento(rel)).contains(&b))
        {
            r.ofx = Some(p.clone());
        }
    }
    r
}

// ---------------------------------------------------------------- contas e conciliação

/// De onde veio o lançamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    /// linha do Lançamentos BANCOS
    Sistema(usize),
    /// linha que só o OFX tem (gerada pelo OFX)
    Ofx(usize),
}

/// Como o lançamento ficou na conferência com o OFX.
#[derive(Debug, Clone, PartialEq)]
pub enum Conc {
    /// sem OFX carregado
    SemOfx,
    /// fora da conferência (conta IGNORAR ou "não lançar")
    Fora,
    /// mesmo dia e mesmo valor
    Igual(usize),
    /// mesmo valor em outro dia (perto)
    OutraData(usize),
    /// soma de vários = um, ou o dia fecha
    Agrupado,
    /// nada no OFX
    SemPar,
    /// lançamento que veio do OFX
    DoOfx,
}

/// Um lançamento do TXT (ou fora dele).
#[derive(Debug, Clone, PartialEq)]
pub struct Lanc {
    pub origem: Origem,
    /// "S:<nº interno>" ou "O:<FITID>": guarda a decisão "não lançar"
    pub id: String,
    pub data: Option<NaiveDate>,
    pub credito: f64,
    pub debito: f64,
    pub historico: String,
    pub nome: String,
    pub chave_nome: String,
    pub contra: String,
    pub obs: String,
    pub doc: String,
    pub conta: String,
    pub regra: String,
    pub debito_conta: String,
    pub credito_conta: String,
    pub texto: String,
    pub situacao: String,
    pub nao_lancar: bool,
    pub conc: Conc,
}

impl Lanc {
    pub fn valor(&self) -> f64 {
        arred(self.credito - self.debito)
    }

    /// Entra no TXT.
    pub fn no_txt(&self) -> bool {
        !self.nao_lancar && self.situacao == OK
    }

    /// Conta na conferência com o OFX (tudo, menos IGNORAR e "não lançar").
    pub fn conferido(&self) -> bool {
        !self.nao_lancar && self.situacao != IGNORAR
    }

    pub fn pendente(&self) -> bool {
        !self.nao_lancar && ![OK, IGNORAR, JA_LANCADO].contains(&self.situacao.as_str())
    }
}

/// Situação de cada linha do OFX.
#[derive(Debug, Clone, PartialEq)]
pub enum ConcOfx {
    Igual(usize),
    OutraData(usize),
    Agrupado,
    /// virou o lançamento de índice tal
    Gerado(usize),
    /// fora do mês da competência: não gera nada
    ForaDoMes,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dia {
    pub data: NaiveDate,
    pub ofx: f64,
    pub sistema: f64,
}

impl Dia {
    pub fn diferenca(&self) -> f64 {
        arred(self.sistema - self.ofx)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resultado {
    pub lancs: Vec<Lanc>,
    pub ofx: Vec<ConcOfx>,
    pub dias: Vec<Dia>,
}

impl Resultado {
    pub fn contagem(&self) -> (usize, usize, usize, f64) {
        let (mut ok, mut ign, mut pend, mut vpend) = (0, 0, 0, 0.0);
        for l in &self.lancs {
            if l.pendente() {
                pend += 1;
                vpend += l.credito + l.debito;
            } else if l.no_txt() {
                ok += 1;
            } else {
                ign += 1;
            }
        }
        (ok, ign, pend, arred(vpend))
    }

    pub fn dias_com_diferenca(&self) -> usize {
        self.dias
            .iter()
            .filter(|d| d.diferenca().abs() > 0.004)
            .count()
    }
}

/// `ValidaConta` da macro.
fn valida_conta(s: &str, plano: Option<&HashMap<String, String>>) -> String {
    let s = norm(s);
    if s.is_empty() {
        return FALTA_CONTA.into();
    }
    if s == IGNORAR || s == JA_LANCADO {
        return s;
    }
    if !so_digitos(&s) || s.trim_start_matches('0').is_empty() {
        return "CONTA INVALIDA".into();
    }
    let s = s.trim_start_matches('0');
    if let Some(p) = plano.filter(|p| !p.is_empty()) {
        match p.get(s) {
            None => return "CONTA NAO ESTA NO PLANO".into(),
            Some(t) if t == "S" => return "CONTA SINTETICA".into(),
            _ => {}
        }
    }
    OK.into()
}

/// As regras do cadastro por "histórico|nome"; as chaves com contas diferentes ficam em `duplicadas`.
struct Regras<'a> {
    /// as contas só do banco, que valem antes
    do_banco: Option<Box<Regras<'a>>>,
    por_chave: HashMap<String, &'a Regra>,
    duplicadas: HashSet<String>,
}

impl<'a> Regras<'a> {
    fn do_banco(cfg: &'a Config, banco: &'a Banco) -> Self {
        if banco.proprio.is_some() {
            return Self::new(&banco.contas);
        }
        Self {
            do_banco: (!banco.contas.is_empty()).then(|| Box::new(Self::new(&banco.contas))),
            ..Self::new(if banco.desconto {
                &cfg.contas_desconto
            } else {
                &cfg.contas
            })
        }
    }

    fn new(contas: &'a [Regra]) -> Self {
        let mut por_chave: HashMap<String, &Regra> = HashMap::new();
        let mut duplicadas = HashSet::new();
        for r in contas {
            let k = format!("{}|{}", r.historico, r.nome);
            match por_chave.get(&k) {
                Some(x) if x.conta != r.conta => {
                    duplicadas.insert(k);
                }
                Some(_) => {}
                None => {
                    por_chave.insert(k, r);
                }
            }
        }
        Self {
            do_banco: None,
            por_chave,
            duplicadas,
        }
    }

    /// A regra exata ("hist|nome"), senão "*|nome", senão "hist|*".
    fn achar(&self, hist: &str, nome: &str) -> Option<(String, &'a Regra)> {
        if let Some(r) = self.do_banco.as_ref().and_then(|b| b.achar(hist, nome)) {
            return Some(r);
        }
        for cand in [
            format!("{hist}|{nome}"),
            format!("*|{nome}"),
            format!("{hist}|*"),
        ] {
            if cand == "*|" {
                continue;
            }
            if let Some(r) = self.por_chave.get(&cand) {
                return Some((cand, r));
            }
        }
        None
    }
}

/// Conta, situação, débito/crédito e histórico do lançamento (o `Processar` da macro, linha a linha).
fn contabilizar(
    l: &mut Lanc,
    regras: &Regras,
    banco: &Banco,
    plano: Option<&HashMap<String, String>>,
) {
    let (mut sit, mut conta, mut pref, mut chave) = (
        FALTA_CONTA.to_string(),
        String::new(),
        String::new(),
        String::new(),
    );
    if let Some((k, r)) = regras.achar(&l.historico, &l.chave_nome) {
        conta = r.conta.clone();
        pref = r.prefixo.clone();
        sit = valida_conta(&conta, plano);
        if regras.duplicadas.contains(&k) {
            sit = "REGRA DUPLICADA".into();
        }
        chave = k;
    }
    let cb = norm(&banco.contabil);
    if sit == OK {
        let mut sb = valida_conta(&cb, plano);
        if sb == IGNORAR || sb == JA_LANCADO {
            sb = "CONTA INVALIDA".into();
        }
        if sb != OK {
            sit = format!("BANCO: {sb}");
        } else if (l.credito > 0.0) == (l.debito > 0.0) || l.credito < 0.0 || l.debito < 0.0 {
            sit = "VALOR INVALIDO".into();
        } else if cb.trim_start_matches('0') == conta.trim_start_matches('0') {
            sit = "DEBITO = CREDITO".into();
        } else if l.data.is_none() {
            sit = "SEM DATA".into();
        }
    }
    let cred = l.credito > 0.0;
    l.debito_conta = if cred { cb.clone() } else { conta.clone() };
    l.credito_conta = if cred { conta.clone() } else { cb };
    l.texto = texto_historico(
        &l.historico,
        &l.nome,
        &l.contra,
        &l.obs,
        &l.doc,
        cred,
        &pref,
    );
    l.conta = conta;
    l.regra = chave;
    l.situacao = sit;
}

fn regra_ofx(cfg: &Config, banco: &Banco, memo: &str, valor: f64) -> (String, bool) {
    let memo = norm(memo);
    for r in cfg.regras_ofx(banco) {
        if r.entrada.is_some_and(|e| e != (valor > 0.0)) {
            continue;
        }
        if r.textos.iter().any(|t| memo.contains(t.as_str())) {
            return (r.chave.clone(), r.com_memo);
        }
    }
    (String::new(), true)
}

/// O lançamento de uma linha que só o extrato tem: histórico pela regra do OFX (ou a de entrada/saída), conta
/// pelas regras do cadastro e o texto do TXT. A Conciliação Bancária usa para sugerir a conta do que sobrou.
fn lanc_do_ofx(
    cfg: &Config,
    regras: &Regras,
    banco: &Banco,
    data: NaiveDate,
    valor: f64,
    memo: &str,
    id: String,
) -> Lanc {
    let (mut chave, com_memo) = regra_ofx(cfg, banco, memo, valor);
    if chave.is_empty() {
        chave = if valor > 0.0 {
            cfg.ofx_entrada.clone()
        } else {
            cfg.ofx_saida.clone()
        };
    }
    let mut l = Lanc {
        origem: Origem::Ofx(0),
        nao_lancar: false,
        id,
        data: Some(data),
        credito: if valor > 0.0 { valor } else { 0.0 },
        debito: if valor < 0.0 { -valor } else { 0.0 },
        obs: if com_memo {
            memo.to_string()
        } else {
            chave.clone()
        },
        historico: chave,
        nome: String::new(),
        chave_nome: String::new(),
        contra: String::new(),
        doc: String::new(),
        conta: String::new(),
        regra: String::new(),
        debito_conta: String::new(),
        credito_conta: String::new(),
        texto: String::new(),
        situacao: String::new(),
        conc: Conc::DoOfx,
    };
    contabilizar(&mut l, regras, banco, cfg.plano.as_ref());
    l
}

/// [`lanc_do_ofx`] para quem está fora do módulo (a Conciliação Bancária): conta e texto sugeridos.
pub fn sugerir_do_extrato(
    cfg: &Config,
    banco: &Banco,
    data: NaiveDate,
    valor: f64,
    memo: &str,
) -> Lanc {
    let regras = Regras::do_banco(cfg, banco);
    lanc_do_ofx(cfg, &regras, banco, data, valor, memo, String::new())
}

/// Junta o sistema e o OFX: contas de cada lançamento, conciliação linha a linha e os lançamentos que só o OFX tem.
/// `nao_lancar`: ids que a pessoa tirou na tela. `comp` = "MM/AAAA" (o OFX fora do mês não gera lançamento).
pub fn processar(
    cfg: &Config,
    banco: &Banco,
    imp: &Importado,
    ofx: Option<&Ofx>,
    nao_lancar: &HashSet<String>,
    comp: &str,
) -> Resultado {
    let regras = Regras::do_banco(cfg, banco);
    let plano = cfg.plano.as_ref();
    let mut lancs: Vec<Lanc> = imp
        .linhas
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let id = if s.interno.is_empty() {
                format!("S#{i}")
            } else {
                format!("S:{}", s.interno)
            };
            let mut l = Lanc {
                origem: Origem::Sistema(i),
                nao_lancar: nao_lancar.contains(&id),
                id,
                data: s.data,
                credito: s.credito,
                debito: s.debito,
                historico: s.historico.clone(),
                nome: s.nome.clone(),
                chave_nome: if banco.desconto {
                    sisplan::cliente(&s.chave_nome)
                } else {
                    s.chave_nome.clone()
                },
                contra: s.contra.clone(),
                obs: s.obs.clone(),
                doc: s.doc.clone(),
                conta: String::new(),
                regra: String::new(),
                debito_conta: String::new(),
                credito_conta: String::new(),
                texto: String::new(),
                situacao: String::new(),
                conc: Conc::SemOfx,
            };
            contabilizar(&mut l, &regras, banco, plano);
            if s.tipo == sisplan::TIPO || s.tipo == vendas::TIPO {
                sisplan::ajustar(&mut l, banco);
            }
            if s.tipo == caixas_bancos::TIPO {
                caixas_bancos::ajustar(&mut l);
            }
            if s.tipo == profrotas::TIPO {
                profrotas::ajustar(&mut l, &cfg.empresa);
            }
            if s.tipo == vendas::TIPO && s.contra == JA_LANCADO {
                l.situacao = JA_LANCADO.into();
            }
            l
        })
        .collect();
    for l in &mut lancs {
        if !l.conferido() {
            l.conc = Conc::Fora;
        }
    }
    let Some(ofx) = ofx else {
        return Resultado {
            lancs,
            ofx: Vec::new(),
            dias: Vec::new(),
        };
    };
    let mut conc_ofx: Vec<Option<ConcOfx>> = vec![None; ofx.linhas.len()];
    let livre_s =
        |lancs: &Vec<Lanc>, i: usize| lancs[i].conferido() && lancs[i].conc == Conc::SemOfx;

    // 1) o dia inteiro fecha (a conferência da planilha): tudo conciliado; casa os iguais só para mostrar o par
    let mut por_dia: BTreeMap<NaiveDate, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (i, l) in lancs.iter().enumerate() {
        if let (true, Some(d)) = (l.conferido(), l.data) {
            por_dia.entry(d).or_default().0.push(i);
        }
    }
    for (j, o) in ofx.linhas.iter().enumerate() {
        por_dia.entry(o.data).or_default().1.push(j);
    }
    let soma_s =
        |lancs: &Vec<Lanc>, ss: &[usize]| ss.iter().map(|&i| cents(lancs[i].valor())).sum::<i64>();
    let soma_o = |os: &[usize]| os.iter().map(|&j| cents(ofx.linhas[j].valor)).sum::<i64>();
    let mut abertos: Vec<NaiveDate> = Vec::new();
    for (d, (ss, os)) in &por_dia {
        // um lado vazio não fecha: entrada e saída que se anulam no mesmo dia (Stone: recebível e Pix do
        // mesmo valor) somam zero, como o lado sem nada, e sumiam do TXT
        let fecha = !ss.is_empty() && !os.is_empty() && soma_s(&lancs, ss) == soma_o(os);
        // mesmo dia e mesmo valor
        let mut fila: HashMap<i64, VecDeque<usize>> = HashMap::new();
        for &i in ss {
            fila.entry(cents(lancs[i].valor()))
                .or_default()
                .push_back(i);
        }
        for &j in os {
            if let Some(i) = fila
                .get_mut(&cents(ofx.linhas[j].valor))
                .and_then(VecDeque::pop_front)
            {
                lancs[i].conc = Conc::Igual(j);
                conc_ofx[j] = Some(ConcOfx::Igual(i));
            }
        }
        if fecha {
            for &i in ss {
                if lancs[i].conc == Conc::SemOfx {
                    lancs[i].conc = Conc::Agrupado;
                }
            }
            for &j in os {
                conc_ofx[j].get_or_insert(ConcOfx::Agrupado);
            }
        } else {
            abertos.push(*d);
        }
    }
    // 2) nos dias que não fecham: um do OFX = soma de vários do sistema (ex.: antecipação = face - juros), e o
    // contrário (o sistema lança o total do dia); depois, o que sobrou no dia fecha junto
    for d in &abertos {
        let (ss, os) = &por_dia[d];
        for &j in os {
            if conc_ofx[j].is_some() {
                continue;
            }
            let itens: Vec<(usize, i64)> = ss
                .iter()
                .filter(|&&i| lancs[i].conc == Conc::SemOfx)
                .map(|&i| (i, cents(lancs[i].valor())))
                .collect();
            if let Some(grupo) = subconjunto(&itens, cents(ofx.linhas[j].valor), 4096) {
                for i in grupo {
                    lancs[i].conc = Conc::Agrupado;
                }
                conc_ofx[j] = Some(ConcOfx::Agrupado);
            }
        }
        for &i in ss {
            if lancs[i].conc != Conc::SemOfx {
                continue;
            }
            let itens: Vec<(usize, i64)> = os
                .iter()
                .filter(|&&j| conc_ofx[j].is_none())
                .map(|&j| (j, cents(ofx.linhas[j].valor)))
                .collect();
            if let Some(grupo) = subconjunto(&itens, cents(lancs[i].valor()), 4096) {
                for j in grupo {
                    conc_ofx[j] = Some(ConcOfx::Agrupado);
                }
                lancs[i].conc = Conc::Agrupado;
            }
        }
        let rs: Vec<usize> = ss
            .iter()
            .copied()
            .filter(|&i| lancs[i].conc == Conc::SemOfx)
            .collect();
        let ro: Vec<usize> = os
            .iter()
            .copied()
            .filter(|&j| conc_ofx[j].is_none())
            .collect();
        if !rs.is_empty() && !ro.is_empty() && soma_s(&lancs, &rs) == soma_o(&ro) {
            for i in rs {
                lancs[i].conc = Conc::Agrupado;
            }
            for j in ro {
                conc_ofx[j] = Some(ConcOfx::Agrupado);
            }
        }
    }
    // 3) mesmo valor em data próxima (o mais perto): data trocada entre o sistema e o banco
    for (j, o) in ofx.linhas.iter().enumerate() {
        if conc_ofx[j].is_some() {
            continue;
        }
        let melhor = (0..lancs.len())
            .filter(|&i| livre_s(&lancs, i) && cents(lancs[i].valor()) == cents(o.valor))
            .filter_map(|i| {
                let dd = (lancs[i].data? - o.data).num_days().abs();
                (dd <= cfg.folga).then_some((dd, i))
            })
            .min();
        if let Some((_, i)) = melhor {
            lancs[i].conc = Conc::OutraData(j);
            conc_ofx[j] = Some(ConcOfx::OutraData(i));
        }
    }
    // 4) sem par: o do sistema fica avisado; o do OFX vira lançamento
    for l in lancs.iter_mut() {
        if l.conferido() && l.conc == Conc::SemOfx {
            l.conc = Conc::SemPar;
        }
    }
    let mes = (
        comp[..2].parse::<u32>().unwrap_or(0),
        comp[3..].parse::<i32>().unwrap_or(0),
    );
    for (j, o) in ofx.linhas.iter().enumerate() {
        if conc_ofx[j].is_some() {
            continue;
        }
        if (o.data.month(), o.data.year()) != mes {
            conc_ofx[j] = Some(ConcOfx::ForaDoMes);
            continue;
        }
        let id = format!("O:{}", o.fitid);
        let memo = if banco.ofx_nome && !o.memo.contains(&o.nome) {
            format!("{} {}", o.memo, o.nome)
        } else {
            o.memo.clone()
        };
        let mut l = lanc_do_ofx(cfg, &regras, banco, o.data, o.valor, &memo, id);
        l.origem = Origem::Ofx(j);
        l.nao_lancar = nao_lancar.contains(&l.id);
        conc_ofx[j] = Some(ConcOfx::Gerado(lancs.len()));
        lancs.push(l);
    }
    // dias: o OFX contra o que vai para o Domínio (sistema conferido + gerado pelo OFX)
    let mut dias: BTreeMap<NaiveDate, (f64, f64)> = BTreeMap::new();
    for o in &ofx.linhas {
        dias.entry(o.data).or_default().0 += o.valor;
    }
    for l in lancs.iter().filter(|l| l.conferido()) {
        if let Some(d) = l.data {
            dias.entry(d).or_default().1 += l.valor();
        }
    }
    Resultado {
        lancs,
        ofx: conc_ofx
            .into_iter()
            .map(|c| c.unwrap_or(ConcOfx::ForaDoMes))
            .collect(),
        dias: dias
            .into_iter()
            .map(|(data, (o, s))| Dia {
                data,
                ofx: arred(o),
                sistema: arred(s),
            })
            .collect(),
    }
}

/// Texto curto da conciliação de um lançamento (coluna da tela).
pub fn texto_conc(l: &Lanc, ofx: Option<&Ofx>) -> String {
    let d = |j: &usize| {
        ofx.and_then(|o| o.linhas.get(*j))
            .map(|x| x.data.format("%d/%m").to_string())
            .unwrap_or_default()
    };
    match &l.conc {
        Conc::SemOfx => "sem OFX".into(),
        Conc::Fora if l.nao_lancar => "não lançar".into(),
        Conc::Fora => "fora da conferência".into(),
        Conc::Igual(_) => "conciliado".into(),
        Conc::OutraData(j) => format!("conciliado (banco em {})", d(j)),
        Conc::Agrupado => "conciliado (agrupado)".into(),
        Conc::SemPar => "SEM PAR NO OFX".into(),
        Conc::DoOfx if l.nao_lancar => "do OFX: não lançar".into(),
        Conc::DoOfx => "GERADO PELO OFX".into(),
    }
}

pub fn texto_conc_ofx(c: &ConcOfx, lancs: &[Lanc]) -> String {
    match c {
        ConcOfx::Igual(_) => "conciliado".into(),
        ConcOfx::OutraData(i) => format!(
            "conciliado (sistema em {})",
            lancs[*i]
                .data
                .map(|d| d.format("%d/%m").to_string())
                .unwrap_or_default()
        ),
        ConcOfx::Agrupado => "conciliado (agrupado)".into(),
        ConcOfx::Gerado(i) if lancs[*i].nao_lancar => "não lançar".into(),
        ConcOfx::Gerado(i) => format!("GERADO: conta {}", lancs[*i].conta),
        ConcOfx::ForaDoMes => "fora da competência".into(),
    }
}

// ---------------------------------------------------------------- TXT

/// Um arquivo TXT: nome, linhas e total.
#[derive(Debug, Clone, PartialEq)]
pub struct Txt {
    pub nome: String,
    pub linhas: Vec<String>,
    pub total: f64,
}

/// Nome do banco no TXT (sem os caracteres que o Windows não aceita).
fn nome_banco(b: &Banco) -> String {
    let mut s = norm(&b.nome_txt);
    if s.is_empty() {
        s = norm(&b.banco);
    }
    s.chars()
        .filter(|c| !"\\/:*?\"<>|".contains(*c))
        .collect::<String>()
        .trim_matches(' ')
        .to_string()
}

/// Os TXT (um por mês da data dos lançamentos), na ordem do arquivo: `dd/mm/aaaa;deb;;cred;;valor;hist;empresa`
/// (a empresa é a filial do banco, quando o banco é de uma filial).
pub fn montar_txt(cfg: &Config, banco: &Banco, r: &Resultado) -> Vec<Txt> {
    let mut g: Vec<Txt> = Vec::new();
    let codigo = if banco.filial.is_empty() {
        &cfg.codigo_dominio
    } else {
        &banco.filial
    };
    for l in r.lancs.iter().filter(|l| l.no_txt()) {
        let Some(d) = l.data else { continue };
        let nome = format!(
            "{} - Pagamentos e Recebimentos - {} - {}.txt",
            cfg.codigo_dominio,
            nome_banco(banco),
            d.format("%Y%m")
        );
        let linha = format!(
            "{};{};;{};;{};{};{}",
            data_br(d),
            l.debito_conta,
            l.credito_conta,
            crate::comum::num_txt(arred(l.credito + l.debito)),
            l.texto,
            codigo
        );
        match g.iter_mut().find(|t| t.nome == nome) {
            Some(t) => {
                t.linhas.push(linha);
                t.total += l.credito + l.debito;
            }
            None => g.push(Txt {
                nome,
                linhas: vec![linha],
                total: l.credito + l.debito,
            }),
        }
    }
    for t in &mut g {
        t.total = arred(t.total);
    }
    g
}

/// O que impede o TXT (vazio = pode gerar) e os avisos para confirmar.
pub fn conferir_para_gerar(
    cfg: &Config,
    imp: &Importado,
    ofx: Option<&Ofx>,
    r: &Resultado,
) -> (Vec<String>, Vec<String>) {
    let (mut trava, mut avisos) = (Vec::new(), Vec::new());
    let (_, _, pend, vpend) = r.contagem();
    if pend > 0 {
        trava.push(format!(
            "{pend} lançamento(s) pendente(s) ({}). Preencha a conta na aba Pendências.",
            dinheiro(vpend)
        ));
    }
    if !so_digitos(&cfg.codigo_dominio) {
        trava.push("Falta o código da empresa no Domínio (codigo_dominio no empresa.json).".into());
    }
    if cfg.pasta.is_empty() {
        trava.push("Falta a pasta da empresa no cadastro.".into());
    }
    match ofx {
        None => avisos.push("Sem OFX: o TXT sai sem conferir com o extrato.".into()),
        Some(_) if imp.linhas.is_empty() => {
            avisos.push("Sem o Lançamentos BANCOS: o TXT sai só com os lançamentos do OFX.".into())
        }
        Some(o) => {
            let datas: Vec<NaiveDate> = imp.linhas.iter().filter_map(|l| l.data).collect();
            let (ini, fim) = (
                o.inicio.or(o.linhas.iter().map(|l| l.data).min()),
                o.fim.or(o.linhas.iter().map(|l| l.data).max()),
            );
            if let (Some(mi), Some(mx), Some(a), Some(b)) =
                (datas.iter().min(), datas.iter().max(), ini, fim)
            {
                if a > *mi || b < *mx {
                    avisos.push(format!(
                        "O OFX ({} a {}) não cobre todo o período do sistema ({} a {}).",
                        data_br(a),
                        data_br(b),
                        data_br(*mi),
                        data_br(*mx)
                    ));
                }
            }
            let sem_par: Vec<&Lanc> = r.lancs.iter().filter(|l| l.conc == Conc::SemPar).collect();
            if !sem_par.is_empty() {
                let v: f64 = sem_par.iter().map(|l| l.valor()).sum();
                avisos.push(format!(
                    "{} lançamento(s) do sistema sem par no OFX ({}) vão para o TXT assim mesmo.",
                    sem_par.len(),
                    dinheiro(v)
                ));
            }
            let gerados = r
                .lancs
                .iter()
                .filter(|l| l.conc == Conc::DoOfx && l.no_txt())
                .count();
            if gerados > 0 {
                avisos.push(format!(
                    "{gerados} lançamento(s) gerado(s) pelo OFX entram no TXT."
                ));
            }
        }
    }
    (trava, avisos)
}

/// Grava os TXT na pasta (cria se não existir). Devolve os caminhos.
pub fn gravar_txt(pasta: &str, txts: &[Txt]) -> Result<Vec<String>, Erro> {
    std::fs::create_dir_all(pasta).map_err(|e| Erro(format!("{pasta}: {e}")))?;
    let mut feitos = Vec::new();
    for t in txts {
        let p = caminho::juntar(pasta, &[&t.nome]);
        // ANSI, CRLF, sem quebra no fim (o Print #f, ...; da macro); o texto já é ASCII (norm)
        let bytes: Vec<u8> = t
            .linhas
            .join("\r\n")
            .chars()
            .map(|c| if (c as u32) < 256 { c as u8 } else { b'?' })
            .collect();
        nucleo::arquivo::gravar(&p, bytes).map_err(|e| Erro(format!("{p}: {e}")))?;
        feitos.push(p);
    }
    Ok(feitos)
}

// ---------------------------------------------------------------- histórico

/// Decisões "não lançar" guardadas da empresa, mês e banco.
pub fn decisoes(hist: &Value, empresa: &str, comp: &str, banco: &str) -> HashSet<String> {
    hist.get(DECISOES)
        .and_then(|d| d.get(empresa))
        .and_then(|d| d.get(comp))
        .and_then(|d| d.get(banco))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn objeto<'a>(v: &'a mut Value, k: &str) -> &'a mut Map<String, Value> {
    let o = v.as_object_mut().expect("objeto");
    let e = o.entry(k.to_string()).or_insert_with(|| json!({}));
    if !e.is_object() {
        *e = json!({});
    }
    e.as_object_mut().unwrap()
}

pub fn guardar_decisoes(
    hist: &mut Value,
    empresa: &str,
    comp: &str,
    banco: &str,
    ids: &HashSet<String>,
) {
    let ids: BTreeSet<&String> = ids.iter().collect();
    guardar_do_banco(hist, DECISOES, empresa, comp, banco, json!(ids));
}

/// Observações escritas na conciliação do dia: id do lançamento -> texto.
pub fn observacoes(
    hist: &Value,
    empresa: &str,
    comp: &str,
    banco: &str,
) -> BTreeMap<String, String> {
    hist[OBSERVACOES][empresa][comp][banco]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

pub fn guardar_observacoes(
    hist: &mut Value,
    empresa: &str,
    comp: &str,
    banco: &str,
    obs: &BTreeMap<String, String>,
) {
    guardar_do_banco(hist, OBSERVACOES, empresa, comp, banco, json!(obs));
}

/// `{grupo: {empresa: {"MM/AAAA": {banco: valor}}}}`
fn guardar_do_banco(
    hist: &mut Value,
    grupo: &str,
    empresa: &str,
    comp: &str,
    banco: &str,
    valor: Value,
) {
    if !hist.is_object() {
        *hist = json!({});
    }
    let e = objeto(hist, grupo)
        .entry(empresa.to_string())
        .or_insert_with(|| json!({}));
    if !e.is_object() {
        *e = json!({});
    }
    objeto(e, comp).insert(banco.to_string(), valor);
}

/// Registra o TXT gerado: `{empresa: {"MM/AAAA": {banco: {...}}}}` (a Home acha o "feito" por aqui).
pub fn registrar(
    hist: &mut Value,
    empresa: &str,
    comp: &str,
    banco: &str,
    txts: &[String],
    r: &Resultado,
    agora: &str,
) {
    if !hist.is_object() {
        *hist = json!({});
    }
    let e = objeto(hist, empresa);
    let c = e.entry(comp.to_string()).or_insert_with(|| json!({}));
    if !c.is_object() {
        *c = json!({});
    }
    let (ok, ign, _, _) = r.contagem();
    let total: f64 = r
        .lancs
        .iter()
        .filter(|l| l.no_txt())
        .map(|l| l.credito + l.debito)
        .sum();
    c.as_object_mut().unwrap().insert(
        banco.to_string(),
        json!({
            "txt": txts,
            "linhas": ok,
            "fora_do_txt": ign,
            "total": arred(total),
            "gerados_pelo_ofx": r.lancs.iter().filter(|l| l.conc == Conc::DoOfx && l.no_txt()).count(),
            "dias_com_diferenca": r.dias_com_diferenca(),
            "gerado_em": agora,
        }),
    );
}

pub fn gravar_historico(arq: &Path, hist: &Value) -> Result<(), Erro> {
    nucleo::json::gravar(arq, hist).map_err(|e| Erro(format!("{}: {e}", arq.display())))
}

#[cfg(test)]
mod testes;
