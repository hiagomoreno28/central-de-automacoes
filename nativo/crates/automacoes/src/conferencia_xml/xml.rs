//! Leitura dos XMLs da pasta: NF-e (modelo 55) e NFC-e (65) com ou sem o protocolo (`nfeProc`/`NFe`), o resumo
//! que vem da distribuição (`resNFe`), os eventos de cancelamento (`procEventoNFe`/`evento`/`resEvento`, tipos
//! 110111 e 110112) e os `.zip` com XMLs dentro. O que não é nenhum desses (NFS-e, CT-e, XML de outro sistema)
//! volta como `Outro` com o motivo, para a tela mostrar o arquivo como ignorado.

use chrono::NaiveDate;
use roxmltree::{Document, Node};
use std::io::Read;
use std::path::Path;

/// Situação da nota no XML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SitXml {
    Autorizada,
    Cancelada,
    Denegada,
    /// NF-e sem o `protNFe` (só assinada): conta como autorizada, com aviso no arquivo
    SemProtocolo,
}

impl SitXml {
    pub fn texto(self) -> &'static str {
        match self {
            SitXml::Autorizada => "autorizada",
            SitXml::Cancelada => "cancelada",
            SitXml::Denegada => "denegada",
            SitXml::SemProtocolo => "sem protocolo",
        }
    }
    /// Autorizada ou sem protocolo: a nota vale e tem de estar escriturada.
    pub fn vale(self) -> bool {
        matches!(self, SitXml::Autorizada | SitXml::SemProtocolo)
    }
}

/// Uma nota lida do XML (NF-e, NFC-e ou o resumo `resNFe`).
#[derive(Debug, Clone, PartialEq)]
pub struct NotaXml {
    /// chave de acesso (44 dígitos)
    pub chave: String,
    pub modelo: u32,
    pub serie: u32,
    pub numero: u64,
    pub emit_cnpj: String,
    pub emit_nome: String,
    /// CNPJ ou CPF do destinatário (vazio na NFC-e sem CPF)
    pub dest_doc: String,
    pub dest_nome: String,
    pub data: Option<NaiveDate>,
    /// `tpNF`: 0 = entrada, 1 = saída (do ponto de vista do emitente)
    pub tp_nf: u32,
    /// `vNF` em centavos; `None` no cancelamento que veio sem a nota
    pub valor: Option<i64>,
    pub situacao: SitXml,
}

/// O que um XML é.
#[derive(Debug, Clone, PartialEq)]
pub enum Doc {
    Nota(NotaXml),
    /// evento de cancelamento homologado da nota com esta chave
    Cancelamento {
        chave: String,
        data: Option<NaiveDate>,
    },
    /// não é NF-e/NFC-e nem cancelamento: o motivo
    Outro(String),
}

/// Partes da chave de acesso: (CNPJ do emitente, modelo, série, número).
pub fn partes_da_chave(chave: &str) -> Option<(String, u32, u32, u64)> {
    if chave.len() != 44 || !chave.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((
        chave[6..20].to_string(),
        chave[20..22].parse().ok()?,
        chave[22..25].parse().ok()?,
        chave[25..34].parse().ok()?,
    ))
}

/// "1234.56" (formato do XML) -> 123456 centavos, sem passar por float.
pub fn centavos_xml(t: &str) -> Option<i64> {
    let t = t.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let (int, dec) = t.split_once('.').unwrap_or((t, ""));
    if int.is_empty() && dec.is_empty() {
        return None;
    }
    if !int.bytes().all(|b| b.is_ascii_digit()) || !dec.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut d: String = dec.chars().take(3).collect();
    while d.len() < 3 {
        d.push('0');
    }
    let mil: i64 = format!("{}{d}", if int.is_empty() { "0" } else { int })
        .parse()
        .ok()?;
    // terceira casa (o XML tem 2; por segurança) arredonda
    let c = (mil + 5) / 10;
    Some(if neg { -c } else { c })
}

/// "2026-11-05T10:00:00-03:00" ou "2026-11-05" -> data.
pub fn data_xml(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t.trim().get(..10)?, "%Y-%m-%d").ok()
}

/// Bytes do arquivo -> texto: UTF-8 (sem o BOM) ou, se não for, ISO-8859-1 (XML antigo de alguns sistemas).
pub fn texto_xml(bytes: &[u8]) -> String {
    let b = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(t) => t.to_string(),
        Err(_) => b.iter().map(|&c| c as char).collect(),
    }
}

fn filho<'a, 'i>(n: Node<'a, 'i>, nome: &str) -> Option<Node<'a, 'i>> {
    n.children()
        .find(|c| c.is_element() && c.tag_name().name() == nome)
}

fn desc<'a, 'i>(n: Node<'a, 'i>, nome: &str) -> Option<Node<'a, 'i>> {
    n.descendants()
        .find(|c| c.is_element() && c.tag_name().name() == nome)
}

fn texto_de(n: Option<Node>, nome: &str) -> String {
    n.and_then(|n| filho(n, nome))
        .and_then(|c| c.text())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn so_digitos(t: &str) -> String {
    t.chars().filter(char::is_ascii_digit).collect()
}

/// Situação pelo `cStat` do protocolo.
fn situacao_do_cstat(c: &str) -> Option<SitXml> {
    match c {
        "100" | "150" => Some(SitXml::Autorizada),
        "101" | "151" | "135" | "155" => Some(SitXml::Cancelada),
        "110" | "205" | "301" | "302" | "303" => Some(SitXml::Denegada),
        _ => None,
    }
}

/// Lê um XML (o texto inteiro).
pub fn ler_doc(texto: &str) -> Doc {
    let doc = match Document::parse(texto) {
        Ok(d) => d,
        Err(e) => return Doc::Outro(format!("XML com erro ({e})")),
    };
    let raiz = doc.root_element();
    if let Some(inf) = desc(raiz, "infNFe") {
        return nota(raiz, inf);
    }
    if let Some(res) = desc(raiz, "resNFe") {
        return resumo(res);
    }
    if let Some(ev) = desc(raiz, "infEvento").or_else(|| desc(raiz, "resEvento")) {
        return evento(raiz, ev);
    }
    let nome = raiz.tag_name().name();
    Doc::Outro(match nome {
        n if n.contains("CTe") || n.contains("cte") => "CT-e (não é NF-e)".to_string(),
        n if n.to_lowercase().contains("nfse")
            || n == "CompNfse"
            || n == "ConsultarNfseResposta" =>
        {
            "NFS-e (não é NF-e)".to_string()
        }
        n => format!("não é NF-e nem NFC-e (<{n}>)"),
    })
}

fn nota(raiz: Node, inf: Node) -> Doc {
    let id = inf.attribute("Id").unwrap_or("");
    let ide = filho(inf, "ide");
    let emit = filho(inf, "emit");
    let dest = filho(inf, "dest");
    let prot = desc(raiz, "infProt");
    let mut chave = so_digitos(id);
    if chave.len() != 44 {
        chave = so_digitos(&texto_de(prot, "chNFe"));
    }
    let Some((cnpj_chave, mod_chave, serie_chave, num_chave)) = partes_da_chave(&chave) else {
        return Doc::Outro("NF-e sem a chave de acesso".into());
    };
    let num = |k: &str, padrao: u64| texto_de(ide, k).parse::<u64>().unwrap_or(padrao);
    let modelo = num("mod", mod_chave as u64) as u32;
    if modelo != 55 && modelo != 65 {
        return Doc::Outro(format!("modelo {modelo} (não é NF-e nem NFC-e)"));
    }
    let data = data_xml(&texto_de(ide, "dhEmi")).or_else(|| data_xml(&texto_de(ide, "dEmi")));
    let tot = desc(inf, "ICMSTot");
    let mut emit_cnpj = so_digitos(&texto_de(emit, "CNPJ"));
    if emit_cnpj.is_empty() {
        emit_cnpj = so_digitos(&texto_de(emit, "CPF"));
    }
    if emit_cnpj.is_empty() {
        emit_cnpj = cnpj_chave;
    }
    let mut dest_doc = so_digitos(&texto_de(dest, "CNPJ"));
    if dest_doc.is_empty() {
        dest_doc = so_digitos(&texto_de(dest, "CPF"));
    }
    let situacao = if prot.is_some() {
        situacao_do_cstat(&texto_de(prot, "cStat")).unwrap_or(SitXml::SemProtocolo)
    } else {
        SitXml::SemProtocolo
    };
    Doc::Nota(NotaXml {
        chave,
        modelo,
        serie: num("serie", serie_chave as u64) as u32,
        numero: num("nNF", num_chave),
        emit_cnpj,
        emit_nome: texto_de(emit, "xNome"),
        dest_doc,
        dest_nome: texto_de(dest, "xNome"),
        data,
        tp_nf: num("tpNF", 1) as u32,
        valor: centavos_xml(&texto_de(tot, "vNF")),
        situacao,
    })
}

fn resumo(res: Node) -> Doc {
    let chave = so_digitos(&texto_de(Some(res), "chNFe"));
    let Some((cnpj_chave, modelo, serie, numero)) = partes_da_chave(&chave) else {
        return Doc::Outro("resumo de NF-e sem a chave".into());
    };
    let mut emit_cnpj = so_digitos(&texto_de(Some(res), "CNPJ"));
    if emit_cnpj.is_empty() {
        emit_cnpj = cnpj_chave;
    }
    let situacao = match texto_de(Some(res), "cSitNFe").as_str() {
        "2" => SitXml::Denegada,
        "3" => SitXml::Cancelada,
        _ => SitXml::Autorizada,
    };
    Doc::Nota(NotaXml {
        chave,
        modelo,
        serie,
        numero,
        emit_cnpj,
        emit_nome: texto_de(Some(res), "xNome"),
        dest_doc: String::new(),
        dest_nome: String::new(),
        data: data_xml(&texto_de(Some(res), "dhEmi")),
        tp_nf: texto_de(Some(res), "tpNF").parse().unwrap_or(1),
        valor: centavos_xml(&texto_de(Some(res), "vNF")),
        situacao,
    })
}

fn evento(raiz: Node, ev: Node) -> Doc {
    let tipo = texto_de(Some(ev), "tpEvento");
    if tipo != "110111" && tipo != "110112" {
        let nome = texto_de(Some(ev), "descEvento");
        let nome = if nome.is_empty() {
            texto_de(Some(ev), "xEvento")
        } else {
            nome
        };
        return Doc::Outro(format!("evento {tipo} {nome} (não é cancelamento)").replace("  ", " "));
    }
    // o retorno do evento (retEvento) diz se foi homologado; sem ele (resEvento, evento solto), vale
    if let Some(ret) = desc(raiz, "retEvento").and_then(|r| filho(r, "infEvento")) {
        let c = texto_de(Some(ret), "cStat");
        if !matches!(c.as_str(), "135" | "136" | "155") {
            return Doc::Outro(format!("cancelamento não homologado (cStat {c})"));
        }
    }
    let chave = so_digitos(&texto_de(Some(ev), "chNFe"));
    if partes_da_chave(&chave).is_none() {
        return Doc::Outro("cancelamento sem a chave da nota".into());
    }
    Doc::Cancelamento {
        chave,
        data: data_xml(&texto_de(Some(ev), "dhEvento")),
    }
}

/// Os XMLs de um arquivo: um `.xml` dá um; um `.zip` dá os `.xml` de dentro (nome dentro do zip, documento).
pub fn ler_arquivo(caminho: &Path) -> Result<Vec<(String, Doc)>, String> {
    let ext = caminho
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "xml" => {
            let b = std::fs::read(caminho).map_err(|e| e.to_string())?;
            Ok(vec![(String::new(), ler_doc(&texto_xml(&b)))])
        }
        "zip" => {
            let f = std::fs::File::open(caminho).map_err(|e| e.to_string())?;
            let mut z = zip::ZipArchive::new(f).map_err(|e| format!("zip com erro ({e})"))?;
            let mut v = Vec::new();
            for i in 0..z.len() {
                let mut item = z.by_index(i).map_err(|e| format!("zip com erro ({e})"))?;
                let nome = item.name().map(|n| n.to_string()).unwrap_or_default();
                if item.is_dir() || !nome.to_lowercase().ends_with(".xml") {
                    continue;
                }
                let mut b = Vec::new();
                item.read_to_end(&mut b)
                    .map_err(|e| format!("{nome}: {e}"))?;
                v.push((nome, ler_doc(&texto_xml(&b))));
            }
            Ok(v)
        }
        _ => Err("não é .xml nem .zip".into()),
    }
}
