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

/// Desenho do direcional virtual (base quadrada vazada + botão), em pixels lógicos; `None` sem dedo na tela.
pub fn desenho_direcional(e: &Entrada, tela: (f64, f64)) -> Option<crate::hud_jogo::TextoPronto> {
    use crate::render::{Cor, RetF};
    let (o, a) = e.direcional()?;
    let (w, h) = (tela.0 as f32, tela.1 as f32);
    let r = RAIO_TOQUE * h;
    let (cx, cy) = (o.0 * w, o.1 * h);
    let ret = |x: f32, y: f32, l: f32, al: f32| RetF { x, y, w: l, h: al };
    let e2 = 2.0;
    let mut rects = vec![
        ret(cx - r, cy - r, 2.0 * r, e2),
        ret(cx - r, cy + r - e2, 2.0 * r, e2),
        ret(cx - r, cy - r, e2, 2.0 * r),
        ret(cx + r - e2, cy - r, e2, 2.0 * r),
    ];
    // O botão acompanha o dedo, preso à base.
    let (dx, dy) = (
        ((a.0 - o.0) * w).clamp(-r, r),
        ((a.1 - o.1) * h).clamp(-r, r),
    );
    rects.push(ret(cx + dx - 10.0, cy + dy - 10.0, 20.0, 20.0));
    Some(crate::hud_jogo::TextoPronto {
        cor: Cor(200, 200, 200),
        rects,
    })
}

/// Botão de ação virtual (canto inferior direito), só em telas de toque: anel e, enquanto apertado, quadrado cheio.
pub fn desenho_acao(e: &Entrada, tela: (f64, f64)) -> crate::hud_jogo::TextoPronto {
    use crate::render::{Cor, RetF};
    let (w, h) = (tela.0 as f32, tela.1 as f32);
    let r = RAIO_TOQUE * h;
    let (cx, cy) = (0.88 * w, 0.78 * h);
    let ret = |x: f32, y: f32, l: f32, al: f32| RetF { x, y, w: l, h: al };
    let e2 = 2.0;
    let mut rects = vec![
        ret(cx - r, cy - r, 2.0 * r, e2),
        ret(cx - r, cy + r - e2, 2.0 * r, e2),
        ret(cx - r, cy - r, e2, 2.0 * r),
        ret(cx + r - e2, cy - r, e2, 2.0 * r),
    ];
    if e.acao() {
        rects.push(ret(cx - r * 0.55, cy - r * 0.55, r * 1.1, r * 1.1));
    }
    crate::hud_jogo::TextoPronto {
        cor: Cor(200, 200, 200),
        rects,
    }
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
        assert!(desenho_direcional(&e, (800.0, 450.0)).is_none());
        e.dedo_baixo(1, 0.2, 0.5);
        e.dedo_move(1, 0.4, 0.5);
        let d = desenho_direcional(&e, (800.0, 450.0)).unwrap();
        assert_eq!(d.rects.len(), 5);
        // botão preso à base: centro fica a no máximo um raio do centro da base
        let b = d.rects[4];
        assert!((b.x + 10.0 - 160.0).abs() <= RAIO_TOQUE * 450.0 + 0.01);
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
    fn botao_de_acao_virtual_enche_quando_apertado() {
        let mut e = Entrada::default();
        let solto = desenho_acao(&e, (800.0, 450.0)).rects.len();
        e.dedo_baixo(1, 0.9, 0.8);
        let apertado = desenho_acao(&e, (800.0, 450.0)).rects.len();
        assert_eq!(apertado, solto + 1);
    }
}
