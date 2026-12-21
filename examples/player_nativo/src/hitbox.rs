//! Depuração: desenha as caixas de colisão (`Body`) das entidades por cima do mundo. Sem SDL.
//! Cores: amarelo = sensor (gatilho), verde = corpo fixo (`massa` 0), rosa = corpo que se move.
use crate::camera_vista::VistaCamera;
use crate::forma;
use crate::render::{Cor, ItemDesenho, RetF};
use serde_json::Value;

const SENSOR: Cor = Cor(255, 220, 60);
const FIXO: Cor = Cor(80, 230, 120);
const MOVEL: Cor = Cor(255, 90, 200);
const LINHA: f32 = 2.0;
const MAX_PONTOS_POR_LADO: usize = 400;

#[derive(Debug, Clone, PartialEq)]
pub enum Caixa {
    Ret(f64, f64),
    Circ(f64),
    Poli(Vec<(f64, f64)>),
}

/// Caixa e cor de um `Body` (mesmas regras de forma da física). `None` se a forma for inválida.
pub fn ler_body(b: &Value) -> Option<(Caixa, Cor)> {
    let m = b.as_object()?;
    let n = |k: &str| m.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let nome = match m.get("forma").and_then(Value::as_str) {
        Some(s) if !s.is_empty() => s,
        _ if n("raio").is_some_and(|r| r != 0.0) => "circulo",
        _ => "retangulo",
    };
    let caixa = match nome {
        "circulo" => Caixa::Circ(n("raio").filter(|r| *r > 0.0)?),
        "poligono" => {
            let p: Vec<(f64, f64)> = m
                .get("pontos")?
                .as_array()?
                .iter()
                .filter_map(|q| {
                    let q = q.as_array()?;
                    Some((q.first()?.as_f64()?, q.get(1)?.as_f64()?))
                })
                .collect();
            if p.len() < 3 {
                return None;
            }
            Caixa::Poli(p)
        }
        _ => Caixa::Ret(n("w").filter(|v| *v > 0.0)?, n("h").filter(|v| *v > 0.0)?),
    };
    let sensor = m.get("sensor").is_some_and(verdadeiro);
    let fixo = n("massa").unwrap_or(0.0) <= 0.0;
    let cor = if sensor {
        SENSOR
    } else if fixo {
        FIXO
    } else {
        MOVEL
    };
    Some((caixa, cor))
}

fn verdadeiro(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn fino(r: RetF, v: &mut Vec<ItemDesenho>, cor: Cor) {
    v.push(ItemDesenho::Cor(cor, r));
}

/// Contorno de uma caixa centrada em (`x`, `y`) do mundo.
pub fn contorno(caixa: &Caixa, cor: Cor, x: f64, y: f64, cam: &VistaCamera) -> Vec<ItemDesenho> {
    let mut v = Vec::new();
    match caixa {
        Caixa::Ret(w, h) => {
            let r = cam.retangulo(RetF {
                x: (x - w / 2.0) as f32,
                y: (y - h / 2.0) as f32,
                w: *w as f32,
                h: *h as f32,
            });
            let l = LINHA.min(r.w / 2.0).min(r.h / 2.0).max(1.0);
            fino(
                RetF {
                    x: r.x,
                    y: r.y,
                    w: r.w,
                    h: l,
                },
                &mut v,
                cor,
            );
            fino(
                RetF {
                    x: r.x,
                    y: r.y + r.h - l,
                    w: r.w,
                    h: l,
                },
                &mut v,
                cor,
            );
            fino(
                RetF {
                    x: r.x,
                    y: r.y + l,
                    w: l,
                    h: r.h - 2.0 * l,
                },
                &mut v,
                cor,
            );
            fino(
                RetF {
                    x: r.x + r.w - l,
                    y: r.y + l,
                    w: l,
                    h: r.h - 2.0 * l,
                },
                &mut v,
                cor,
            );
        }
        Caixa::Circ(raio) => {
            let r = cam.retangulo(RetF {
                x: (x - raio) as f32,
                y: (y - raio) as f32,
                w: (2.0 * raio) as f32,
                h: (2.0 * raio) as f32,
            });
            for p in forma::anel(r.w, r.h, r.w / 2.0, LINHA, cor) {
                fino(
                    RetF {
                        x: r.x + p.x,
                        y: r.y + p.y,
                        w: p.w,
                        h: p.h,
                    },
                    &mut v,
                    cor,
                );
            }
        }
        Caixa::Poli(pts) => {
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                let (pa, pb) = (
                    cam.retangulo(RetF {
                        x: (x + a.0) as f32,
                        y: (y + a.1) as f32,
                        w: 0.0,
                        h: 0.0,
                    }),
                    cam.retangulo(RetF {
                        x: (x + b.0) as f32,
                        y: (y + b.1) as f32,
                        w: 0.0,
                        h: 0.0,
                    }),
                );
                let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
                let n = ((dx.hypot(dy) / LINHA).ceil() as usize).clamp(1, MAX_PONTOS_POR_LADO);
                for k in 0..=n {
                    let t = k as f32 / n as f32;
                    fino(
                        RetF {
                            x: pa.x + dx * t - LINHA / 2.0,
                            y: pa.y + dy * t - LINHA / 2.0,
                            w: LINHA,
                            h: LINHA,
                        },
                        &mut v,
                        cor,
                    );
                }
            }
        }
    }
    // Cruz pequena no centro (o ponto que a física usa).
    let c = cam.retangulo(RetF {
        x: x as f32,
        y: y as f32,
        w: 0.0,
        h: 0.0,
    });
    fino(
        RetF {
            x: c.x - 3.0,
            y: c.y - 1.0,
            w: 6.0,
            h: 2.0,
        },
        &mut v,
        cor,
    );
    fino(
        RetF {
            x: c.x - 1.0,
            y: c.y - 3.0,
            w: 2.0,
            h: 6.0,
        },
        &mut v,
        cor,
    );
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_formas_e_cores() {
        let (c, cor) = ler_body(&json!({"w": 40, "h": 20, "massa": 1})).unwrap();
        assert_eq!((c, cor), (Caixa::Ret(40.0, 20.0), MOVEL));
        let (c, cor) = ler_body(&json!({"raio": 10, "massa": 0})).unwrap();
        assert_eq!((c, cor), (Caixa::Circ(10.0), FIXO));
        let (_, cor) = ler_body(&json!({"w": 4, "h": 4, "sensor": true, "massa": 3})).unwrap();
        assert_eq!(cor, SENSOR);
        let (c, _) = ler_body(&json!({"forma":"poligono","pontos":[[0,0],[10,0],[0,10]]})).unwrap();
        assert!(matches!(c, Caixa::Poli(p) if p.len() == 3));
        assert!(ler_body(&json!({"forma":"poligono","pontos":[[0,0]]})).is_none());
        assert!(ler_body(&json!({"forma":"circulo"})).is_none());
        assert!(ler_body(&json!({"w": 0, "h": 5})).is_none());
        assert!(ler_body(&json!(5)).is_none());
    }

    #[test]
    fn contornos_ficam_na_caixa() {
        let cam = VistaCamera::identidade((800.0, 450.0));
        let itens = contorno(&Caixa::Ret(40.0, 20.0), FIXO, 100.0, 100.0, &cam);
        for i in &itens {
            let ItemDesenho::Cor(_, r) = i else { panic!() };
            assert!(r.x >= 80.0 - 3.1 && r.x + r.w <= 120.0 + 3.1, "{r:?}");
            assert!(r.y >= 90.0 - 3.1 && r.y + r.h <= 110.0 + 3.1, "{r:?}");
        }
        assert!(itens.len() >= 4);
        let c = contorno(&Caixa::Circ(30.0), MOVEL, 200.0, 200.0, &cam);
        assert!(c.len() > 10);
        let p = contorno(
            &Caixa::Poli(vec![(0.0, 0.0), (50.0, 0.0), (0.0, 50.0)]),
            SENSOR,
            10.0,
            10.0,
            &cam,
        );
        assert!(p.len() > 30);
    }
}
