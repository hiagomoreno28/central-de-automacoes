//! Páginas em vez de rolagem (`Paginas` do `central_automacoes.py`): cartões em colunas automáticas de no
//! mínimo `minimo` px, divididos em páginas que cabem na altura da área. Áreas lado a lado (flex-wrap): uma
//! área com menos cartões que colunas ocupa só as colunas dela e a próxima vem ao lado, se couber; uma área
//! maior que uma linha fica sozinha e o título dela se repete na página em que continua.
//! Só a conta: quem desenha é a tela, com as linhas e células que saem daqui.

pub const VAO: f32 = 16.0;

/// Uma área: título (ou nenhum) e a altura de cada cartão na largura da coluna.
pub struct Secao {
    pub titulo: Option<String>,
    pub alturas: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Celula {
    /// título da área `secao`, que tem `total` cartões
    Cab { secao: usize, total: usize },
    /// cartão `item` da área `secao`
    Cartao { secao: usize, item: usize },
}

/// Linha da grade: altura (cartões já com o vão de baixo) e as células (célula, coluna, colunas ocupadas).
#[derive(Debug, Clone, PartialEq)]
pub struct Linha {
    pub altura: f32,
    pub celulas: Vec<(Celula, usize, usize)>,
}

pub type Pagina = Vec<Linha>;

/// Quantas colunas cabem e a largura de cada uma.
pub fn colunas(largura: f32, minimo: f32) -> (usize, f32) {
    let cols = (((largura + VAO) / (minimo + VAO)).floor() as usize).max(1);
    (cols, (largura - VAO * (cols as f32 - 1.0)) / cols as f32)
}

/// Faixas de áreas lado a lado: [(área, coluna inicial, colunas ocupadas)].
fn faixas(secoes: &[Secao], cols: usize) -> Vec<Vec<(usize, usize, usize)>> {
    let (mut faixas, mut atual, mut livre) = (Vec::new(), Vec::new(), cols);
    for (i, s) in secoes.iter().enumerate() {
        let n = s.alturas.len();
        let span = n.min(cols).max(1);
        if n > cols || span > livre {
            if !atual.is_empty() {
                faixas.push(std::mem::take(&mut atual));
            }
            livre = cols;
        }
        atual.push((i, cols - livre, span));
        livre -= span;
        if n > cols {
            faixas.push(std::mem::take(&mut atual));
            livre = cols;
        }
    }
    if !atual.is_empty() {
        faixas.push(atual);
    }
    faixas
}

/// Divide as áreas em páginas de no máximo `altura_area` (uma linha mais alta que a área fica sozinha).
pub fn paginar(secoes: &[Secao], cols: usize, alt_cab: f32, altura_area: f32) -> Vec<Pagina> {
    let tem_titulo = |i: usize| secoes[i].titulo.is_some();
    let alt_cab = if secoes.iter().any(|s| s.titulo.is_some()) {
        alt_cab
    } else {
        0.0
    };
    let (mut paginas, mut atual, mut usado): (Vec<Pagina>, Pagina, f32) =
        (Vec::new(), Vec::new(), 0.0);
    let cabe = |alt: f32, paginas: &mut Vec<Pagina>, atual: &mut Pagina, usado: &mut f32| {
        if !atual.is_empty() && *usado + alt > altura_area {
            paginas.push(std::mem::take(atual));
            *usado = 0.0;
        }
    };
    let maior = |hs: &mut dyn Iterator<Item = f32>| hs.fold(0.0f32, f32::max) + VAO;
    for faixa in faixas(secoes, cols) {
        let (s0, _, _) = faixa[0];
        if faixa.len() > 1 || secoes[s0].alturas.len() <= cols {
            // faixa de uma linha só: vai inteira para a página
            let com_cab = faixa.iter().any(|&(s, _, _)| tem_titulo(s));
            let alt = maior(
                &mut faixa
                    .iter()
                    .flat_map(|&(s, _, _)| secoes[s].alturas.iter().copied()),
            );
            cabe(
                alt + if com_cab { alt_cab } else { 0.0 },
                &mut paginas,
                &mut atual,
                &mut usado,
            );
            if com_cab {
                atual.push(Linha {
                    altura: alt_cab,
                    celulas: faixa
                        .iter()
                        .filter(|&&(s, _, _)| tem_titulo(s))
                        .map(|&(s, col, span)| {
                            let total = secoes[s].alturas.len();
                            (Celula::Cab { secao: s, total }, col, span)
                        })
                        .collect(),
                });
                usado += alt_cab;
            }
            let mut celulas = Vec::new();
            for &(s, col, _) in &faixa {
                for item in 0..secoes[s].alturas.len() {
                    celulas.push((Celula::Cartao { secao: s, item }, col + item, 1));
                }
            }
            atual.push(Linha {
                altura: alt,
                celulas,
            });
            usado += alt;
            continue;
        }
        // área grande: linha a linha, o título se repete no começo de cada página
        let total = secoes[s0].alturas.len();
        for (n, inicio) in (0..total).step_by(cols).enumerate() {
            let fim = (inicio + cols).min(total);
            let alt = maior(&mut secoes[s0].alturas[inicio..fim].iter().copied());
            let mut cab = if tem_titulo(s0) && (n == 0 || atual.is_empty()) {
                alt_cab
            } else {
                0.0
            };
            cabe(cab + alt, &mut paginas, &mut atual, &mut usado);
            if tem_titulo(s0) && atual.is_empty() {
                cab = alt_cab;
            }
            if cab > 0.0 {
                atual.push(Linha {
                    altura: alt_cab,
                    celulas: vec![(Celula::Cab { secao: s0, total }, 0, cols)],
                });
                usado += cab;
            }
            atual.push(Linha {
                altura: alt,
                celulas: (inicio..fim)
                    .map(|item| (Celula::Cartao { secao: s0, item }, item - inicio, 1))
                    .collect(),
            });
            usado += alt;
        }
    }
    if !atual.is_empty() {
        paginas.push(atual);
    }
    paginas
}

#[cfg(test)]
mod testes {
    use super::*;

    fn secao(titulo: &str, n: usize) -> Secao {
        Secao {
            titulo: Some(titulo.into()),
            alturas: vec![100.0; n],
        }
    }

    #[test]
    fn colunas_como_no_python() {
        assert_eq!(colunas(1000.0, 220.0).0, 4);
        assert_eq!(colunas(100.0, 220.0).0, 1);
        let (c, w) = colunas(900.0, 220.0);
        assert_eq!(c, 3);
        assert!((w - (900.0 - 32.0) / 3.0).abs() < 1e-3);
    }

    #[test]
    fn areas_pequenas_ficam_lado_a_lado() {
        let s = [
            secao("Fiscal", 2),
            secao("Contábil", 1),
            secao("Folha", 1),
            secao("Revisão", 4),
        ];
        let pags = paginar(&s, 4, 40.0, 10_000.0);
        assert_eq!(pags.len(), 1);
        let p = &pags[0];
        // Fiscal, Contábil e Folha numa faixa (2 + 1 + 1 colunas); Revisão sozinha na seguinte
        assert_eq!(p[0].celulas.len(), 3);
        assert_eq!(p[0].celulas[2], (Celula::Cab { secao: 2, total: 1 }, 3, 1));
        assert_eq!(p[1].celulas.len(), 4);
        assert_eq!(p[2].celulas[0], (Celula::Cab { secao: 3, total: 4 }, 0, 4));
    }

    #[test]
    fn area_grande_repete_o_titulo_na_pagina_seguinte() {
        let s = [secao("Revisão", 9)];
        // 3 colunas, 3 linhas de 116 + título 40: cabem título + 2 linhas por página
        let pags = paginar(&s, 3, 40.0, 300.0);
        assert_eq!(pags.len(), 2);
        assert!(matches!(pags[1][0].celulas[0].0, Celula::Cab { .. }));
        assert_eq!(pags[1].len(), 2);
    }

    #[test]
    fn sem_titulo_pagina_so_pelos_cartoes() {
        let s = [Secao {
            titulo: None,
            alturas: vec![100.0; 10],
        }];
        let pags = paginar(&s, 2, 40.0, 250.0);
        assert_eq!(pags.len(), 3); // 5 linhas de 116, duas por página
        assert!(pags.iter().flatten().all(|l| l.altura == 116.0));
    }
}
