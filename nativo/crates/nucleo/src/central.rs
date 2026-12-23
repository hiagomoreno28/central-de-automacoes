//! A lógica da Central que não é tela, como em `central_automacoes.py`: catálogo das automações, `central.json`,
//! empresas (cadastro + central.json), argumentos para abrir uma automação e o `central_historico.json`.
//! Mesmos arquivos e mesmo formato do Python; `tests/paridade_central.rs` compara os dois.

use crate::{empresas, json};
use chrono::NaiveDateTime;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::{fmt, fs, io};
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

/// `PADRAO["automacoes"]` do Python. Mudou lá, muda aqui (o teste de paridade confere).
static PADRAO: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("catalogo.json")).expect("catalogo.json inválido")
});

pub const AREAS: [&str; 4] = ["Fiscal", "Contábil", "Folha", "Revisão"];
/// `central_historico.json` guarda só as últimas aberturas
pub const MAX_REGISTROS: usize = 1000;

pub fn padrao() -> &'static Map<String, Value> {
    &PADRAO
}

/// `sem_acento` do Python: tira as marcas (NFKD) e põe em minúsculas.
pub fn sem_acento(txt: &str) -> String {
    txt.nfkd()
        .filter(|&c| canonical_combining_class(c) == 0)
        .collect::<String>()
        .to_lowercase()
}

/// Erro ao ler o `central.json`: o arquivo, o JSON ou o formato (com o texto do `validar_cfg`).
#[derive(Debug)]
pub enum Erro {
    Arquivo(io::Error),
    Json(serde_json::Error),
    Formato(String),
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Arquivo(e) => write!(f, "{e}"),
            Erro::Json(e) => write!(f, "JSON inválido: {e}"),
            Erro::Formato(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Erro {}

fn e_texto(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::String(_)))
}

/// Confere o formato do `central.json`, com as mesmas mensagens do Python.
pub fn validar_cfg(cfg: &Value) -> Result<(), String> {
    let Some(cfg) = cfg.as_object() else {
        return Err("o arquivo deve ser um objeto { ... }".into());
    };
    let Some(auts) = cfg.get("automacoes").and_then(Value::as_object) else {
        return Err(r#""automacoes" deve ser um objeto { "id": { ... } }"#.into());
    };
    let Some(emps) = cfg.get("empresas").and_then(Value::as_array) else {
        return Err(r#""empresas" deve ser uma lista [ ... ]"#.into());
    };
    for (k, a) in auts {
        let Some(a) = a.as_object() else {
            return Err(format!(r#"automação "{k}": deve ser um objeto {{ ... }}"#));
        };
        for campo in ["nome", "pasta"] {
            if (a.contains_key(campo) || !PADRAO.contains_key(k)) && !e_texto(a.get(campo)) {
                return Err(format!(r#"automação "{k}": precisa de "{campo}" (texto)"#));
            }
        }
    }
    for (i, e) in emps.iter().enumerate() {
        let nome = match e.get("nome") {
            Some(Value::String(n)) if e.is_object() => n,
            _ => {
                return Err(format!(
                    r#"empresa nº {}: precisa de "nome" (texto)"#,
                    i + 1
                ))
            }
        };
        let lista_ok = e.get("automacoes").is_none_or(Value::is_array);
        let nomes_ok = e.get("nomes").is_none_or(Value::is_object);
        if !lista_ok || !nomes_ok {
            return Err(format!(
                r#"empresa "{nome}": "automacoes" deve ser lista e "nomes" objeto"#
            ));
        }
        if !e.get("pasta").is_none_or(Value::is_string) {
            return Err(format!(r#"empresa "{nome}": "pasta" deve ser texto"#));
        }
    }
    Ok(())
}

/// Catálogo do código com os ajustes e as automações novas do `central.json`.
pub fn catalogo(cfg: &Value) -> Map<String, Value> {
    let mut cat = PADRAO.clone();
    if let Some(auts) = cfg.get("automacoes").and_then(Value::as_object) {
        for (k, a) in auts {
            let mut junta = cat
                .get(k)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            if let Some(a) = a.as_object() {
                junta.extend(a.clone());
            }
            cat.insert(k.clone(), Value::Object(junta));
        }
    }
    cat
}

/// Lê o `central.json` (com ou sem BOM). Sem ele, cria um vazio. Acrescenta o que faltar e tira o que for
/// igual ao catálogo (versões antigas copiavam tudo); se mudou, grava.
pub fn carregar_cfg(arq: &Path) -> Result<Value, Erro> {
    if !arq.exists() {
        let cfg = serde_json::json!({"automacoes": {}, "empresas": []});
        salvar_cfg(arq, &cfg).map_err(Erro::Arquivo)?;
        return Ok(cfg);
    }
    let bruto = fs::read_to_string(arq).map_err(Erro::Arquivo)?;
    let mut cfg: Value =
        serde_json::from_str(bruto.trim_start_matches('\u{feff}')).map_err(Erro::Json)?;
    let mut mudou = false;
    if let Some(o) = cfg.as_object_mut() {
        for k in ["automacoes", "empresas"] {
            if !o.contains_key(k) {
                let vazio = if k == "automacoes" {
                    Value::Object(Map::new())
                } else {
                    Value::Array(Vec::new())
                };
                o.insert(k.into(), vazio);
                mudou = true;
            }
        }
    }
    validar_cfg(&cfg).map_err(Erro::Formato)?;
    let auts = cfg["automacoes"].as_object_mut().expect("validado");
    let antigas: Vec<String> = auts
        .keys()
        .filter(|k| PADRAO.contains_key(*k))
        .cloned()
        .collect();
    for k in antigas {
        let a = auts[&k].as_object().expect("validado");
        let ajustes: Map<String, Value> = a
            .iter()
            .filter(|(c, v)| PADRAO[&k].get(*c).unwrap_or(&Value::Null) != *v)
            .map(|(c, v)| (c.clone(), v.clone()))
            .collect();
        if ajustes.len() != a.len() {
            mudou = true;
            if ajustes.is_empty() {
                auts.shift_remove(&k);
            } else {
                auts.insert(k, Value::Object(ajustes));
            }
        }
    }
    if mudou {
        salvar_cfg(arq, &cfg).map_err(Erro::Arquivo)?;
    }
    Ok(cfg)
}

/// Grava como o `salvar_cfg` do Python (recuo de 1, sem quebra de linha no fim), pelo `.tmp`.
pub fn salvar_cfg(arq: &Path, cfg: &Value) -> io::Result<()> {
    json::gravar_sem_quebra(arq, cfg)
}

/// Empresa como a Central usa: do cadastro (`cadastro` = pasta dela em `cadastro/empresas/`) ou só do
/// `central.json`. `nomes` = o nome que vai em `--empresa` para cada automação.
#[derive(Debug, Clone, PartialEq)]
pub struct Empresa {
    pub nome: String,
    pub pasta: String,
    pub automacoes: Vec<String>,
    pub nomes: Map<String, Value>,
    pub cadastro: Option<PathBuf>,
}

impl Empresa {
    /// Nome que a automação recebe em `--empresa`.
    pub fn nome_para(&self, aut_id: &str) -> &str {
        self.nomes
            .get(aut_id)
            .and_then(Value::as_str)
            .unwrap_or(&self.nome)
    }

    pub fn tem(&self, aut_id: &str) -> bool {
        self.automacoes.iter().any(|a| a == aut_id)
    }
}

/// Empresas de `cadastro/empresas/`; em `nomes` só os textos das automações do catálogo.
pub fn empresas_do_cadastro(
    raiz: &Path,
    cat: &Map<String, Value>,
) -> (Vec<Empresa>, Vec<(PathBuf, json::Erro)>) {
    let (lista, erros) = empresas::listar(raiz);
    let lista = lista
        .into_iter()
        .map(|e| {
            let nomes = e
                .dados
                .get("nomes")
                .and_then(Value::as_object)
                .map(|n| {
                    n.iter()
                        .filter(|(k, v)| cat.contains_key(*k) && v.is_string())
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect()
                })
                .unwrap_or_default();
            Empresa {
                nome: e.nome,
                pasta: e.pasta,
                automacoes: e.automacoes,
                nomes,
                cadastro: Some(e.pasta_cadastro),
            }
        })
        .collect();
    (lista, erros)
}

/// As empresas que estão só no `central.json` (já validado).
pub fn empresas_do_central(cfg: &Value) -> Vec<Empresa> {
    crate::py::lista(cfg, "empresas")
        .iter()
        .map(|e| Empresa {
            nome: e["nome"].as_str().unwrap_or_default().into(),
            pasta: e.get("pasta").and_then(Value::as_str).unwrap_or("").into(),
            automacoes: crate::py::lista(e, "automacoes")
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            nomes: e
                .get("nomes")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
            cadastro: None,
        })
        .collect()
}

fn chave_nome(nome: &str) -> String {
    sem_acento(&nome.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// As do cadastro primeiro; as do `central.json` que não estão no cadastro continuam (sem acento/caixa).
pub fn juntar_empresas(do_cadastro: Vec<Empresa>, do_central: Vec<Empresa>) -> Vec<Empresa> {
    let ja: std::collections::HashSet<String> =
        do_cadastro.iter().map(|e| chave_nome(&e.nome)).collect();
    let mut lista = do_cadastro;
    lista.extend(
        do_central
            .into_iter()
            .filter(|e| !ja.contains(&chave_nome(&e.nome))),
    );
    lista
}

/// Pasta relativa do catálogo ("Revisão/Folha") dentro da base, parte por parte, como o `Path` do Python.
pub fn pasta_da(base: &Path, aut: &Value) -> PathBuf {
    let rel = aut.get("pasta").and_then(Value::as_str).unwrap_or("");
    rel.split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .fold(base.to_path_buf(), |p, parte| p.join(parte))
}

/// `--empresa`, `--pasta` e `--base` que a automação lê ao abrir, e a pasta dela.
pub fn argumentos(
    base: &Path,
    aut_id: &str,
    aut: &Value,
    emp: &Empresa,
) -> Result<(Vec<String>, PathBuf), String> {
    let mut args = vec!["--empresa".to_string(), emp.nome_para(aut_id).to_string()];
    if !emp.pasta.is_empty() && Path::new(&emp.pasta).is_dir() {
        args.extend(["--pasta".to_string(), emp.pasta.clone()]);
    }
    let pasta = pasta_da(base, aut);
    if !pasta.is_dir() {
        let nome = aut.get("nome").and_then(Value::as_str).unwrap_or(aut_id);
        return Err(format!(
            "Pasta da automação {nome} não encontrada:\n{}",
            pasta.display()
        ));
    }
    args.extend(["--base".to_string(), pasta.display().to_string()]);
    Ok((args, pasta))
}

/// Aberturas gravadas pela Central (objetos com "automacao", "empresa" e "quando"), da mais antiga.
/// Arquivo faltando ou quebrado: lista vazia (a Home não pode deixar de abrir por isso).
pub fn registros(arq: &Path) -> Vec<Map<String, Value>> {
    let dados = json::ler(arq).unwrap_or(Value::Null);
    crate::py::lista(&dados, "registros")
        .iter()
        .filter_map(Value::as_object)
        .filter(|r| {
            ["automacao", "empresa", "quando"]
                .iter()
                .all(|k| r.contains_key(*k))
        })
        .cloned()
        .collect()
}

/// Anota que a automação foi aberta para a empresa (`quando` em AAAA-MM-DD HH:MM).
pub fn registrar_uso(
    arq: &Path,
    aut_id: &str,
    empresa: &str,
    quando: NaiveDateTime,
) -> io::Result<()> {
    let mut lista = registros(arq);
    let mut novo = Map::new();
    novo.insert("automacao".into(), aut_id.into());
    novo.insert("empresa".into(), empresa.into());
    novo.insert(
        "quando".into(),
        quando.format("%Y-%m-%d %H:%M").to_string().into(),
    );
    lista.push(novo);
    let inicio = lista.len().saturating_sub(MAX_REGISTROS);
    let lista: Vec<Value> = lista.drain(inicio..).map(Value::Object).collect();
    json::gravar_sem_quebra(arq, &serde_json::json!({ "registros": lista }))
}

/// Linha do `central.log` (ao lado do programa), como o `registrar_erro` do Python; sem gravar, segue.
pub fn registrar_erro(log: &Path, texto: &str) {
    use std::io::Write;
    let quando = chrono::Local::now().format("%d/%m/%Y %H:%M:%S");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(f, "--- {quando}\n{}", texto.trim_end());
    }
}

// ---------- Home: competência, o que foi rodado e pendências do cadastro ----------

/// Competência que se fecha num dia: a do mês anterior (em 10/2026 se fecha a 09/2026).
pub fn competencia_do_dia(dia: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let (ano, mes) = if dia.month() > 1 {
        (dia.year(), dia.month() - 1)
    } else {
        (dia.year() - 1, 12)
    };
    format!("{mes:02}/{ano}")
}

/// "09/2026" com passo -1 -> "08/2026"; +1 -> "10/2026".
pub fn mudar_competencia(comp: &str, passo: i32) -> String {
    let mes: i32 = comp.get(..2).and_then(|m| m.parse().ok()).unwrap_or(1) - 1 + passo;
    let ano: i32 = comp.get(3..).and_then(|a| a.parse().ok()).unwrap_or(2000);
    format!("{:02}/{}", mes.rem_euclid(12) + 1, ano + mes.div_euclid(12))
}

/// Histórico que a própria automação grava (`{empresa: {"MM/AAAA": ...}}`), se ela tiver um.
pub fn historico_da(base: &Path, aut: &Value) -> Map<String, Value> {
    let Some(arq) = aut
        .get("historico")
        .and_then(Value::as_str)
        .filter(|h| !h.is_empty())
    else {
        return Map::new();
    };
    match json::ler(&pasta_da(base, aut).join(arq)) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// {empresa: {automação: feito}} só com as automações ligadas (e do catálogo) de cada empresa. Feito = aberta
/// pela Central no mês seguinte à competência ou com a competência no histórico da própria automação.
pub fn situacao(
    empresas: &[Empresa],
    cat: &Map<String, Value>,
    comp: &str,
    regs: &[Map<String, Value>],
    historicos: &Map<String, Value>,
) -> Map<String, Value> {
    let abertas: Vec<(&Value, &Value)> = regs
        .iter()
        .filter(|r| {
            r["quando"]
                .as_str()
                .and_then(|q| NaiveDateTime::parse_from_str(q, "%Y-%m-%d %H:%M").ok())
                .is_some_and(|d| competencia_do_dia(d.date()) == comp)
        })
        .map(|r| (&r["automacao"], &r["empresa"]))
        .collect();
    let mut res = Map::new();
    for emp in empresas {
        let mut linha = Map::new();
        for aut_id in &emp.automacoes {
            if !cat.contains_key(aut_id) {
                continue;
            }
            let nome = sem_acento(emp.nome_para(aut_id));
            let no_hist = historicos
                .get(aut_id)
                .and_then(Value::as_object)
                .is_some_and(|h| {
                    h.iter().any(|(k, v)| {
                        v.as_object().is_some_and(|v| v.contains_key(comp))
                            && sem_acento(k).starts_with(&nome)
                    })
                });
            let aberta = abertas
                .iter()
                .any(|(a, e)| a.as_str() == Some(aut_id) && e.as_str() == Some(&emp.nome));
            linha.insert(aut_id.clone(), Value::Bool(aberta || no_hist));
        }
        res.insert(emp.nome.clone(), Value::Object(linha));
    }
    res
}

/// As `n` últimas (automação, empresa, quando) sem repetir o par, da mais nova.
pub fn recentes(regs: &[Map<String, Value>], n: usize) -> Vec<(Value, Value, Value)> {
    let mut lista: Vec<(Value, Value, Value)> = Vec::new();
    for r in regs.iter().rev() {
        let par = (&r["automacao"], &r["empresa"]);
        if !lista.iter().any(|(a, e, _)| (a, e) == par) {
            lista.push((par.0.clone(), par.1.clone(), r["quando"].clone()));
        }
        if lista.len() == n {
            break;
        }
    }
    lista
}

/// Do texto do "Validar cadastro": [(empresa, automação)] com !! (falta algo no cadastro).
pub fn pendencias(texto: &str) -> Vec<(String, String)> {
    let (mut lista, mut empresa) = (Vec::new(), String::new());
    for linha in texto.lines() {
        if let Some(resto) = linha.strip_prefix("== ") {
            empresa = resto
                .rsplit_once(" (")
                .map_or(resto, |(a, _)| a)
                .to_string();
        } else if let Some(resto) = linha.trim().strip_prefix("!!") {
            lista.push((empresa.clone(), resto.trim().to_string()));
        }
    }
    lista
}

/// Nome da empresa no quadro e nas abas: sem o que vem entre parênteses ("Cd Produtos (Norte ...)" -> "Cd Produtos").
pub fn nome_curto(nome: &str) -> &str {
    let curto = nome.split('(').next().unwrap_or("").trim();
    if curto.is_empty() {
        nome
    } else {
        curto
    }
}
