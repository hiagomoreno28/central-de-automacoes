//! Revisão do Balancete: a regra do `Revisão/Balancete/revisao_balancete.py`, sem tela. Lê o balancete em PDF do
//! Domínio (pelo `leitura::plumber`, o mesmo texto do pdfplumber do `.py`) e aponta o que conferir: leitura,
//! natureza invertida, contas paradas, transitórias, despesas que sumiram ou variaram, saldo do extrato,
//! cruzamentos entre contas e a continuidade com o mês anterior. Também os textos da tela e o CSV.

pub mod tela;

use crate::comum::{linhas_py, round2, soma_py};
use crate::conciliacao::Celula;
use nucleo::cadastro;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// As regras padrão (o `PADRAO` do `.py`), calibradas com o balancete da Cd Produtos de 08/2026.
pub const PADRAO: &str = include_str!("padrao.json");

pub fn padrao() -> Value {
    serde_json::from_str(PADRAO).expect("padrao.json da revisão do balancete")
}

pub const SEV: [&str; 3] = ["ERRO", "ATENÇÃO", "INFO"];

/// O que dizer quando a natureza está invertida, por grupo.
const MSG_NATUREZA: [(&str, &str, &str); 6] = [
    (
        "Bancos e caixa",
        "Saldo credor em banco/caixa",
        "Conferir o extrato; saldo negativo (cheque especial/conta garantida) vai para o passivo.",
    ),
    (
        "Adiant. fornecedores",
        "Adiantamento com saldo credor",
        "Baixa maior que o adiantamento: conferir se a NF foi lançada em duplicidade.",
    ),
    (
        "Fornecedores",
        "Fornecedor com saldo devedor",
        "Pagamento a maior, em duplicidade, adiantamento não reclassificado ou NF não lançada.",
    ),
    (
        "Fornecedores RJ",
        "Credor da RJ com saldo devedor",
        "Pagamento/deságio maior que a dívida: conferir parcela e deságio.",
    ),
    (
        "Despesas",
        "Despesa com saldo credor",
        "Estorno ou lançamento invertido: conferir o razão.",
    ),
    (
        "Custos",
        "Custo com natureza invertida",
        "Conferir o razão.",
    ),
];

fn msg_natureza(g: &str) -> Option<(&'static str, &'static str)> {
    MSG_NATUREZA
        .iter()
        .find(|(n, _, _)| *n == g)
        .map(|(_, t, s)| (*t, *s))
}

const NUM: &str = r"-?\d{1,3}(?:\.\d{3})*,\d{2}";

// 1754  2.1.3.01.00008  SALARIOS A PAGAR  139.458,27C  173.195,03  184.191,04  150.454,28C
// o número tem formato estrito porque há descrição que termina em dígitos colada no saldo
static LINHA_BAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^\s*(\d+)\s+(\d[\d.]*)\s+(.+?)\s*({NUM}[DC]?|\({NUM}\))\s+({NUM})\s+({NUM})\s+({NUM}[DC]?|\({NUM}\))\s*$"
    ))
    .unwrap()
});
static REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[([^\]]+)\]\.(debito|credito|saldo_anterior|saldo_atual)").unwrap()
});

/// Valor com natureza: (5339656.37, "C").
pub type Saldo = (f64, String);

/// Uma conta do balancete.
#[derive(Debug, Clone, PartialEq)]
pub struct Conta {
    pub codigo: String,
    pub classificacao: String,
    pub descricao: String,
    pub saldo_anterior: Saldo,
    pub debito: f64,
    pub credito: f64,
    pub saldo_atual: Saldo,
    /// não é mãe de nenhuma outra
    pub analitica: bool,
}

impl Conta {
    fn campo(&self, nome: &str) -> f64 {
        match nome {
            "debito" => self.debito,
            "credito" => self.credito,
            "saldo_anterior" => self.saldo_anterior.0,
            _ => self.saldo_atual.0,
        }
    }
}

/// O balancete lido: cabeçalho (Empresa, C.N.P.J., Período, Consolidado), contas e o texto do PDF.
#[derive(Debug, Clone, PartialEq)]
pub struct Balancete {
    pub cab: Vec<(String, String)>,
    pub contas: Vec<Conta>,
    pub texto: String,
    pub caminho: String,
}

/// Um apontamento da revisão.
#[derive(Debug, Clone, PartialEq)]
pub struct Apontamento {
    pub sev: &'static str,
    pub grupo: String,
    pub conta: String,
    pub classificacao: String,
    pub valor: Option<f64>,
    pub problema: String,
    pub sugestao: String,
}

/// Sem acento e minúsculo (sem tirar os espaços das pontas, como o `norm` do `.py`).
pub fn norm(s: &str) -> String {
    use unicode_normalization::char::is_combining_mark;
    use unicode_normalization::UnicodeNormalization;
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

/// "5.339.656,37C" -> (5339656.37, "C")
pub fn num(s: &str) -> Saldo {
    if let Some(dentro) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        // entre parênteses = negativo (balancete sem D/C)
        let (v, nat) = num(dentro);
        return (-v, nat);
    }
    let nat = match s.chars().last() {
        Some(c @ ('D' | 'C')) => c.to_string(),
        _ => String::new(),
    };
    let v = s
        .trim_end_matches(['D', 'C'])
        .replace('.', "")
        .replace(',', ".")
        .parse()
        .unwrap_or(0.0);
    (v, nat)
}

/// Valor digitado: "1.234,56", "-1234.56", "1.234,56D" (D/C opcional, sem = devedor) -> com sinal, D positivo.
pub fn ler_numero(s: &str) -> Option<f64> {
    let mut s = s.trim().to_uppercase().replace(' ', "");
    let nat = s.chars().last().filter(|c| *c == 'D' || *c == 'C');
    s = s.trim_end_matches(['D', 'C']).to_string();
    if s.contains(',') {
        s = s.replace('.', "").replace(',', ".");
    }
    // o float() do Python aceita "1_000", "inf" e "nan": aqui só número de verdade
    if !s
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'E'))
    {
        return None;
    }
    let v: f64 = s.parse().ok()?;
    Some(if nat == Some('C') { -v } else { v })
}

/// (valor, "C"/"D") -> número com sinal: D positivo.
pub fn devedor(par: &Saldo) -> f64 {
    if par.1 == "C" {
        -par.0
    } else {
        par.0
    }
}

pub fn brl(v: Option<f64>) -> String {
    v.map(|v| crate::comum::moeda(v).chars().skip(3).collect())
        .unwrap_or_default()
}

fn brl_v(v: f64) -> String {
    brl(Some(v))
}

pub fn brl_dc(par: &Saldo) -> String {
    brl_v(par.0) + &par.1
}

/// Classificações que são mãe de alguma outra (ex.: "1.1" e "1" de "1.1.1").
pub fn analiticas<'a>(classificacoes: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let mut maes = HashSet::new();
    for cl in classificacoes {
        for (i, _) in cl.match_indices('.') {
            maes.insert(cl[..i].to_string());
        }
    }
    maes
}

/// O balancete a partir do texto do PDF.
/// Balancete sem D/C (o consolidado da Cd Produtos, 09/2026): o saldo vem na natureza do grupo e entre parênteses
/// quando é o contrário ("(227.526,92)" no ICMS s/ compra). Só quando nenhuma conta traz D/C: a natureza do grupo
/// sai da conta de 1º nível (passivo, patrimônio e receita = C; o resto = D).
fn sem_natureza(contas: &mut [Conta]) {
    let tem_dc = |s: &Saldo| s.1 == "D" || s.1 == "C";
    if contas.is_empty()
        || contas
            .iter()
            .any(|c| tem_dc(&c.saldo_anterior) || tem_dc(&c.saldo_atual))
    {
        return;
    }
    let credor: HashSet<String> = contas
        .iter()
        .filter(|c| !c.classificacao.contains('.'))
        .filter(|c| {
            let d = norm(&c.descricao);
            d.contains("passivo") || d.contains("patrimonio") || d.contains("receita")
        })
        .map(|c| c.classificacao.clone())
        .collect();
    for c in contas.iter_mut() {
        let grupo = c.classificacao.split('.').next().unwrap_or("");
        let natural = if credor.contains(grupo) { "C" } else { "D" };
        let contrario = if natural == "C" { "D" } else { "C" };
        for saldo in [&mut c.saldo_anterior, &mut c.saldo_atual] {
            if saldo.0 == 0.0 {
                continue;
            }
            let nat = if saldo.0 < 0.0 { contrario } else { natural };
            *saldo = (saldo.0.abs(), nat.to_string());
        }
    }
}

pub fn ler_balancete_texto(caminho: &str, texto: &str) -> Balancete {
    let mut cab = Vec::new();
    let corte = Regex::new(r"\s{2,}|Folha:|Número livro:").unwrap();
    for chave in ["Empresa", "C.N.P.J.", "Período"] {
        let rx = Regex::new(&format!(r"{}:\s*(.+)", regex::escape(chave))).unwrap();
        if let Some(m) = rx.captures(texto) {
            let v = corte.split(&m[1]).next().unwrap_or("").trim().to_string();
            cab.push((chave.to_string(), v));
        }
    }
    if let Some(m) = Regex::new(r"CONSOLIDADO\s*\(Empresas:\s*([\d,\s]+)\)")
        .unwrap()
        .captures(texto)
    {
        cab.push(("Consolidado".into(), m[1].trim().to_string()));
    }
    let mut contas = Vec::new();
    for linha in linhas_py(texto) {
        let Some(m) = LINHA_BAL.captures(linha) else {
            continue;
        };
        contas.push(Conta {
            codigo: m[1].to_string(),
            classificacao: m[2].to_string(),
            descricao: m[3].trim().to_string(),
            saldo_anterior: num(&m[4]),
            debito: num(&m[5]).0,
            credito: num(&m[6]).0,
            saldo_atual: num(&m[7]),
            analitica: true,
        });
    }
    sem_natureza(&mut contas);
    let maes = analiticas(contas.iter().map(|c| c.classificacao.as_str()));
    for c in &mut contas {
        c.analitica = !maes.contains(&c.classificacao);
    }
    Balancete {
        cab,
        contas,
        texto: texto.to_string(),
        caminho: caminho.to_string(),
    }
}

/// Lê o balancete: PDF ou a planilha que o Domínio exporta (.xls; .xlsx também serve).
pub fn ler_balancete(caminho: &str) -> Result<Balancete, String> {
    if eh_planilha(caminho) {
        let linhas = crate::conciliacao::ler_planilha(caminho).map_err(|e| e.0)?;
        return Ok(ler_balancete_planilha(caminho, &linhas));
    }
    let texto = leitura::pdf::texto_como_pdfplumber(Path::new(caminho), true, false)?;
    Ok(ler_balancete_texto(caminho, &texto))
}

/// .xls, .xlsx ou .xlsm.
pub fn eh_planilha(caminho: &str) -> bool {
    Path::new(caminho).extension().is_some_and(|e| {
        matches!(
            e.to_string_lossy().to_lowercase().as_str(),
            "xls" | "xlsx" | "xlsm"
        )
    })
}

/// Texto da célula como aparece no Excel (código 15.0 -> "15").
fn texto_celula(c: &Celula) -> String {
    match c {
        Celula::Num(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", *f as i64),
        Celula::Num(f) => brl_v(*f),
        outra => outra.texto().trim().to_string(),
    }
}

/// Valor com sinal da planilha -> (valor, D/C): no Excel do Domínio o saldo credor vem negativo.
fn saldo_assinado(v: f64) -> Saldo {
    if v < 0.0 {
        (-v, "C".into())
    } else if v > 0.0 {
        (v, "D".into())
    } else {
        (0.0, String::new())
    }
}

/// O balancete exportado em Excel pelo Domínio: cabeçalho (Empresa:, C.N.P.J.:, Período:, CONSOLIDADO) nas
/// primeiras linhas, depois a linha de títulos (Código, Classificação, Descrição da conta, Saldo Anterior, Débito,
/// Crédito, Saldo Atual) e uma conta por linha, com os saldos com sinal (negativo = credor). As colunas saem dos
/// títulos, não da posição, porque o Domínio deixa colunas vazias entre elas.
pub fn ler_balancete_planilha(caminho: &str, linhas: &[Vec<Celula>]) -> Balancete {
    let texto: String = linhas
        .iter()
        .map(|l| {
            l.iter()
                .map(texto_celula)
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("  ")
        })
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut cab = Vec::new();
    for chave in ["Empresa", "C.N.P.J.", "Período"] {
        let rotulo = norm(&format!("{chave}:"));
        let valor = linhas.iter().find_map(|l| {
            let i = l.iter().position(|c| norm(&texto_celula(c)) == rotulo)?;
            l[i + 1..].iter().map(texto_celula).find(|t| !t.is_empty())
        });
        if let Some(v) = valor {
            cab.push((chave.to_string(), v));
        }
    }
    if let Some(m) = Regex::new(r"CONSOLIDADO\s*\(Empresas:\s*([\d,\s]+)\)")
        .unwrap()
        .captures(&texto)
    {
        cab.push(("Consolidado".into(), m[1].trim().to_string()));
    }
    let coluna = |l: &[Celula], nome: &str| {
        l.iter()
            .position(|c| norm(&texto_celula(c)).starts_with(nome))
    };
    let mut colunas: Option<[usize; 7]> = None;
    let mut contas = Vec::new();
    let classif = Regex::new(r"^\d+(\.\d+)*$").unwrap();
    for l in linhas {
        let titulos = [
            "codigo",
            "classificacao",
            "descricao",
            "saldo anterior",
            "debito",
            "credito",
            "saldo atual",
        ]
        .map(|n| coluna(l, n));
        if titulos.iter().all(Option::is_some) {
            colunas = Some(titulos.map(Option::unwrap));
            continue;
        }
        let Some(c) = colunas else {
            continue;
        };
        let cel = |i: usize| l.get(c[i]).unwrap_or(&Celula::Vazia);
        let codigo = texto_celula(cel(0));
        let classificacao = texto_celula(cel(1));
        if !codigo.chars().all(|x| x.is_ascii_digit())
            || codigo.is_empty()
            || !classif.is_match(&classificacao)
        {
            continue;
        }
        let v = |i: usize| {
            crate::conciliacao::valor(cel(i))
                .ok()
                .flatten()
                .unwrap_or(0.0)
        };
        contas.push(Conta {
            codigo,
            classificacao,
            descricao: texto_celula(cel(2)),
            saldo_anterior: saldo_assinado(v(3)),
            debito: v(4).abs(),
            credito: v(5).abs(),
            saldo_atual: saldo_assinado(v(6)),
            analitica: true,
        });
    }
    let maes = analiticas(contas.iter().map(|c| c.classificacao.as_str()));
    for c in &mut contas {
        c.analitica = !maes.contains(&c.classificacao);
    }
    Balancete {
        cab,
        contas,
        texto,
        caminho: caminho.to_string(),
    }
}

/// (mês, ano) do fim do período: "Período: 01/08/2026 - 31/08/2026" -> (8, 2026).
pub fn competencia(bal: &Balancete) -> Option<(i64, i64)> {
    let m = Regex::new(r"Per[íi]odo:.*?-\s*\d{2}/(\d{2})/(\d{4})")
        .unwrap()
        .captures(&bal.texto)?;
    Some((m[1].parse().ok()?, m[2].parse().ok()?))
}

pub fn pertence(clas: &str, prefixos: &[String]) -> bool {
    prefixos
        .iter()
        .any(|p| clas == p || clas.starts_with(&format!("{p}.")))
}

pub fn achar_conta<'a>(contas: &'a [Conta], r: &str) -> Option<&'a Conta> {
    let r = norm(r.trim());
    contas
        .iter()
        .find(|c| r == c.codigo || r == c.classificacao || norm(&c.descricao) == r)
}

// ---------------------------------------------------------------- fórmulas

pub use crate::comum::formula::ErroFormula;

/// O `SyntaxError` do `ast.parse` (o `.py` troca a mensagem do Python, que muda de versão para versão, por esta).
pub const ERRO_DIGITACAO: &str = "erro de digitação: confira colchetes, parênteses e operadores";

/// Calcula a fórmula só com + - * / e nomes de valores (o `avaliar` do `.py`, sem eval).
pub fn avaliar(formula: &str, valores: &HashMap<String, f64>) -> Result<f64, ErroFormula> {
    crate::comum::formula::avaliar(formula, |k| valores.get(k).copied(), ERRO_DIGITACAO)
}

/// "[1.1.5].saldo_atual + [x].debito" -> valor; `Falta(ref)` se a conta não existir.
pub fn avaliar_cruzamento(formula: &str, contas: &[Conta]) -> Result<f64, ErroFormula> {
    let mut valores = HashMap::new();
    let mut saida = String::new();
    let mut fim = 0;
    for m in REF.captures_iter(formula) {
        let todo = m.get(0).unwrap();
        let conta =
            achar_conta(contas, &m[1]).ok_or_else(|| ErroFormula::Falta(m[1].to_string()))?;
        let nome = format!("v{}", valores.len());
        valores.insert(nome.clone(), conta.campo(&m[2]));
        saida.push_str(&formula[fim..todo.start()]);
        saida.push_str(&nome);
        fim = todo.end();
    }
    saida.push_str(&formula[fim..]);
    avaliar(&saida, &valores)
}

// ---------------------------------------------------------------- regras

/// `float(regras.get(chave, padrao))`.
fn numero(regras: &Value, chave: &str, padrao: f64) -> f64 {
    match regras.get(chave) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(padrao),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(padrao),
        _ => padrao,
    }
}

fn textos(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// Os grupos das regras: nome -> prefixos, na ordem do JSON.
pub fn grupos(regras: &Value) -> Vec<(String, Vec<String>)> {
    regras
        .get("grupos")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), textos(Some(v))))
                .collect()
        })
        .unwrap_or_default()
}

fn grupo_de(grupos: &[(String, Vec<String>)], c: &Conta) -> String {
    grupos
        .iter()
        .find(|(_, ps)| pertence(&c.classificacao, ps))
        .map(|(g, _)| g.clone())
        .unwrap_or_default()
}

/// O 1º caractere da classificação (`c["classificacao"][0]`).
/// A partir de quantas contas de resultado sem continuidade a revisão junta tudo num apontamento só.
pub const MUITAS_QUEBRAS: usize = 10;

fn primeiro(c: &Conta) -> String {
    c.classificacao
        .chars()
        .next()
        .map(String::from)
        .unwrap_or_default()
}

/// A revisão: os apontamentos, em ordem de gravidade, grupo e classificação.
pub fn revisar(
    bal: &Balancete,
    regras: &Value,
    anterior: Option<&Balancete>,
    extratos: &BTreeMap<String, f64>,
) -> Vec<Apontamento> {
    let tol = numero(regras, "tolerancia", 0.01);
    let contas = &bal.contas;
    let grupos = grupos(regras);
    let mut aps: Vec<Apontamento> = Vec::new();
    let ap = |aps: &mut Vec<Apontamento>,
              sev: &'static str,
              c: Option<&Conta>,
              valor: Option<f64>,
              problema: String,
              sugestao: &str,
              grupo: Option<&str>| {
        aps.push(Apontamento {
            sev,
            grupo: match (grupo, c) {
                (Some(g), _) => g.to_string(),
                (None, Some(c)) => grupo_de(&grupos, c),
                (None, None) => "Geral".into(),
            },
            conta: c.map_or(String::new(), |c| format!("{} {}", c.codigo, c.descricao)),
            classificacao: c.map_or(String::new(), |c| c.classificacao.clone()),
            valor,
            problema,
            sugestao: sugestao.to_string(),
        });
    };

    // 1) integridade da leitura: sintética = soma das filhas diretas; débitos = créditos
    let mut filhas_de: HashMap<&str, Vec<&Conta>> = HashMap::new();
    for o in contas {
        if let Some((mae, _)) = o.classificacao.rsplit_once('.') {
            filhas_de.entry(mae).or_default().push(o);
        }
    }
    for c in contas {
        if c.analitica {
            continue;
        }
        let Some(filhas) = filhas_de.get(c.classificacao.as_str()) else {
            continue;
        };
        for campo in ["debito", "credito"] {
            let soma = round2(soma_py(filhas.iter().map(|f| f.campo(campo))));
            if (soma - c.campo(campo)).abs() > tol {
                ap(
                    &mut aps,
                    "ERRO",
                    Some(c),
                    Some(c.campo(campo) - soma),
                    format!(
                        "Soma das contas filhas ({campo}) não bate com a sintética: {}",
                        brl_v(soma)
                    ),
                    "Linha do PDF não lida ou conta sem classificação – use 'Ver texto'.",
                    Some("Leitura"),
                );
            }
        }
    }
    let topo: Vec<&Conta> = contas
        .iter()
        .filter(|c| !c.classificacao.contains('.'))
        .collect();
    let tot_d = round2(soma_py(topo.iter().map(|c| c.debito)));
    let tot_c = round2(soma_py(topo.iter().map(|c| c.credito)));
    if (tot_d - tot_c).abs() > tol {
        ap(
            &mut aps,
            "ERRO",
            None,
            Some(tot_d - tot_c),
            format!(
                "Total de débitos ({}) diferente do total de créditos ({})",
                brl_v(tot_d),
                brl_v(tot_c)
            ),
            "Lançamento sem contrapartida ou linha do PDF não lida.",
            Some("Leitura"),
        );
    }
    for (campo, nome) in [
        ("saldo_anterior", "saldo anterior"),
        ("saldo_atual", "saldo atual"),
    ] {
        let s = round2(soma_py(topo.iter().map(|c| {
            devedor(if campo == "saldo_anterior" {
                &c.saldo_anterior
            } else {
                &c.saldo_atual
            })
        })));
        if s.abs() > tol {
            ap(
                &mut aps,
                "ERRO",
                None,
                Some(s),
                format!("Saldos devedores e credores não fecham ({nome})"),
                "",
                Some("Leitura"),
            );
        }
    }

    // 2) regras por conta analítica
    let nat_esp = regras.get("natureza").cloned().unwrap_or_else(|| json!({}));
    let nat_de = |k: &str| nat_esp.get(k).and_then(Value::as_str).map(String::from);
    let redutoras: Vec<String> = textos(regras.get("redutoras"))
        .iter()
        .map(|r| norm(r))
        .collect();
    let transit: Vec<String> = textos(regras.get("transitorias"))
        .iter()
        .map(|t| norm(t))
        .collect();
    let paradas: HashSet<String> = textos(regras.get("paradas")).into_iter().collect();
    let recorrentes: HashSet<String> = textos(regras.get("recorrentes")).into_iter().collect();
    let variacao: HashSet<String> = textos(regras.get("variacao")).into_iter().collect();
    let comp = competencia(bal);
    let apur: i64 = match regras
        .get("apuracao")
        .map_or(Some("trimestral"), Value::as_str)
    {
        Some("anual") => 12,
        Some("mensal") => 1,
        _ => 3,
    };
    // meses já somados no saldo anterior do resultado
    let meses_antes = comp.map_or(0, |c| (c.0 - 1).rem_euclid(apur));
    let ant_por_cod: HashMap<&str, &Conta> = anterior
        .map(|a| a.contas.iter().map(|c| (c.codigo.as_str(), c)).collect())
        .unwrap_or_default();
    let pct = numero(regras, "variacao_pct", 30.0);
    let minimo = numero(regras, "variacao_minima", 1000.0);
    let resultado: HashSet<String> = match regras.get("resultado") {
        Some(v) => textos(Some(v)).into_iter().collect(),
        None => ["3", "4"].iter().map(|s| s.to_string()).collect(),
    };
    let parada_minimo = numero(regras, "parada_minimo", 0.01);

    for c in contas {
        if !c.analitica {
            continue;
        }
        let g = grupo_de(&grupos, c);
        let desc = norm(&c.descricao);
        let mov = if c.debito != 0.0 { c.debito } else { c.credito };
        let (v_atual, nat) = (c.saldo_atual.0, c.saldo_atual.1.as_str());

        if transit.iter().any(|t| desc.contains(t.as_str())) {
            if v_atual > tol {
                ap(
                    &mut aps,
                    "ERRO",
                    Some(c),
                    Some(v_atual),
                    format!("Conta transitória não zerou ({})", brl_dc(&c.saldo_atual)),
                    "Falta a outra perna da transferência (entrada/saída entre contas).",
                    None,
                );
            }
            continue;
        }

        if let Some(mut esperado) = nat_de(&primeiro(c)).filter(|e| !e.is_empty()) {
            if !nat.is_empty() && v_atual > tol {
                let redutora = desc.trim_start().starts_with("(-")
                    || redutoras.iter().any(|r| desc.contains(r.as_str()));
                if redutora {
                    esperado = if esperado == "C" {
                        "D".into()
                    } else {
                        "C".into()
                    };
                }
                if nat != esperado {
                    let (mut titulo, mut sug) = msg_natureza(&g)
                        .unwrap_or(("Natureza invertida", "Conferir o razão da conta."));
                    if redutora {
                        (titulo, sug) = (
                            "Conta redutora com natureza invertida",
                            "Conferir o razão da conta.",
                        );
                    }
                    ap(
                        &mut aps,
                        if msg_natureza(&g).is_some() {
                            "ERRO"
                        } else {
                            "ATENÇÃO"
                        },
                        Some(c),
                        Some(v_atual),
                        format!("{titulo}: {} (esperado {esperado})", brl_dc(&c.saldo_atual)),
                        sug,
                        None,
                    );
                }
            }
        }

        if paradas.contains(&g) && mov == 0.0 && v_atual >= parada_minimo {
            let sug = if g == "Bancos e caixa" {
                "Confirmar no extrato se o saldo existe e se a conta ainda está ativa."
            } else {
                "Sem movimento no mês: pendência antiga? Conferir o razão / pedir posição ao fornecedor."
            };
            ap(
                &mut aps,
                "INFO",
                Some(c),
                Some(v_atual),
                format!(
                    "Saldo parado ({}), sem débito nem crédito no mês",
                    brl_dc(&c.saldo_atual)
                ),
                sug,
                None,
            );
        }

        if recorrentes.contains(&g) && mov == 0.0 && c.saldo_anterior.0 > tol && meses_antes != 0 {
            ap(
                &mut aps,
                "ATENÇÃO",
                Some(c),
                Some(c.saldo_anterior.0),
                "Conta com valor nos meses anteriores e sem lançamento neste mês".into(),
                "Despesa recorrente esquecida ou lançada em outra conta?",
                None,
            );
        }

        if resultado.contains(&primeiro(c)) {
            // conta de resultado devedora (custo/despesa) ou credora (receita), pela natureza do plano
            let despesa = nat_de(&primeiro(c)).as_deref() == Some("D");
            if msg_natureza(&g).is_some() && despesa && c.credito > tol && nat != "C" {
                ap(
                    &mut aps,
                    "INFO",
                    Some(c),
                    Some(c.credito),
                    format!(
                        "Crédito de {} em conta de despesa/custo no mês",
                        brl_v(c.credito)
                    ),
                    "Estorno ou reclassificação: conferir se a contrapartida está certa.",
                    None,
                );
            }
            if variacao.contains(&g) {
                let mes = if despesa {
                    round2(c.debito - c.credito)
                } else {
                    round2(c.credito - c.debito)
                };
                let (rf, base) = if anterior.is_some() {
                    let rf = ant_por_cod.get(c.codigo.as_str()).map_or(0.0, |a| {
                        round2(if despesa {
                            a.debito - a.credito
                        } else {
                            a.credito - a.debito
                        })
                    });
                    (rf, "mês anterior")
                } else if meses_antes != 0 {
                    let rf = round2(
                        devedor(&c.saldo_anterior) * (if despesa { 1.0 } else { -1.0 })
                            / meses_antes as f64,
                    );
                    (
                        rf,
                        if meses_antes > 1 {
                            "média"
                        } else {
                            "mês anterior (saldo acumulado)"
                        },
                    )
                } else {
                    // o `continue` do `.py`: pula também a conferência do extrato
                    continue;
                };
                if mov != 0.0
                    && (mes - rf).abs() >= minimo
                    && (rf == 0.0 || (mes - rf).abs() / rf.abs() * 100.0 >= pct)
                {
                    let var = if rf != 0.0 {
                        format!("{:+.0}%", (mes - rf) / rf.abs() * 100.0)
                    } else {
                        "nova".into()
                    };
                    ap(
                        &mut aps,
                        "ATENÇÃO",
                        Some(c),
                        Some(mes),
                        format!("Variação {var}: mês {} x {base} {}", brl_v(mes), brl_v(rf)),
                        "Conferir o razão: lançamento em duplicidade, competência errada ou classificação.",
                        None,
                    );
                }
            }
        }

        if g == "Bancos e caixa" {
            if let Some(ext) = extratos.get(&c.codigo) {
                let dif = round2(devedor(&c.saldo_atual) - ext);
                if dif.abs() > tol {
                    ap(
                        &mut aps,
                        "ERRO",
                        Some(c),
                        Some(dif),
                        format!(
                            "Saldo contábil {} x extrato {}",
                            brl_dc(&c.saldo_atual),
                            brl_v(*ext)
                        ),
                        "Conciliar: lançamento faltando, em duplicidade ou com data errada.",
                        None,
                    );
                }
            }
        }
    }

    // 3) cruzamentos entre contas
    let vazio = Vec::new();
    for x in regras
        .get("cruzamentos")
        .and_then(Value::as_array)
        .unwrap_or(&vazio)
    {
        let nome = nucleo::py::texto_ou_vazio(x.get("nome"));
        if nucleo::py::verdadeiro(x.get("nao_configurado")) {
            // cadastro: a empresa ainda não disse qual conta é
            let faltam = textos(x.get("nao_configurado")).join(", ");
            ap(
                &mut aps,
                "INFO",
                None,
                None,
                format!("{nome}: não configurado (falta a conta de {faltam})"),
                "Preencher o contas.json da empresa no cadastro.",
                Some("Cruzamentos"),
            );
            continue;
        }
        let formula = |k: &str| match x.get(k).and_then(Value::as_str) {
            Some(f) => avaliar_cruzamento(f, contas),
            None => Err(ErroFormula::Falta(k.to_string())),
        };
        let ab = formula("a").and_then(|a| formula("b").map(|b| (a, b)));
        match ab {
            Err(ErroFormula::Falta(r)) => ap(
                &mut aps,
                "ATENÇÃO",
                None,
                None,
                format!("{nome}: conta {r} não está no balancete"),
                "Ajustar a regra (Editar regras).",
                Some("Cruzamentos"),
            ),
            Err(ErroFormula::Invalida(e)) => ap(
                &mut aps,
                "ATENÇÃO",
                None,
                None,
                format!("{nome}: fórmula inválida ({e})"),
                "",
                Some("Cruzamentos"),
            ),
            Ok((a, b)) => {
                if (a - b).abs() > tol {
                    ap(
                        &mut aps,
                        "ERRO",
                        None,
                        Some(round2(a - b)),
                        format!("{nome}: {} x {}", brl_v(a), brl_v(b)),
                        &nucleo::py::texto_ou_vazio(x.get("obs")),
                        Some("Cruzamentos"),
                    );
                }
            }
        }
    }

    // 4) continuidade com o balancete anterior
    if let Some(anterior) = anterior {
        let comp_ant = competencia(anterior);
        // resultado zerado no início da apuração
        let novo_periodo =
            matches!((comp, comp_ant), (Some(c), Some(_)) if (c.0 - 1).rem_euclid(apur) == 0);
        // muitas contas de resultado sem continuidade de uma vez = o resultado foi encerrado ou reaberto entre a
        // emissão dos dois balancetes (Tecmobil 04 x 05/2026: 112 linhas iguais); vira um apontamento só
        let quebras_resultado = contas
            .iter()
            .filter(|c| !novo_periodo && resultado.contains(&primeiro(c)))
            .filter(|c| {
                let era = ant_por_cod
                    .get(c.codigo.as_str())
                    .map_or(0.0, |a| devedor(&a.saldo_atual));
                (devedor(&c.saldo_anterior) - era).abs() > tol
            })
            .count();
        let juntar_resultado = quebras_resultado >= MUITAS_QUEBRAS;
        if juntar_resultado {
            let exemplo = contas
                .iter()
                .filter(|c| !c.analitica && resultado.contains(&primeiro(c)))
                .find_map(|c| {
                    let a = ant_por_cod.get(c.codigo.as_str())?;
                    ((devedor(&c.saldo_anterior) - devedor(&a.saldo_atual)).abs() > tol).then(
                        || {
                            format!(
                                "{} {}: {} x {}",
                                c.codigo,
                                c.descricao,
                                brl_dc(&c.saldo_anterior),
                                brl_dc(&a.saldo_atual)
                            )
                        },
                    )
                })
                .unwrap_or_default();
            ap(
                &mut aps,
                "ERRO",
                None,
                None,
                format!(
                    "Saldo anterior de {quebras_resultado} contas de resultado não bate com o saldo final do mês anterior (ex.: {exemplo})"
                ),
                "O resultado foi encerrado ou reaberto (ou houve lançamentos retroativos em massa) depois de emitir o balancete do mês anterior: emita de novo o balancete anterior e compare.",
                Some("Continuidade"),
            );
        }
        for c in contas {
            let a = ant_por_cod.get(c.codigo.as_str());
            if (novo_periodo || juntar_resultado) && resultado.contains(&primeiro(c)) {
                continue;
            }
            let v_ant = devedor(&c.saldo_anterior);
            let v_era = a.map_or(0.0, |a| devedor(&a.saldo_atual));
            if (v_ant - v_era).abs() > tol {
                ap(
                    &mut aps,
                    "ERRO",
                    Some(c),
                    Some(round2(v_ant - v_era)),
                    format!(
                        "Saldo anterior {} x saldo final do mês anterior {}",
                        brl_dc(&c.saldo_anterior),
                        a.map_or("0,00".to_string(), |a| brl_dc(&a.saldo_atual))
                    ),
                    "Lançamento retroativo depois do fechamento do mês anterior.",
                    Some("Continuidade"),
                );
            }
        }
        let cods: HashSet<&str> = contas.iter().map(|c| c.codigo.as_str()).collect();
        for a in &anterior.contas {
            if !cods.contains(a.codigo.as_str()) && a.saldo_atual.0 > tol {
                ap(
                    &mut aps,
                    "ERRO",
                    Some(a),
                    Some(a.saldo_atual.0),
                    format!(
                        "Conta tinha saldo {} e sumiu do balancete",
                        brl_dc(&a.saldo_atual)
                    ),
                    "",
                    Some("Continuidade"),
                );
            }
        }
    }

    let ordem = |s: &str| SEV.iter().position(|x| *x == s).unwrap_or(0);
    aps.sort_by(|a, b| {
        (ordem(a.sev), &a.grupo, &a.classificacao).cmp(&(ordem(b.sev), &b.grupo, &b.classificacao))
    });
    aps
}

// ---------------------------------------------------------------- textos da tela

/// As regras com as chaves do PADRAO que faltam.
pub fn regras_com_padrao(regras: &Value) -> Value {
    let mut r = padrao();
    if let (Some(m), Some(extra)) = (r.as_object_mut(), regras.as_object()) {
        for (k, v) in extra {
            m.insert(k.clone(), v.clone());
        }
    }
    r
}

pub fn texto_cabecalho(bal: &Balancete) -> String {
    let partes: Vec<String> = bal.cab.iter().map(|(k, v)| format!("{k} {v}")).collect();
    format!("{}   ({} contas)", partes.join("   "), bal.contas.len())
}

pub fn texto_lido(p: &str, bal: &Balancete) -> String {
    let periodo = bal
        .cab
        .iter()
        .find(|(k, _)| k == "Período")
        .map_or("?", |(_, v)| v.as_str());
    format!(
        "{}: {} contas lidas – período {periodo}",
        crate::caminho::nome(p),
        bal.contas.len()
    )
}

/// A pasta "MM-AAAA" diz uma competência e o PDF outra? (ex.: balancete de agosto salvo em 09-2026)
pub fn aviso_competencia(p: &str, bal: &Balancete) -> Option<String> {
    let comp = competencia(bal)?;
    let rx = Regex::new(r"^(\d{2})-(\d{4})$").unwrap();
    let normal = crate::caminho::normal(p);
    let partes: Vec<&str> = normal
        .split(['/', '\\'])
        .filter(|x| !x.is_empty())
        .collect();
    let m = partes.iter().rev().find_map(|parte| rx.captures(parte))?;
    let pasta: (i64, i64) = (m[1].parse().ok()?, m[2].parse().ok()?);
    (pasta != comp).then(|| {
        format!(
            "{} é de {:02}/{}, mas está na pasta {}. Confira se é o balancete certo.",
            if eh_planilha(p) { "O Excel" } else { "O PDF" },
            comp.0,
            comp.1,
            &m[0]
        )
    })
}

pub fn contagem(aps: &[Apontamento]) -> [usize; 3] {
    SEV.map(|s| aps.iter().filter(|a| a.sev == s).count())
}

pub fn resumo(aps: &[Apontamento]) -> String {
    let n = contagem(aps);
    format!("Erros: {}    Atenção: {}    Info: {}", n[0], n[1], n[2])
}

pub fn texto_revisao(aps: &[Apontamento], com_anterior: bool) -> String {
    let n = contagem(aps);
    format!(
        "Revisão: {} erro(s), {} atenção, {} info{}",
        n[0],
        n[1],
        n[2],
        if com_anterior {
            " (com mês anterior)"
        } else {
            ""
        }
    )
}

pub fn grupos_do_filtro(aps: &[Apontamento]) -> Vec<String> {
    let mut g: Vec<String> = aps.iter().map(|a| a.grupo.clone()).collect();
    g.sort();
    g.dedup();
    let mut v = vec!["Todos".to_string()];
    v.extend(g);
    v
}

/// Linhas da aba Apontamentos com os filtros de gravidade e grupo: (cor, valores).
pub fn linhas_apontamentos(aps: &[Apontamento], fs: &str, fg: &str) -> Vec<(String, [String; 7])> {
    aps.iter()
        .filter(|a| (fs == "Todos" || fs == a.sev) && (fg == "Todos" || fg == a.grupo))
        .map(|a| {
            (
                a.sev.to_string(),
                [
                    a.sev.to_string(),
                    a.grupo.clone(),
                    a.conta.clone(),
                    a.classificacao.clone(),
                    brl(a.valor),
                    a.problema.clone(),
                    a.sugestao.clone(),
                ],
            )
        })
        .collect()
}

pub fn contas_banco<'a>(bal: &'a Balancete, regras: &Value) -> Vec<&'a Conta> {
    let ps = grupos(regras)
        .into_iter()
        .find(|(g, _)| g == "Bancos e caixa")
        .map(|(_, p)| p)
        .unwrap_or_default();
    bal.contas
        .iter()
        .filter(|c| c.analitica && pertence(&c.classificacao, &ps))
        .collect()
}

/// Linhas da aba Bancos: (código, cor, valores); cor "" = sem cor.
pub fn linhas_bancos(
    bal: &Balancete,
    regras: &Value,
    extratos: &BTreeMap<String, f64>,
) -> Vec<(String, String, [String; 8])> {
    let tol = numero(regras, "tolerancia", 0.01);
    contas_banco(bal, regras)
        .into_iter()
        .map(|c| {
            let ext = extratos.get(&c.codigo).copied();
            let dif = ext.map(|e| round2(devedor(&c.saldo_atual) - e));
            let mut tag = match dif {
                None => "",
                Some(d) if d.abs() <= tol => "ok",
                Some(_) => "ERRO",
            };
            if dif.is_none() && c.saldo_atual.1 == "C" {
                tag = "ERRO";
            }
            (
                c.codigo.clone(),
                tag.to_string(),
                [
                    c.codigo.clone(),
                    c.descricao.clone(),
                    brl_dc(&c.saldo_anterior),
                    brl_v(c.debito),
                    brl_v(c.credito),
                    brl_dc(&c.saldo_atual),
                    brl(ext),
                    match dif {
                        None => String::new(),
                        Some(d) if d.abs() <= tol => "OK".into(),
                        Some(d) => brl_v(d),
                    },
                ],
            )
        })
        .collect()
}

/// Linhas da aba Contas do balancete: (cor, valores); cor "sint" = conta sintética (negrito).
pub fn linhas_contas(bal: &Balancete, regras: &Value) -> Vec<(String, [String; 8])> {
    let grupos = grupos(regras);
    bal.contas
        .iter()
        .map(|c| {
            (
                if c.analitica { "" } else { "sint" }.to_string(),
                [
                    c.codigo.clone(),
                    c.classificacao.clone(),
                    c.descricao.clone(),
                    grupo_de(&grupos, c),
                    brl_dc(&c.saldo_anterior),
                    brl_v(c.debito),
                    brl_v(c.credito),
                    brl_dc(&c.saldo_atual),
                ],
            )
        })
        .collect()
}

/// (pergunta, valor inicial) do duplo clique num banco.
pub fn texto_extrato(c: &Conta, atual: Option<f64>) -> (String, String) {
    (
        format!(
            "{}\nSaldo contábil: {}\n\nSaldo final do extrato (negativo = devedor no banco; vazio = apagar):",
            c.descricao,
            brl_dc(&c.saldo_atual)
        ),
        brl(atual),
    )
}

pub fn nome_csv(bal: &Balancete) -> String {
    match competencia(bal) {
        Some((m, a)) => format!("Revisao Balancete {m:02}-{a}.csv"),
        None => "Revisao Balancete.csv".into(),
    }
}

/// As linhas do "Exportar CSV".
pub fn linhas_csv(
    bal: &Balancete,
    anterior: Option<&Balancete>,
    aps: &[Apontamento],
    extratos: &BTreeMap<String, f64>,
    regras: &Value,
) -> Vec<Vec<String>> {
    let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut w: Vec<Vec<String>> = bal
        .cab
        .iter()
        .map(|(k, x)| vec![k.clone(), x.clone()])
        .collect();
    w.push(vec!["Balancete".into(), bal.caminho.clone()]);
    if let Some(a) = anterior {
        w.push(vec!["Mês anterior".into(), a.caminho.clone()]);
    }
    w.push(vec![]);
    w.push(v(&[
        "Gravidade",
        "Grupo",
        "Conta",
        "Classificação",
        "Valor",
        "Problema",
        "O que conferir",
    ]));
    for a in aps {
        w.push(vec![
            a.sev.to_string(),
            a.grupo.clone(),
            a.conta.clone(),
            a.classificacao.clone(),
            brl(a.valor),
            a.problema.clone(),
            a.sugestao.clone(),
        ]);
    }
    if !extratos.is_empty() {
        w.push(vec![]);
        w.push(v(&["Banco", "Saldo contábil", "Extrato", "Diferença"]));
        for c in contas_banco(bal, regras) {
            if let Some(ext) = extratos.get(&c.codigo) {
                w.push(vec![
                    format!("{} {}", c.codigo, c.descricao),
                    brl_dc(&c.saldo_atual),
                    brl_v(*ext),
                    brl_v(round2(devedor(&c.saldo_atual) - ext)),
                ]);
            }
        }
    }
    w
}

/// `csv.writer(delimiter=";")` com BOM (utf-8-sig) e CRLF.
pub fn gravar_csv(arq: &str, linhas: &[Vec<String>]) -> Result<(), String> {
    let mut t = String::from("\u{feff}");
    for l in linhas {
        let campos: Vec<String> = l
            .iter()
            .map(|c| {
                if c.contains([';', '"', '\r', '\n']) {
                    format!("\"{}\"", c.replace('"', "\"\""))
                } else {
                    c.clone()
                }
            })
            .collect();
        t.push_str(&campos.join(";"));
        t.push_str("\r\n");
    }
    nucleo::arquivo::gravar(arq, t).map_err(|e| format!("Não consegui gravar:\n{arq}\n{e}"))
}

/// As regras da empresa pedida pela Central (`cadastro.Regras.da_empresa`): (regras do cadastro, arquivo
/// das particularidades); `None` se ela não estiver no cadastro com a revisão ligada.
pub fn regras_da_empresa(base: &Path, pedida: &str) -> Result<Option<(Value, PathBuf)>, String> {
    crate::comum::regras_da_revisao(base, pedida, "revisao_balancete")
}

/// As regras sem cadastro: o `regras.json` da pasta da automação (criado com o padrão na 1ª vez).
pub fn carregar_regras(pasta: &Path) -> Result<Value, String> {
    let arq = pasta.join("regras.json");
    if arq.exists() {
        let t = std::fs::read_to_string(&arq).map_err(|e| format!("{}: {e}", arq.display()))?;
        let v: Value = serde_json::from_str(&t).map_err(|e| format!("{}: {e}", arq.display()))?;
        return Ok(regras_com_padrao(&v));
    }
    salvar_regras(pasta, &padrao())?;
    Ok(padrao())
}

/// Grava o `regras.json` (`json.dumps(indent=1, ensure_ascii=False)`, sem quebra no fim).
pub fn salvar_regras(pasta: &Path, regras: &Value) -> Result<(), String> {
    let arq = pasta.join("regras.json");
    // O Python grava com Path.write_text (modo texto): no Windows, cada \n vira \r\n.
    let mut texto = nucleo::json::texto(regras)
        .trim_end_matches('\n')
        .to_string();
    if cfg!(windows) {
        texto = texto.replace('\n', "\r\n");
    }
    nucleo::arquivo::gravar(&arq, texto).map_err(|e| format!("{}: {e}", arq.display()))
}

/// O que o "Editar regras" mostra: as particularidades da empresa ou as regras inteiras.
pub fn particularidades(arq: &Path) -> Result<Value, String> {
    cadastro::ler(arq, Value::Object(Map::new())).map_err(|e| e.to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O consolidado da Cd Produtos (09/2026) vem sem D/C, com o contrário da natureza entre parênteses (texto
    /// com os valores de verdade, recortado).
    const SEM_DC: &str = "Empresa: CD PRODUTOS ALIMENTICIOS LTDA Folha: 0001
Período: 01/09/2026 - 30/09/2026
CONSOLIDADO (Empresas: 199,202,203,204,208,240)
1 1 ATIVO 1.000,00 0,00 0,00 1.000,00
2 1.2 IMOBILIZADO 1.000,00 0,00 0,00 1.000,00
168 1.2.3.02 DEPRECIAÇÃO ACUMULADA (200,00) 0,00 0,00 (200,00)
3 1.2.3.01 MAQUINAS 1.200,00 0,00 0,00 1.200,00
188 2 PASSIVO 1.000,00 0,00 0,00 1.000,00
3970 2.1.1.01.00799 JOAO CARLOS RIBEIRO MOURA (INTERMARCA) 0,00 292,76 292,76 0,00
4683 2.2.1.03.00005 (-) ENCARGOS PARCELAMENTO 02110001200433147532402(248,90) 0,00 0,00 (248,90)
2215 2.3 PATRIMONIO LÍQUIDO 1.248,90 0,00 0,00 1.248,90
2260 4.1.1.02.00003 (-) ICMS S/ COMPRA (227.526,92) 1.555,06 103.599,83 (329.571,69)
";

    #[test]
    fn balancete_sem_dc_com_parenteses() {
        let b = ler_balancete_texto("x.pdf", SEM_DC);
        let c = |cl: &str| b.contas.iter().find(|c| c.classificacao == cl).unwrap();
        assert_eq!(b.contas.len(), 9);
        assert_eq!(c("1").saldo_atual, (1000.0, "D".into()));
        assert_eq!(c("1.2.3.02").saldo_atual, (200.0, "C".into()));
        assert_eq!(c("2").saldo_atual, (1000.0, "C".into()));
        assert_eq!(
            c("2.1.1.01.00799").descricao,
            "JOAO CARLOS RIBEIRO MOURA (INTERMARCA)"
        );
        assert_eq!(c("2.1.1.01.00799").saldo_atual, (0.0, String::new()));
        assert_eq!(c("2.2.1.03.00005").saldo_atual, (248.9, "D".into()));
        let icms = c("4.1.1.02.00003");
        assert_eq!(icms.saldo_anterior, (227526.92, "C".into()));
        assert_eq!((icms.debito, icms.credito), (1555.06, 103599.83));
        assert_eq!(icms.saldo_atual, (329571.69, "C".into()));
    }

    #[test]
    fn com_dc_nao_muda() {
        let t =
            "1754 2.1.3.01.00008 SALARIOS A PAGAR 139.458,27C 173.195,03 184.191,04 150.454,28C\n\
                 10 1.1.1 CAIXA 100,00 0,00 0,00 100,00\n";
        let b = ler_balancete_texto("x.pdf", t);
        assert_eq!(b.contas[0].saldo_atual, (150454.28, "C".into()));
        // sem D/C numa linha de um balancete que tem D/C: continua sem natureza
        assert_eq!(b.contas[1].saldo_atual, (100.0, String::new()));
    }

    fn com_resultado(mes: &str, base: f64) -> Balancete {
        let mut t = format!(
            "Período: 01/{mes}/2026 - 28/{mes}/2026\n10 1.1.1 CAIXA 100,00D 0,00 0,00 100,00D\n"
        );
        for i in 0..12 {
            let v = brl(Some(base + i as f64));
            t += &format!(
                "{} 4.2.1.01.{:05} DESPESA {i} {v}D 0,00 0,00 {v}D\n",
                500 + i,
                i + 1
            );
        }
        ler_balancete_texto("x.pdf", &t)
    }

    #[test]
    fn muitas_contas_de_resultado_sem_continuidade_viram_um_apontamento() {
        let ant = com_resultado("04", 100.0);
        let atual = com_resultado("05", 900.0);
        let aps = revisar(&atual, &padrao(), Some(&ant), &BTreeMap::new());
        let cont: Vec<&Apontamento> = aps.iter().filter(|a| a.grupo == "Continuidade").collect();
        assert_eq!(cont.len(), 1, "{cont:?}");
        assert!(cont[0]
            .problema
            .starts_with("Saldo anterior de 12 contas de resultado"));
        // poucas continuam uma por uma
        let mut poucas = com_resultado("05", 100.0);
        poucas.contas[1].saldo_anterior.0 = 5.0;
        let aps = revisar(&poucas, &padrao(), Some(&ant), &BTreeMap::new());
        let cont: Vec<&Apontamento> = aps.iter().filter(|a| a.grupo == "Continuidade").collect();
        assert_eq!(cont.len(), 1);
        assert!(cont[0].problema.starts_with("Saldo anterior 5,00D"));
    }
}
