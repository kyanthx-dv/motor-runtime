//! Contorno (stroke) que segue a forma do desenho: componente `Contorno` nos objetos e `estilo.contorno` na interface
//! (num `texto`, segue as letras). Só a leitura e a conta da máscara, sem SDL.
//!
//! ```json
//! "Contorno": {"grossura": 3, "cor": [0, 0, 0], "lado": "externo"}
//! ```
//! - `grossura`: 0,5 a 16 pixels do jogo. `cor`: padrão preto. `ligado: false` guarda sem desenhar.
//! - `lado`: `externo` (padrão, por fora), `centro` (metade para cada lado) ou `interno` (por cima do desenho).
//!
//! A máscara sai da distância de cada pixel até a borda da imagem já no tamanho final (depois do 9-slice), uma vez por
//! imagem, tamanho e grossura; depois é só mais uma textura.
use serde_json::Value;

pub const COMPONENTE: &str = "Contorno";
pub const GROSSURA_MAX: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Lado {
    #[default]
    Externo,
    Centro,
    Interno,
    /// Não é um traço: o halo desfocado do `brilho`.
    Brilho,
}

impl Lado {
    /// Quanto o contorno passa para fora do desenho.
    pub fn fora(self, grossura: f32) -> f32 {
        match self {
            Self::Externo | Self::Brilho => grossura,
            Self::Centro => grossura / 2.0,
            Self::Interno => 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contorno {
    pub grossura: f64,
    pub cor: [f64; 3],
    pub lado: Lado,
    pub ligado: bool,
}

impl Default for Contorno {
    fn default() -> Self {
        Self {
            grossura: 2.0,
            cor: [0.0; 3],
            lado: Lado::Externo,
            ligado: true,
        }
    }
}

pub fn ler(v: &Value, onde: &str) -> Result<Contorno, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto (grossura, cor, lado)"))?;
    let mut c = Contorno::default();
    for (k, v) in m {
        match k.as_str() {
            "grossura" => {
                c.grossura = v
                    .as_f64()
                    .filter(|n| (0.0..=GROSSURA_MAX).contains(n))
                    .ok_or_else(|| format!("{onde}: `grossura` vai de 0 a {GROSSURA_MAX}"))?;
            }
            "cor" => {
                let l: Vec<f64> = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_f64)
                    .filter(|n| (0.0..=255.0).contains(n))
                    .collect();
                c.cor = l
                    .try_into()
                    .map_err(|_| format!("{onde}: `cor` é [r, g, b] com números de 0 a 255"))?;
            }
            "lado" => {
                c.lado = match v.as_str() {
                    Some("externo") => Lado::Externo,
                    Some("centro") => Lado::Centro,
                    Some("interno") => Lado::Interno,
                    _ => return Err(format!("{onde}: `lado` é externo, centro ou interno")),
                }
            }
            "ligado" => {
                c.ligado = v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: `ligado` é true ou false"))?;
            }
            _ => return Err(format!("{onde}: não tem o campo \"{k}\"")),
        }
    }
    Ok(c)
}

const LONGE: f32 = 1.0e12;

/// Distância ao quadrado até o zero mais perto numa linha (Felzenszwalb e Huttenlocher).
fn linha(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    let mut k = 0;
    v[0] = 0;
    z[0] = -LONGE;
    z[1] = LONGE;
    for q in 1..n {
        loop {
            let p = v[k];
            let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
            if s > z[k] || k == 0 {
                if s > z[k] {
                    k += 1;
                }
                v[k] = q;
                z[k] = s.max(-LONGE);
                z[k + 1] = LONGE;
                break;
            }
            k -= 1;
        }
    }
    k = 0;
    for (q, saida) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dx = q as f32 - p as f32;
        *saida = dx * dx + f[p];
    }
}

/// Distância de cada pixel até o pixel mais perto em que `alvo` é verdadeiro.
fn distancias(alvo: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut d: Vec<f32> = alvo.iter().map(|a| if *a { 0.0 } else { LONGE }).collect();
    let n = w.max(h);
    let (mut f, mut s) = (vec![0.0; n], vec![0.0; n]);
    let (mut v, mut z) = (vec![0; n], vec![0.0; n + 1]);
    for x in 0..w {
        for y in 0..h {
            f[y] = d[y * w + x];
        }
        linha(&f[..h], &mut s, &mut v, &mut z);
        for y in 0..h {
            d[y * w + x] = s[y];
        }
    }
    for y in 0..h {
        f[..w].copy_from_slice(&d[y * w..(y + 1) * w]);
        linha(&f[..w], &mut s, &mut v, &mut z);
        d[y * w..(y + 1) * w].copy_from_slice(&s[..w]);
    }
    for x in &mut d {
        *x = x.sqrt();
    }
    d
}

/// Máscara do contorno para uma imagem de opacidade `alfa` (`w` x `h`), com `grossura` em pixels dela. Devolve a
/// largura, a altura, quanto passou para cada lado e a opacidade de cada pixel.
pub fn mascara(
    alfa: &[u8],
    w: usize,
    h: usize,
    grossura: f32,
    lado: Lado,
) -> (usize, usize, usize, Vec<u8>) {
    let borda = lado.fora(grossura).ceil() as usize + 1;
    let (lw, lh) = (w + 2 * borda, h + 2 * borda);
    let mut a = vec![0u8; lw * lh];
    for y in 0..h {
        let de = (y + borda) * lw + borda;
        a[de..de + w].copy_from_slice(&alfa[y * w..(y + 1) * w]);
    }
    if lado == Lado::Brilho {
        let m = crate::brilho::halo(&a, lw, lh, grossura);
        return (lw, lh, borda, m);
    }
    // Desenho translúcido por inteiro também tem dentro e fora: conta a metade da maior opacidade dele.
    let maior = a.iter().copied().max().unwrap_or(0);
    if maior == 0 {
        return (lw, lh, borda, a);
    }
    let meio = maior.div_ceil(2);
    let dentro: Vec<bool> = a.iter().map(|v| *v >= meio).collect();
    let fora: Vec<bool> = dentro.iter().map(|d| !d).collect();
    let ate_dentro = distancias(&dentro, lw, lh);
    let ate_fora = distancias(&fora, lw, lh);
    let g_fora = lado.fora(grossura);
    let g_dentro = grossura - g_fora;
    let cobre = |g: f32, d: f32| (g - d + 1.0).clamp(0.0, 1.0);
    let m = (0..lw * lh)
        .map(|i| {
            let c = if dentro[i] {
                // O contorno por fora fica atrás do desenho: entra uns pixels por baixo dele, para não sobrar um fio na
                // junta. Num desenho translúcido isso via-se, por isso ali só completa a borda meio transparente.
                let falta = if maior > 250 && ate_fora[i] <= 2.0 {
                    1.0
                } else {
                    1.0 - f32::from(a[i]) / f32::from(maior)
                };
                let de_dentro = if g_dentro > 0.0 {
                    cobre(g_dentro, ate_fora[i])
                } else {
                    0.0
                };
                if lado == Lado::Externo {
                    de_dentro.max(falta)
                } else {
                    de_dentro
                }
            } else if g_fora > 0.0 {
                cobre(g_fora, ate_dentro[i])
            } else {
                0.0
            };
            (c * 255.0).round() as u8
        })
        .collect();
    (lw, lh, borda, m)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_e_recusa() {
        let c = ler(
            &json!({"grossura": 4, "cor": [1, 2, 3], "lado": "interno", "ligado": false}),
            "x",
        )
        .unwrap();
        assert_eq!(
            (c.grossura, c.cor, c.lado, c.ligado),
            (4.0, [1.0, 2.0, 3.0], Lado::Interno, false)
        );
        assert_eq!(ler(&json!({}), "x").unwrap(), Contorno::default());
        for ruim in [
            json!({"grossura": 17}),
            json!({"cor": [1]}),
            json!({"lado": "x"}),
            json!({"nada": 1}),
            json!(3),
        ] {
            assert!(ler(&ruim, "x").is_err(), "{ruim}");
        }
    }

    /// Quadrado cheio 10x10: conta os pixels de contorno cheios na linha do meio, de fora para dentro.
    fn meio(lado: Lado, g: f32) -> (usize, usize) {
        let (w, _, borda, m) = mascara(&[255; 100], 10, 10, g, lado);
        let l = &m[(borda + 5) * w..(borda + 6) * w];
        let cheios = |s: &[u8]| s.iter().filter(|a| **a > 200).count();
        (cheios(&l[..borda]), cheios(&l[borda..borda + 5]))
    }

    #[test]
    fn cada_lado_poe_a_grossura_no_lugar_certo() {
        assert_eq!(
            meio(Lado::Externo, 3.0),
            (3, 2),
            "entra 2 por baixo do desenho"
        );
        assert_eq!(meio(Lado::Interno, 3.0), (0, 3));
        assert_eq!(meio(Lado::Centro, 4.0), (2, 2));
    }

    #[test]
    fn segue_a_forma_e_aguenta_o_vazio_e_o_translucido() {
        // Um pixel só: o contorno de 3 é um disco, não um quadrado.
        let (w, _, b, m) = mascara(&[255], 1, 1, 3.0, Lado::Externo);
        assert_eq!(m[b * w + b + 3], 255);
        assert!(m[(b + 3) * w + b + 3] == 0, "o canto fica de fora");
        assert!(mascara(&[0; 16], 4, 4, 3.0, Lado::Centro)
            .3
            .iter()
            .all(|a| *a == 0));
        let (w, _, b, m) = mascara(&[90; 16], 4, 4, 2.0, Lado::Externo);
        assert_eq!((m[(b + 1) * w + b + 1], m[(b + 1) * w + b - 1]), (0, 255));
    }
}
