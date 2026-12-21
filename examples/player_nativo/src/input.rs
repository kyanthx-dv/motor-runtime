//! Entrada do jogador (PR 1 do Jogo v1), sem SDL: teclado (setas/WASD) e toque (direcional flutuante na metade
//! esquerda da tela) viram os eixos `(x, y)` em [-1, 1] que `cena.entrada` espera. Y positivo = para baixo.
//! O `jogo.rs` só traduz eventos do SDL para estas chamadas.

/// Raio do direcional de toque, em unidades de altura de tela (toque normalizado 0..1, x corrigido pela proporção).
pub const RAIO_TOQUE: f32 = 0.12;
/// Abaixo disto (fração do raio) o toque não move.
pub const ZONA_MORTA: f32 = 0.2;
const PROPORCAO: f32 = 16.0 / 9.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direcao {
    Esquerda,
    Direita,
    Cima,
    Baixo,
}

#[derive(Debug, Clone, Copy)]
struct Dedo {
    id: i64,
    origem: (f32, f32),
    atual: (f32, f32),
}

#[derive(Debug, Default)]
pub struct Entrada {
    teclas: [bool; 4],
    dedo: Option<Dedo>,
    /// Botão de ação: tecla Espaço ou um dedo na metade direita da tela.
    acao_tecla: bool,
    acao_dedo: Option<i64>,
}

fn indice(d: Direcao) -> usize {
    match d {
        Direcao::Esquerda => 0,
        Direcao::Direita => 1,
        Direcao::Cima => 2,
        Direcao::Baixo => 3,
    }
}

impl Entrada {
    pub fn tecla(&mut self, d: Direcao, apertada: bool) {
        self.teclas[indice(d)] = apertada;
    }

    pub fn acao_tecla(&mut self, apertada: bool) {
        self.acao_tecla = apertada;
    }

    /// Botão de ação apertado agora (teclado ou toque).
    pub fn acao(&self) -> bool {
        self.acao_tecla || self.acao_dedo.is_some()
    }

    /// Janela perdeu o foco etc.: nada fica "preso" apertado.
    pub fn soltar_tudo(&mut self) {
        self.teclas = [false; 4];
        self.dedo = None;
        self.acao_tecla = false;
        self.acao_dedo = None;
    }

    /// Toque começou em (x, y) normalizados 0..1. A metade esquerda comanda o direcional (um dedo por vez); a
    /// direita é o botão de ação. Devolve `true` se o toque foi usado como direcional.
    pub fn dedo_baixo(&mut self, id: i64, x: f32, y: f32) -> bool {
        if x >= 0.5 && self.acao_dedo.is_none() {
            self.acao_dedo = Some(id);
            return false;
        }
        if self.dedo.is_none() && x < 0.5 {
            self.dedo = Some(Dedo {
                id,
                origem: (x, y),
                atual: (x, y),
            });
            return true;
        }
        false
    }

    pub fn dedo_move(&mut self, id: i64, x: f32, y: f32) {
        if let Some(d) = self.dedo.as_mut().filter(|d| d.id == id) {
            d.atual = (x, y);
        }
    }

    pub fn dedo_cima(&mut self, id: i64) {
        if self.acao_dedo == Some(id) {
            self.acao_dedo = None;
        }
        if self.dedo.is_some_and(|d| d.id == id) {
            self.dedo = None;
        }
    }

    /// Origem e posição atual do direcional de toque (normalizadas), para desenhar o botão virtual.
    pub fn direcional(&self) -> Option<((f32, f32), (f32, f32))> {
        self.dedo.map(|d| (d.origem, d.atual))
    }

    fn eixos_toque(&self) -> (f32, f32) {
        let Some(d) = self.dedo else {
            return (0.0, 0.0);
        };
        // Em unidades de altura, para o círculo não ficar achatado em telas largas.
        let dx = (d.atual.0 - d.origem.0) * PROPORCAO / RAIO_TOQUE;
        let dy = (d.atual.1 - d.origem.1) / RAIO_TOQUE;
        let m = dx.hypot(dy);
        if !m.is_finite() || m < ZONA_MORTA {
            return (0.0, 0.0);
        }
        let k = if m > 1.0 { 1.0 / m } else { 1.0 };
        (dx * k, dy * k)
    }

    /// Eixos finais para `cena.entrada`: teclado e toque somam e o vetor é limitado a comprimento 1.
    pub fn eixos(&self) -> (f64, f64) {
        let t = |a: bool, b: bool| (b as i32 - a as i32) as f32;
        let (tx, ty) = (
            t(self.teclas[0], self.teclas[1]),
            t(self.teclas[2], self.teclas[3]),
        );
        let (jx, jy) = self.eixos_toque();
        let (x, y) = (tx + jx, ty + jy);
        let m = x.hypot(y);
        let k = if m > 1.0 { 1.0 / m } else { 1.0 };
        ((x * k) as f64, (y * k) as f64)
    }
}

/// Disco cheio feito de faixas horizontais de 2 px (o renderer só desenha retângulos).
pub fn disco(cx: f32, cy: f32, r: f32) -> Vec<crate::render::RetF> {
    faixas(cx, cy, r, 0.0)
}

/// Anel de espessura `esp` (borda para dentro).
pub fn anel(cx: f32, cy: f32, r: f32, esp: f32) -> Vec<crate::render::RetF> {
    faixas(cx, cy, r, (r - esp).max(0.0))
}

fn faixas(cx: f32, cy: f32, r: f32, r_in: f32) -> Vec<crate::render::RetF> {
    use crate::render::RetF;
    let mut v = Vec::new();
    if !(r.is_finite() && r > 0.0) {
        return v;
    }
    let passo = 2.0_f32;
    let mut y = -r;
    while y < r {
        let m = y + passo / 2.0; // meio da faixa
        let ext = (r * r - m * m).max(0.0).sqrt();
        let int = if r_in > 0.0 && m.abs() < r_in {
            (r_in * r_in - m * m).max(0.0).sqrt()
        } else {
            0.0
        };
        if int > 0.0 {
            v.push(RetF {
                x: cx - ext,
                y: cy + y,
                w: ext - int,
                h: passo,
            });
            v.push(RetF {
                x: cx + int,
                y: cy + y,
                w: ext - int,
                h: passo,
            });
        } else if ext > 0.0 {
            v.push(RetF {
                x: cx - ext,
                y: cy + y,
                w: 2.0 * ext,
                h: passo,
            });
        }
        y += passo;
    }
    v
}

fn camada(rects: Vec<crate::render::RetF>, r: u8, g: u8, b: u8) -> crate::hud_jogo::TextoPronto {
    crate::hud_jogo::TextoPronto {
        cor: crate::render::Cor(r, g, b),
        rects,
    }
}

/// Direcional virtual redondo: base (disco escuro + aro) e botão que acompanha o dedo; vazio sem dedo na tela.
pub fn desenho_direcional(e: &Entrada, tela: (f64, f64)) -> Vec<crate::hud_jogo::TextoPronto> {
    let Some((o, a)) = e.direcional() else {
        return Vec::new();
    };
    let (w, h) = (tela.0 as f32, tela.1 as f32);
    let r = RAIO_TOQUE * h;
    let (cx, cy) = (o.0 * w, o.1 * h);
    // O botão acompanha o dedo, preso ao círculo da base.
    let (mut dx, mut dy) = ((a.0 - o.0) * w, (a.1 - o.1) * h);
    let m = dx.hypot(dy);
    if m > r {
        dx *= r / m;
        dy *= r / m;
    }
    vec![
        camada(disco(cx, cy, r), 40, 46, 70),
        camada(anel(cx, cy, r, 3.0), 150, 160, 200),
        camada(disco(cx + dx, cy + dy, r * 0.42), 220, 226, 245),
    ]
}

/// Botão de ação virtual redondo (canto inferior direito), só em telas de toque; acende enquanto apertado.
pub fn desenho_acao(e: &Entrada, tela: (f64, f64)) -> Vec<crate::hud_jogo::TextoPronto> {
    let (w, h) = (tela.0 as f32, tela.1 as f32);
    let r = RAIO_TOQUE * h;
    let (cx, cy) = (0.88 * w, 0.78 * h);
    let (fundo, miolo) = if e.acao() {
        ((90, 110, 180), (235, 240, 255))
    } else {
        ((40, 46, 70), (120, 130, 175))
    };
    vec![
        camada(disco(cx, cy, r), fundo.0, fundo.1, fundo.2),
        camada(anel(cx, cy, r, 3.0), 150, 160, 200),
        camada(disco(cx, cy, r * 0.5), miolo.0, miolo.1, miolo.2),
    ]
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4
    }

    #[test]
    fn sem_entrada_e_zero() {
        assert_eq!(Entrada::default().eixos(), (0.0, 0.0));
    }

    #[test]
    fn teclas_dao_eixos_e_opostas_se_anulam() {
        let mut e = Entrada::default();
        e.tecla(Direcao::Direita, true);
        assert_eq!(e.eixos(), (1.0, 0.0));
        e.tecla(Direcao::Esquerda, true);
        assert_eq!(e.eixos(), (0.0, 0.0));
        e.tecla(Direcao::Esquerda, false);
        e.tecla(Direcao::Cima, true);
        assert!(perto(
            e.eixos(),
            (
                std::f64::consts::FRAC_1_SQRT_2,
                -std::f64::consts::FRAC_1_SQRT_2
            )
        ));
        e.tecla(Direcao::Cima, false);
        e.tecla(Direcao::Baixo, true);
        e.tecla(Direcao::Direita, false);
        assert_eq!(e.eixos(), (0.0, 1.0));
    }

    #[test]
    fn diagonal_tem_comprimento_um() {
        let mut e = Entrada::default();
        e.tecla(Direcao::Direita, true);
        e.tecla(Direcao::Baixo, true);
        let (x, y) = e.eixos();
        assert!((x.hypot(y) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn toque_so_na_metade_esquerda_e_um_dedo() {
        let mut e = Entrada::default();
        assert!(!e.dedo_baixo(1, 0.7, 0.5));
        assert!(e.dedo_baixo(2, 0.2, 0.5));
        assert!(!e.dedo_baixo(3, 0.3, 0.5));
        e.dedo_move(3, 0.9, 0.9); // dedo alheio não mexe
        assert_eq!(e.eixos(), (0.0, 0.0));
    }

    #[test]
    fn toque_move_na_direcao_com_zona_morta_e_limite() {
        let mut e = Entrada::default();
        e.dedo_baixo(1, 0.2, 0.5);
        // dentro da zona morta
        e.dedo_move(1, 0.2 + 0.01, 0.5);
        assert_eq!(e.eixos(), (0.0, 0.0));
        // longe à direita: satura em 1
        e.dedo_move(1, 0.45, 0.5);
        assert!(perto(e.eixos(), (1.0, 0.0)));
        // para cima (y negativo)
        e.dedo_move(1, 0.2, 0.0);
        assert!(perto(e.eixos(), (0.0, -1.0)));
        // meio raio à esquerda: proporcional
        e.dedo_move(1, 0.2 - RAIO_TOQUE / 2.0 / PROPORCAO, 0.5);
        assert!(perto(e.eixos(), (-0.5, 0.0)));
    }

    #[test]
    fn soltar_dedo_zera_e_libera_outro() {
        let mut e = Entrada::default();
        e.dedo_baixo(1, 0.2, 0.5);
        e.dedo_move(1, 0.4, 0.5);
        e.dedo_cima(9); // outro dedo: ignora
        assert!(e.direcional().is_some());
        e.dedo_cima(1);
        assert_eq!(e.eixos(), (0.0, 0.0));
        assert!(e.dedo_baixo(5, 0.1, 0.1));
    }

    #[test]
    fn direcional_so_desenha_com_dedo() {
        let mut e = Entrada::default();
        assert!(desenho_direcional(&e, (800.0, 450.0)).is_empty());
        e.dedo_baixo(1, 0.2, 0.5);
        e.dedo_move(1, 0.9, 0.5); // muito além do raio
        let d = desenho_direcional(&e, (800.0, 450.0));
        assert_eq!(d.len(), 3);
        // botão preso à base: o centro dele fica a no máximo um raio do centro da base (160, 225)
        let raio = RAIO_TOQUE * 450.0;
        let xs: Vec<f32> = d[2].rects.iter().map(|r| r.x).collect();
        let xf: Vec<f32> = d[2].rects.iter().map(|r| r.x + r.w).collect();
        let cx = (xs.iter().cloned().fold(f32::MAX, f32::min)
            + xf.iter().cloned().fold(f32::MIN, f32::max))
            / 2.0;
        assert!((cx - 160.0).abs() <= raio + 0.5, "cx {cx}");
    }

    #[test]
    fn soltar_tudo_limpa_teclas_e_dedo() {
        let mut e = Entrada::default();
        e.tecla(Direcao::Cima, true);
        e.dedo_baixo(1, 0.2, 0.5);
        e.soltar_tudo();
        assert_eq!(e.eixos(), (0.0, 0.0));
        assert!(e.direcional().is_none());
    }

    #[test]
    fn teclado_e_toque_somam_limitados() {
        let mut e = Entrada::default();
        e.tecla(Direcao::Direita, true);
        e.dedo_baixo(1, 0.2, 0.5);
        e.dedo_move(1, 0.45, 0.5);
        assert!(perto(e.eixos(), (1.0, 0.0)));
    }

    #[test]
    fn acao_por_tecla_e_por_toque_na_metade_direita() {
        let mut e = Entrada::default();
        assert!(!e.acao());
        e.acao_tecla(true);
        assert!(e.acao());
        e.acao_tecla(false);
        assert!(!e.acao());
        assert!(!e.dedo_baixo(7, 0.8, 0.5), "a direita não é direcional");
        assert!(e.acao());
        e.dedo_cima(8); // dedo alheio não solta
        assert!(e.acao());
        e.dedo_cima(7);
        assert!(!e.acao());
        e.dedo_baixo(9, 0.9, 0.5);
        e.soltar_tudo();
        assert!(!e.acao());
    }

    #[test]
    fn botao_de_acao_virtual_muda_de_cor_quando_apertado() {
        let mut e = Entrada::default();
        let solto = desenho_acao(&e, (800.0, 450.0));
        e.dedo_baixo(1, 0.9, 0.8);
        let apertado = desenho_acao(&e, (800.0, 450.0));
        assert_eq!(solto.len(), apertado.len());
        assert_ne!(solto[0].cor, apertado[0].cor);
    }

    #[test]
    fn disco_e_anel_ficam_dentro_do_raio_e_o_anel_tem_buraco() {
        let d = disco(100.0, 100.0, 50.0);
        assert!(d.len() >= 40);
        for r in &d {
            assert!(r.x >= 50.0 - 0.01 && r.x + r.w <= 150.0 + 0.01, "{r:?}");
            assert!(r.y >= 50.0 - 0.01 && r.y + r.h <= 150.0 + 0.01, "{r:?}");
        }
        let a = anel(100.0, 100.0, 50.0, 3.0);
        // Faixa do meio: só as duas bordas (nada cobre o centro).
        let meio: Vec<_> = a
            .iter()
            .filter(|r| r.y <= 100.0 && r.y + r.h > 100.0)
            .collect();
        assert_eq!(meio.len(), 2);
        assert!(meio.iter().all(|r| r.w <= 3.5));
        assert!(disco(0.0, 0.0, 0.0).is_empty());
        assert!(disco(0.0, 0.0, f32::NAN).is_empty());
    }

    #[test]
    fn controles_de_toque_desenham_tres_camadas() {
        let mut e = Entrada::default();
        assert!(desenho_direcional(&e, (800.0, 450.0)).is_empty());
        assert_eq!(desenho_acao(&e, (800.0, 450.0)).len(), 3);
        e.dedo_baixo(1, 0.2, 0.7);
        e.dedo_move(1, 0.3, 0.7);
        assert_eq!(desenho_direcional(&e, (800.0, 450.0)).len(), 3);
    }
}
