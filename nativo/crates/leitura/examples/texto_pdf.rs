//! Mostra o texto que o `leitura::pdf` tira de um PDF: `cargo run --example texto_pdf -- ARQUIVO.pdf`.
fn main() {
    let arq = std::env::args().nth(1).expect("uso: texto_pdf ARQUIVO.pdf");
    match leitura::pdf::texto(std::path::Path::new(&arq)) {
        Ok(t) => println!("{t}"),
        Err(e) => eprintln!("{e}"),
    }
}
