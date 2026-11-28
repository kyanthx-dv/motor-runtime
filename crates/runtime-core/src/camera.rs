//! Sistema de câmera (`core/systems/camera.js`): `estado.camera = { modo, x, y, zoom, seguir, suavizar, limites }`.
//! Exige `x` e `y` numéricos (o JS propagaria NaN).

use crate::cena::Cena;
use serde_json::Value;

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}

impl Cena {
    /// Roda a câmera um quadro. `tela` = (largura, altura) em unidades do mundo (zoom 1).
    pub fn camera(&mut self, dt: f64, tela: (f64, f64)) {
        let Value::Object(est) = &self.estado else {
            return;
        };
        let Some(Value::Object(cam)) = est.get("camera") else {
            return;
        };
        let (Some(mut x), Some(mut y)) = (num(cam.get("x")), num(cam.get("y"))) else {
            return;
        };
        let modo = cam.get("modo").and_then(Value::as_str).unwrap_or("");
        let seguir_ator = cam.get("seguir").and_then(Value::as_str) == Some("@ator");
        let nome_alvo = if seguir_ator {
            est.get("atorPrincipal")
        } else {
            cam.get("seguir")
        }
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
        let suavizar = match cam.get("suavizar") {
            None | Some(Value::Null) => 8.0,
            v => num(v).unwrap_or(8.0),
        };
        let zoom = match num(cam.get("zoom")) {
            Some(z) if z != 0.0 && !z.is_nan() => z,
            _ => 1.0,
        };
        let limites = cam.get("limites").and_then(|l| {
            Some((
                num(l.get("x0"))?,
                num(l.get("y0"))?,
                num(l.get("x1"))?,
                num(l.get("y1"))?,
            ))
        });
        let (px, py) = (x, y);
        if modo != "fixo" && modo != "arrastar" {
            let alvo = if nome_alvo.is_empty() {
                None
            } else {
                self.find(&nome_alvo).and_then(|e| e.transform)
            };
            if let Some((ax, ay)) = alvo {
                let k = 1.0 - (-suavizar * dt).exp();
                x += (ax - x) * k;
                y += (ay - y) * k;
            }
            if modo != "seguir" {
                if let Some((x0, y0, x1, y1)) = limites {
                    if x1 > x0 && y1 > y0 {
                        let (hw, hh) = (tela.0 / zoom / 2.0, tela.1 / zoom / 2.0);
                        x = if x1 - x0 <= hw * 2.0 {
                            (x0 + x1) / 2.0
                        } else {
                            (x0 + hw).max((x1 - hw).min(x))
                        };
                        y = if y1 - y0 <= hh * 2.0 {
                            (y0 + y1) / 2.0
                        } else {
                            (y0 + hh).max((y1 - hh).min(y))
                        };
                    }
                }
            }
        }
        if let Value::Object(est) = &mut self.estado {
            if let Some(Value::Object(cam)) = est.get_mut("camera") {
                cam.insert("px".to_string(), Value::from(px));
                cam.insert("py".to_string(), Value::from(py));
                cam.insert("x".to_string(), Value::from(x));
                cam.insert("y".to_string(), Value::from(y));
            }
        }
    }
}
