//! Núcleo da Central nativa: tudo o que não é tela. Lê e grava os mesmos arquivos do app Python
//! (`cadastro/`, históricos, `central.json`), no mesmo formato, para os dois conviverem na transição.

pub mod arquivo;
pub mod cadastro;
pub mod central;
pub mod copia;
pub mod empresas;
pub mod fechamento;
pub mod ficha;
pub mod json;
pub mod py;
pub mod raiz;
