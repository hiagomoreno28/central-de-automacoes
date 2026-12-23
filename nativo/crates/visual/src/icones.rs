//! Ícones de linha no estilo Lucide, os mesmos de `ICONES` do `visual.py`, numa grade 24 x 24, desenhados
//! com o pincel do egui (sem arquivo de imagem).

use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

/// Pedaço de ícone: L = linha (pontos), C = círculo, E = elipse (rx, ry), R = retângulo arredondado,
/// P = polígono cheio, A = arco (caixa, início, extensão em graus, anti-horário a partir das 3 h, como no Tk).
pub enum Traco {
    L(&'static [f32]),
    C(f32, f32, f32),
    E(f32, f32, f32, f32),
    R(f32, f32, f32, f32, f32),
    A(f32, f32, f32, f32, f32, f32),
    P(&'static [f32]),
}

use Traco::*;

pub const ICONES: &[(&str, &[Traco])] = &[
    (
        "seta",
        &[L(&[7., 17., 17., 7.]), L(&[8., 7., 17., 7., 17., 16.])],
    ),
    (
        "voltar",
        &[L(&[19., 12., 5., 12.]), L(&[12., 19., 5., 12., 12., 5.])],
    ),
    ("x", &[L(&[6., 6., 18., 18.]), L(&[18., 6., 6., 18.])]),
    (
        "casa",
        &[
            L(&[3., 10.5, 12., 3., 21., 10.5]),
            L(&[5., 9., 5., 21., 19., 21., 19., 9.]),
            L(&[10., 21., 10., 15., 14., 15., 14., 21.]),
        ],
    ),
    ("busca", &[C(11., 11., 7.), L(&[20., 20., 16., 16.])]),
    (
        "config",
        &[
            C(12., 12., 3.),
            C(12., 12., 7.),
            L(&[12., 2., 12., 5.]),
            L(&[12., 19., 12., 22.]),
            L(&[2., 12., 5., 12.]),
            L(&[19., 12., 22., 12.]),
            L(&[4.9, 4.9, 7., 7.]),
            L(&[17., 17., 19.1, 19.1]),
            L(&[4.9, 19.1, 7., 17.]),
            L(&[17., 7., 19.1, 4.9]),
        ],
    ),
    (
        "empresas",
        &[
            L(&[4., 21., 4., 5., 6., 3., 13., 3., 15., 5., 15., 21.]),
            L(&[15., 9., 18., 9., 20., 11., 20., 21.]),
            L(&[2., 21., 22., 21.]),
            L(&[8., 7., 11., 7.]),
            L(&[8., 11., 11., 11.]),
            L(&[8., 15., 11., 15.]),
        ],
    ),
    (
        "biblioteca",
        &[
            L(&[5., 4., 5., 20.]),
            L(&[9., 4., 9., 20.]),
            L(&[13.5, 4.7, 18., 19.7]),
        ],
    ),
    (
        "compartilhados",
        &[
            L(&[
                3., 11., 3., 6., 5., 4., 9., 4., 11., 6.5, 19., 6.5, 21., 8.5, 21., 18., 19., 20.,
                11., 20.,
            ]),
            L(&[3., 20., 3., 18., 7., 14., 12., 14.]),
            L(&[9.5, 11.5, 12., 14., 9.5, 16.5]),
        ],
    ),
    ("novos", &[C(12., 12., 9.), C(12., 12., 2.)]),
    (
        "sino",
        &[
            A(6., 3., 18., 15., 0., 180.),
            L(&[6., 9., 6., 15., 3.5, 17., 20.5, 17., 18., 15., 18., 9.]),
            L(&[10., 20.5, 14., 20.5]),
        ],
    ),
    (
        "equipe",
        &[
            C(9., 8., 3.5),
            A(2.5, 13.5, 15.5, 26.5, 0., 180.),
            A(12.5, 4.6, 19.5, 11.4, -90., 180.),
            L(&[18., 14., 21.5, 20.]),
        ],
    ),
    (
        "arquivo",
        &[
            L(&[
                14., 2., 6., 2., 4., 4., 4., 20., 6., 22., 18., 22., 20., 20., 20., 8., 14., 2.,
            ]),
            L(&[14., 2., 14., 8., 20., 8.]),
            L(&[8., 13., 16., 13.]),
            L(&[8., 17., 16., 17.]),
        ],
    ),
    ("abaixo", &[L(&[6., 9., 12., 15., 18., 9.])]),
    ("lateral", &[R(3., 3., 21., 21., 2.), L(&[9., 3., 9., 21.])]),
    // redesenho de 04/12/2026: menu do mês e da análise
    (
        "mes",
        &[
            R(3., 4., 21., 21., 3.),
            L(&[3., 9., 21., 9.]),
            L(&[8., 2., 8., 6.]),
            L(&[16., 2., 16., 6.]),
        ],
    ),
    (
        "grafico",
        &[
            L(&[3., 3., 3., 21., 21., 21.]),
            L(&[7., 15., 11., 11., 14., 14., 20., 7.]),
        ],
    ),
    (
        "relogio",
        &[
            C(12., 13., 8.),
            L(&[12., 9., 12., 13., 14.5, 15.5]),
            L(&[9., 2., 15., 2.]),
        ],
    ),
    (
        "barras",
        &[
            L(&[6., 20., 6., 10.]),
            L(&[12., 20., 12., 4.]),
            L(&[18., 20., 18., 13.]),
        ],
    ),
    ("check", &[L(&[5., 12.5, 10., 17.5, 19., 7.])]),
    // situações das tarefas: a fazer, em andamento (meio cheio) e com erro; aguardando é o relógio, feita o check
    ("a_fazer", &[C(12., 12., 7.)]),
    (
        "andamento",
        &[
            C(12., 12., 8.),
            P(&[
                12., 4., 15.1, 4.6, 17.7, 6.3, 19.4, 8.9, 20., 12., 19.4, 15.1, 17.7, 17.7, 15.1,
                19.4, 12., 20.,
            ]),
        ],
    ),
    (
        "alerta",
        &[
            L(&[12., 4., 21., 20., 3., 20., 12., 4.]),
            L(&[12., 10., 12., 14.]),
            C(12., 17., 0.9),
        ],
    ),
    (
        "tema",
        &[
            C(12., 12., 9.),
            P(&[
                12., 3., 15.4, 3.7, 18.4, 5.6, 20.3, 8.6, 21., 12., 20.3, 15.4, 18.4, 18.4, 15.4,
                20.3, 12., 21.,
            ]),
        ],
    ),
];

/// Desenha o ícone com o canto superior esquerdo em `canto` e `tam` px de lado.
pub fn icone(p: &Painter, nome: &str, canto: Pos2, tam: f32, cor: Color32) {
    let Some((_, tracos)) = ICONES.iter().find(|(n, _)| *n == nome) else {
        return;
    };
    let s = tam / 24.0;
    let traco = Stroke::new((1.65 * s).max(1.0), cor);
    let pt = |x: f32, y: f32| canto + vec2(x * s, y * s);
    for t in *tracos {
        match *t {
            L(v) => {
                let pts: Vec<Pos2> = v.chunks(2).map(|c| pt(c[0], c[1])).collect();
                p.line(pts.clone(), traco);
                // pontas e juntas redondas, como o capstyle="round" do Tk
                for q in pts {
                    p.circle_filled(q, traco.width / 2.0, cor);
                }
            }
            P(v) => {
                let pts: Vec<Pos2> = v.chunks(2).map(|c| pt(c[0], c[1])).collect();
                p.add(Shape::convex_polygon(pts, cor, Stroke::NONE));
            }
            C(x, y, r) if r < 1.0 => {
                p.circle_filled(pt(x, y), (r * s).max(0.8), cor);
            }
            C(x, y, r) => {
                p.circle_stroke(pt(x, y), r * s, traco);
            }
            E(x, y, rx, ry) => {
                p.line(arco(pt(x, y), rx * s, ry * s, 0.0, 360.0), traco);
            }
            R(x1, y1, x2, y2, r) => {
                let ret = Rect::from_min_max(pt(x1, y1), pt(x2, y2));
                p.rect_stroke(ret, r * s, traco, StrokeKind::Middle);
            }
            A(x1, y1, x2, y2, ini, ext) => {
                let (a, b) = (pt(x1, y1), pt(x2, y2));
                let centro = pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                p.line(
                    arco(centro, (b.x - a.x) / 2.0, (b.y - a.y) / 2.0, ini, ext),
                    traco,
                );
            }
        }
    }
}

/// Pontos de um arco de elipse; ângulos como no Tk (graus, anti-horário, tela com y para baixo).
fn arco(c: Pos2, rx: f32, ry: f32, ini: f32, ext: f32) -> Vec<Pos2> {
    let n = 24;
    (0..=n)
        .map(|i| {
            let a = (ini + ext * i as f32 / n as f32).to_radians();
            pos2(c.x + rx * a.cos(), c.y - ry * a.sin())
        })
        .collect()
}
