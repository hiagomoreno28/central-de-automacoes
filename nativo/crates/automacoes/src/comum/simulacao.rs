//! A tela de simular e gerar o TXT, igual na EFD ICMS, na EFD Contribuições, no Estoque e na RJ: os passos, a
//! situação, os avisos, os lançamentos, os arquivos lidos, o registro e o histórico. Aqui nada é calculado:
//! cada automação entrega em [`Resultado`] o que o `apurar` dela devolveu.

use super::tela::{aviso, historico, registro, secao, tabela, tema, LinhaTabela, Tom};
use super::{caminho_da_pasta, moeda, soma_py};
use eframe::egui::{self, vec2, Key, Modifiers, RichText, ScrollArea, Sense, Ui};
use visual::{cabecalho, cartao, dica, fonte, icone, Botao, Estilo};

/// Um lançamento do TXT, como aparece na tabela: data, débito, crédito, histórico e valor.
pub type Lancamento = [String; 5];

/// O que a tela mostra de uma simulação.
#[derive(Default, Clone, Debug)]
pub struct Resultado {
    pub avisos: Vec<String>,
    /// (o que é, nome do arquivo)
    pub arquivos: Vec<(String, String)>,
    /// (o que é, valor já escrito)
    pub resumo: Vec<(String, String)>,
    pub lancamentos: Vec<Lancamento>,
    pub total: f64,
}

impl Resultado {
    /// `linhas` = as do TXT, já separadas nas colunas (data, débito, -, crédito, -, valor, histórico, filial).
    pub fn novo<'a>(linhas: impl IntoIterator<Item = Vec<&'a str>>) -> Self {
        let mut valores = Vec::new();
        let lancamentos = linhas
            .into_iter()
            .map(|l| {
                let c = |i: usize| l.get(i).copied().unwrap_or_default().to_string();
                let valor = c(5).replace('.', "").replace(',', ".").parse::<f64>();
                let texto = match valor {
                    Ok(v) => {
                        valores.push(v);
                        moeda(v).trim_start_matches("R$ ").to_string()
                    }
                    Err(_) => c(5),
                };
                [c(0), c(1), c(3), c(6), texto]
            })
            .collect();
        Self {
            lancamentos,
            total: soma_py(valores),
            ..Default::default()
        }
    }
}

/// Separa uma linha do TXT nas oito colunas; o histórico pode ter ";" dentro.
pub fn colunas_do_txt(linha: &str) -> Vec<&str> {
    let mut c: Vec<&str> = linha.splitn(7, ';').collect();
    if let Some((hist, filial)) = c.last().and_then(|u| u.rsplit_once(';')) {
        c.pop();
        c.extend([hist, filial]);
    }
    c
}

#[derive(Default, Debug, Clone, PartialEq)]
enum Fase {
    #[default]
    Nada,
    Erro(String),
    Simulado,
    /// o caminho do TXT gravado
    Gerado(String),
}

/// A última simulação e de que dados ela é.
#[derive(Default)]
pub struct Simulacao {
    fase: Fase,
    r: Resultado,
    /// os dados da tela quando simulou (empresa, competência, valores digitados)
    dados: String,
    erro_ao_abrir: Option<String>,
}

/// O que fazer com o TXT, na situação de agora.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Passo {
    Simular,
    Avisos,
    Gerar,
    Pronto,
}

impl Simulacao {
    pub fn pronta(&mut self, r: Resultado, dados: String) {
        *self = Self {
            fase: Fase::Simulado,
            r,
            dados,
            erro_ao_abrir: None,
        };
    }

    pub fn falhou(&mut self, erro: &str) {
        *self = Self {
            fase: Fase::Erro(erro.to_string()),
            ..Default::default()
        };
    }

    pub fn gerou(&mut self, saida: &str) {
        self.fase = Fase::Gerado(saida.to_string());
    }

    /// Trocar a empresa, a competência ou um valor invalida a simulação.
    pub fn conferir_dados(&mut self, dados: &str) {
        if matches!(self.fase, Fase::Simulado | Fase::Gerado(_)) && self.dados != dados {
            *self = Self::default();
        }
    }

    /// "Gerar TXT" só depois de uma simulação sem erro.
    pub fn pode_gerar(&self) -> bool {
        matches!(self.fase, Fase::Simulado | Fase::Gerado(_))
    }

    fn passo(&self) -> Passo {
        match &self.fase {
            Fase::Nada | Fase::Erro(_) => Passo::Simular,
            Fase::Simulado if !self.r.avisos.is_empty() => Passo::Avisos,
            Fase::Simulado => Passo::Gerar,
            Fase::Gerado(_) => Passo::Pronto,
        }
    }

    /// Cabeçalho com um botão principal por vez: "Simular" até a simulação sair, depois "Gerar TXT". Ctrl+Enter
    /// simula. Devolve (gerar, simular).
    pub fn topo(&self, ui: &mut Ui, titulo: &str, sub: &str, lendo: Option<&str>) -> (bool, bool) {
        let (mut gerar, mut simular) = (false, false);
        let livre = lendo.is_none();
        let pode = self.pode_gerar();
        cabecalho(ui, titulo, sub, |ui| {
            let b = Botao::new("Gerar TXT").ativo(livre && pode);
            let b = ui.add(if pode { b.estilo(Estilo::Primario) } else { b });
            gerar = if pode {
                b.clicked()
            } else {
                b.on_hover_text("Liberado quando a simulação sair sem erro");
                false
            };
            let nome = if pode { "Simular de novo" } else { "Simular" };
            let b = Botao::new(nome).ativo(livre);
            let b = ui.add(if pode { b } else { b.estilo(Estilo::Primario) });
            simular = dica(b, "Ler os dados do mês sem gravar nada", Some("Ctrl Enter")).clicked();
            if let Some(t) = lendo {
                super::tela::selo_lendo(ui, t);
            }
        });
        let ctx = ui.ctx();
        if livre
            && ctx.memory(|m| m.top_modal_layer().is_none())
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
        {
            simular = true;
        }
        (gerar, simular)
    }

    /// Os passos e o que fazer agora.
    fn situacao(&mut self, ui: &mut Ui) {
        let atual = self.passo();
        cartao(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(22.0, 8.0);
                for (i, nome) in ["Empresa e competência", "Simular", "Avisos", "Gerar TXT"]
                    .into_iter()
                    .enumerate()
                {
                    passo_ui(ui, i, atual as usize + 1, nome);
                }
            });
            ui.add_space(12.0);
            let (cor, forte, texto) = self.frase();
            let mut abrir = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if let Fase::Gerado(saida) = &self.fase {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(Botao::new("Abrir a pasta")).clicked() {
                            abrir = Some(caminho_da_pasta(saida));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            frase_ui(ui, cor, &forte, &texto)
                        });
                    });
                } else {
                    frase_ui(ui, cor, &forte, &texto);
                }
            });
            if let Some(p) = abrir {
                self.erro_ao_abrir = super::abrir_no_sistema(&p).err();
            }
            if let Some(e) = &self.erro_ao_abrir {
                aviso(ui, &format!("Não consegui abrir a pasta: {e}"), Tom::Erro);
            }
        });
    }

    fn frase(&self) -> (egui::Color32, String, String) {
        let n = self.r.lancamentos.len();
        let quantos = if n == 1 {
            "1 lançamento".to_string()
        } else {
            format!("{n} lançamentos")
        };
        match &self.fase {
            Fase::Nada => (
                tema().tinta,
                "Simule para conferir.".into(),
                "Nada é gravado na simulação.".into(),
            ),
            Fase::Erro(e) => (
                Tom::Erro.cores().1,
                "A simulação não terminou.".into(),
                erro_curto(e),
            ),
            Fase::Simulado => {
                let forte = match self.r.avisos.len() {
                    0 => "Simulação pronta.".to_string(),
                    1 => "Simulação pronta, com 1 aviso.".to_string(),
                    n => format!("Simulação pronta, com {n} avisos."),
                };
                let cor = if self.r.avisos.is_empty() {
                    tema().tinta
                } else {
                    Tom::Atencao.cores().1
                };
                (cor, forte, format!("{quantos}. Nada foi gravado ainda."))
            }
            Fase::Gerado(saida) => (
                Tom::Ok.cores().1,
                "TXT gerado.".into(),
                format!("{quantos} em {}", crate::caminho::nome(saida)),
            ),
        }
    }

    /// A situação e, embaixo: antes de simular, só o histórico; depois, avisos, lançamentos, arquivos e registro.
    pub fn corpo<L: AsRef<[String]>>(
        &mut self,
        ui: &mut Ui,
        id: &str,
        texto: &str,
        hist: &Historico<L>,
    ) {
        let hist_ui = |ui: &mut Ui, altura: f32| {
            historico(
                ui,
                &format!("histórico {id}"),
                hist.nota,
                hist.colunas,
                hist.direita,
                hist.linhas,
                altura,
            )
        };
        let so_historico = match &self.fase {
            Fase::Nada => true,
            // o erro inteiro já está na situação
            Fase::Erro(e) => erro_curto(e) == *e,
            _ => false,
        };
        if so_historico {
            self.situacao(ui);
            ui.add_space(16.0);
            let altura = (ui.available_height() - 90.0).max(120.0);
            hist_ui(ui, altura);
            return;
        }
        ScrollArea::vertical()
            .id_salt(format!("simulação {id}"))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // a barra de rolagem não fica por cima dos cartões
                ui.set_max_width(ui.available_width() - 10.0);
                self.situacao(ui);
                ui.add_space(16.0);
                let este = &*self;
                let principal = |ui: &mut Ui| {
                    este.avisos_ui(ui);
                    este.lancamentos_ui(ui, id);
                    registro_ui(ui, id, texto);
                };
                let lado = |ui: &mut Ui| {
                    este.lista_ui(ui, "Valores do mês", &este.r.resumo);
                    este.lista_ui(ui, "Arquivos lidos", &este.r.arquivos);
                    hist_ui(ui, 150.0);
                    ui.add_space(8.0);
                };
                if ui.available_width() < 900.0 {
                    principal(ui);
                    lado(ui);
                    return;
                }
                let (w, vao) = (ui.available_width(), 16.0);
                let dir = (w * 0.34).clamp(320.0, 440.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = vao;
                    for (larg, esquerda) in [(w - dir - vao, true), (dir, false)] {
                        ui.allocate_ui_with_layout(
                            // altura de sobra: com pouca, a tabela rolaria dentro dela mesma
                            vec2(larg, 4000.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(larg);
                                if esquerda {
                                    principal(ui)
                                } else {
                                    lado(ui)
                                }
                            },
                        );
                    }
                });
            });
    }

    fn avisos_ui(&self, ui: &mut Ui) {
        if self.r.avisos.is_empty() {
            return;
        }
        secao(
            ui,
            "Avisos para conferir",
            "eles não impedem o TXT",
            |_| {},
            |ui| {
                for (i, a) in self.r.avisos.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(8.0);
                    }
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        icone(ui.painter(), "alerta", r.min, 18.0, Tom::Atencao.cores().1);
                        corpo_ui(ui, a);
                    });
                }
            },
        );
        ui.add_space(16.0);
    }

    fn lancamentos_ui(&self, ui: &mut Ui, id: &str) {
        let n = self.r.lancamentos.len();
        if n == 0 {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Lançamentos do TXT")
                    .font(fonte("nav"))
                    .color(tema().tinta),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("Total {}", moeda(self.r.total)))
                        .font(fonte("corpo_m"))
                        .color(tema().tinta),
                );
            });
        });
        ui.add_space(8.0);
        let linhas: Vec<LinhaTabela> = self
            .r
            .lancamentos
            .iter()
            .map(|l| (tema().tinta, false, &l[..]))
            .collect();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
            let hist =
                (ui.available_width() - 24.0 - 90.0 - 70.0 * 2.0 - 110.0 - 5.0 * 8.0).max(220.0);
            tabela(
                ui,
                &format!("lançamentos {id}"),
                &[
                    ("Data", 90.0, false),
                    ("Débito", 70.0, false),
                    ("Crédito", 70.0, false),
                    ("Histórico", hist, false),
                    ("Valor", 110.0, true),
                ],
                &linhas,
                None,
                (n as f32 * 31.0 + 6.0).min(320.0),
            );
        });
        ui.add_space(16.0);
    }

    /// Cartão com pares (o que é, valor), um embaixo do outro.
    fn lista_ui(&self, ui: &mut Ui, titulo: &str, itens: &[(String, String)]) {
        if itens.is_empty() {
            return;
        }
        secao(
            ui,
            titulo,
            "",
            |_| {},
            |ui| {
                for (i, (nome, valor)) in itens.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(8.0);
                    }
                    ui.label(
                        RichText::new(nome)
                            .font(fonte("legenda"))
                            .color(tema().apagado),
                    );
                    corpo_ui(ui, valor);
                }
            },
        );
        ui.add_space(16.0);
    }
}

/// O erro como aparece na situação: se for uma lista comprida, só o começo (o resto fica no registro).
fn erro_curto(erro: &str) -> String {
    const LINHAS: usize = 6;
    let total = erro.lines().count();
    if total <= LINHAS {
        return erro.to_string();
    }
    let mut t: Vec<&str> = erro.lines().take(LINHAS - 1).collect();
    let resto = format!("E mais {} linhas no registro.", total - t.len());
    t.push(&resto);
    t.join("\n")
}

/// O histórico de TXT já gerados que a automação mostra.
pub struct Historico<'a, L> {
    pub nota: &'a str,
    pub colunas: &'a [&'a str],
    /// a coluna alinha à direita (valores)
    pub direita: fn(usize) -> bool,
    pub linhas: &'a [L],
}

fn registro_ui(ui: &mut Ui, id: &str, texto: &str) {
    secao(
        ui,
        "Registro",
        "",
        |_| {},
        |ui| registro(ui, &format!("registro {id}"), texto, 220.0),
    );
    ui.add_space(16.0);
}

fn corpo_ui(ui: &mut Ui, texto: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(texto)
                .font(fonte("corpo"))
                .color(tema().tinta),
        )
        .wrap(),
    );
}

fn frase_ui(ui: &mut Ui, cor: egui::Color32, forte: &str, texto: &str) {
    ui.label(RichText::new(forte).font(fonte("corpo_m")).color(cor));
    ui.add(
        egui::Label::new(
            RichText::new(texto)
                .font(fonte("corpo"))
                .color(tema().apagado),
        )
        .wrap(),
    );
}

/// Bolinha com o número (ou o visto, se já passou) e o nome do passo.
fn passo_ui(ui: &mut Ui, i: usize, atual: usize, nome: &str) {
    let (feito, agora) = (i < atual, i == atual);
    let cor = if agora { tema().tinta } else { tema().apagado };
    let f = fonte(if agora { "corpo_m" } else { "corpo" });
    let t = ui.painter().layout_no_wrap(nome.to_string(), f, cor);
    let (r, _) = ui.allocate_exact_size(vec2(24.0 + 8.0 + t.size().x, 24.0), Sense::hover());
    let p = ui.painter();
    let c = egui::pos2(r.left() + 12.0, r.center().y);
    if feito || agora {
        p.circle_filled(c, 12.0, tema().painel);
    }
    let borda = if agora {
        tema().tinta
    } else {
        tema().linha_campo
    };
    p.circle_stroke(c, 11.5, egui::Stroke::new(1.0, borda));
    if feito {
        icone(p, "check", c - vec2(7.0, 7.0), 14.0, tema().positivo);
    } else {
        p.text(
            c,
            egui::Align2::CENTER_CENTER,
            i + 1,
            fonte("legenda_m"),
            cor,
        );
    }
    p.galley(
        egui::pos2(r.left() + 32.0, r.center().y - t.size().y / 2.0),
        t,
        cor,
    );
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linhas() -> Vec<Vec<&'static str>> {
        vec![
            colunas_do_txt("30/11/2026;10;;20;;1234,50;ICMS A; B;1"),
            colunas_do_txt("30/11/2026;11;;21;;1.000,00;OUTRO;1"),
        ]
    }

    #[test]
    fn lancamentos_como_no_txt() {
        let r = Resultado::novo(linhas());
        assert_eq!(
            r.lancamentos[0],
            ["30/11/2026", "10", "20", "ICMS A; B", "1.234,50"]
        );
        assert_eq!(r.lancamentos[1][4], "1.000,00");
        assert_eq!(r.total, 2234.5);
    }

    #[test]
    fn erro_comprido_mostra_o_comeco() {
        assert_eq!(erro_curto("a\nb"), "a\nb");
        assert_eq!(
            erro_curto("1\n2\n3\n4\n5\n6\n7\n8"),
            "1\n2\n3\n4\n5\nE mais 3 linhas no registro."
        );
    }

    #[test]
    fn gerar_so_depois_de_simular_os_mesmos_dados() {
        let mut s = Simulacao::default();
        assert!(!s.pode_gerar());
        s.pronta(Resultado::novo(linhas()), "a".into());
        assert_eq!(s.passo(), Passo::Gerar);
        s.conferir_dados("a");
        assert!(s.pode_gerar());
        s.conferir_dados("b");
        assert!(!s.pode_gerar(), "mudou a competência");
        s.falhou("falta o PDF");
        s.conferir_dados("c");
        assert_eq!(s.passo(), Passo::Simular);
        assert!(!s.pode_gerar());
        let mut r = Resultado::novo(linhas());
        r.avisos.push("confira".into());
        s.pronta(r, "c".into());
        assert_eq!(s.passo(), Passo::Avisos);
        assert!(s.pode_gerar(), "aviso não impede o TXT");
        s.gerou("/x/a.txt");
        assert_eq!(s.passo(), Passo::Pronto);
    }
}
