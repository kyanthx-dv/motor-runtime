//! Brilho (neon): um halo colorido que segue a forma do desenho. Componente `Brilho` nos objetos, `brilho` no `Texto` do
//! mapa e `estilo.brilho` na interface (num `texto`, segue as letras). Sem SDL.
//!
//! ```json
//! "Brilho": {"cor": [255, 60, 200], "tamanho": 18, "forca": 1, "pulsar": 1.5}
//! ```
//! - `tamanho`: 1 a 64 pixels do jogo. `forca`: 0 a 1. `pulsar`: segundos de cada vai e vem (0 = parado; só nos
//!   objetos). `ligado: false` guarda sem desenhar.
//! - No escuro (`estado.luz`) o objeto também ilumina um pouco à volta.
//!
//! O halo é a mesma máscara do contorno, desfocada: feita uma vez por imagem e tamanho, depois é só mais uma textura.
use crate::contorno::{Contorno, Lado};
use serde_json::Value;

pub const COMPONENTE: &str = "Brilho";
pub const TAMANHO_MAX: f64 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brilho {
    pub cor: [f64; 3],
    pub tamanho: f64,
    pub forca: f64,
    pub pulsar: f64,
    pub ligado: bool,
}

pub fn ler(v: &Value, onde: &str, pulsa: bool) -> Result<Brilho, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto (cor, tamanho, forca)"))?;
    let mut b = Brilho {
        cor: [80.0, 220.0, 255.0],
        tamanho: 16.0,
        forca: 1.0,
        pulsar: 0.0,
        ligado: true,
    };
    for (k, v) in m {
        let n = |min, max| crate::luz::numero(v, k, min, max, onde);
        match k.as_str() {
            "cor" => b.cor = crate::luz::cor_de(v, onde)?,
            "tamanho" => b.tamanho = n(0.0, TAMANHO_MAX)?,
            "forca" => b.forca = n(0.0, 1.0)?,
            "pulsar" if pulsa => b.pulsar = n(0.0, 60.0)?,
            "ligado" => {
                b.ligado = v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: `ligado` é true ou false"))?;
            }
            _ => return Err(format!("{onde}: não tem o campo \"{k}\"")),
        }
    }
    Ok(b)
}

impl Brilho {
    pub fn aparece(&self) -> bool {
        self.ligado && self.forca > 0.0 && self.tamanho >= 1.0
    }

    /// A máscara a pedir: um contorno desfocado.
    pub fn traco(&self) -> Contorno {
        Contorno {
            grossura: self.tamanho,
            cor: self.cor,
            lado: Lado::Brilho,
            ligado: true,
        }
    }

    /// Força no instante `t` (o pulsar anda com o tempo).
    pub fn forca_agora(&self, t: f64) -> f64 {
        if self.pulsar <= 0.0 {
            return self.forca;
        }
        let onda = (t * std::f64::consts::TAU / self.pulsar).cos() * 0.5 + 0.5;
        self.forca * (0.35 + 0.65 * onda)
    }
}

/// Uma passada de média com raio `r` nas linhas de `a`, deixando o resultado de pé (transposto).
fn media(a: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut saida = vec![0.0; w * h];
    let n = (2 * r + 1) as f32;
    for y in 0..h {
        let l = &a[y * w..(y + 1) * w];
        let mut soma: f32 = l.iter().take(r).sum();
        for x in 0..w {
            if x + r < w {
                soma += l[x + r];
            }
            if x > r {
                soma -= l[x - r - 1];
            }
            saida[x * h + y] = soma / n;
        }
    }
    saida
}

/// O halo de uma forma: `a` é a opacidade dela já com a margem à volta (`w` x `h`), `g` até onde o halo chega.
pub fn halo(a: &[u8], w: usize, h: usize, g: f32) -> Vec<u8> {
    let forma: Vec<f32> = a.iter().map(|v| f32::from(*v) / 255.0).collect();
    // Três médias seguidas são quase uma curva de sino, e o alcance das três juntas é `g`.
    let r = (g / 3.0).round().max(1.0) as usize;
    let mut m = forma.clone();
    for _ in 0..3 {
        m = media(&m, w, h, r);
        m = media(&m, h, w, r);
    }
    // Numa forma pequena o desfoque dilui tudo: o ponto mais forte por fora vale sempre o mesmo.
    let maior = m
        .iter()
        .zip(&forma)
        .filter(|(_, f)| **f < 0.5)
        .fold(0.05f32, |x, (b, _)| x.max(*b));
    m.iter()
        .zip(&forma)
        .map(|(b, dentro)| {
            // Mais vivo perto da borda; por dentro, só um banho de cor, para o desenho continuar a ler-se.
            let v = (b / maior * 0.9).min(1.0) * (1.0 - 0.6 * dentro);
            (v * 255.0).round() as u8
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn halo_e_forte_na_borda_e_some_longe() {
        let (w, h) = (60, 60);
        let mut a = vec![0u8; w * h];
        for y in 20..40 {
            for x in 20..40 {
                a[y * w + x] = 255;
            }
        }
        let m = halo(&a, w, h, 18.0);
        let em = |x: usize| m[30 * w + x];
        assert!(
            em(41) > em(46) && em(46) > em(52) && em(52) > 0,
            "{:?}",
            (em(41), em(46), em(52))
        );
        assert_eq!(em(59), 0);
        assert!(em(30) < em(41), "por dentro é mais fraco");
        // simétrico
        assert!((i32::from(em(18)) - i32::from(em(41))).abs() <= 2);
    }

    #[test]
    fn pulsa_entre_a_forca_e_um_terco() {
        let b = ler(&json!({"pulsar": 2, "forca": 1}), "x", true).unwrap();
        assert!((b.forca_agora(0.0) - 1.0).abs() < 1e-9);
        assert!((b.forca_agora(1.0) - 0.35).abs() < 1e-9);
        assert!(ler(&json!({"pulsar": 2}), "x", false).is_err());
        assert!(ler(&json!({"tamanho": 900}), "x", true).is_err());
        assert!(!ler(&json!({"ligado": false}), "x", true).unwrap().aparece());
    }
}
