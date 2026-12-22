//! Efeitos no objeto: `tingir` (a cor do desenho é multiplicada por uma cor e volta ao normal) e `piscar`
//! (some e aparece, como quando o jogador fica invencível depois do dano). Sem SDL.
//!
//! Numa regra (`fazer`) ou num script (`e.tingir(255, 80, 80, 0.3)`, `e.piscar(1.0)`):
//! ```json
//! {"tingir": {"alvo": "a", "cor": [255, 70, 70], "duracao": 0.3}}
//! {"piscar": {"alvo": "a", "duracao": 1.0, "intervalo": 0.08}}
//! ```
//! - `alvo`: `"a"`, `"b"` (os objetos da regra) ou o nome de um objeto. Vale também para objetos sem imagem.
//! - `tingir` multiplica as cores (por isso escurece: o vermelho só tira verde e azul) e volta ao normal no fim.
//! - `piscar` alterna entre quase invisível e normal a cada `intervalo` (padrão 0,08 s) durante `duracao`.
use crate::render::Cor;
use serde_json::Value;
use std::collections::HashMap;

pub const DUR_MIN: f64 = 0.05;
pub const DUR_MAX: f64 = 30.0;
/// Opacidade do objeto na fase "apagada" do piscar.
const ALFA_APAGADO: u8 = 50;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pedido {
    Tingir { cor: Cor, duracao: f64 },
    Piscar { duracao: f64, intervalo: f64 },
}

fn duracao(m: &serde_json::Map<String, Value>, onde: &str) -> Result<f64, String> {
    m.get("duracao")
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite() && (DUR_MIN..=DUR_MAX).contains(d))
        .ok_or_else(|| format!("{onde}: `duracao` é um número de {DUR_MIN} a {DUR_MAX} (segundos)"))
}

/// Lê o corpo de `tingir` (sem o `alvo`, que quem chama já tratou).
pub fn ler_tingir(m: &serde_json::Map<String, Value>, onde: &str) -> Result<Pedido, String> {
    let c = match m.get("cor") {
        None => Cor(255, 70, 70),
        Some(v) => {
            let a = v
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or_else(|| format!("{onde}: `cor` é [r, g, b]"))?;
            let n = |i: usize| {
                a[i].as_u64()
                    .filter(|n| *n <= 255)
                    .map(|n| n as u8)
                    .ok_or_else(|| format!("{onde}: `cor` usa inteiros de 0 a 255"))
            };
            Cor(n(0)?, n(1)?, n(2)?)
        }
    };
    let d = if m.contains_key("duracao") {
        duracao(m, onde)?
    } else {
        0.3
    };
    Ok(Pedido::Tingir { cor: c, duracao: d })
}

/// Lê o corpo de `piscar` (sem o `alvo`).
pub fn ler_piscar(m: &serde_json::Map<String, Value>, onde: &str) -> Result<Pedido, String> {
    let d = if m.contains_key("duracao") {
        duracao(m, onde)?
    } else {
        1.0
    };
    let i = match m.get("intervalo") {
        None => 0.08,
        Some(v) => v
            .as_f64()
            .filter(|i| i.is_finite() && (0.02..=2.0).contains(i))
            .ok_or_else(|| format!("{onde}: `intervalo` é um número de 0.02 a 2 (segundos)"))?,
    };
    Ok(Pedido::Piscar {
        duracao: d,
        intervalo: i,
    })
}

#[derive(Debug, Default, Clone, Copy)]
struct Ativa {
    tinta: Option<(Cor, f64, f64)>,
    pisca: Option<(f64, f64, f64)>,
}

/// Efeitos em andamento, por objeto.
#[derive(Debug, Default)]
pub struct Tintas(HashMap<u64, Ativa>);

impl Tintas {
    pub fn pedir(&mut self, id: u64, p: Pedido) {
        let a = self.0.entry(id).or_default();
        match p {
            Pedido::Tingir { cor, duracao } => a.tinta = Some((cor, duracao, 0.0)),
            Pedido::Piscar { duracao, intervalo } => a.pisca = Some((duracao, intervalo, 0.0)),
        }
    }

    pub fn limpar(&mut self) {
        self.0.clear();
    }

    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }

    pub fn avancar(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.25);
        for a in self.0.values_mut() {
            if let Some((_, d, t)) = &mut a.tinta {
                *t += dt;
                if *t >= *d {
                    a.tinta = None;
                }
            }
            if let Some((d, _, t)) = &mut a.pisca {
                *t += dt;
                if *t >= *d {
                    a.pisca = None;
                }
            }
        }
        self.0.retain(|_, a| a.tinta.is_some() || a.pisca.is_some());
    }

    /// Cor que multiplica o desenho e opacidade (0 a 255) do objeto agora; `None` = sem efeito.
    pub fn de(&self, id: u64) -> Option<(Cor, u8)> {
        let a = self.0.get(&id)?;
        let cor = match a.tinta {
            Some((c, d, t)) => {
                let k = (1.0 - t / d).clamp(0.0, 1.0);
                let m = |x: u8| (255.0 + (f64::from(x) - 255.0) * k).round() as u8;
                Cor(m(c.0), m(c.1), m(c.2))
            }
            None => Cor(255, 255, 255),
        };
        let alfa = match a.pisca {
            Some((_, i, t)) if ((t / i) as u64).is_multiple_of(2) => ALFA_APAGADO,
            _ => 255,
        };
        Some((cor, alfa))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn obj(v: Value) -> serde_json::Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn le_com_padroes_e_rejeita_valores_ruins() {
        assert_eq!(
            ler_tingir(&obj(json!({})), "t").unwrap(),
            Pedido::Tingir {
                cor: Cor(255, 70, 70),
                duracao: 0.3
            }
        );
        assert_eq!(
            ler_piscar(&obj(json!({})), "t").unwrap(),
            Pedido::Piscar {
                duracao: 1.0,
                intervalo: 0.08
            }
        );
        assert!(ler_tingir(&obj(json!({"cor": [1, 2]})), "t").is_err());
        assert!(ler_tingir(&obj(json!({"cor": [1, 2, 300]})), "t").is_err());
        assert!(ler_tingir(&obj(json!({"duracao": 0})), "t").is_err());
        assert!(ler_piscar(&obj(json!({"intervalo": 0.001})), "t").is_err());
        assert!(ler_piscar(&obj(json!({"duracao": "x"})), "t").is_err());
    }

    #[test]
    fn tingir_volta_ao_branco_e_some() {
        let mut t = Tintas::default();
        t.pedir(
            7,
            Pedido::Tingir {
                cor: Cor(255, 0, 0),
                duracao: 1.0,
            },
        );
        assert_eq!(t.de(7), Some((Cor(255, 0, 0), 255)), "começa na cor cheia");
        t.avancar(0.25);
        t.avancar(0.25);
        assert_eq!(t.de(7), Some((Cor(255, 128, 128), 255)), "meio caminho");
        t.avancar(0.25);
        t.avancar(0.25);
        assert_eq!(t.de(7), None);
        assert!(t.vazio());
        assert_eq!(t.de(1), None, "objeto sem efeito");
    }

    #[test]
    fn piscar_alterna_e_acaba() {
        let mut t = Tintas::default();
        t.pedir(
            1,
            Pedido::Piscar {
                duracao: 0.5,
                intervalo: 0.1,
            },
        );
        assert_eq!(t.de(1).unwrap().1, ALFA_APAGADO);
        t.avancar(0.1);
        assert_eq!(t.de(1).unwrap().1, 255);
        t.avancar(0.1);
        assert_eq!(t.de(1).unwrap().1, ALFA_APAGADO);
        t.avancar(0.2);
        t.avancar(0.2);
        assert_eq!(t.de(1), None);
    }

    #[test]
    fn tingir_e_piscar_juntos() {
        let mut t = Tintas::default();
        t.pedir(
            1,
            Pedido::Tingir {
                cor: Cor(255, 0, 0),
                duracao: 1.0,
            },
        );
        t.pedir(
            1,
            Pedido::Piscar {
                duracao: 1.0,
                intervalo: 0.1,
            },
        );
        assert_eq!(t.de(1), Some((Cor(255, 0, 0), ALFA_APAGADO)));
    }
}
