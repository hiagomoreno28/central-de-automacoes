//! Relatório "Extrato de Caixas / Bancos" (sistema de transportadora) no lugar do Lançamentos BANCOS: a planilha é a
//! impressão do relatório, um banco por arquivo, com o cabeçalho repetido em cada página e tudo como texto. Traz o
//! saldo de cada linha e o total do período, que têm de fechar.
//!
//! A conta é achada pela RAZÃO SOCIAL (o histórico da regra, sem nome). A mesma razão social pode querer dizer várias
//! coisas (a própria empresa: transferência, salário, tarifa...; o governo: cada imposto). Para isso há duas chaves no
//! cadastro: `regras_sistema` (o texto do HISTÓRICO dá a chave que acha a conta) e `nomes_por_historico` (o que as
//! regras não acham fica pela razão social com o HISTÓRICO, nunca só pela razão social).

use super::*;

pub(super) const TIPO: &str = "CAIXAS/BANCOS";
const TITULO: &str = "EXTRATO DE CAIXAS / BANCOS";
const COLUNAS: [&str; 7] = [
    "DATA",
    "LANCAMENTO",
    "RAZAO SOCIAL",
    "HISTORICO",
    "CREDITO",
    "DEBITO",
    "SALDO",
];

/// Pelo texto do relatório, a chave que acha a conta (`"regras_sistema"` no cadastro).
#[derive(Debug, Clone, PartialEq)]
pub struct RegraTexto {
    /// começo da razão social; vazio = qualquer uma
    pub nomes: Vec<String>,
    /// um destes no histórico
    pub textos: Vec<String>,
    /// só entradas, só saídas ou as duas
    pub entrada: Option<bool>,
    pub chave: String,
}

pub(super) fn ler_regras(v: &Value) -> Vec<RegraTexto> {
    v.get("regras_sistema")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|x| RegraTexto {
            nomes: lista_textos(x.get("nome")),
            textos: lista_textos(x.get("texto")),
            entrada: entrada_ou_saida(x),
            chave: norm(&texto_de(x, "chave")),
        })
        .filter(|x| !x.chave.is_empty() && !x.textos.is_empty())
        .collect()
}

/// O arquivo é o Extrato de Caixas / Bancos (o título numa das primeiras linhas).
pub fn e_relatorio(celulas: &[Vec<Celula>]) -> bool {
    celulas
        .iter()
        .take(15)
        .any(|l| l.iter().any(|c| norm(&txt(c)) == TITULO))
}

/// "7 - BANCO TAL": o código e o nome do banco, sozinhos na linha.
fn banco_da_linha(l: &[Celula]) -> Option<String> {
    let mut cheias = l.iter().map(|c| norm(&txt(c))).filter(|t| !t.is_empty());
    let t = cheias.next()?;
    let (cod, nome) = t.split_once(" - ")?;
    (cheias.next().is_none() && so_digitos(cod) && !nome.is_empty()).then(|| t.clone())
}

/// A razão social que o relatório cortou com "…", inteira como está nas contas do cadastro. Só quando o começo dá uma
/// conta só; o nome cortado que já está no cadastro fica como está.
fn nome_inteiro(cfg: &Config, banco: Option<&Banco>, cortado: String) -> String {
    let mut achadas = banco
        .map_or(&[][..], |b| &b.contas)
        .iter()
        .chain(&cfg.contas)
        .filter(|r| r.nome.is_empty() && r.historico.starts_with(&cortado));
    let Some(r) = achadas.clone().next() else {
        return cortado;
    };
    if achadas.clone().any(|x| x.historico == cortado) || achadas.any(|x| x.conta != r.conta) {
        return cortado;
    }
    r.historico.clone()
}

/// Histórico da regra e nome que acham a conta da linha.
fn chaves(cfg: &Config, nome: &str, texto: &str, entrada: bool) -> (String, String) {
    let comeca = |lista: &[String]| lista.iter().any(|n| nome.starts_with(n.as_str()));
    let regra = cfg.regras_sistema.iter().find(|r| {
        r.entrada.is_none_or(|e| e == entrada)
            && (r.nomes.is_empty() || comeca(&r.nomes))
            && r.textos.iter().any(|t| texto.contains(t.as_str()))
    });
    match regra {
        Some(r) => (r.chave.clone(), String::new()),
        None if nome.is_empty() => (texto.to_string(), String::new()),
        None if comeca(&cfg.nomes_por_historico) => (texto.to_string(), nome.to_string()),
        None => (nome.to_string(), String::new()),
    }
}

pub(super) fn importar(
    cfg: &Config,
    arquivo: &str,
    celulas: &[Vec<Celula>],
    banco: Option<&Banco>,
) -> Result<Importado, Erro> {
    let mut nome_banco = String::new();
    let mut col: Option<[usize; 7]> = None;
    let mut linhas: Vec<LinhaSistema> = Vec::new();
    let mut usados = HashSet::new();
    let mut repetidos = 0;
    let (mut si, mut saldo) = (0.0, 0.0);
    let mut total: Option<[f64; 3]> = None;
    for (n, l) in celulas.iter().enumerate() {
        if let Some(b) = banco_da_linha(l) {
            if !nome_banco.is_empty() && nome_banco != b {
                return erro(format!(
                    "NÃO IMPORTADO: o relatório tem mais de um banco ({nome_banco} e {b}). Exporte um banco por arquivo."
                ));
            }
            nome_banco = b;
            continue;
        }
        let textos: Vec<String> = l.iter().map(|c| norm(&txt(c))).collect();
        let pos = COLUNAS.map(|k| textos.iter().position(|t| t == k));
        if pos.iter().all(Option::is_some) {
            col = Some(pos.map(Option::unwrap));
            continue;
        }
        let Some([c_data, c_lanc, c_nome, c_hist, c_cred, c_deb, c_saldo]) = col else {
            continue;
        };
        let t = |c: usize| textos.get(c).cloned().unwrap_or_default();
        let v = |c: usize| l.get(c).map(num).unwrap_or(0.0);
        if textos.iter().any(|t| t == "TOTAL DO PERIODO") {
            total = Some([v(c_cred), v(c_deb), v(c_saldo)]);
            continue;
        }
        let (Some(dt), interno) = (l.get(c_data).and_then(data), t(c_lanc)) else {
            continue;
        };
        if interno.is_empty() {
            continue;
        }
        let (cr, db, s) = (v(c_cred), v(c_deb), v(c_saldo));
        if linhas.is_empty() {
            si = arred(s - cr + db);
            saldo = si;
        }
        saldo = arred(saldo + cr - db);
        if (saldo - s).abs() > 0.004 {
            return erro(format!(
                "NÃO IMPORTADO: o saldo não fecha na linha {} ({} lançamento {interno}). Calculado {} / no arquivo {}",
                n + 1,
                data_br(dt),
                dinheiro(saldo),
                dinheiro(s)
            ));
        }
        if !usados.insert(interno.clone()) {
            repetidos += 1;
        }
        let (mut nome, obs) = (t(c_nome), t(c_hist));
        if !nome.is_empty() && l.get(c_nome).is_some_and(|c| txt(c).trim().ends_with('…')) {
            nome = nome_inteiro(cfg, banco, nome);
        }
        let (historico, chave_nome) = chaves(cfg, &nome, &obs, cr > 0.0);
        linhas.push(LinhaSistema {
            banco: nome_banco.clone(),
            data: Some(dt),
            tipo: TIPO.into(),
            interno,
            credito: cr,
            debito: db,
            historico,
            obs,
            nome,
            chave_nome,
            ..Default::default()
        });
    }
    if nome_banco.is_empty() {
        return erro(
            "NÃO IMPORTADO: Extrato de Caixas / Bancos sem o nome do banco (\"código - banco\").",
        );
    }
    if col.is_none() {
        return erro("NÃO IMPORTADO: Extrato de Caixas / Bancos sem o cabeçalho (Data, Lançamento, Razão Social, Histórico, Crédito, Débito e Saldo).");
    }
    if let Some(b) = banco {
        if !do_banco(b, &norm(&b.sistema), std::slice::from_ref(&nome_banco)) {
            return erro(format!(
                "NÃO IMPORTADO: o banco escolhido é o {} ({}) e o arquivo tem o banco {nome_banco}.",
                b.banco, b.sistema
            ));
        }
    }
    if linhas.is_empty() {
        return erro("NÃO IMPORTADO: nenhum lançamento encontrado.");
    }
    let Some([tc, td, ts]) = total else {
        return erro(
            "NÃO IMPORTADO: não achei a linha TOTAL DO PERÍODO. O arquivo pode estar cortado.",
        );
    };
    let sc = arred(linhas.iter().map(|l| l.credito).sum());
    let sd = arred(linhas.iter().map(|l| l.debito).sum());
    if [sc - tc, sd - td, saldo - ts]
        .iter()
        .any(|x| x.abs() > 0.004)
    {
        return erro(format!(
            "NÃO IMPORTADO: a soma não bate com o TOTAL DO PERÍODO.\nCréditos {} / {}, débitos {} / {}, saldo {} / {}",
            dinheiro(sc),
            dinheiro(tc),
            dinheiro(sd),
            dinheiro(td),
            dinheiro(saldo),
            dinheiro(ts)
        ));
    }
    Ok(Importado {
        arquivo: arquivo.to_string(),
        linhas,
        saldo_inicial: si,
        saldo_final: ts,
        creditos: sc,
        debitos: sd,
        repetidos,
        bancos: vec![nome_banco.clone()],
        banco: nome_banco,
        ..Default::default()
    })
}

/// O histórico do TXT: `VLR REF {razão social} {histórico}`, sem a pontuação do sistema nem o "Motorista:" que o
/// relatório corta.
pub(super) fn ajustar(l: &mut Lanc) {
    let obs = l.obs.replace("CT-E", "CTE").replace([',', ':'], "");
    let obs = obs.trim();
    let obs = obs.strip_suffix(" MOTORISTA").unwrap_or(obs);
    l.texto = norm(&format!("VLR REF {} {obs}", l.nome));
}
