//! Cópia de segurança dos dados da Central: um `.zip` com o cadastro das empresas, os históricos, o fechamento, as
//! decisões dos apontamentos e a calibração do robô. Fica em `copias`, ao lado da pasta dos dados, e também numa segunda
//! pasta, se o escritório escolher uma (rede, pendrive).
//!
//! O que vem com o programa (`cadastro/geral` e o `_modelo`) não entra: restaurar não traz regra geral velha de volta.
//! Restaurar troca os arquivos que estão na cópia e não apaga nenhum outro.

use crate::arquivo;
use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use serde_json::{json, Value};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Quantas cópias automáticas ficam guardadas em cada pasta (as feitas pelo botão não são apagadas).
pub const GUARDAR: usize = 30;

/// Onde está a segunda pasta e como foi a última cópia nela. Não entra na cópia: é deste computador.
const AJUSTES: &str = "copia.json";
const PASTA: &str = "copias";
/// Pastas do repositório, para quem roda a Central de dentro dele.
const FORA: [&str; 4] = ["nativo", "docs", "nfse-nacional", PASTA];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Automatica,
    Manual,
    /// feita sozinha antes de restaurar outra
    AntesDeRestaurar,
}

impl Tipo {
    const TODOS: [Self; 3] = [Self::Automatica, Self::Manual, Self::AntesDeRestaurar];

    fn sufixo(self) -> &'static str {
        match self {
            Self::Automatica => "",
            Self::Manual => "_manual",
            Self::AntesDeRestaurar => "_antes-de-restaurar",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copia {
    pub arquivo: PathBuf,
    pub quando: NaiveDateTime,
    pub tipo: Tipo,
    pub bytes: u64,
}

/// A pasta das cópias neste computador: ao lado de `dados`, para não ir junto se ela for apagada.
pub fn pasta_local(base: &Path) -> PathBuf {
    match base.parent() {
        Some(pai) if base.file_name().is_some_and(|n| n == "dados") => pai.join(PASTA),
        _ => base.join(PASTA),
    }
}

/// Dentro da segunda pasta, uma pasta por computador: dois podem usar a mesma pasta da rede.
pub fn pasta_do_computador(segunda: &Path) -> PathBuf {
    let pc = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "computador".into());
    segunda.join(format!("Cópias da Central - {pc}"))
}

/// O arquivo (caminho a partir da pasta dos dados, com `/`) entra na cópia?
fn no_escopo(rel: &str) -> bool {
    let p: Vec<&str> = rel.split('/').collect();
    let json = rel.ends_with(".json");
    if rel.ends_with(".tmp")
        || p.iter()
            .any(|x| x.is_empty() || x.starts_with('.') || x.contains([':', '\\']))
    {
        return false;
    }
    match p.as_slice() {
        [_] => json && rel != AJUSTES,
        ["cadastro", "empresas", empresa, _, ..] => !empresa.starts_with('_'),
        ["cadastro", ..] => false,
        [primeira, ..] if FORA.contains(primeira) => false,
        [_, _] | [_, _, _] if json => true,
        [_, "alvos", _] | [_, _, "alvos", _] => true,
        _ => false,
    }
}

/// Os arquivos que entram na cópia, em ordem.
fn arquivos(base: &Path) -> io::Result<Vec<String>> {
    fn andar(pasta: &Path, rel: &str, nivel: usize, saida: &mut Vec<String>) -> io::Result<()> {
        for item in fs::read_dir(pasta)? {
            let item = item?;
            let nome = item.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() {
                nome.clone()
            } else {
                format!("{rel}/{nome}")
            };
            let tipo = item.file_type()?;
            if tipo.is_dir() {
                let fora = nome.starts_with('.') || (nivel == 0 && FORA.contains(&nome.as_str()));
                // fora do cadastro, nada do que interessa fica a mais de 3 pastas
                if !fora && (nivel < 3 || r.starts_with("cadastro/empresas/")) {
                    andar(&item.path(), &r, nivel + 1, saida)?;
                }
            } else if tipo.is_file() && no_escopo(&r) {
                saida.push(r);
            }
        }
        Ok(())
    }
    let mut v = Vec::new();
    andar(base, "", 0, &mut v)?;
    v.sort();
    Ok(v)
}

fn da_empresa(rel: &str) -> bool {
    rel.starts_with("cadastro/empresas/") && rel.ends_with("/empresa.json")
}

fn compactar(itens: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let erro = |e: &dyn std::fmt::Display| format!("Não consegui montar a cópia: {e}");
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let op = zip::write::SimpleFileOptions::default();
    for (rel, bytes) in itens {
        z.start_file(rel.as_str(), op).map_err(|e| erro(&e))?;
        z.write_all(bytes).map_err(|e| erro(&e))?;
    }
    Ok(z.finish().map_err(|e| erro(&e))?.into_inner())
}

/// Faz uma cópia em `pasta`. Só devolve `Ok` depois de ler de volta o arquivo gravado e conferir tudo o que há nele.
pub fn fazer(
    base: &Path,
    pasta: &Path,
    tipo: Tipo,
    quando: NaiveDateTime,
) -> Result<Copia, String> {
    let lista = arquivos(base).map_err(|e| format!("{}: {e}", base.display()))?;
    if !lista.iter().any(|a| da_empresa(a)) {
        return Err("Não há empresas na pasta dos dados: a cópia não foi feita.".into());
    }
    let mut itens = Vec::with_capacity(lista.len());
    for rel in lista {
        let bytes =
            fs::read(base.join(&rel)).map_err(|e| format!("Não consegui ler {rel}: {e}"))?;
        itens.push((rel, bytes));
    }
    let zip = compactar(&itens)?;
    fs::create_dir_all(pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
    let mut quando = quando;
    let destino = loop {
        let d = pasta.join(format!(
            "central_{}{}.zip",
            quando.format("%Y-%m-%d_%H-%M-%S"),
            tipo.sufixo()
        ));
        if !d.exists() {
            break d;
        }
        quando += TimeDelta::seconds(1);
    };
    arquivo::gravar(&destino, &zip).map_err(|e| format!("{}: {e}", destino.display()))?;
    if abrir(&destino)? != itens {
        let _ = fs::remove_file(&destino);
        return Err("A cópia não conferiu com os dados e foi descartada. Tente de novo.".into());
    }
    Ok(Copia {
        arquivo: destino,
        quando,
        tipo,
        bytes: zip.len() as u64,
    })
}

/// Repete uma cópia já feita na segunda pasta, que precisa existir (pendrive no lugar, rede ligada).
pub fn repetir(copia: &Copia, segunda: &Path) -> Result<(), String> {
    if !segunda.is_dir() {
        return Err(format!("Não achei a pasta {}", segunda.display()));
    }
    let pasta = pasta_do_computador(segunda);
    let erro = |e: io::Error| format!("{}: {e}", pasta.display());
    fs::create_dir_all(&pasta).map_err(erro)?;
    let bytes = fs::read(&copia.arquivo).map_err(erro)?;
    let destino = pasta.join(copia.arquivo.file_name().unwrap_or_default());
    arquivo::gravar(&destino, &bytes).map_err(erro)?;
    if fs::read(&destino).map_err(erro)? != bytes {
        return Err(format!("A cópia em {} não conferiu.", pasta.display()));
    }
    limpar(&pasta);
    Ok(())
}

/// As cópias de uma pasta, da mais nova para a mais velha.
pub fn listar(pasta: &Path) -> Vec<Copia> {
    let Ok(itens) = fs::read_dir(pasta) else {
        return Vec::new();
    };
    let mut v: Vec<Copia> = itens
        .flatten()
        .filter_map(|i| {
            let (quando, tipo) = do_nome(&i.file_name().to_string_lossy())?;
            Some(Copia {
                arquivo: i.path(),
                quando,
                tipo,
                bytes: i.metadata().ok()?.len(),
            })
        })
        .collect();
    v.sort_by_key(|c| std::cmp::Reverse(c.quando));
    v
}

fn do_nome(nome: &str) -> Option<(NaiveDateTime, Tipo)> {
    let meio = nome.strip_prefix("central_")?.strip_suffix(".zip")?;
    let (data, sufixo) = (meio.get(..19)?, meio.get(19..)?);
    let tipo = Tipo::TODOS.into_iter().find(|t| t.sufixo() == sufixo)?;
    let quando = NaiveDateTime::parse_from_str(data, "%Y-%m-%d_%H-%M-%S").ok()?;
    Some((quando, tipo))
}

/// Falta a cópia de hoje? A de antes de restaurar não conta.
pub fn falta_hoje(pasta: &Path, hoje: NaiveDate) -> bool {
    !listar(pasta)
        .iter()
        .any(|c| c.quando.date() == hoje && c.tipo != Tipo::AntesDeRestaurar)
}

/// Apaga as automáticas além das [`GUARDAR`] mais novas. Só mexe em arquivo com o nome das cópias da Central.
pub fn limpar(pasta: &Path) {
    let velhas = listar(pasta)
        .into_iter()
        .filter(|c| c.tipo == Tipo::Automatica)
        .skip(GUARDAR);
    for c in velhas {
        let _ = fs::remove_file(c.arquivo);
    }
}

/// O que há numa cópia, conferido: (caminho, conteúdo), só o que a Central copia.
pub fn abrir(arq: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let ruim = |e: &dyn std::fmt::Display| {
        format!("Este arquivo não é uma cópia inteira da Central ({e}).")
    };
    let f = fs::File::open(arq).map_err(|e| format!("{}: {e}", arq.display()))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| ruim(&e))?;
    let mut itens = Vec::new();
    for i in 0..z.len() {
        let mut item = z.by_index(i).map_err(|e| ruim(&e))?;
        let rel = item.name().map_err(|e| ruim(&e))?.replace('\\', "/");
        if item.is_dir() || !no_escopo(&rel) {
            continue;
        }
        let mut bytes = Vec::new();
        item.read_to_end(&mut bytes).map_err(|e| ruim(&e))?;
        itens.push((rel, bytes));
    }
    if !itens.iter().any(|(r, _)| da_empresa(r)) {
        return Err(ruim(&"não tem empresas"));
    }
    itens.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(itens)
}

/// Põe os arquivos da cópia no lugar. Se um não puder ser gravado, os já trocados voltam ao que eram. Devolve quantos
/// mudaram.
pub fn restaurar(base: &Path, itens: &[(String, Vec<u8>)]) -> Result<usize, String> {
    let mut trocados: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    for (rel, bytes) in itens {
        let destino = base.join(rel);
        let r = ler_se_houver(&destino).and_then(|antes| {
            if antes.as_deref() == Some(bytes) {
                return Ok(());
            }
            if let Some(pasta) = destino.parent() {
                fs::create_dir_all(pasta)?;
            }
            arquivo::gravar(&destino, bytes)?;
            trocados.push((destino.clone(), antes));
            Ok(())
        });
        if let Err(e) = r {
            let presos: Vec<String> = trocados
                .iter()
                .rev()
                .filter(|(arq, antes)| {
                    match antes {
                        Some(b) => arquivo::gravar(arq, b),
                        None => fs::remove_file(arq),
                    }
                    .is_err()
                })
                .map(|(arq, _)| arq.display().to_string())
                .collect();
            return Err(if presos.is_empty() {
                format!("Não consegui gravar {rel}: {e}\nNada mudou nos dados.")
            } else {
                format!(
                    "Não consegui gravar {rel}: {e}\nEstes arquivos ficaram com o conteúdo da cópia:\n{}",
                    presos.join("\n")
                )
            });
        }
    }
    Ok(trocados.len())
}

fn ler_se_houver(arq: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(arq) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A segunda pasta e como foi a última cópia nela.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Segunda {
    pub pasta: Option<String>,
    pub ultima: Option<NaiveDateTime>,
    pub erro: Option<String>,
}

const DATA: &str = "%Y-%m-%dT%H:%M:%S";

impl Segunda {
    pub fn ler(base: &Path) -> Self {
        let v = crate::json::ler(&base.join(AJUSTES)).unwrap_or(Value::Null);
        let t = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        Self {
            pasta: t("pasta").filter(|p| !p.is_empty()),
            ultima: t("ultima").and_then(|d| NaiveDateTime::parse_from_str(&d, DATA).ok()),
            erro: t("erro"),
        }
    }

    pub fn gravar(&self, base: &Path) -> io::Result<()> {
        let v = json!({
            "pasta": self.pasta,
            "ultima": self.ultima.map(|d| d.format(DATA).to_string()),
            "erro": self.erro,
        });
        crate::json::gravar(&base.join(AJUSTES), &v)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Uma pasta de dados fictícia, em `<temp>/<nome>/dados`.
    fn dados(nome: &str) -> PathBuf {
        let raiz =
            std::env::temp_dir().join(format!("central_copia_{nome}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let base = raiz.join("dados");
        for (rel, t) in [
            ("central.json", "{}"),
            ("apontamentos.json", "{\"a\": 1}"),
            ("copia.json", "{}"),
            ("central.json.1-0.tmp", "x"),
            ("cadastro/geral/efd_icms.json", "geral"),
            ("cadastro/empresas/_modelo/empresa.json", "modelo"),
            ("cadastro/empresas/tecmobil/empresa.json", "Tecmobil"),
            ("fechamento/11-2026.json", "mes"),
            ("Efd Icms/efd_icms_historico.json", "hist"),
            ("Revisão/Folha/folha_historico.json", "folha"),
            ("Folha/alvos/botão.png", "png"),
            ("Folha/nota.pdf", "pdf"),
            ("nativo/target/x.json", "x"),
        ] {
            let a = base.join(rel);
            fs::create_dir_all(a.parent().unwrap()).unwrap();
            fs::write(a, t).unwrap();
        }
        base
    }

    fn dia(d: u32, seg: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, d)
            .unwrap()
            .and_hms_opt(10, 0, seg)
            .unwrap()
    }

    fn ler(base: &Path, rel: &str) -> String {
        fs::read_to_string(base.join(rel)).unwrap()
    }

    #[test]
    fn copia_so_os_dados() {
        let base = dados("escopo");
        let c = fazer(&base, &pasta_local(&base), Tipo::Manual, dia(28, 0)).unwrap();
        let nomes: Vec<String> = abrir(&c.arquivo)
            .unwrap()
            .into_iter()
            .map(|i| i.0)
            .collect();
        assert_eq!(
            nomes,
            [
                "Efd Icms/efd_icms_historico.json",
                "Folha/alvos/botão.png",
                "Revisão/Folha/folha_historico.json",
                "apontamentos.json",
                "cadastro/empresas/tecmobil/empresa.json",
                "central.json",
                "fechamento/11-2026.json",
            ]
        );
        assert_eq!(
            c.arquivo.parent().unwrap(),
            base.parent().unwrap().join("copias")
        );
        assert_eq!(listar(&pasta_local(&base)), [c]);
    }

    #[test]
    fn nome_perigoso_fica_de_fora() {
        for rel in [
            "../fora.json",
            "cadastro/empresas/../../../fora.json",
            "/etc/x.json",
            "C:/x.json",
            "cadastro/geral/efd_icms.json",
            "Folha/programa.exe",
        ] {
            assert!(!no_escopo(rel), "{rel}");
        }
    }

    #[test]
    fn restaurar_volta_o_que_estava_e_nao_apaga_o_resto() {
        let base = dados("restaurar");
        let c = fazer(&base, &pasta_local(&base), Tipo::Automatica, dia(28, 0)).unwrap();
        fs::write(base.join("central.json"), "mudou").unwrap();
        fs::remove_file(base.join("cadastro/empresas/tecmobil/empresa.json")).unwrap();
        fs::write(base.join("cadastro/geral/efd_icms.json"), "geral nova").unwrap();
        fs::write(base.join("fechamento/12-2026.json"), "novo").unwrap();
        assert_eq!(restaurar(&base, &abrir(&c.arquivo).unwrap()), Ok(2));
        assert_eq!(ler(&base, "central.json"), "{}");
        assert_eq!(
            ler(&base, "cadastro/empresas/tecmobil/empresa.json"),
            "Tecmobil"
        );
        assert_eq!(ler(&base, "cadastro/geral/efd_icms.json"), "geral nova");
        assert_eq!(ler(&base, "fechamento/12-2026.json"), "novo");
    }

    #[test]
    fn erro_no_meio_devolve_o_que_ja_trocou() {
        let base = dados("meio");
        let mut itens = vec![
            ("apontamentos.json".to_string(), b"da copia".to_vec()),
            ("novo.json".to_string(), b"da copia".to_vec()),
        ];
        // uma pasta no lugar do arquivo: não dá para gravar
        fs::create_dir_all(base.join("preso.json")).unwrap();
        itens.push(("preso.json".into(), b"da copia".to_vec()));
        let e = restaurar(&base, &itens).unwrap_err();
        assert!(e.contains("Nada mudou"), "{e}");
        assert_eq!(ler(&base, "apontamentos.json"), "{\"a\": 1}");
        assert!(!base.join("novo.json").exists());
    }

    #[test]
    fn copia_estragada_nao_abre() {
        let base = dados("estragada");
        let c = fazer(&base, &pasta_local(&base), Tipo::Manual, dia(28, 0)).unwrap();
        let b = fs::read(&c.arquivo).unwrap();
        fs::write(&c.arquivo, &b[..b.len() / 2]).unwrap();
        assert!(abrir(&c.arquivo).is_err());
        // um byte trocado dentro do primeiro arquivo
        let mut b2 = b;
        b2[70] ^= 0xff;
        fs::write(&c.arquivo, &b2).unwrap();
        assert!(abrir(&c.arquivo).is_err());
    }

    #[test]
    fn guarda_as_30_automaticas_mais_novas_e_todas_as_outras() {
        let base = dados("limpar");
        let p = pasta_local(&base);
        assert!(falta_hoje(&p, dia(28, 0).date()));
        fazer(&base, &p, Tipo::Manual, dia(1, 0)).unwrap();
        for i in 0..32 {
            fazer(&base, &p, Tipo::Automatica, dia(2, i)).unwrap();
        }
        fs::write(p.join("minhas notas.zip"), "x").unwrap();
        limpar(&p);
        let l = listar(&p);
        assert_eq!(l.len(), GUARDAR + 1);
        assert_eq!(l[0].quando, dia(2, 31));
        assert_eq!(l.last().unwrap().tipo, Tipo::Manual);
        assert!(p.join("minhas notas.zip").exists());
        assert!(!falta_hoje(&p, dia(2, 0).date()));
    }

    #[test]
    fn segunda_pasta() {
        let base = dados("segunda");
        let c = fazer(&base, &pasta_local(&base), Tipo::Manual, dia(28, 0)).unwrap();
        let rede = base.parent().unwrap().join("rede");
        assert!(repetir(&c, &rede)
            .unwrap_err()
            .contains("Não achei a pasta"));
        fs::create_dir(&rede).unwrap();
        repetir(&c, &rede).unwrap();
        assert_eq!(listar(&pasta_do_computador(&rede)).len(), 1);
        let s = Segunda {
            pasta: Some(rede.display().to_string()),
            ultima: Some(dia(28, 0)),
            erro: None,
        };
        s.gravar(&base).unwrap();
        assert_eq!(Segunda::ler(&base), s);
    }
}
