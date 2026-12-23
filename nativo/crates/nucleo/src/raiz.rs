//! Pasta dos dados da Central (onde ficam `cadastro/`, `central.json` e os históricos). No programa instalado é
//! `%LOCALAPPDATA%\Central de Automacoes\dados`, preparada pelo `dados_locais.ps1`: os dados das empresas não ficam no
//! repositório.

use std::path::{Path, PathBuf};

/// Como no Python: o `raiz.txt` ao lado do programa manda; sem ele (rodando pelo `cargo run`), vale a
/// variável `CENTRAL_DADOS` e, sem ela, procura para cima a partir do programa e da pasta atual uma pasta que tenha `cadastro/geral`.
pub fn achar() -> Option<PathBuf> {
    let programa = std::env::current_exe().ok();
    if let Some(dir) = programa.as_deref().and_then(Path::parent) {
        if let Ok(txt) = std::fs::read_to_string(dir.join("raiz.txt")) {
            let pasta = PathBuf::from(txt.trim_start_matches('\u{feff}').trim());
            return e_raiz(&pasta).then_some(pasta);
        }
    }
    if let Some(pasta) = do_ambiente() {
        return e_raiz(&pasta).then_some(pasta);
    }
    let inicios = programa.into_iter().chain(std::env::current_dir().ok());
    inicios
        .flat_map(|p| p.ancestors().map(Path::to_path_buf).collect::<Vec<_>>())
        .find(|p| e_raiz(p))
}

/// A pasta de dados da variável `CENTRAL_DADOS` (para o `cargo run` e os testes com arquivo real).
pub fn do_ambiente() -> Option<PathBuf> {
    std::env::var_os("CENTRAL_DADOS").map(PathBuf::from)
}

pub fn e_raiz(pasta: &Path) -> bool {
    pasta.join("cadastro").join("geral").is_dir()
}
