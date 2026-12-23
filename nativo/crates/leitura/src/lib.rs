//! Leitura dos arquivos que as automações em Rust abrem. Por enquanto, o texto do PDF (`pdf`), lido pelo pdfium:
//! o `pdfium.dll` (no Linux `libpdfium.so`) fica ao lado do programa; nos testes, na pasta de `PDFIUM_DIR`.

pub mod pdf;
pub mod plumber;
