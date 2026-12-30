//! Conciliação lançamento a lançamento, como a tela "Conciliação Bancária" do Domínio (pedido do escritório,
//! 06/12/2026): a conta do banco e o período, os critérios marcáveis (Data, Valor, Histórico, Tipo soma/subtrai,
//! número do documento do extrato no histórico contábil), a conciliação automática pelos critérios e a manual
//! (um ou mais de cada lado, com a mesma soma), a lista dos conciliados com "Desconciliar" e, no fim, o que
//! sobrou do extrato vira lançamento no TXT de importação (o mesmo arquivo da Importação de Extrato).
//!
//! Só a regra: a tela está em `tela/conciliar.rs`. Os pares ficam gravados em `conciliacao_pares.json`, na
//! pasta da automação, por empresa, conta e período (a tela volta como estava ao listar de novo).

use super::{centavos, norm, so_digitos, Mov, TOL};
use chrono::NaiveDate;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const ARQUIVO: &str = "conciliacao_pares.json";

/// Os critérios marcáveis: o par automático precisa bater em todos os marcados.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Criterios {
    pub data: bool,
    pub valor: bool,
    pub historico: bool,
    /// soma (entrada) ou subtrai (saída)
    pub tipo: bool,
    /// número do documento do extrato no histórico contábil
    pub documento: bool,
}

impl Default for Criterios {
    fn default() -> Self {
        Criterios {
            data: true,
            valor: true,
            historico: false,
            tipo: true,
            documento: false,
        }
    }
}

impl Criterios {
    pub fn algum(&self) -> bool {
        self.data || self.valor || self.historico || self.tipo || self.documento
    }
}

/// Um par conciliado: um ou mais lançamentos de cada lado (índices em [`Pareamento::ext`] e `raz`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Par {
    pub ext: Vec<usize>,
    pub raz: Vec<usize>,
    pub auto: bool,
}

/// "S" (soma, entrada no banco) ou "D" (subtrai, saída), como a coluna Tipo do Domínio.
pub fn tipo(v: f64) -> &'static str {
    if v < 0.0 {
        "D"
    } else {
        "S"
    }
}

/// Palavras que contam na comparação do histórico (sem números, sem as curtas e sem as de sempre).
fn palavras(h: &str) -> HashSet<String> {
    const FORA: &[&str] = &[
        "pagto",
        "pagamento",
        "pag",
        "valor",
        "ref",
        "conf",
        "para",
        "com",
        "dos",
        "das",
        "nf",
        "nfe",
        "doc",
        "ted",
        "pix",
        "transf",
        "transferencia",
        "ltda",
        "s/a",
        "sa",
        "me",
        "eireli",
    ];
    norm(h)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| p.len() >= 3 && !p.chars().all(|c| c.is_ascii_digit()))
        .filter(|p| !FORA.contains(p))
        .map(str::to_string)
        .collect()
}

/// Histórico parecido: um contém o outro, ou metade das palavras do menor aparece no outro.
pub fn historico_parecido(a: &str, b: &str) -> bool {
    let (na, nb) = (norm(a), norm(b));
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if na.contains(&nb) || nb.contains(&na) {
        return true;
    }
    let (pa, pb) = (palavras(a), palavras(b));
    let menor = pa.len().min(pb.len());
    if menor == 0 {
        return false;
    }
    let comuns = pa.intersection(&pb).count();
    comuns * 2 >= menor && comuns > 0
}

/// O documento do extrato (sem zeros à esquerda, 3 dígitos ou mais) aparece no histórico ou no número contábil.
pub fn documento_no_historico(doc: &str, raz: &Mov) -> bool {
    let d = so_digitos(doc);
    let d = d.trim_start_matches('0');
    if d.len() < 3 {
        return false;
    }
    raz.historico
        .split(|c: char| !c.is_ascii_digit())
        .chain(std::iter::once(raz.doc.as_str()))
        .any(|n| !n.is_empty() && n.trim_start_matches('0') == d)
}

/// O lançamento do extrato e o contábil batem em todos os critérios marcados.
pub fn combina(e: &Mov, r: &Mov, c: &Criterios) -> bool {
    if !c.algum() {
        return false;
    }
    (!c.data || e.data == r.data)
        && (!c.valor || centavos(e.valor).abs() == centavos(r.valor).abs())
        && (!c.tipo || (e.valor < 0.0) == (r.valor < 0.0))
        && (!c.historico || historico_parecido(&e.historico, &r.historico))
        && (!c.documento || documento_no_historico(&e.doc, r))
}

/// A chave de um lançamento para gravar o par: data, centavos, histórico e a ocorrência (lançamentos iguais).
pub fn chaves(movs: &[Mov]) -> Vec<String> {
    let mut vistas: HashMap<String, usize> = HashMap::new();
    movs.iter()
        .map(|m| {
            let base = format!("{}|{}|{}", m.data, centavos(m.valor), norm(&m.historico));
            let n = vistas.entry(base.clone()).or_default();
            *n += 1;
            format!("{base}|{n}")
        })
        .collect()
}

/// Os dois lados no período, os pares e o que já foi para o TXT.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pareamento {
    pub ext: Vec<Mov>,
    pub raz: Vec<Mov>,
    pub pares: Vec<Par>,
    /// lançamentos do extrato que viraram lançamento no TXT ("Gerar lançamentos")
    pub gerados: Vec<usize>,
}

impl Pareamento {
    /// Só os lançamentos de `ini` a `fim` (os dois inclusive).
    pub fn novo(ext: &[Mov], raz: &[Mov], ini: NaiveDate, fim: NaiveDate) -> Self {
        let no = |m: &&Mov| m.data >= ini && m.data <= fim;
        Pareamento {
            ext: ext.iter().filter(no).cloned().collect(),
            raz: raz.iter().filter(no).cloned().collect(),
            pares: Vec::new(),
            gerados: Vec::new(),
        }
    }

    fn usados(&self) -> (HashSet<usize>, HashSet<usize>) {
        let mut e: HashSet<usize> = self.gerados.iter().copied().collect();
        let mut r = HashSet::new();
        for p in &self.pares {
            e.extend(&p.ext);
            r.extend(&p.raz);
        }
        (e, r)
    }

    /// Os do extrato ainda sem par (nem gerados), na ordem.
    pub fn livres_ext(&self) -> Vec<usize> {
        let (e, _) = self.usados();
        (0..self.ext.len()).filter(|i| !e.contains(i)).collect()
    }

    /// Os contábeis ainda sem par, na ordem.
    pub fn livres_raz(&self) -> Vec<usize> {
        let (_, r) = self.usados();
        (0..self.raz.len()).filter(|i| !r.contains(i)).collect()
    }

    pub fn soma_ext(&self, is: &[usize]) -> f64 {
        is.iter().map(|&i| self.ext[i].valor).sum()
    }

    pub fn soma_raz(&self, is: &[usize]) -> f64 {
        is.iter().map(|&i| self.raz[i].valor).sum()
    }

    /// Conciliação automática: para cada um do extrato sem par, o contábil livre que bate nos critérios (o de
    /// data mais perto; empate, o primeiro). Devolve quantos pares fez.
    pub fn automatica(&mut self, c: &Criterios) -> usize {
        if !c.algum() {
            return 0;
        }
        let mut livres: Vec<usize> = self.livres_raz();
        let mut feitos = 0;
        for i in self.livres_ext() {
            let e = &self.ext[i];
            let melhor = livres
                .iter()
                .enumerate()
                .filter(|(_, &j)| combina(e, &self.raz[j], c))
                .min_by_key(|(_, &j)| ((self.raz[j].data - e.data).num_days().abs(), j));
            if let Some((k, &j)) = melhor {
                livres.remove(k);
                self.pares.push(Par {
                    ext: vec![i],
                    raz: vec![j],
                    auto: true,
                });
                feitos += 1;
            }
        }
        feitos
    }

    /// Conciliação manual: os marcados dos dois lados, com a mesma soma.
    pub fn manual(&mut self, ext: &[usize], raz: &[usize]) -> Result<(), String> {
        if ext.is_empty() || raz.is_empty() {
            return Err(
                "Marque pelo menos um lançamento do extrato e um lançamento contábil.".into(),
            );
        }
        let (le, lr) = (self.livres_ext(), self.livres_raz());
        if ext.iter().any(|i| !le.contains(i)) || raz.iter().any(|j| !lr.contains(j)) {
            return Err("Algum dos marcados já está conciliado.".into());
        }
        let (se, sr) = (self.soma_ext(ext), self.soma_raz(raz));
        if (se - sr).abs() > TOL {
            return Err(format!(
                "As somas não batem: extrato {} e contábil {} (diferença {}).",
                super::brl(se),
                super::brl(sr),
                super::brl(sr - se)
            ));
        }
        let mut ext = ext.to_vec();
        let mut raz = raz.to_vec();
        ext.sort();
        raz.sort();
        self.pares.push(Par {
            ext,
            raz,
            auto: false,
        });
        Ok(())
    }

    pub fn desconciliar(&mut self, k: usize) {
        if k < self.pares.len() {
            self.pares.remove(k);
        }
    }

    /// Tira um lançamento da lista de gerados (volta a ficar sem par; o TXT não muda).
    pub fn desfazer_gerado(&mut self, i: usize) {
        self.gerados.retain(|&g| g != i);
    }

    /// Os pares e os gerados pelas chaves, para gravar.
    pub fn para_gravar(&self) -> Value {
        let (ce, cr) = (chaves(&self.ext), chaves(&self.raz));
        let pares: Vec<Value> = self
            .pares
            .iter()
            .map(|p| {
                json!({
                    "extrato": p.ext.iter().map(|&i| ce[i].clone()).collect::<Vec<_>>(),
                    "contabil": p.raz.iter().map(|&j| cr[j].clone()).collect::<Vec<_>>(),
                    "auto": p.auto,
                })
            })
            .collect();
        let gerados: Vec<String> = self.gerados.iter().map(|&i| ce[i].clone()).collect();
        json!({"pares": pares, "gerados": gerados})
    }

    /// Volta os pares gravados (os que ainda acham todos os lançamentos). Devolve quantos voltaram.
    pub fn restaurar(&mut self, v: &Value) -> usize {
        let (ce, cr) = (chaves(&self.ext), chaves(&self.raz));
        let pos =
            |cs: &[String], k: &Value| k.as_str().and_then(|k| cs.iter().position(|c| c == k));
        let (mut ue, mut ur) = self.usados();
        let mut n = 0;
        for p in v["pares"].as_array().into_iter().flatten() {
            let es: Option<Vec<usize>> = p["extrato"]
                .as_array()
                .map(|a| a.iter().map(|k| pos(&ce, k)).collect::<Option<Vec<_>>>())
                .unwrap_or(None);
            let rs: Option<Vec<usize>> = p["contabil"]
                .as_array()
                .map(|a| a.iter().map(|k| pos(&cr, k)).collect::<Option<Vec<_>>>())
                .unwrap_or(None);
            let (Some(es), Some(rs)) = (es, rs) else {
                continue;
            };
            if es.is_empty()
                || rs.is_empty()
                || es.iter().any(|i| ue.contains(i))
                || rs.iter().any(|j| ur.contains(j))
            {
                continue;
            }
            ue.extend(&es);
            ur.extend(&rs);
            self.pares.push(Par {
                ext: es,
                raz: rs,
                auto: p["auto"].as_bool().unwrap_or(false),
            });
            n += 1;
        }
        for k in v["gerados"].as_array().into_iter().flatten() {
            if let Some(i) = pos(&ce, k) {
                if !ue.contains(&i) {
                    ue.insert(i);
                    self.gerados.push(i);
                }
            }
        }
        n
    }
}

/// A chave do período gravado: "empresa|conta|AAAA-MM-DD|AAAA-MM-DD".
pub fn chave_gravada(empresa: &str, conta: &str, ini: NaiveDate, fim: NaiveDate) -> String {
    format!("{}|{}|{ini}|{fim}", norm(empresa), norm(conta))
}

/// Lê o `conciliacao_pares.json` (vazio se não existir ou estiver quebrado).
pub fn ler_gravados(arq: &Path) -> Value {
    std::fs::read_to_string(arq)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

/// Grava os pares de um período no `conciliacao_pares.json` (os outros períodos ficam). Arquivo ilegível: erro.
pub fn gravar(arq: &Path, chave: &str, p: &Pareamento) -> Result<(), String> {
    // ilegível é erro: gravar por cima apagaria os pares dos outros períodos e empresas
    let mut tudo = crate::comum::historico_para_gravar(arq)?;
    let obj: &mut Map<String, Value> = tudo.as_object_mut().expect("objeto");
    obj.insert(chave.to_string(), p.para_gravar());
    let texto = serde_json::to_string_pretty(&tudo).map_err(|e| e.to_string())?;
    nucleo::arquivo::gravar(arq, texto).map_err(|e| format!("{}: {e}", arq.display()))
}

// ---------------------------------------------------------------- gerar lançamentos

/// Um lançamento que sobrou do extrato, pronto para o TXT (a conta e o histórico a pessoa pode mudar).
#[derive(Debug, Clone, PartialEq)]
pub struct Gerar {
    /// índice em [`Pareamento::ext`]
    pub ext: usize,
    pub data: NaiveDate,
    pub valor: f64,
    /// contrapartida (a conta do banco é a do cadastro)
    pub conta: String,
    pub historico: String,
    /// de onde veio a conta ("regra do cadastro: ...", vazio = digitar)
    pub origem: String,
}

/// O texto do TXT: maiúsculas sem acento, sem ";" e sem quebra (o `norm` da Importação de Extrato).
pub fn texto_txt(h: &str) -> String {
    crate::importacao_extrato::norm(h)
}

/// A linha do TXT do Domínio: `dd/mm/aaaa;deb;;cred;;valor;hist;empresa`. Entrada: débito no banco.
pub fn linha_txt(g: &Gerar, conta_banco: &str, empresa: &str) -> String {
    let contra = g.conta.trim();
    let (deb, cred) = if g.valor > 0.0 {
        (conta_banco, contra)
    } else {
        (contra, conta_banco)
    };
    format!(
        "{};{};;{};;{};{};{}",
        g.data.format("%d/%m/%Y"),
        deb,
        cred,
        crate::comum::num_txt(g.valor.abs()),
        texto_txt(&g.historico),
        empresa
    )
}

/// O que impede gravar (vazio = pode).
pub fn conferir(gs: &[Gerar], conta_banco: &str, empresa: &str) -> Vec<String> {
    let mut v = Vec::new();
    if gs.is_empty() {
        v.push("Nenhum lançamento do extrato sem par no período.".into());
    }
    if so_digitos(conta_banco).is_empty() {
        v.push("Falta a conta contábil do banco (\"contabil\" no bancos.json).".into());
    }
    if so_digitos(empresa).is_empty() {
        v.push("Falta o código da empresa no Domínio (codigo_dominio no empresa.json).".into());
    }
    let sem: Vec<String> = gs
        .iter()
        .filter(|g| so_digitos(&g.conta).is_empty() || g.conta.trim() != so_digitos(&g.conta))
        .map(|g| format!("{} {}", g.data.format("%d/%m"), super::brl(g.valor)))
        .collect();
    if !sem.is_empty() {
        v.push(format!(
            "{} lançamento(s) sem conta (só números): {}.",
            sem.len(),
            sem.join(", ")
        ));
    }
    if let Some(g) = gs.iter().find(|g| {
        g.conta.trim().trim_start_matches('0') == conta_banco.trim().trim_start_matches('0')
    }) {
        v.push(format!(
            "{} {}: a contrapartida é a própria conta do banco.",
            g.data.format("%d/%m"),
            super::brl(g.valor)
        ));
    }
    v
}

/// O código da empresa no Domínio (`codigo_dominio` do `empresa.json`), pela empresa pedida pela Central.
pub fn codigo_da_empresa(base: &Path, pedida: &str) -> String {
    let Some(raiz) = base.ancestors().find(|p| nucleo::raiz::e_raiz(p)) else {
        return String::new();
    };
    let cad = nucleo::cadastro::Cadastro::da_raiz(raiz);
    let (todas, _) = cad.empresas();
    nucleo::cadastro::achar(&todas, pedida)
        .map(|e| nucleo::py::texto_ou_vazio(e.dados.get("codigo_dominio")))
        .unwrap_or_default()
}

/// Nome do TXT, o mesmo da Importação de Extrato: "202 - Pagamentos e Recebimentos - SICOOB - 202609.txt".
pub fn nome_txt(empresa: &str, banco: &str, d: NaiveDate) -> String {
    let b: String = texto_txt(banco)
        .chars()
        .filter(|c| !"\\/:*?\"<>|".contains(*c))
        .collect();
    format!(
        "{} - Pagamentos e Recebimentos - {} - {}.txt",
        empresa,
        b.trim(),
        d.format("%Y%m")
    )
}

/// A pasta do TXT: `{pasta da empresa}\AAAA\MM-AAAA\IMPORTAÇÃO` ou a do cadastro (a da Importação de Extrato).
pub fn pasta_txt(pasta_empresa: &str, d: NaiveDate, sub: &str) -> String {
    crate::importacao_extrato::subpasta(pasta_empresa, &d.format("%m/%Y").to_string(), sub)
}

/// Acrescenta as linhas no TXT (cria se não existir; linha que já está no arquivo não entra de novo). Grava como
/// a Importação de Extrato: ANSI, CRLF, sem quebra no fim. Devolve (novas, repetidas).
pub fn acrescentar_txt(arq: &str, linhas: &[String]) -> Result<(usize, usize), String> {
    let antes: Vec<String> = match std::fs::read(arq) {
        Ok(b) => b
            .iter()
            .map(|&c| c as char)
            .collect::<String>()
            .split("\r\n")
            .flat_map(|l| l.split('\n'))
            .map(|l| l.trim_end_matches('\r').to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("{arq}: {e}")),
    };
    let ja: HashSet<&str> = antes.iter().map(String::as_str).collect();
    let novas: Vec<&String> = linhas.iter().filter(|l| !ja.contains(l.as_str())).collect();
    let repetidas = linhas.len() - novas.len();
    if novas.is_empty() {
        return Ok((0, repetidas));
    }
    let mut todas: Vec<&str> = antes.iter().map(String::as_str).collect();
    todas.extend(novas.iter().map(|l| l.as_str()));
    if let Some(pai) = Path::new(arq).parent() {
        std::fs::create_dir_all(pai).map_err(|e| format!("{}: {e}", pai.display()))?;
    }
    let bytes: Vec<u8> = todas
        .join("\r\n")
        .chars()
        .map(|c| if (c as u32) < 256 { c as u8 } else { b'?' })
        .collect();
    nucleo::arquivo::gravar(arq, bytes).map_err(|e| format!("{arq}: {e}"))?;
    Ok((novas.len(), repetidas))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn d(dia: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, dia).unwrap()
    }

    fn m(dia: u32, valor: f64, hist: &str, doc: &str) -> Mov {
        Mov {
            data: d(dia),
            valor,
            historico: hist.into(),
            doc: doc.into(),
            saldo: None,
            cpart: String::new(),
        }
    }

    fn exemplo() -> Pareamento {
        let ext = vec![
            m(1, -150.0, "PIX ENVIADO ARCOS", "123456"),
            m(2, 1000.0, "TED RECEBIDA CLIENTE X", ""),
            m(3, -50.0, "TARIFA PACOTE", ""),
            m(3, -50.0, "TARIFA PACOTE", ""),
            m(5, -300.0, "PAGTO BOLETO", "778899"),
            m(30, -9.9, "IOF", ""),
        ];
        let raz = vec![
            m(1, -150.0, "PAGTO ARCOS S/A NF 123456", "10"),
            m(4, 1000.0, "RECEBIMENTO CLIENTE X", "11"),
            m(3, -50.0, "TARIFAS BANCARIAS", "12"),
            m(5, -100.0, "PAGTO FORNECEDOR Y NF 1", "13"),
            m(5, -200.0, "PAGTO FORNECEDOR Y NF 2", "13"),
        ];
        let mut ext = ext;
        let mut fora = m(1, 5.0, "FORA", "");
        fora.data = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        ext.push(fora);
        Pareamento::novo(&ext, &raz, d(1), d(30))
    }

    #[test]
    fn periodo_corta_os_lados() {
        let p = exemplo();
        assert_eq!(p.ext.len(), 6);
        assert_eq!(p.raz.len(), 5);
    }

    #[test]
    fn automatica_pelos_criterios() {
        let mut p = exemplo();
        // data + valor + tipo: só o PIX (01) e uma tarifa (03)
        assert_eq!(p.automatica(&Criterios::default()), 2);
        assert_eq!(p.pares[0].ext, vec![0]);
        assert_eq!(p.pares[0].raz, vec![0]);
        assert_eq!(p.pares[1].ext, vec![2]);
        assert_eq!(p.livres_ext(), vec![1, 3, 4, 5]);
        // sem a data: a TED de 02 casa com o recebimento de 04
        let c = Criterios {
            data: false,
            ..Criterios::default()
        };
        assert_eq!(p.automatica(&c), 1);
        assert_eq!(p.pares[2].ext, vec![1]);
        assert_eq!(p.pares[2].raz, vec![1]);
        // nenhum critério: nada
        let nada = Criterios {
            data: false,
            valor: false,
            historico: false,
            tipo: false,
            documento: false,
        };
        assert_eq!(p.automatica(&nada), 0);
    }

    #[test]
    fn documento_e_historico() {
        let p = exemplo();
        assert!(documento_no_historico("0123456", &p.raz[0]));
        assert!(!documento_no_historico("12", &p.raz[0]));
        assert!(historico_parecido(
            "TED RECEBIDA CLIENTE X",
            "RECEBIMENTO CLIENTE X"
        ));
        assert!(!historico_parecido(
            "TARIFA PACOTE",
            "PAGTO ARCOS S/A NF 123456"
        ));
        let c = Criterios {
            data: false,
            valor: true,
            historico: false,
            tipo: false,
            documento: true,
        };
        assert!(combina(&p.ext[0], &p.raz[0], &c));
        assert!(!combina(&p.ext[2], &p.raz[2], &c));
    }

    #[test]
    fn manual_soma_e_desconciliar() {
        let mut p = exemplo();
        // o boleto de 300 pagou as duas NFs
        assert!(p.manual(&[4], &[3]).unwrap_err().contains("não batem"));
        p.manual(&[4], &[4, 3]).unwrap();
        assert_eq!(p.pares[0].raz, vec![3, 4]);
        assert!(!p.pares[0].auto);
        assert!(p.manual(&[4], &[0]).unwrap_err().contains("já está"));
        assert!(p.manual(&[], &[0]).is_err());
        p.desconciliar(0);
        assert!(p.pares.is_empty());
        assert_eq!(p.livres_raz().len(), 5);
    }

    #[test]
    fn gravar_e_restaurar() {
        let mut p = exemplo();
        p.automatica(&Criterios::default());
        p.manual(&[4], &[3, 4]).unwrap();
        p.gerados.push(5);
        let v = p.para_gravar();
        // a 2ª tarifa igual tem outra chave (ocorrência)
        let mut q = exemplo();
        assert_eq!(q.restaurar(&v), 3);
        assert_eq!(q.pares, p.pares);
        assert_eq!(q.gerados, vec![5]);
        assert_eq!(q.livres_ext(), vec![1, 3]);
        // arquivo
        let dir = std::env::temp_dir().join(format!("pares_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let arq = dir.join(ARQUIVO);
        let k = chave_gravada("Cd Produtos", "13 - SICOOB", d(1), d(30));
        gravar(&arq, &k, &p).unwrap();
        gravar(&arq, "outra", &Pareamento::default()).unwrap();
        let lido = ler_gravados(&arq);
        assert_eq!(lido[&k], v);
        assert!(lido.get("outra").is_some());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn linhas_do_txt() {
        let saida = Gerar {
            ext: 5,
            data: d(30),
            valor: -9.9,
            conta: "512".into(),
            historico: "IOF s/ operação; conta".into(),
            origem: String::new(),
        };
        assert_eq!(
            linha_txt(&saida, "13", "202"),
            "30/09/2026;512;;13;;9,90;IOF S/ OPERACAO CONTA;202"
        );
        let entrada = Gerar {
            valor: 1000.0,
            conta: "301".into(),
            historico: "Rendimento".into(),
            ..saida.clone()
        };
        assert_eq!(
            linha_txt(&entrada, "13", "202"),
            "30/09/2026;13;;301;;1000,00;RENDIMENTO;202"
        );
        assert!(conferir(std::slice::from_ref(&saida), "13", "202").is_empty());
        let sem = Gerar {
            conta: "".into(),
            ..saida.clone()
        };
        assert_eq!(conferir(&[sem], "13", "202").len(), 1);
        let banco = Gerar {
            conta: "013".into(),
            ..saida.clone()
        };
        assert!(conferir(&[banco], "13", "202")[0].contains("própria conta"));
        assert_eq!(conferir(&[], "", "").len(), 3);
        assert_eq!(
            nome_txt("202", "Itaú", d(30)),
            "202 - Pagamentos e Recebimentos - ITAU - 202609.txt"
        );
    }

    #[test]
    fn acrescenta_sem_repetir() {
        let dir = std::env::temp_dir().join(format!("txt_pares_{}", std::process::id()));
        let arq = dir
            .join("IMPORTAÇÃO")
            .join("202 - x.txt")
            .display()
            .to_string();
        let a = vec!["01/09/2026;13;;301;;1,00;A;202".to_string()];
        assert_eq!(acrescentar_txt(&arq, &a).unwrap(), (1, 0));
        let b = vec![a[0].clone(), "02/09/2026;512;;13;;2,00;B;202".to_string()];
        assert_eq!(acrescentar_txt(&arq, &b).unwrap(), (1, 1));
        assert_eq!(
            std::fs::read_to_string(&arq).unwrap(),
            format!("{}\r\n{}", b[0], b[1])
        );
        assert_eq!(acrescentar_txt(&arq, &b).unwrap(), (0, 2));
        std::fs::remove_dir_all(dir).ok();
    }
}
