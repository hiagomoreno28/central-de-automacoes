//! Cadastro das empresas: porta do `cadastro.py` (ver `cadastro/LEIAME.md`). Junta as camadas
//! geral -> perfil -> empresa, troca os papéis (`{pis_recolher}`) pelas contas e monta, para cada
//! automação, o mesmo formato que o Python entrega a ela (`ADAPTADORES`). O validador sai com o mesmo
//! texto do `python cadastro.py validar`. Conferido contra o Python em `tests/paridade_cadastro.rs`.
//!
//! A tela de cadastro (`ficha`, `salvar_ficha`) vem com a Central nativa (etapa 3).

use crate::empresas::Empresa;
use crate::json;
use crate::py::{self, campo, lista, ou, verdadeiro, Erro};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

pub(crate) static PAPEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\{(\w+)\}$").unwrap()); // campo que é só um papel
static VARIAVEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(\w+)\}").unwrap());
static PAPEL_FORMULA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\{(\w+)\}\]").unwrap());
static NAO_DIGITO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\D").unwrap());

pub(crate) const CAMPOS_CONTA: [&str; 3] = ["codigo", "classificacao", "nome"];
const SO_CODIGO: [&str; 1] = ["codigo"];
const PRECISAM_PASTA: [&str; 6] = [
    "efd_contribuicoes",
    "efd_icms",
    "estoque",
    "rj",
    "conciliacao_bancaria",
    "servicos_tomados",
];

type Adaptador = fn(&Cadastro, &Empresa, &mut Vec<String>) -> Result<Value, Erro>;

/// Automações que já leem o cadastro, na ordem do `ADAPTADORES` do Python.
pub const ADAPTADORES: [(&str, Adaptador); 9] = [
    ("efd_contribuicoes", efd_contribuicoes),
    ("efd_icms", efd_icms),
    ("estoque", estoque),
    ("rj", rj),
    ("revisao_balancete", revisao_balancete),
    ("conferencia_folha", conferencia_folha),
    ("conciliacao_bancaria", conciliacao_bancaria),
    ("folha", relatorios_folha),
    ("servicos_tomados", servicos_tomados),
];

/// A pasta `cadastro/` (dentro da raiz das automações).
pub struct Cadastro {
    pub pasta: PathBuf,
}

impl Cadastro {
    pub fn da_raiz(raiz: &Path) -> Self {
        Self {
            pasta: raiz.join("cadastro"),
        }
    }

    /// Empresas do cadastro (pastas com `_` ficam de fora) e os `empresa.json` com erro.
    pub fn empresas(&self) -> (Vec<Empresa>, Vec<(PathBuf, json::Erro)>) {
        crate::empresas::listar(self.pasta.parent().unwrap_or(Path::new("")))
    }

    /// Regras da automação para a empresa: geral -> perfil -> arquivo da empresa.
    pub fn regras(&self, emp: &Empresa, automacao: &str) -> Result<Value, Erro> {
        let mut r = ler(
            &self.pasta.join("geral").join(format!("{automacao}.json")),
            json!({}),
        )?;
        if verdadeiro(emp.dados.get("perfil")) {
            let perfil = py::texto(&emp.dados["perfil"]);
            let p = ler(
                &self.pasta.join("perfis").join(format!("{perfil}.json")),
                json!({}),
            )?;
            r = juntar(&r, &ou(&p, automacao, json!({})));
        }
        Ok(juntar(
            &r,
            &ler(
                &emp.pasta_cadastro.join(format!("{automacao}.json")),
                json!({}),
            )?,
        ))
    }

    /// Regras de uma automação já no formato que ela usa; `None` se a automação ainda não lê o cadastro.
    pub fn adaptar(
        &self,
        emp: &Empresa,
        automacao: &str,
        faltas: &mut Vec<String>,
    ) -> Option<Result<Value, Erro>> {
        ADAPTADORES
            .iter()
            .find(|(id, _)| *id == automacao)
            .map(|(_, f)| f(self, emp, faltas))
    }
}

/// Lê um JSON do cadastro; arquivo que não existe vale `padrao`.
pub fn ler(arq: &Path, padrao: Value) -> Result<Value, Erro> {
    if !arq.exists() {
        return Ok(padrao);
    }
    json::ler(arq).map_err(|e| Erro::Cadastro(format!("{}: {e}", arq.display())))
}

/// Nome sem acento, pontuação e caixa, para comparar nomes de empresa.
pub fn chave(s: &str) -> String {
    let ascii: String = s
        .nfkd()
        .filter(char::is_ascii)
        .collect::<String>()
        .to_ascii_lowercase();
    ascii
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------- junção das camadas ----------

/// Junta `extra` por cima de `base`: objetos chave a chave; listas de objetos com "id" pelo id (mesmo id
/// mescla, id novo acrescenta no fim; lista vazia não muda nada); "desligar": [ids] tira regras da base;
/// outras listas e valores são substituídos.
pub fn juntar(base: &Value, extra: &Value) -> Value {
    match (base, extra) {
        (Value::Object(b), Value::Object(e)) => {
            let mut r = b.clone();
            for (k, v) in e {
                if k == "desligar" {
                    continue;
                }
                let novo = match r.get(k) {
                    Some(atual) => juntar(atual, v),
                    None => v.clone(),
                };
                r.insert(k.clone(), novo);
            }
            let desligar = lista(extra, "desligar");
            if !desligar.is_empty() {
                for v in r.values_mut() {
                    if let Value::Array(itens) = v {
                        itens.retain(|x| {
                            !(x.is_object()
                                && desligar.contains(x.get("id").unwrap_or(&Value::Null)))
                        });
                    }
                }
            }
            Value::Object(r)
        }
        (Value::Array(b), Value::Array(e)) if e.is_empty() && com_id(b) => base.clone(),
        (Value::Array(b), Value::Array(e)) if com_id(b) && com_id(e) => {
            let mut r = b.clone();
            let pos: Vec<Value> = b.iter().map(|x| x["id"].clone()).collect();
            for x in e {
                match pos.iter().position(|id| *id == x["id"]) {
                    Some(i) => r[i] = juntar(&r[i], x),
                    None => r.push(x.clone()),
                }
            }
            Value::Array(r)
        }
        _ => extra.clone(),
    }
}

fn com_id(itens: &[Value]) -> bool {
    !itens.is_empty() && itens.iter().all(|x| x.get("id").is_some() && x.is_object())
}

// ---------- empresas ----------

/// Empresa pelo id, nome ou um dos `nomes` (sem acento/pontuação; aceita um começando pelo outro).
pub fn achar<'a>(todas: &'a [Empresa], pedida: &str) -> Option<&'a Empresa> {
    let p = chave(pedida);
    for exato in [true, false] {
        for e in todas {
            let mut nomes = vec![Value::String(e.id.clone()), Value::String(e.nome.clone())];
            if let Some(Value::Object(n)) = e.dados.get("nomes") {
                nomes.extend(n.values().cloned());
            }
            for n in &nomes {
                let ks: Vec<String> = match n {
                    Value::Array(a) => a.iter().filter_map(Value::as_str).map(chave).collect(),
                    Value::String(s) => vec![chave(s)],
                    _ => vec![],
                };
                let bate = |k: &String| {
                    *k == p
                        || (!exato
                            && (format!("{k} ").starts_with(&format!("{p} "))
                                || format!("{p} ").starts_with(&format!("{k} "))))
                };
                if ks.iter().any(bate) {
                    return Some(e);
                }
            }
        }
    }
    None
}

/// contas.json da empresa (papel -> conta), sem as chaves de comentário (`_...`).
pub fn contas(emp: &Empresa) -> Result<Map<String, Value>, Erro> {
    let c = ler(&emp.pasta_cadastro.join("contas.json"), json!({}))?;
    Ok(c.as_object()
        .map(|o| {
            o.iter()
                .filter(|(k, _)| !k.starts_with('_'))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default())
}

/// plano_contas.csv exportado do Domínio (código;classificação;descrição), se existir: código -> linha.
pub fn plano(emp: &Empresa) -> Option<Vec<(String, HashMap<String, String>)>> {
    let texto = std::fs::read_to_string(emp.pasta_cadastro.join("plano_contas.csv")).ok()?;
    let mut linhas = ler_csv(texto.trim_start_matches('\u{feff}'), ';').into_iter();
    let cab = linhas.next().unwrap_or_default();
    let mut saida: Vec<(String, HashMap<String, String>)> = Vec::new();
    for l in linhas {
        let d: HashMap<String, String> = cab.iter().cloned().zip(l).collect();
        let cod = d
            .get("codigo")
            .filter(|s| !s.is_empty())
            .or(d.get("código"))
            .cloned()
            .unwrap_or_default();
        let cod = cod.trim().to_string();
        match saida.iter_mut().find(|(c, _)| *c == cod) {
            Some(x) => x.1 = d, // como num dict do Python: a última linha com o mesmo código vale
            None => saida.push((cod, d)),
        }
    }
    Some(saida)
}

/// CSV simples do Excel/Domínio: separador, aspas duplas e "" dentro das aspas.
fn ler_csv(texto: &str, sep: char) -> Vec<Vec<String>> {
    let (mut linhas, mut linha, mut cel, mut aspas) =
        (Vec::new(), Vec::new(), String::new(), false);
    let mut cs = texto.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '"' if aspas && cs.peek() == Some(&'"') => {
                cel.push('"');
                cs.next();
            }
            '"' => aspas = !aspas,
            c if c == sep && !aspas => linha.push(std::mem::take(&mut cel)),
            '\r' if !aspas => {}
            '\n' if !aspas => {
                linha.push(std::mem::take(&mut cel));
                linhas.push(std::mem::take(&mut linha));
            }
            c => cel.push(c),
        }
    }
    if !cel.is_empty() || !linha.is_empty() {
        linha.push(cel);
        linhas.push(linha);
    }
    linhas
}

pub(crate) fn estabelecimentos(emp: &Empresa) -> &[Value] {
    lista(&emp.dados, "estabelecimentos")
}

/// Estabelecimento marcado como matriz, senão o primeiro, senão {}.
pub fn matriz(emp: &Empresa) -> Value {
    let ests = estabelecimentos(emp);
    ests.iter()
        .find(|e| verdadeiro(e.get("matriz")))
        .or(ests.first())
        .cloned()
        .unwrap_or(json!({}))
}

/// Nome da empresa dentro da automação (os históricos gravados usam esse nome).
fn nome_em(emp: &Empresa, automacao: &str) -> Result<Value, Erro> {
    let nome = campo(&emp.dados, "nome")?;
    Ok(emp
        .dados
        .get("nomes")
        .and_then(|n| n.get(automacao))
        .unwrap_or(nome)
        .clone())
}

fn marcadores(emp: &Empresa) -> &[Value] {
    lista(&emp.dados, "marcadores")
}

// ---------- troca de papéis e variáveis ----------

/// Conta de um papel. O valor em contas.json pode ser o código reduzido ("2240"), uma conta com vários
/// jeitos de achar ({"codigo", "classificacao", "nome"}) ou um mapa por estabelecimento. `ordem`: o que a
/// automação prefere (TXT = código; revisões procuram por classificação, código ou nome).
pub fn conta_do_papel(
    papeis: &Map<String, Value>,
    papel: &str,
    est_id: Option<&str>,
    ordem: &[&str],
) -> Option<String> {
    let mut v = papeis.get(papel);
    if let Some(Value::Object(o)) = v {
        if !CAMPOS_CONTA.iter().any(|k| o.contains_key(*k)) {
            v = est_id.filter(|e| !e.is_empty()).and_then(|e| o.get(e));
        }
    }
    if let Some(Value::Object(o)) = v {
        v = ordem
            .iter()
            .find(|k| verdadeiro(o.get(**k)))
            .and_then(|k| o.get(*k));
    }
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(x) => Some(py::texto(x)),
    }
}

/// Troca só as variáveis conhecidas; as da hora de gerar ({mm}, {aaaa}, {pasta_mes}...) ficam.
pub fn trocar(texto: &str, valores: &HashMap<String, String>) -> String {
    VARIAVEL
        .replace_all(texto, |c: &regex::Captures| {
            valores
                .get(&c[1])
                .cloned()
                .unwrap_or_else(|| c[0].to_string())
        })
        .into_owned()
}

fn variaveis_empresa(emp: &Empresa, est: &Value) -> Result<HashMap<String, String>, Erro> {
    let t = |d: &Value, k: &str| py::texto_ou_vazio(d.get(k));
    Ok(HashMap::from([
        ("empresa".into(), py::texto(campo(&emp.dados, "nome")?)),
        ("codigo".into(), t(&emp.dados, "codigo_dominio")),
        ("estabelecimento".into(), t(est, "nome")),
        ("filial".into(), t(est, "filial")),
        ("cnpj".into(), t(est, "cnpj")),
    ]))
}

/// Lançamentos-modelo -> lançamentos com conta. Lançamento com papel sem conta fica de fora (a automação
/// avisa se o valor dele vier diferente de zero) e vai para `faltas`.
fn montar_lancamentos(
    modelos: &[Value],
    papeis: &Map<String, Value>,
    variaveis: &HashMap<String, String>,
    est_id: Option<&str>,
    faltas: &mut Vec<String>,
    onde: &str,
) -> Result<Vec<Value>, Erro> {
    let mut saida = Vec::new();
    for m in modelos {
        let (mut l, mut ok) = (Map::new(), true);
        for c in ["debito", "credito"] {
            let texto = py::texto_ou_vazio(m.get(c));
            if let Some(p) = PAPEL.captures(&texto) {
                let conta = conta_do_papel(papeis, &p[1], est_id, &SO_CODIGO);
                if conta.is_none() {
                    ok = false;
                    let nome = py::texto(m.get("id").map_or_else(|| campo(m, "valor"), Ok)?);
                    faltas.push(format!(
                        "{onde}lançamento '{nome}': falta a conta do papel '{}' em contas.json",
                        &p[1]
                    ));
                }
                l.insert(c.into(), conta.map_or(Value::Null, Value::String));
            } else {
                l.insert(c.into(), Value::String(py::texto(campo(m, c)?)));
            }
        }
        if ok {
            let hist = trocar(&py::texto_ou_vazio(m.get("historico")), variaveis);
            saida.push(json!({"valor": campo(m, "valor")?, "debito": l["debito"], "credito": l["credito"], "historico": hist}));
        }
    }
    Ok(saida)
}

/// [{papel}] numa fórmula de revisão -> [conta]. Papel sem conta vai para `faltas` e fica como está.
fn trocar_contas(
    texto: &str,
    papeis: &Map<String, Value>,
    ordem: &[&str],
    faltas: &mut Vec<String>,
) -> String {
    PAPEL_FORMULA
        .replace_all(texto, |c: &regex::Captures| {
            match conta_do_papel(papeis, &c[1], None, ordem) {
                Some(conta) => format!("[{conta}]"),
                None => {
                    faltas.push(c[1].to_string());
                    c[0].to_string()
                }
            }
        })
        .into_owned()
}

/// Regra com "quando" (marcador ou lista de marcadores) só vale se a empresa tiver todos.
pub fn vale(regra: &Value, emp: &Empresa) -> bool {
    let q = regra.get("quando");
    if !verdadeiro(q) {
        return true;
    }
    let pedidos = match q {
        Some(Value::Array(a)) => a.clone(),
        Some(x) => vec![x.clone()],
        None => vec![],
    };
    pedidos.iter().all(|p| marcadores(emp).contains(p))
}

fn id_de(v: &Value) -> Option<&str> {
    v.get("id").and_then(Value::as_str)
}

fn so_texto(v: &Value) -> String {
    py::texto(v)
}

// ---------- adaptadores (mesmo formato dos .json antigos de cada automação) ----------

fn efd_contribuicoes(
    cad: &Cadastro,
    emp: &Empresa,
    faltas: &mut Vec<String>,
) -> Result<Value, Erro> {
    let (r, papeis, m) = (
        cad.regras(emp, "efd_contribuicoes")?,
        contas(emp)?,
        matriz(emp),
    );
    let var = variaveis_empresa(emp, &m)?;
    let nome = nome_em(emp, "efd_contribuicoes")?;
    let pasta = campo(&emp.dados, "pasta")?.clone();
    let filial = ou(&r, "filial", ou(&m, "filial", json!("")));
    let saida = trocar(&so_texto(campo(&r, "saida")?), &var);
    let lancs = montar_lancamentos(
        lista(&r, "lancamentos"),
        &papeis,
        &var,
        id_de(&m),
        faltas,
        "",
    )?;
    Ok(
        json!({"nome": nome, "pasta": pasta, "filial": filial, "saida": saida, "lancamentos": lancs}),
    )
}

fn efd_icms(cad: &Cadastro, emp: &Empresa, faltas: &mut Vec<String>) -> Result<Value, Erro> {
    let (r, papeis) = (cad.regras(emp, "efd_icms")?, contas(emp)?);
    let mut ests = Vec::new();
    for est in estabelecimentos(emp) {
        let var = variaveis_empresa(emp, est)?;
        let lancs = if verdadeiro(est.get("sem_movimento")) {
            vec![] // só confere: a automação avisa se aparecer valor
        } else {
            let mut modelos = Value::Array(
                lista(&r, "lancamentos")
                    .iter()
                    .filter(|m| vale(m, emp))
                    .cloned()
                    .collect(),
            );
            let est_id = campo(est, "id")?;
            let excecao = r
                .get("estabelecimentos")
                .and_then(|e| e.get(so_texto(est_id)))
                .cloned()
                .unwrap_or(json!({}));
            if let Some(l) = excecao.get("lancamentos") {
                modelos = juntar(&modelos, l);
            }
            let onde = format!("{}: ", so_texto(campo(est, "nome")?));
            let modelos = modelos.as_array().cloned().unwrap_or_default();
            montar_lancamentos(&modelos, &papeis, &var, est_id.as_str(), faltas, &onde)?
        };
        ests.push(
            json!({"nome": campo(est, "nome")?, "cnpj": ou(est, "cnpj", json!("")),
                         "filial": ou(est, "filial", json!("")), "lancamentos": lancs}),
        );
    }
    let var = variaveis_empresa(emp, &matriz(emp))?;
    let nome = nome_em(emp, "efd_icms")?;
    let pasta = campo(&emp.dados, "pasta")?.clone();
    let saida = trocar(&so_texto(campo(&r, "saida")?), &var);
    Ok(json!({"nome": nome, "pasta": pasta, "saida": saida, "estabelecimentos": ests}))
}

/// Campo de conta que pode ser um código ("161") ou um papel ("{juros_rj}"). Papel sem conta: "" e vai para faltas.
fn conta_ou_papel(
    valor: Option<&Value>,
    papeis: &Map<String, Value>,
    faltas: &mut Vec<String>,
    onde: &str,
) -> String {
    let texto = if verdadeiro(valor) {
        py::texto(valor.unwrap())
    } else {
        String::new()
    };
    let Some(p) = PAPEL.captures(&texto) else {
        return texto;
    };
    let conta = conta_do_papel(papeis, &p[1], None, &SO_CODIGO);
    if conta.is_none() {
        faltas.push(format!(
            "{onde}falta a conta do papel '{}' em contas.json",
            &p[1]
        ));
    }
    conta.unwrap_or_default()
}

/// Inventários da empresa no Estoque; sem nenhum em estoque.json, um só ("Estoque", na matriz).
pub(crate) fn inventarios_estoque(emp: &Empresa, r: &Value) -> Vec<Value> {
    match r.get("inventarios") {
        Some(Value::Array(a)) if !a.is_empty() => a.clone(),
        _ => vec![
            json!({"id": "estoque", "nome": "Estoque", "estabelecimento": ou(&matriz(emp), "id", Value::Null), "_padrao": true}),
        ],
    }
}

/// Lançamentos-modelo de um inventário: os da empresa (geral -> empresa) com o que o inventário muda.
fn modelos_estoque(r: &Value, inv: &Value) -> Result<Vec<Value>, Erro> {
    let mut modelos = ou(r, "lancamentos", json!([]));
    if verdadeiro(inv.get("lancamentos")) {
        modelos = juntar(&modelos, &inv["lancamentos"]);
    }
    let fora = lista(inv, "desligar");
    let mut saida = Vec::new();
    for m in modelos.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        if !fora.contains(campo(m, "id")?) {
            saida.push(m.clone());
        }
    }
    Ok(saida)
}

/// Estoque no formato das EFDs (v3.3): por inventário, os lançamentos inicial e final com conta e histórico.
fn estoque(cad: &Cadastro, emp: &Empresa, faltas: &mut Vec<String>) -> Result<Value, Erro> {
    let (r, papeis) = (cad.regras(emp, "estoque")?, contas(emp)?);
    let ests = estabelecimentos(emp)
        .iter()
        .map(|e| Ok((campo(e, "id")?.clone(), e)))
        .collect::<Result<Vec<_>, Erro>>()?;
    let nome = nome_em(emp, "estoque")?;
    let mut invs = Vec::new();
    for inv in inventarios_estoque(emp, &r) {
        if !vale(&inv, emp) {
            continue;
        }
        let pedido = inv.get("estabelecimento").unwrap_or(&Value::Null);
        let achado = ests
            .iter()
            .find(|(id, _)| id == pedido)
            .map(|(_, e)| (*e).clone());
        let est = achado
            .filter(|e| verdadeiro(Some(e)))
            .unwrap_or_else(|| matriz(emp));
        let inv_nome = so_texto(campo(&inv, "nome")?);
        let mut var = variaveis_empresa(emp, &est)?;
        var.insert("inventario".into(), inv_nome.clone());
        let modelos: Vec<Value> = modelos_estoque(&r, &inv)?
            .into_iter()
            .filter(|m| vale(m, emp))
            .collect();
        let filial = ou(&inv, "filial", ou(&est, "filial", json!("")));
        if !verdadeiro(Some(&filial)) {
            faltas.push(format!("{inv_nome}: o estabelecimento não tem filial"));
        }
        let lancs = montar_lancamentos(
            &modelos,
            &papeis,
            &var,
            id_de(&est),
            faltas,
            &format!("{inv_nome}: "),
        )?;
        let lancs: Vec<Value> = lancs
            .into_iter()
            .map(|mut l| {
                let dia = if l["valor"] == "final" {
                    "ultimo"
                } else {
                    "primeiro"
                };
                l.as_object_mut().unwrap().insert("dia".into(), json!(dia));
                l
            })
            .collect();
        invs.push(json!({"id": campo(&inv, "id")?, "nome": inv["nome"], "chave": format!("{} - {inv_nome}", so_texto(&nome)),
                         "estabelecimento": ou(&est, "nome", json!("")), "filial": filial, "lancamentos": lancs}));
    }
    let saida = trocar(
        &so_texto(campo(&r, "saida")?),
        &variaveis_empresa(emp, &matriz(emp))?,
    );
    Ok(
        json!({"nome": nome, "pasta": ou(&emp.dados, "pasta", json!("")), "saida": saida, "inventarios": invs}),
    )
}

/// Recuperação Judicial: os CSVs de credores e deságio ficam na pasta da empresa no cadastro.
fn rj(cad: &Cadastro, emp: &Empresa, faltas: &mut Vec<String>) -> Result<Value, Erro> {
    let (r, papeis, pasta) = (cad.regras(emp, "rj")?, contas(emp)?, &emp.pasta_cadastro);
    if !marcadores(emp).contains(&json!("rj")) {
        faltas.push("a empresa não tem o marcador 'rj' em empresa.json".into());
    }
    let desagio = py::texto_ou_vazio(r.get("arquivo_desagio"));
    let nome = nome_em(emp, "rj")?;
    let pasta_base = campo(&emp.dados, "pasta")?.clone();
    let (pasta_rj, pasta_saida, arquivo_saida) = (
        campo(&r, "pasta_rj")?,
        campo(&r, "pasta_saida")?,
        campo(&r, "arquivo_saida")?,
    );
    let codigo = ou(
        &r,
        "codigo_empresa",
        ou(&emp.dados, "codigo_dominio", json!("")),
    );
    let juros = conta_ou_papel(r.get("conta_juros"), &papeis, faltas, "juros: ");
    let mut pagamento = Map::new();
    if let Some(Value::Object(cp)) = r.get("contas_pagamento") {
        for (modo, v) in cp {
            pagamento.insert(
                modo.clone(),
                json!(conta_ou_papel(
                    Some(v),
                    &papeis,
                    faltas,
                    &format!("pagamento {modo}: ")
                )),
            );
        }
    }
    let arquivo_contas = so_texto(campo(&r, "arquivo_contas")?);
    let arq_desagio = pasta.join(&desagio);
    let item = json!({"nome": nome, "pasta_base": pasta_base, "pasta_rj": pasta_rj, "pasta_saida": pasta_saida,
        "arquivo_saida": arquivo_saida, "codigo_empresa": codigo, "conta_juros": juros, "contas_pagamento": pagamento,
        "arquivo_contas": pasta.join(&arquivo_contas).display().to_string(),
        "arquivo_desagio": if !desagio.is_empty() && arq_desagio.exists() { arq_desagio.display().to_string() } else { String::new() },
        "historico_desagio": ou(&r, "historico_desagio", json!(""))});
    if !pasta.join(&arquivo_contas).exists() {
        faltas.push(format!(
            "falta o {arquivo_contas} (credor;conta;parcela) na pasta da empresa no cadastro"
        ));
    }
    Ok(item)
}

/// bancos.json da empresa: cada conta bancária, a conta contábil e onde fica o extrato do mês.
pub fn bancos(emp: &Empresa) -> Result<Vec<Value>, Erro> {
    let b = ler(&emp.pasta_cadastro.join("bancos.json"), json!([]))?;
    Ok(b.as_array()
        .map(|a| a.iter().filter(|x| x.is_object()).cloned().collect())
        .unwrap_or_default())
}

fn conciliacao_bancaria(
    cad: &Cadastro,
    emp: &Empresa,
    faltas: &mut Vec<String>,
) -> Result<Value, Erro> {
    let (r, papeis) = (cad.regras(emp, "conciliacao_bancaria")?, contas(emp)?);
    let mut lista_bancos = Vec::new();
    for mut b in bancos(emp)? {
        let nome = format!(
            "{} {}",
            py::texto_ou_vazio(b.get("banco")),
            py::texto_ou_vazio(b.get("conta"))
        )
        .trim()
        .to_string();
        let contabil = conta_ou_papel(b.get("contabil"), &papeis, faltas, &format!("{nome}: "));
        let o = b.as_object_mut().unwrap();
        o.insert("contabil".into(), json!(contabil));
        if !o.contains_key("extrato") {
            o.insert("extrato".into(), ou(&r, "extrato_padrao", json!("")));
        }
        for c in ["banco", "conta", "arquivo"] {
            if !verdadeiro(b.get(c)) {
                let quem = if nome.is_empty() { "?" } else { &nome };
                faltas.push(format!("banco {quem}: falta '{c}' em bancos.json"));
            }
        }
        lista_bancos.push(b);
    }
    if lista_bancos.is_empty() {
        faltas
            .push("falta o bancos.json da empresa (contas bancárias e arquivo do extrato)".into());
    }
    let conhecidos: Vec<Value> = lista(&r, "historicos_conhecidos")
        .iter()
        .filter(|h| vale(h, emp))
        .cloned()
        .collect();
    Ok(
        json!({"pasta": ou(&emp.dados, "pasta", json!("")), "bancos": lista_bancos, "historicos_conhecidos": conhecidos}),
    )
}

/// Nomes da empresa no F8 do Domínio Folha (uma empresa pode ter várias: matriz, filiais).
pub fn nomes_folha(emp: &Empresa) -> Result<Vec<Value>, Erro> {
    let n = emp
        .dados
        .get("nomes")
        .and_then(|n| n.get("dominio_folha"))
        .filter(|n| verdadeiro(Some(n)));
    let n = match n {
        Some(n) => n.clone(),
        None => campo(&emp.dados, "nome")?.clone(),
    };
    Ok(match n {
        Value::Array(a) => a,
        outro => vec![outro],
    })
}

fn relatorios_folha(
    cad: &Cadastro,
    emp: &Empresa,
    _faltas: &mut Vec<String>,
) -> Result<Value, Erro> {
    let r = cad.regras(emp, "folha")?;
    Ok(json!({"nomes": nomes_folha(emp)?, "relatorios_fora": ou(&r, "relatorios_fora", json!([]))}))
}

fn papeis_revisao(r: &Value, emp: &Empresa) -> Result<Map<String, Value>, Erro> {
    let mut p = r
        .get("contas_padrao")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    p.extend(contas(emp)?);
    Ok(p)
}

fn ordem_de(r: &Value, padrao: [&'static str; 3]) -> Vec<String> {
    match r.get("referencia") {
        Some(Value::Array(a)) => a.iter().map(py::texto).collect(),
        _ => padrao.iter().map(|s| s.to_string()).collect(),
    }
}

/// regras.json da Revisão do Balancete para a empresa. Cruzamento com papel sem conta ganha
/// "nao_configurado" (a revisão mostra como INFO, não como divergência).
fn revisao_balancete(
    cad: &Cadastro,
    emp: &Empresa,
    faltas: &mut Vec<String>,
) -> Result<Value, Erro> {
    let mut r = cad.regras(emp, "revisao_balancete")?;
    let papeis = papeis_revisao(&r, emp)?;
    let ordem = ordem_de(&r, ["classificacao", "codigo", "nome"]);
    let ordem: Vec<&str> = ordem.iter().map(String::as_str).collect();
    let mut cruz = Vec::new();
    for x in lista(&r, "cruzamentos") {
        if !vale(x, emp) {
            continue;
        }
        let (mut x, mut falta) = (x.clone(), Vec::new());
        let a = trocar_contas(&so_texto(campo(&x, "a")?), &papeis, &ordem, &mut falta);
        let b = trocar_contas(&so_texto(campo(&x, "b")?), &papeis, &ordem, &mut falta);
        let o = x.as_object_mut().unwrap();
        o.insert("a".into(), json!(a));
        o.insert("b".into(), json!(b));
        if !falta.is_empty() {
            falta.sort();
            falta.dedup();
            o.insert("nao_configurado".into(), json!(falta));
            faltas.push(format!(
                "cruzamento '{}': falta a conta do(s) papel(éis) {}",
                so_texto(campo(&x, "nome")?),
                falta.join(", ")
            ));
        }
        cruz.push(x);
    }
    r.as_object_mut()
        .ok_or(Erro::Chave("cruzamentos".into()))?
        .insert("cruzamentos".into(), json!(cruz));
    Ok(r)
}

/// regras.json da Conferência da Folha para a empresa: "conta": "{papel}" vira a conta
/// (por padrão o nome da conta no Domínio, em contas_padrao).
fn conferencia_folha(
    cad: &Cadastro,
    emp: &Empresa,
    faltas: &mut Vec<String>,
) -> Result<Value, Erro> {
    let mut r = cad.regras(emp, "conferencia_folha")?;
    let papeis = papeis_revisao(&r, emp)?;
    let ordem = ordem_de(&r, ["nome", "classificacao", "codigo"]);
    let ordem: Vec<&str> = ordem.iter().map(String::as_str).collect();
    let mut confs = Vec::new();
    for x in lista(&r, "conferencias") {
        if !vale(x, emp) {
            continue;
        }
        let mut x = x.clone();
        let conta_texto = so_texto(campo(&x, "conta")?);
        if let Some(p) = PAPEL.captures(&conta_texto) {
            match conta_do_papel(&papeis, &p[1], None, &ordem) {
                None => {
                    x.as_object_mut()
                        .unwrap()
                        .insert("nao_configurado".into(), json!([&p[1]]));
                    let quem = so_texto(x.get("id").unwrap_or(&x["conta"]));
                    faltas.push(format!(
                        "conferência '{quem}': falta a conta do papel '{}'",
                        &p[1]
                    ));
                }
                Some(conta) => {
                    x.as_object_mut()
                        .unwrap()
                        .insert("conta".into(), json!(conta));
                }
            }
        }
        confs.push(x);
    }
    r.as_object_mut()
        .ok_or(Erro::Chave("conferencias".into()))?
        .insert("conferencias".into(), json!(confs));
    Ok(r)
}

/// Serviços Tomados: CNPJs da empresa (separam prestador de tomador) e onde ficam as notas e a relação.
fn servicos_tomados(
    cad: &Cadastro,
    emp: &Empresa,
    faltas: &mut Vec<String>,
) -> Result<Value, Erro> {
    let r = cad.regras(emp, "servicos_tomados")?;
    let cnpjs: Vec<String> = estabelecimentos(emp)
        .iter()
        .map(|e| {
            NAO_DIGITO
                .replace_all(&py::texto_ou_vazio(e.get("cnpj")), "")
                .into_owned()
        })
        .filter(|c| !c.is_empty())
        .collect();
    if cnpjs.is_empty() {
        faltas.push("falta o CNPJ dos estabelecimentos em empresa.json (separa o prestador do tomador nas notas)".into());
    }
    Ok(
        json!({"pasta": ou(&emp.dados, "pasta", json!("")), "cnpjs": cnpjs,
              "pasta_notas": ou(&r, "pasta_notas", json!("{aaaa}/{mm}-{aaaa}/NF")),
              "relacao": ou(&r, "relacao", json!([])), "tolerancia": ou(&r, "tolerancia", json!(0.01)),
              "apelidos": ou(&r, "apelidos", json!({}))}),
    )
}

// ---------- validação ----------

/// Problemas de uma automação ligada: lista vazia = tudo certo; `None` = automação que ainda lê o próprio .json.
pub type Validacao = Vec<(String, Option<Vec<String>>)>;

/// {automação: [problemas]} para cada automação ligada na empresa, começando por "empresa".
pub fn validar(cad: &Cadastro, emp: &Empresa) -> Result<Validacao, Erro> {
    let d = &emp.dados;
    let mut geral = Vec::new();
    for c in ["nome", "automacoes"] {
        if !verdadeiro(d.get(c)) {
            geral.push(format!("empresa.json: falta '{c}'"));
        }
    }
    let ligadas: Vec<String> = lista(d, "automacoes").iter().map(py::texto).collect();
    if !verdadeiro(d.get("pasta")) && ligadas.iter().any(|a| PRECISAM_PASTA.contains(&a.as_str())) {
        geral.push(
            "empresa.json: falta 'pasta' (onde as automações procuram os arquivos do mês)".into(),
        );
    }
    let ids: Vec<&Value> = estabelecimentos(emp)
        .iter()
        .map(|e| e.get("id").unwrap_or(&Value::Null))
        .collect();
    let repetido = ids.iter().enumerate().any(|(i, a)| ids[..i].contains(a));
    if repetido || ids.iter().any(|v| v.is_null()) {
        geral.push("empresa.json: todo estabelecimento precisa de um 'id' diferente".into());
    }
    let papeis = contas(emp)?;
    if let Some(pl) = plano(emp) {
        let tem = |cod: &str| pl.iter().any(|(c, _)| c == cod);
        let mut por_clas: Vec<(String, String)> = Vec::new();
        for (cod, l) in &pl {
            let clas = l
                .get("classificacao")
                .filter(|s| !s.is_empty())
                .or(l.get("classificação"))
                .cloned()
                .unwrap_or_default();
            let clas = clas.trim().to_string();
            match por_clas.iter_mut().find(|(c, _)| *c == clas) {
                Some(x) => x.1 = cod.clone(),
                None => por_clas.push((clas, cod.clone())),
            }
        }
        let clas_de = |c: &str| {
            por_clas
                .iter()
                .find(|(k, _)| k == c)
                .map(|(_, v)| v.clone())
        };
        for (papel, v) in &papeis {
            let uma = !v.is_object() || CAMPOS_CONTA.iter().any(|k| v.get(*k).is_some());
            let cs: Vec<&Value> = if uma {
                vec![v]
            } else {
                v.as_object().unwrap().values().collect()
            };
            for c in cs {
                let cod = if c.is_object() {
                    c.get("codigo")
                } else {
                    Some(c)
                };
                let clas = if c.is_object() {
                    c.get("classificacao")
                } else {
                    None
                };
                if verdadeiro(cod) {
                    let cod = py::texto(cod.unwrap());
                    if !tem(&cod) && clas_de(&cod).is_none() {
                        geral.push(format!(
                            "contas.json: '{papel}' = {cod} não existe no plano_contas.csv"
                        ));
                    }
                    if verdadeiro(clas) && tem(&cod) {
                        let clas = py::texto(clas.unwrap());
                        if clas_de(&clas).is_some_and(|x| x != cod) {
                            geral.push(format!("contas.json: '{papel}': código {cod} e classificação {clas} são contas diferentes no plano"));
                        }
                    }
                }
            }
        }
    }
    let mut conhecidos: Vec<String> =
        match ler(&cad.pasta.join("geral").join("papeis.json"), json!({}))? {
            Value::Object(o) => o.keys().cloned().collect(),
            Value::Array(a) => a.iter().map(py::texto).collect(),
            _ => vec![],
        };
    // inventário novo da tela de cadastro tem papéis próprios (estoque_{inventário}...): valem os citados no estoque.json
    let est = ler(&emp.pasta_cadastro.join("estoque.json"), json!({}))?.to_string();
    conhecidos.extend(VARIAVEL.captures_iter(&est).map(|c| c[1].to_string()));
    for papel in papeis.keys() {
        if !conhecidos.is_empty() && !conhecidos.contains(papel) {
            geral.push(format!(
                "contas.json: papel '{papel}' não está em cadastro/geral/papeis.json"
            ));
        }
    }
    let mut res: Validacao = vec![("empresa".into(), Some(geral))];
    for a in ligadas {
        let mut faltas = Vec::new();
        let resultado = match cad.adaptar(emp, &a, &mut faltas) {
            None => None,
            Some(Err(e)) => {
                faltas.push(format!("não consegui montar as regras: {e}"));
                Some(faltas)
            }
            Some(Ok(cfg)) => {
                if a == "efd_icms" {
                    for est in lista(&cfg, "estabelecimentos") {
                        if verdadeiro(est.get("lancamentos")) && !verdadeiro(est.get("filial")) {
                            faltas.push(format!(
                                "{}: tem lançamentos mas não tem filial",
                                py::texto_ou_vazio(est.get("nome"))
                            ));
                        }
                    }
                } else if a == "efd_contribuicoes" && !verdadeiro(cfg.get("filial")) {
                    faltas.push("falta a filial da matriz em empresa.json".into());
                }
                Some(faltas)
            }
        };
        match res.iter_mut().find(|(k, _)| *k == a) {
            Some(x) => x.1 = resultado, // automação repetida em empresa.json: como no dict do Python, vale a última
            None => res.push((a, resultado)),
        }
    }
    Ok(res)
}

/// Relatório do validador para as empresas da lista: (texto, tem_pendencia), igual ao `python cadastro.py validar`.
pub fn texto_validacao(cad: &Cadastro, empresas: &[&Empresa]) -> Result<(String, bool), Erro> {
    let (mut linhas, mut erro) = (Vec::new(), false);
    for emp in empresas {
        linhas.push(format!(
            "== {} ({})",
            py::texto(campo(&emp.dados, "nome")?),
            emp.id
        ));
        for (a, probs) in validar(cad, emp)? {
            let Some(probs) = probs else {
                linhas.push(format!("  --  {a} (ainda usa o .json da automação)"));
                continue;
            };
            linhas.push(format!(
                "  {} {a}",
                if probs.is_empty() { "OK " } else { "!! " }
            ));
            linhas.extend(probs.iter().map(|p| format!("       - {p}")));
            erro |= !probs.is_empty();
        }
    }
    Ok((linhas.join("\n"), erro))
}
