//! Tela de cadastro da Central (`ficha`, `salvar_ficha`, `inventario_novo` do `cadastro.py`): o que a tela
//! mostra de uma empresa (ou de uma nova) e a gravação, que põe nos arquivos da empresa só o que difere do
//! geral. A ficha é o mesmo dicionário do Python (um `Value`), para o teste de paridade comparar direto.

use crate::cadastro::{
    chave, conta_do_papel, contas, estabelecimentos, inventarios_estoque, juntar, ler, matriz,
    vale, Cadastro, CAMPOS_CONTA, PAPEL,
};
use crate::empresas::Empresa;
use crate::json;
use crate::py::{self, lista, ou, verdadeiro, Erro};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// automações com lançamentos editáveis na tela
pub const COM_LANCAMENTOS: [&str; 3] = ["efd_contribuicoes", "efd_icms", "estoque"];
/// os botões de variável embaixo dos históricos
pub const VARIAVEIS_HISTORICO: [&str; 7] = [
    "competencia",
    "mm",
    "aaaa",
    "estabelecimento",
    "filial",
    "empresa",
    "cnpj",
];

/// id de pasta a partir do nome: "Perrone Móveis Ltda." -> "perrone_moveis_ltda".
pub fn id_para(nome: &str) -> String {
    chave(nome).replace(' ', "_")
}

fn grava(arq: &Path, dados: &Value) -> Result<(), Erro> {
    json::gravar(arq, dados).map_err(|e| Erro::Cadastro(format!("{}: {e}", arq.display())))
}

/// O papel de um campo de conta ("{pis_recolher}" -> "pis_recolher"); conta fixa: None.
fn papel_de(v: Option<&Value>) -> Option<String> {
    let t = v.map(py::texto).unwrap_or_default();
    PAPEL.captures(&t).map(|c| c[1].to_string())
}

fn texto_ou_nulo(v: Option<String>) -> Value {
    v.map_or(Value::Null, Value::String)
}

/// Objetos de uma lista com "id", pelo id (o último com o mesmo id vale, na posição do primeiro).
fn por_id(itens: &[Value]) -> Vec<(Value, Value)> {
    let mut r: Vec<(Value, Value)> = Vec::new();
    for x in itens.iter().filter(|x| x.is_object()) {
        if let Some(id) = x.get("id") {
            match r.iter_mut().find(|(k, _)| k == id) {
                Some(par) => par.1 = x.clone(),
                None => r.push((id.clone(), x.clone())),
            }
        }
    }
    r
}

fn achar_id<'a>(pares: &'a [(Value, Value)], id: &Value) -> Option<&'a Value> {
    pares.iter().find(|(k, _)| k == id).map(|(_, v)| v)
}

/// Empresa nova na tela: só as EFDs ligadas.
fn empresa_nova() -> Empresa {
    Empresa {
        id: String::new(),
        nome: String::new(),
        pasta: String::new(),
        automacoes: vec!["efd_contribuicoes".into(), "efd_icms".into()],
        dados: json!({"automacoes": ["efd_contribuicoes", "efd_icms"], "marcadores": []}),
        pasta_cadastro: PathBuf::new(),
    }
}

/// O que a tela de cadastro mostra: dados da empresa (ou de uma nova), contas da matriz por papel e, para
/// cada automação de `COM_LANCAMENTOS`, os lançamentos do geral com o que a empresa muda.
pub fn ficha(cad: &Cadastro, emp: Option<&Empresa>) -> Result<Value, Erro> {
    let nova = empresa_nova();
    let tem_pasta = emp.is_some();
    let emp = emp.unwrap_or(&nova);
    let d = &emp.dados;
    let m = matriz(emp);
    let papeis = if tem_pasta { contas(emp)? } else { Map::new() };
    let m_id = m.get("id").cloned();
    let mut f = json!({
        // cadastro.empresas() do Python põe o nome da pasta quando o empresa.json não tem "id"
        "id": if tem_pasta { d.get("id").cloned().unwrap_or(json!(emp.id)) } else { Value::Null }, "nome": ou(d, "nome", json!("")),
        "codigo_dominio": ou(d, "codigo_dominio", json!("")), "pasta": ou(d, "pasta", json!("")),
        "cnpj": ou(&m, "cnpj", json!("")), "filial": ou(&m, "filial", json!("")),
        "automacoes": lista(d, "automacoes"), "marcadores": lista(d, "marcadores"),
        "contas": {}, "lancamentos": {}, "matriz": m_id.clone().unwrap_or(json!("matriz")),
    });
    for aut in COM_LANCAMENTOS {
        let mut r = ler(
            &cad.pasta.join("geral").join(format!("{aut}.json")),
            json!({}),
        )?;
        if verdadeiro(d.get("perfil")) {
            let perfil = py::texto(&d["perfil"]);
            let p = ler(
                &cad.pasta.join("perfis").join(format!("{perfil}.json")),
                json!({}),
            )?;
            r = juntar(&r, &ou(&p, aut, json!({})));
        }
        let proprio = if tem_pasta {
            ler(&emp.pasta_cadastro.join(format!("{aut}.json")), json!({}))?
        } else {
            json!({})
        };
        if aut == "estoque" {
            ficha_estoque(&mut f, emp, &r, &proprio, &papeis)?;
            continue;
        }
        let desligar = lista(&proprio, "desligar");
        let mudancas = por_id(lista(&proprio, "lancamentos"));
        let mut linhas = Vec::new();
        for l in lista(&r, "lancamentos") {
            let id = py::campo(l, "id")?;
            let vazio = json!({});
            let mud = achar_id(&mudancas, id).unwrap_or(&vazio);
            let hist_geral = ou(l, "historico", json!(""));
            let mut linha = json!({
                "id": id, "nome": ou(l, "nome", id.clone()), "quando": ou(l, "quando", Value::Null),
                "historico_geral": hist_geral.clone(),
                "historico": ou(mud, "historico", hist_geral),
                "ligado": !desligar.contains(id) && vale(l, emp),
            });
            for c in ["debito", "credito"] {
                let papel = papel_de(Some(mud.get(c).or(l.get(c)).unwrap_or(&json!(""))));
                if let Some(p) = &papel {
                    let conta = conta_do_papel(
                        &papeis,
                        p,
                        m_id.as_ref().and_then(Value::as_str),
                        &["codigo"],
                    );
                    let contas_f = f["contas"].as_object_mut().expect("objeto");
                    if !contas_f.contains_key(p) {
                        contas_f.insert(p.clone(), json!(conta.unwrap_or_default()));
                    }
                }
                linha[c] = texto_ou_nulo(papel);
            }
            linhas.push(linha);
        }
        f["lancamentos"][aut] = Value::Array(linhas);
    }
    Ok(f)
}

/// Chave da conta na tela: o papel ou, se em contas.json ele for um mapa por estabelecimento (ex.: estoque da
/// Cd Produtos), "papel@estabelecimento".
pub fn chave_conta(papeis: &Map<String, Value>, papel: &str, est_id: &Value) -> String {
    match papeis.get(papel) {
        Some(Value::Object(o)) if !CAMPOS_CONTA.iter().any(|k| o.contains_key(*k)) => {
            format!("{papel}@{}", py::texto(est_id))
        }
        _ => papel.to_string(),
    }
}

/// Uma linha da aba Estoque: lançamento `modelo` (da empresa) no inventário `inv`.
#[allow(clippy::too_many_arguments)]
fn linha_estoque(
    f: &mut Value,
    papeis: &Map<String, Value>,
    inv: &Value,
    est_id: &Value,
    modelo: &Value,
    ligado: bool,
    historico: Value,
    campos: &Value,
) -> Result<Value, Erro> {
    let mid = py::campo(modelo, "id")?;
    let inv_id = py::texto(py::campo(inv, "id")?);
    let inv_nome = py::texto(py::campo(inv, "nome")?);
    let mut linha = json!({
        "id": format!("{inv_id}/{}", py::texto(mid)),
        "nome": format!("{inv_nome}: {}", py::texto(modelo.get("nome").unwrap_or(mid))),
        "quando": null, "ligado": ligado, "historico_geral": ou(modelo, "historico", json!("")),
        "historico": historico,
    });
    for c in ["debito", "credito"] {
        let papel = papel_de(Some(campos.get(c).unwrap_or(&json!(""))));
        let geral = papel_de(Some(modelo.get(c).unwrap_or(&json!(""))));
        linha[format!("papel_{c}")] = texto_ou_nulo(papel.clone());
        linha[format!("papel_{c}_geral")] = texto_ou_nulo(geral);
        linha[c] = match &papel {
            Some(p) => {
                let k = chave_conta(papeis, p, est_id);
                let conta = conta_do_papel(papeis, p, est_id.as_str(), &["codigo"]);
                let contas_f = f["contas"].as_object_mut().expect("objeto");
                if !contas_f.contains_key(&k) {
                    contas_f.insert(k.clone(), json!(conta.unwrap_or_default()));
                }
                json!(k)
            }
            None => Value::Null,
        };
    }
    Ok(linha)
}

/// Aba Estoque: para cada inventário, os lançamentos inicial e final (ligado, contas, histórico).
fn ficha_estoque(
    f: &mut Value,
    emp: &Empresa,
    r: &Value,
    proprio: &Value,
    papeis: &Map<String, Value>,
) -> Result<(), Erro> {
    let modelos = juntar(
        &ou(r, "lancamentos", json!([])),
        &ou(proprio, "lancamentos", json!([])),
    );
    let modelos = modelos.as_array().cloned().unwrap_or_default();
    let fora_empresa = lista(proprio, "desligar").to_vec();
    // como o {e["id"]: e ...} do Python: estabelecimento sem id é KeyError
    for e in estabelecimentos(emp).iter().filter(|e| e.is_object()) {
        py::campo(e, "id")?;
    }
    let ests = por_id(estabelecimentos(emp));
    f["modelos_estoque"] = Value::Array(modelos.clone());
    f["inventarios"] = json!([]);
    let mut linhas = Vec::new();
    for inv in inventarios_estoque(emp, proprio) {
        let est = inv
            .get("estabelecimento")
            .and_then(|e| achar_id(&ests, e))
            .filter(|e| verdadeiro(Some(e)))
            .cloned()
            .unwrap_or_else(|| matriz(emp));
        let est_id = est
            .get("id")
            .cloned()
            .unwrap_or_else(|| f["matriz"].clone());
        let mud = por_id(lista(&inv, "lancamentos"));
        let mut fora = fora_empresa.clone();
        fora.extend(lista(&inv, "desligar").iter().cloned());
        for m in &modelos {
            let mid = py::campo(m, "id")?;
            let campos = juntar(m, achar_id(&mud, mid).unwrap_or(&json!({})));
            let ligado = !fora.contains(mid) && vale(m, emp);
            let hist = ou(&campos, "historico", json!(""));
            linhas.push(linha_estoque(
                f, papeis, &inv, &est_id, m, ligado, hist, &campos,
            )?);
        }
        let filial = inv
            .get("filial")
            .cloned()
            .unwrap_or_else(|| ou(&est, "filial", json!("")));
        f["inventarios"].as_array_mut().expect("lista").push(json!({
            "id": py::campo(&inv, "id")?, "nome": py::campo(&inv, "nome")?, "estabelecimento": est_id,
            "filial": filial, "padrao": verdadeiro(inv.get("_padrao")),
        }));
    }
    f["lancamentos"]["estoque"] = Value::Array(linhas);
    Ok(())
}

/// Acrescenta à ficha um inventário (na matriz) com papéis próprios (estoque_{id}, estoque_inicial_{id}...).
/// Devolve as linhas novas (já em `f["lancamentos"]["estoque"]`).
pub fn inventario_novo(f: &mut Value, nome: &str) -> Result<Vec<Value>, Erro> {
    let nome = nome.split_whitespace().collect::<Vec<_>>().join(" ");
    let ident = id_para(&nome);
    if ident.is_empty() {
        return Err(Erro::Cadastro("Informe o nome do inventário.".into()));
    }
    if lista(f, "inventarios")
        .iter()
        .any(|i| i.get("id").and_then(Value::as_str) == Some(&ident))
    {
        return Err(Erro::Cadastro(format!(
            "O inventário \"{nome}\" já existe."
        )));
    }
    let inv = json!({"id": ident, "nome": nome, "estabelecimento": f["matriz"].clone(),
                     "filial": ou(f, "filial", json!("")), "padrao": false});
    f["inventarios"]
        .as_array_mut()
        .ok_or_else(|| Erro::Chave("inventarios".into()))?
        .push(inv.clone());
    let mut novas = Vec::new();
    for m in lista(f, "modelos_estoque").to_vec() {
        let mut campos = Map::new();
        for c in ["debito", "credito"] {
            if let Some(p) = papel_de(m.get(c)) {
                campos.insert(c.into(), json!(format!("{{{p}_{ident}}}")));
            }
        }
        let hist = ou(&m, "historico", json!(""));
        novas.push(linha_estoque(
            f,
            &Map::new(),
            &inv,
            &inv["estabelecimento"],
            &m,
            true,
            hist,
            &Value::Object(campos),
        )?);
    }
    f["lancamentos"]["estoque"]
        .as_array_mut()
        .ok_or_else(|| Erro::Chave("estoque".into()))?
        .extend(novas.iter().cloned());
    Ok(novas)
}

fn tira_vazios(x: &mut Map<String, Value>) {
    for k in ["lancamentos", "desligar"] {
        if x.get(k).is_some_and(|v| !verdadeiro(Some(v))) {
            x.shift_remove(k);
        }
    }
}

fn so_id(m: &Map<String, Value>) -> bool {
    m.keys().all(|k| k == "id")
}

/// Histórico da linha: diferente do geral fica na empresa; em branco ou igual, sai.
fn acerta_historico(m: &mut Map<String, Value>, l: &Value) {
    let h = l["historico"].as_str().unwrap_or("").trim().to_string();
    let geral = l["historico_geral"].as_str();
    if !h.is_empty() && Some(h.as_str()) != geral {
        m.insert("historico".into(), json!(h));
    } else {
        m.shift_remove("historico");
    }
}

/// estoque.json da empresa a partir da aba Estoque: por inventário, só o que difere dos lançamentos da
/// empresa (histórico, papéis) e os desligados. O "desligar" da empresa passa para os inventários.
fn salvar_estoque(arq: &Path, linhas: &[Value], invs: &[Value]) -> Result<(), Erro> {
    let mut dados = ler(arq, json!({}))?;
    let dados_o = dados
        .as_object_mut()
        .ok_or_else(|| Erro::Cadastro(format!("{}: deve ser um objeto", arq.display())))?;
    let fora_empresa = dados_o
        .shift_remove("desligar")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let atuais = por_id(lista(&Value::Object(dados_o.clone()), "inventarios"));
    let prefixo = |l: &Value| {
        let id = l["id"].as_str().unwrap_or("");
        let (inv, lid) = id.split_once('/').unwrap_or((id, ""));
        (inv.to_string(), lid.to_string())
    };
    let mut novos = Vec::new();
    for inv in invs {
        let inv_id = inv["id"].clone();
        let ls: Vec<&Value> = linhas
            .iter()
            .filter(|l| Some(prefixo(l).0.as_str()) == inv_id.as_str())
            .collect();
        let igual = |l: &&Value| {
            l["ligado"].as_bool() == Some(true)
                && {
                    let h = l["historico"].as_str().unwrap_or("").trim();
                    h.is_empty() || Some(h) == l["historico_geral"].as_str()
                }
                && l["papel_debito"] == l["papel_debito_geral"]
                && l["papel_credito"] == l["papel_credito_geral"]
        };
        if verdadeiro(inv.get("padrao"))
            && achar_id(&atuais, &inv_id).is_none()
            && invs.len() == 1
            && fora_empresa.is_empty()
            && ls.iter().all(igual)
        {
            continue; // o inventário de sempre, sem nada diferente: não precisa estar no arquivo
        }
        let mut x = achar_id(&atuais, &inv_id)
            .cloned()
            .unwrap_or_else(|| {
                json!({"id": inv_id, "nome": inv["nome"], "estabelecimento": inv["estabelecimento"]})
            });
        let x = x.as_object_mut().expect("objeto");
        let mut mud: Vec<(String, Map<String, Value>)> =
            por_id(lista(&Value::Object(x.clone()), "lancamentos"))
                .into_iter()
                .map(|(k, v)| (py::texto(&k), v.as_object().cloned().unwrap_or_default()))
                .collect();
        let mut na_tela = Vec::new();
        for l in &ls {
            let lid = prefixo(l).1;
            na_tela.push(json!(lid));
            let i = match mud.iter().position(|(k, _)| *k == lid) {
                Some(i) => i,
                None => {
                    let mut novo = Map::new();
                    novo.insert("id".into(), json!(lid));
                    mud.push((lid.clone(), novo));
                    mud.len() - 1
                }
            };
            let m = &mut mud[i].1;
            acerta_historico(m, l);
            for c in ["debito", "credito"] {
                let p = &l[format!("papel_{c}")];
                if verdadeiro(Some(p)) && *p != l[format!("papel_{c}_geral")] {
                    m.insert(c.into(), json!(format!("{{{}}}", py::texto(p))));
                }
            }
        }
        x.insert(
            "lancamentos".into(),
            Value::Array(
                mud.into_iter()
                    .filter(|(_, m)| !so_id(m))
                    .map(|(_, m)| Value::Object(m))
                    .collect(),
            ),
        );
        let mut desligar: Vec<Value> = lista(&Value::Object(x.clone()), "desligar")
            .iter()
            .chain(fora_empresa.iter())
            .filter(|d| !na_tela.contains(d))
            .cloned()
            .collect();
        desligar.extend(
            ls.iter()
                .filter(|l| l["ligado"].as_bool() != Some(true))
                .map(|l| json!(prefixo(l).1)),
        );
        x.insert("desligar".into(), Value::Array(desligar));
        tira_vazios(x);
        novos.push(Value::Object(x.clone()));
    }
    let ids_tela: Vec<&Value> = invs.iter().map(|i| &i["id"]).collect();
    novos.extend(
        atuais
            .iter()
            .filter(|(k, _)| !ids_tela.contains(&k))
            .map(|(_, v)| v.clone()),
    );
    if novos.is_empty() {
        dados_o.shift_remove("inventarios");
    } else {
        dados_o.insert("inventarios".into(), Value::Array(novos));
    }
    if !dados_o.is_empty() || arq.exists() {
        grava(arq, &dados)?;
    }
    Ok(())
}

/// Troca o código mantendo o formato que já estava em contas.json (classificação, nome, mapa por estabelecimento).
fn conta_nova(atual: Option<&Value>, codigo: &str, est_id: &str) -> Value {
    match atual {
        Some(Value::Object(o)) if CAMPOS_CONTA.iter().any(|k| o.contains_key(*k)) => {
            let mut n = o.clone();
            n.insert("codigo".into(), json!(codigo));
            Value::Object(n)
        }
        Some(Value::Object(o)) => {
            let mut n = o.clone();
            n.insert(est_id.into(), conta_nova(o.get(est_id), codigo, est_id));
            Value::Object(n)
        }
        _ => json!(codigo),
    }
}

/// Grava a ficha da tela: empresa.json, contas.json e, por automação, só o que difere do geral (históricos e
/// "desligar"). Empresa nova (sem "id") ganha a pasta. Devolve a pasta da empresa.
pub fn salvar_ficha(cad: &Cadastro, f: &Value) -> Result<PathBuf, Erro> {
    let texto = |k: &str| {
        f.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let nome = f
        .get("nome")
        .and_then(Value::as_str)
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if nome.is_empty() {
        return Err(Erro::Cadastro("Informe o nome da empresa.".into()));
    }
    let pasta = if verdadeiro(f.get("id")) {
        cad.pasta.join("empresas").join(py::texto(&f["id"]))
    } else {
        let pasta = cad.pasta.join("empresas").join(id_para(&nome));
        let (todas, _) = cad.empresas();
        if pasta.exists() || todas.iter().any(|e| chave(&e.nome) == chave(&nome)) {
            let nome_pasta = pasta.file_name().unwrap_or_default().to_string_lossy();
            return Err(Erro::Cadastro(format!(
                "A empresa \"{nome}\" já está no cadastro ({nome_pasta})."
            )));
        }
        std::fs::create_dir_all(&pasta)
            .map_err(|e| Erro::Cadastro(format!("{}: {e}", pasta.display())))?;
        pasta
    };
    let id = pasta
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut emp = ler(&pasta.join("empresa.json"), json!({}))?;
    let e = emp
        .as_object_mut()
        .ok_or_else(|| Erro::Cadastro("empresa.json deve ser um objeto".into()))?;
    e.insert("id".into(), json!(id));
    e.insert("nome".into(), json!(nome));
    e.insert("codigo_dominio".into(), json!(texto("codigo_dominio")));
    e.insert("pasta".into(), json!(texto("pasta")));
    e.insert("automacoes".into(), json!(lista(f, "automacoes")));
    e.entry("nomes").or_insert(json!({}));
    let ests = e
        .entry("estabelecimentos")
        .or_insert(json!([]))
        .as_array_mut()
        .ok_or_else(|| Erro::Cadastro("\"estabelecimentos\" deve ser uma lista".into()))?;
    let i = ests
        .iter()
        .position(|x| verdadeiro(x.get("matriz")))
        .or(if ests.is_empty() { None } else { Some(0) });
    let i = match i {
        Some(i) => i,
        None => {
            ests.push(json!({"id": "matriz", "nome": "MATRIZ", "matriz": true}));
            ests.len() - 1
        }
    };
    ests[i]["cnpj"] = json!(texto("cnpj"));
    ests[i]["filial"] = json!(texto("filial"));
    let m_id = py::texto(py::campo(&ests[i], "id")?);
    let mut marcadores: Vec<Value> = e
        .get("marcadores")
        .map(|v| v.as_array().cloned().unwrap_or_default())
        .unwrap_or_else(|| lista(f, "marcadores").to_vec());
    // lançamento com "quando" ligado na tela liga o marcador
    if let Some(Value::Object(lancs)) = f.get("lancamentos") {
        for linhas in lancs.values() {
            for l in linhas.as_array().map(Vec::as_slice).unwrap_or(&[]) {
                if !verdadeiro(l.get("quando")) || l["ligado"].as_bool() != Some(true) {
                    continue;
                }
                let qs = match &l["quando"] {
                    Value::Array(a) => a.clone(),
                    q => vec![q.clone()],
                };
                for q in qs {
                    if !marcadores.contains(&q) {
                        marcadores.push(q);
                    }
                }
            }
        }
    }
    e.insert("marcadores".into(), Value::Array(marcadores));

    let mut papeis = ler(&pasta.join("contas.json"), json!({}))?;
    let p = papeis
        .as_object_mut()
        .ok_or_else(|| Erro::Cadastro("contas.json deve ser um objeto".into()))?;
    if let Some(Value::Object(cs)) = f.get("contas") {
        for (chave_tela, codigo) in cs {
            let codigo = if verdadeiro(Some(codigo)) {
                py::texto(codigo).trim().to_string()
            } else {
                String::new()
            };
            let (papel, est_id) = chave_tela.split_once('@').unwrap_or((chave_tela, ""));
            if !est_id.is_empty() && p.get(papel).is_some_and(Value::is_object) {
                let novo = conta_nova(p.get(papel), &codigo, est_id);
                p.insert(papel.into(), novo);
            } else if !codigo.is_empty() || p.contains_key(papel) {
                let novo = if codigo.is_empty() {
                    json!("")
                } else {
                    conta_nova(p.get(papel), &codigo, &m_id)
                };
                p.insert(papel.into(), novo);
            }
        }
    }
    grava(&pasta.join("empresa.json"), &emp)?;
    grava(&pasta.join("contas.json"), &papeis)?;

    // `vale` com os marcadores que acabaram de ser gravados
    let salva = Empresa {
        id: id.clone(),
        nome: nome.clone(),
        pasta: String::new(),
        automacoes: Vec::new(),
        dados: emp.clone(),
        pasta_cadastro: pasta.clone(),
    };
    if let Some(Value::Object(lancs)) = f.get("lancamentos") {
        for (aut, linhas) in lancs {
            let linhas = linhas.as_array().map(Vec::as_slice).unwrap_or(&[]);
            let arq = pasta.join(format!("{aut}.json"));
            if aut == "estoque" {
                salvar_estoque(&arq, linhas, lista(f, "inventarios"))?;
                continue;
            }
            let mut dados = ler(&arq, json!({}))?;
            let ids: Vec<&Value> = linhas.iter().map(|l| &l["id"]).collect();
            let fora: Vec<&Value> = linhas
                .iter()
                .filter(|l| {
                    l["ligado"].as_bool() != Some(true)
                        && (!verdadeiro(l.get("quando")) || vale(l, &salva))
                })
                .map(|l| &l["id"])
                .collect();
            let mut desligar: Vec<Value> = lista(&dados, "desligar")
                .iter()
                .filter(|x| !ids.contains(x))
                .cloned()
                .collect();
            desligar.extend(
                linhas
                    .iter()
                    .filter(|l| fora.contains(&&l["id"]))
                    .map(|l| l["id"].clone()),
            );
            let mut mud: Vec<(Value, Map<String, Value>)> = por_id(lista(&dados, "lancamentos"))
                .into_iter()
                .map(|(k, v)| (k, v.as_object().cloned().unwrap_or_default()))
                .collect();
            for l in linhas {
                let i = match mud.iter().position(|(k, _)| *k == l["id"]) {
                    Some(i) => i,
                    None => {
                        let mut novo = Map::new();
                        novo.insert("id".into(), l["id"].clone());
                        mud.push((l["id"].clone(), novo));
                        mud.len() - 1
                    }
                };
                acerta_historico(&mut mud[i].1, l);
            }
            let d = dados
                .as_object_mut()
                .ok_or_else(|| Erro::Cadastro(format!("{}: deve ser um objeto", arq.display())))?;
            d.insert(
                "lancamentos".into(),
                Value::Array(
                    mud.into_iter()
                        .filter(|(_, m)| !so_id(m))
                        .map(|(_, m)| Value::Object(m))
                        .collect(),
                ),
            );
            d.insert("desligar".into(), Value::Array(desligar));
            tira_vazios(d);
            if !d.is_empty() || arq.exists() {
                grava(&arq, &dados)?;
            }
        }
    }
    Ok(pasta)
}
