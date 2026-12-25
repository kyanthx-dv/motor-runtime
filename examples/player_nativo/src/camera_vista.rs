//! Câmera no desenho: converte coordenadas do mundo em coordenadas da tela lógica.
//!
//! O `runtime-core` já simula a câmera (`estado.camera`: `x`/`y` = centro da vista no mundo, `zoom`, `px`/`py` = posição
//! antes do último passo). Aqui só se aplica o resultado ao que vai para o `Renderer`:
//! `tela = (mundo - centro) * zoom + tela/2`. Sem câmera, a transformação é a identidade e o desenho não muda.
//! O HUD não passa por aqui: ele fica em coordenadas de tela.
use crate::render::RetF;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VistaCamera {
    x: f64,
    y: f64,
    zoom: f64,
    tela: (f64, f64),
    /// Sem `estado.camera`: a vista nunca se mexe.
    parada: bool,
}

/// Coloca a câmera já no lugar certo (alvo e limites) ao começar ou reiniciar a partida, sem deslizar nem aparecer um
/// quadro com a câmera fora dos limites. Sem `estado.camera`, não faz nada.
pub fn assentar(cena: &mut runtime_core::Cena, tela: (f64, f64)) {
    cena.camera(1.0e9, tela); // passo enorme: a suavização chega ao alvo de uma vez
    if let Some(Value::Object(cam)) = cena.estado.get_mut("camera") {
        for (p, c) in [("px", "x"), ("py", "y")] {
            if let Some(v) = cam.get(c).cloned() {
                cam.insert(p.to_string(), v);
            }
        }
    }
}

impl VistaCamera {
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// Sem câmera: o mundo é a tela. Se a tela cresceu além da base (`expandir`, celular), o mundo fica no meio.
    pub fn identidade(tela: (f64, f64)) -> Self {
        let base = crate::tela::base_da_tela(tela);
        Self {
            x: base.0 / 2.0,
            y: base.1 / 2.0,
            zoom: 1.0,
            tela,
            parada: true,
        }
    }

    pub fn parada(&self) -> bool {
        self.parada
    }

    /// Lê `estado.camera`. Sem `x` e `y` numéricos e finitos (o runtime também ignora essa câmera), vale a identidade.
    /// `zoom` inválido (zero, negativo, NaN) vale 1. `alfa` (0 a 1) é a fração do passo, a mesma do desenho das
    /// entidades: com `px`/`py` presentes a câmera é interpolada entre o passo anterior e o atual, para não tremer
    /// em relação ao que ela segue.
    pub fn ler(estado: &Value, alfa: f64, tela: (f64, f64)) -> Self {
        let Some(cam) = estado.get("camera").and_then(Value::as_object) else {
            return Self::identidade(tela);
        };
        let num = |k: &str| cam.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        let (Some(x), Some(y)) = (num("x"), num("y")) else {
            return Self::identidade(tela);
        };
        let zoom = num("zoom").filter(|z| *z > 0.0).unwrap_or(1.0);
        let (x, y) = match (num("px"), num("py")) {
            (Some(px), Some(py)) => {
                let a = alfa.clamp(0.0, 1.0);
                (px + (x - px) * a, py + (y - py) * a)
            }
            _ => (x, y),
        };
        Self {
            x,
            y,
            zoom,
            tela,
            parada: false,
        }
    }

    /// Ponto da tela lógica (pixels) -> ponto do mundo (o inverso do que a câmera desenha).
    pub fn para_mundo(&self, p: (f32, f32)) -> (f64, f64) {
        (
            self.x + (f64::from(p.0) - self.tela.0 / 2.0) / self.zoom,
            self.y + (f64::from(p.1) - self.tela.1 / 2.0) / self.zoom,
        )
    }

    /// Aplica tremor (pixels da tela lógica) e pulso de zoom (multiplicador) por cima da câmera.
    pub fn com_efeitos(mut self, dx: f64, dy: f64, zoom: f64) -> Self {
        self.zoom *= zoom;
        self.x += dx / self.zoom;
        self.y += dy / self.zoom;
        self
    }

    /// Câmera de uma camada com paralaxe: `fator` 1 acompanha o mundo, 0 fica parada na tela (e 0,5 anda na metade).
    pub fn paralaxe(&self, fx: f64, fy: f64) -> Self {
        let (cx, cy) = (self.tela.0 / 2.0, self.tela.1 / 2.0);
        Self {
            x: cx + (self.x - cx) * fx,
            y: cy + (self.y - cy) * fy,
            zoom: 1.0 + (self.zoom - 1.0) * fx,
            tela: self.tela,
            parada: self.parada,
        }
    }

    /// Área do mundo que aparece na tela: `(x0, y0, x1, y1)`.
    pub fn visivel(&self) -> (f64, f64, f64, f64) {
        let (mx, my) = (self.tela.0 / 2.0 / self.zoom, self.tela.1 / 2.0 / self.zoom);
        (self.x - mx, self.y - my, self.x + mx, self.y + my)
    }

    /// Retângulo do mundo (canto superior esquerdo e tamanho) para a tela lógica.
    pub fn retangulo(&self, r: RetF) -> RetF {
        let z = self.zoom as f32;
        RetF {
            x: ((r.x as f64 - self.x) * self.zoom + self.tela.0 / 2.0) as f32,
            y: ((r.y as f64 - self.y) * self.zoom + self.tela.1 / 2.0) as f32,
            w: r.w * z,
            h: r.h * z,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    const TELA: (f64, f64) = (800.0, 450.0);
    fn r(x: f32, y: f32, w: f32, h: f32) -> RetF {
        RetF { x, y, w, h }
    }

    #[test]
    fn sem_camera_nao_muda_nada() {
        for estado in [
            json!({}),
            json!({ "camera": {} }),
            json!({ "camera": { "x": 10 } }),
        ] {
            let c = VistaCamera::ler(&estado, 0.5, TELA);
            assert_eq!(
                c.retangulo(r(123.5, 40.25, 10.0, 6.0)),
                r(123.5, 40.25, 10.0, 6.0)
            );
        }
    }

    #[test]
    fn o_centro_da_camera_vai_para_o_meio_da_tela() {
        let est = json!({ "camera": { "x": 1000, "y": 500, "zoom": 1 } });
        let c = VistaCamera::ler(&est, 1.0, TELA);
        assert_eq!(
            c.retangulo(r(1000.0, 500.0, 20.0, 10.0)),
            r(400.0, 225.0, 20.0, 10.0)
        );
        assert_eq!(
            c.retangulo(r(1010.0, 495.0, 4.0, 4.0)),
            r(410.0, 220.0, 4.0, 4.0)
        );
    }

    #[test]
    fn zoom_aproxima_a_partir_do_centro() {
        let est = json!({ "camera": { "x": 100, "y": 50, "zoom": 2 } });
        let c = VistaCamera::ler(&est, 1.0, TELA);
        // 10 unidades à direita do centro viram 20 pixels; o tamanho dobra
        assert_eq!(
            c.retangulo(r(110.0, 50.0, 8.0, 4.0)),
            r(420.0, 225.0, 16.0, 8.0)
        );
    }

    #[test]
    fn interpola_entre_o_passo_anterior_e_o_atual() {
        let est = json!({ "camera": { "x": 100, "y": 40, "px": 0, "py": 20 } });
        let meio = VistaCamera::ler(&est, 0.5, TELA);
        assert_eq!(
            meio.retangulo(r(50.0, 30.0, 1.0, 1.0)),
            r(400.0, 225.0, 1.0, 1.0)
        );
        let fim = VistaCamera::ler(&est, 1.0, TELA);
        assert_eq!(
            fim.retangulo(r(100.0, 40.0, 1.0, 1.0)),
            r(400.0, 225.0, 1.0, 1.0)
        );
        // alfa fora de 0..1 não extrapola
        let alem = VistaCamera::ler(&est, 3.0, TELA);
        assert_eq!(alem, fim);
        // px sem py: sem interpolação
        let est = json!({ "camera": { "x": 100, "y": 40, "px": 0 } });
        assert_eq!(VistaCamera::ler(&est, 0.5, TELA), fim);
    }

    #[test]
    fn valores_invalidos_caem_no_padrao() {
        for z in [json!(0), json!(-2), json!("grande"), json!(null)] {
            let est = json!({ "camera": { "x": 0, "y": 0, "zoom": z } });
            let c = VistaCamera::ler(&est, 1.0, TELA);
            assert_eq!(
                c.retangulo(r(10.0, 0.0, 2.0, 2.0)),
                r(410.0, 225.0, 2.0, 2.0)
            );
        }
        let est = json!({ "camera": { "x": "a", "y": 0 } });
        assert_eq!(
            VistaCamera::ler(&est, 1.0, TELA),
            VistaCamera::identidade(TELA)
        );
    }

    #[test]
    fn sem_camera_a_tela_maior_deixa_o_mundo_no_meio() {
        let c = VistaCamera::identidade((1000.0, 450.0));
        assert_eq!(c.para_mundo((500.0, 225.0)), (400.0, 225.0));
        assert_eq!(c.visivel(), (-100.0, 0.0, 900.0, 450.0));
        let v = VistaCamera::identidade((450.0, 1000.0));
        assert_eq!(v.para_mundo((225.0, 500.0)), (225.0, 400.0));
    }
}
