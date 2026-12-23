//! Gravação segura: o arquivo fica inteiro ou como estava, nunca pela metade.
//!
//! Escreve um temporário na mesma pasta (nome próprio de cada gravação, para duas gravações ao mesmo tempo não
//! escreverem no mesmo `.tmp`), manda o Windows pôr no disco (`sync_all`) e só então troca pelo arquivo de
//! verdade. Se faltar luz, travar o programa ou o disco encher no meio, o arquivo antigo continua lá. A troca
//! tenta de novo por um instante se o arquivo estiver preso (antivírus, indexador, OneDrive sincronizando); se
//! continuar preso (aberto no Excel), devolve o erro e apaga o temporário.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static CONTADOR: AtomicU64 = AtomicU64::new(0);

/// Tentativas de troca com o arquivo preso, e a espera entre elas.
const TENTATIVAS: u32 = 6;
const ESPERA: Duration = Duration::from_millis(50);

fn temporario(arq: &Path) -> PathBuf {
    let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
    let mut nome = arq.file_name().unwrap_or_default().to_owned();
    nome.push(format!(".{}-{n}.tmp", std::process::id()));
    arq.with_file_name(nome)
}

fn escrever(tmp: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::File::create(tmp)?;
    f.write_all(bytes)?;
    f.sync_all()
}

fn trocar(tmp: &Path, arq: &Path) -> io::Result<()> {
    let mut tentativa = 1;
    loop {
        match fs::rename(tmp, arq) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && tentativa < TENTATIVAS => {
                tentativa += 1;
                std::thread::sleep(ESPERA);
            }
            r => return r,
        }
    }
}

/// Grava `bytes` em `arq` de uma vez (temporário + troca). O erro é o da escrita ou o da troca; com
/// `PermissionDenied` o arquivo costuma estar aberto em outro programa.
pub fn gravar(arq: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let arq = arq.as_ref();
    let tmp = temporario(arq);
    let r = escrever(&tmp, bytes.as_ref()).and_then(|()| trocar(&tmp, arq));
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nucleo-arquivo-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn sobras(d: &Path) -> Vec<String> {
        fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect()
    }

    #[test]
    fn grava_e_troca_sem_deixar_temporario() {
        let d = pasta("troca");
        let arq = d.join("regras.json");
        gravar(&arq, "antigo").unwrap();
        gravar(&arq, "novo").unwrap();
        assert_eq!(fs::read_to_string(&arq).unwrap(), "novo");
        assert!(sobras(&d).is_empty());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn erro_mantem_o_antigo_e_apaga_o_temporario() {
        let d = pasta("erro");
        // o destino é uma pasta com coisa dentro: a troca falha
        let arq = d.join("ocupado");
        fs::create_dir_all(arq.join("dentro")).unwrap();
        assert!(gravar(&arq, "x").is_err());
        assert!(arq.join("dentro").is_dir());
        assert!(sobras(&d).is_empty());
        // pasta que não existe: falha na escrita, sem criar nada
        assert!(gravar(d.join("nao/existe.json"), "x").is_err());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn gravacoes_ao_mesmo_tempo_nao_se_misturam() {
        let d = pasta("juntas");
        let arq = d.join("hist.json");
        let textos: Vec<String> = (0..8).map(|i| format!("{i}").repeat(20_000)).collect();
        std::thread::scope(|s| {
            for t in &textos {
                let arq = &arq;
                s.spawn(move || {
                    // no Windows a troca pode falhar se outra estiver trocando no mesmo instante
                    let _ = gravar(arq, t);
                });
            }
        });
        let fim = fs::read_to_string(&arq).unwrap();
        assert!(textos.contains(&fim), "arquivo misturado");
        assert!(sobras(&d).is_empty());
        fs::remove_dir_all(d).unwrap();
    }
}
