//! Testes de paridade sem Python (etapa 7.2).
//!
//! Os testes de paridade comparavam o Rust com o código Python de verdade, por um script `.py` em cada teste.
//! Na parte 1 (05/12/2026) o que cada script devolveu (a saída) e o que ele gravou nas pastas de trabalho
//! ficou guardado em `tests/gravado/<sistema>/<nome>/` do crate; na parte 2 (06/12/2026) o Python saiu do repo
//! e essas gravações viraram o gabarito fixo: o teste repete a gravação (a saída volta como se o Python tivesse
//! rodado e os arquivos são regravados nas mesmas pastas) e compara com o Rust como antes.
//!
//! Os caminhos (pasta temporária com o número do processo, o repo, a pasta de trabalho, os argumentos) são
//! guardados como marcadores (`⟦repo⟧`, `⟦arg1⟧`, `⟦arg1/..⟧`...) e trocados de volta na hora de repetir.
//! Cada sistema tem a sua gravação (`linux`, `windows`): no Windows os caminhos saem com `\`.
//!
//! O gabarito foi gravado com os dados do repo de 06/12/2026 (`cadastro/`, `central.json`, os JSON e históricos
//! das pastas das automações, as notas de teste), que ficaram congelados em `repo/` deste crate ([`repo`]): os
//! testes leem esse, não o repo de verdade, para uma empresa nova, uma conta mudada ou um histórico gravado pela
//! Central não deixarem o gabarito velho. O `⟦repo⟧` das gravações volta como essa pasta. Regra mudada de propósito no Rust: o teste do caso falha e o caso sai da paridade
//! (vira teste no próprio módulo, com o valor novo); ver o `EXPANSAO.md`, "Paridade sem Python".

use std::collections::{BTreeMap, HashMap};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Uma chamada do script de teste (o script não roda mais: a chamada só diz qual gravação repetir e os caminhos
/// que voltam no lugar dos marcadores).
pub struct Python<'a> {
    nome: String,
    args: Vec<OsString>,
    pasta: Option<PathBuf>,
    manifesto: &'a str,
}

/// Os dados do repo com que o gabarito foi gravado (congelados em 06/12/2026, junto com a saída do Python): é o
/// "repo" dos testes de paridade.
pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("repo")
}

/// `nome` identifica a chamada dentro do crate (ex.: `"efd_icms/preparar"`), `manifesto` é o
/// `env!("CARGO_MANIFEST_DIR")` do crate do teste e `script` o `.py` que fez a gravação (só para quem lê o teste:
/// os scripts saíram do repo com o Python).
pub fn python<'a>(manifesto: &'a str, nome: &str, _script: &str) -> Python<'a> {
    Python {
        nome: nome.to_string(),
        args: Vec::new(),
        pasta: None,
        manifesto,
    }
}

impl Python<'_> {
    pub fn arg(mut self, a: impl AsRef<OsStr>) -> Self {
        self.args.push(a.as_ref().to_os_string());
        self
    }

    pub fn args<I: IntoIterator<Item = S>, S: AsRef<OsStr>>(mut self, a: I) -> Self {
        for x in a {
            self.args.push(x.as_ref().to_os_string());
        }
        self
    }

    /// Pasta em que o script roda (`current_dir`).
    pub fn pasta(mut self, p: impl AsRef<Path>) -> Self {
        self.pasta = Some(p.as_ref().to_path_buf());
        self
    }

    /// Era "sem o `-I` do Python" na gravação; repetir não muda nada.
    pub fn sem_isolar(self) -> Self {
        self
    }

    /// Repete a gravação e devolve a saída do script.
    pub fn saida(self) -> Vec<u8> {
        let n = numero(&self.nome);
        let dir = Path::new(self.manifesto)
            .join("tests/gravado")
            .join(sistema())
            .join(&self.nome)
            .join(n.to_string());
        let marcas = self.marcas();
        let pastas = self.pastas();
        self.repetir(&dir, &marcas, &pastas)
    }

    /// Marcador -> caminho, do mais comprido para o mais curto (o mais específico é trocado primeiro).
    fn marcas(&self) -> Vec<(String, String)> {
        let mut m: Vec<(String, String)> = Vec::new();
        let mut por = |nome: String, p: &Path| {
            let s = texto_caminho(p);
            if s.len() > 3 && !m.iter().any(|(_, x)| *x == s) {
                m.push((nome, s));
            }
        };
        por("repo".into(), &repo());
        if let Some(p) = &self.pasta {
            por("pasta".into(), p);
            if let Some(pai) = p.parent() {
                por("pasta/..".into(), pai);
            }
        }
        for (i, a) in self.args.iter().enumerate() {
            let p = Path::new(a);
            if p.is_absolute() {
                por(format!("arg{i}"), p);
                if let Some(pai) = p.parent() {
                    por(format!("arg{i}/.."), pai);
                }
            }
        }
        for t in temporarias() {
            por("temp".into(), &t);
        }
        m.sort_by_key(|(_, s)| std::cmp::Reverse(s.len()));
        m
    }

    /// Pastas em que o script pode gravar: a pasta de trabalho e os argumentos que são pastas ou ainda não existem
    /// (o script cria), menos o repo.
    fn pastas(&self) -> Vec<(String, PathBuf)> {
        let repo = repo();
        let mut v = Vec::new();
        if let Some(p) = &self.pasta {
            v.push(("pasta".to_string(), p.clone()));
        }
        for (i, a) in self.args.iter().enumerate() {
            let p = Path::new(a);
            if p.is_absolute() && !p.is_file() && texto_caminho(p) != texto_caminho(&repo) {
                v.push((format!("arg{i}"), p.to_path_buf()));
            }
        }
        // pasta dentro de outra da lista: os arquivos dela já entram pela de fora
        let todas = v.clone();
        v.retain(|(_, p)| !todas.iter().any(|(_, q)| q != p && p.starts_with(q)));
        v
    }

    fn repetir(
        &self,
        dir: &Path,
        marcas: &[(String, String)],
        pastas: &[(String, PathBuf)],
    ) -> Vec<u8> {
        let saida = std::fs::read(dir.join("saida")).unwrap_or_else(|_| {
            panic!(
                "sem gravação do Python em {}: caso novo não entra na paridade (o Python saiu do repo); \
                 teste no próprio módulo",
                dir.display()
            )
        });
        // pastas que o script criou (as vazias também contam: "pasta do mês sem extrato")
        if let Ok(t) = std::fs::read_to_string(dir.join("pastas")) {
            for linha in t.lines() {
                if let Some((nome, rel)) = linha.split_once('/') {
                    if let Some((_, p)) = pastas.iter().find(|(n, _)| n == nome) {
                        std::fs::create_dir_all(p.join(rel)).unwrap();
                    }
                }
            }
        }
        let base = dir.join("arquivos");
        for (nome, p) in pastas {
            let gravados = arquivos(&base.join(nome));
            for (rel, conteudo) in gravados {
                let destino = p.join(&rel);
                std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
                let c = if e_texto(&rel) {
                    desmarcar(&conteudo, marcas)
                } else {
                    conteudo
                };
                std::fs::write(destino, c).unwrap();
            }
        }
        if let Ok(t) = std::fs::read_to_string(dir.join("datas")) {
            for linha in t.lines() {
                let (onde, ns) = linha.rsplit_once('\t').unwrap();
                let (nome, rel) = onde.split_once('/').unwrap();
                if let Some((_, p)) = pastas.iter().find(|(n, _)| n == nome) {
                    let quando = std::time::UNIX_EPOCH
                        + std::time::Duration::from_nanos(ns.parse().unwrap());
                    let arq = std::fs::File::options()
                        .write(true)
                        .open(p.join(rel))
                        .unwrap();
                    arq.set_modified(quando).unwrap();
                }
            }
        }
        if let Ok(t) = std::fs::read_to_string(dir.join("apagados")) {
            for linha in t.lines() {
                if let Some((nome, rel)) = linha.split_once('/') {
                    if let Some((_, p)) = pastas.iter().find(|(n, _)| n == nome) {
                        let _ = std::fs::remove_file(p.join(rel));
                    }
                }
            }
        }
        desmarcar(&saida, marcas)
    }
}

fn sistema() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

/// Número da chamada com esse nome neste processo (um teste que roda o mesmo script várias vezes).
fn numero(nome: &str) -> usize {
    static CONTAS: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);
    let mut g = CONTAS.lock().unwrap_or_else(|e| e.into_inner());
    let n = g
        .get_or_insert_with(HashMap::new)
        .entry(nome.to_string())
        .or_insert(0);
    *n += 1;
    *n
}

fn temporarias() -> Vec<PathBuf> {
    let t = std::env::temp_dir();
    let mut v = vec![t.clone()];
    if let Ok(c) = std::fs::canonicalize(&t) {
        v.push(PathBuf::from(
            c.display().to_string().trim_start_matches(r"\\?\"),
        ));
    }
    v
}

fn texto_caminho(p: &Path) -> String {
    p.display()
        .to_string()
        .trim_end_matches(['/', '\\'])
        .to_string()
}

/// Arquivos de uma pasta (caminho relativo com `/` -> conteúdo).
fn arquivos(pasta: &Path) -> BTreeMap<String, Vec<u8>> {
    fn andar(p: &Path, base: &Path, saida: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = std::fs::read_dir(p) else { return };
        for d in rd.flatten() {
            let caminho = d.path();
            if caminho.is_dir() {
                andar(&caminho, base, saida);
            } else if let Ok(c) = std::fs::read(&caminho) {
                let rel = caminho
                    .strip_prefix(base)
                    .unwrap()
                    .display()
                    .to_string()
                    .replace('\\', "/");
                saida.insert(rel, c);
            }
        }
    }
    let mut v = BTreeMap::new();
    andar(pasta, pasta, &mut v);
    v
}

/// Os caminhos só são trocados em arquivos de texto (num PDF ou planilha, mudar o tamanho estraga o arquivo).
fn e_texto(rel: &str) -> bool {
    let r = rel.to_lowercase();
    ![".pdf", ".xlsx", ".xlsm", ".xls", ".png", ".jpg", ".jpeg"]
        .iter()
        .any(|e| r.ends_with(e))
}

/// Formas em que um caminho aparece: como está e escapado no JSON (`\` -> `\\`, só no Windows).
fn formas(s: &str) -> Vec<(String, &'static str)> {
    let mut v = Vec::new();
    let j = s.replace('\\', "\\\\");
    if j != s {
        v.push((j, ":json"));
    }
    v.push((s.to_string(), ""));
    v
}

/// Como a gravação marcou os caminhos (fica para o teste de ida e volta).
#[cfg(test)]
fn marcar(b: &[u8], marcas: &[(String, String)]) -> Vec<u8> {
    let Ok(t) = std::str::from_utf8(b) else {
        return b.to_vec();
    };
    let mut t = t.to_string();
    for (nome, s) in marcas {
        for (f, sufixo) in formas(s) {
            t = t.replace(&f, &format!("⟦{nome}{sufixo}⟧"));
        }
    }
    t.into_bytes()
}

fn desmarcar(b: &[u8], marcas: &[(String, String)]) -> Vec<u8> {
    let Ok(t) = std::str::from_utf8(b) else {
        return b.to_vec();
    };
    let mut t = t.to_string();
    for (nome, s) in marcas {
        for (f, sufixo) in formas(s) {
            t = t.replace(&format!("⟦{nome}{sufixo}⟧"), &f);
        }
    }
    t.into_bytes()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn marca_e_desmarca() {
        let m = vec![
            ("arg1".to_string(), "/tmp/x-12/python".to_string()),
            ("arg1/..".to_string(), "/tmp/x-12".to_string()),
            ("temp".to_string(), "/tmp".to_string()),
        ];
        let t =
            b"{\"a\": \"/tmp/x-12/python/a.txt\", \"b\": \"/tmp/x-12/modelo\", \"c\": \"/tmp/y\"}";
        let g = marcar(t, &m);
        assert_eq!(
            String::from_utf8(g.clone()).unwrap(),
            "{\"a\": \"⟦arg1⟧/a.txt\", \"b\": \"⟦arg1/..⟧/modelo\", \"c\": \"⟦temp⟧/y\"}"
        );
        assert_eq!(desmarcar(&g, &m), t.to_vec());
    }

    #[test]
    fn caminho_do_windows_no_json() {
        let m = vec![("pasta".to_string(), r"C:\T\p-1".to_string())];
        let t = br#"["C:\\T\\p-1\\a.txt", "C:\T\p-1"]"#;
        let g = marcar(t, &m);
        assert_eq!(
            String::from_utf8(g.clone()).unwrap(),
            r#"["⟦pasta:json⟧\\a.txt", "⟦pasta⟧"]"#
        );
        assert_eq!(desmarcar(&g, &m), t.to_vec());
    }
}
