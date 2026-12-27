//! `math` dos scripts: aleatório com semente e ruído suave (Perlin), sem SDL e sem acesso a nada fora da conta.
//!
//! - `math.random()` (0 a 1), `math.random(max)` (0 a max), `math.random(a, b)`; `math.randomSeed(n)` fixa a sequência.
//! - `math.noise(x)`, `math.noise(x, y)`, `math.noise(x, y, z)`: ruído suave de 0 a 1 (mesma entrada e mesma
//!   semente dão sempre o mesmo valor); `math.noiseSeed(n)` troca o "mundo" do ruído.
//!
//! No player cada partida sorteia diferente; com `--semente N` (ou `math.randomSeed`) repete-se igual. O ruído parte
//! sempre do mesmo valor, para um mundo gerado não mudar sozinho.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const SEMENTE_PADRAO: u64 = 0x9E37_79B9_7F4A_7C15;
/// 0 = tudo fixo (testes). O player põe aqui a hora, para cada partida ter sorteios diferentes.
static SEMENTE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn semear(n: u64) {
    SEMENTE.store(n, std::sync::atomic::Ordering::Relaxed);
}

/// Semente de um gerador novo: `fixa`, ou uma diferente a cada vez se o player semeou.
pub fn semente(fixa: u64) -> u64 {
    let n = SEMENTE.load(std::sync::atomic::Ordering::Relaxed);
    if n == 0 {
        return fixa;
    }
    semear(n.wrapping_add(SEMENTE_PADRAO).max(1));
    // Mistura (splitmix64): horas próximas dão sorteios bem diferentes.
    let mut z = n ^ fixa;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Gerador xorshift64* (o mesmo estilo do `sortear`), nunca fica em zero.
#[derive(Clone)]
pub struct Aleatorio(Rc<Cell<u64>>);

impl Aleatorio {
    pub fn novo() -> Self {
        Aleatorio(Rc::new(Cell::new(semente(SEMENTE_PADRAO))))
    }

    /// Mistura a semente (splitmix64) para que 1, 2, 3... deem sequências bem diferentes.
    pub fn semear(&self, n: f64) {
        let mut z = (n.to_bits()).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        self.0.set(z | 1);
    }

    /// Próximo número em [0, 1).
    pub fn proximo(&self) -> f64 {
        let mut x = self.0.get() | 1;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0.set(x);
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Ruído de Perlin 3D com tabela de permutação embaralhada pela semente.
#[derive(Clone)]
pub struct Ruido(Rc<RefCell<[u8; 512]>>);

impl Ruido {
    pub fn novo() -> Self {
        let r = Ruido(Rc::new(RefCell::new([0; 512])));
        r.semear(0.0);
        r
    }

    pub fn semear(&self, n: f64) {
        let a = Aleatorio(Rc::new(Cell::new(1)));
        a.semear(n);
        let mut p: Vec<u8> = (0..=255).collect();
        for i in (1..256).rev() {
            let j = (a.proximo() * (i + 1) as f64) as usize;
            p.swap(i, j.min(i));
        }
        let mut t = self.0.borrow_mut();
        for i in 0..512 {
            t[i] = p[i & 255];
        }
    }

    /// Valor de 0 a 1. Eixos que faltam usam deslocamentos "quebrados" para não cair só em pontos da grade
    /// (onde o ruído de Perlin sempre vale 0,5).
    pub fn valor(&self, x: f64, y: f64, z: f64) -> f64 {
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            return 0.5;
        }
        let p = self.0.borrow();
        let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
        let (xi, yi, zi) = (
            (fx as i64 & 255) as usize,
            (fy as i64 & 255) as usize,
            (fz as i64 & 255) as usize,
        );
        let (x, y, z) = (x - fx, y - fy, z - fz);
        let (u, v, w) = (suave(x), suave(y), suave(z));
        let h = |i: usize| p[i] as usize;
        let a = h(xi) + yi;
        let (aa, ab) = (h(a) + zi, h(a + 1) + zi);
        let b = h(xi + 1) + yi;
        let (ba, bb) = (h(b) + zi, h(b + 1) + zi);
        let g = |hash: usize, x, y, z| grad(p[hash], x, y, z);
        let r = lerp(
            w,
            lerp(
                v,
                lerp(u, g(aa, x, y, z), g(ba, x - 1.0, y, z)),
                lerp(u, g(ab, x, y - 1.0, z), g(bb, x - 1.0, y - 1.0, z)),
            ),
            lerp(
                v,
                lerp(u, g(aa + 1, x, y, z - 1.0), g(ba + 1, x - 1.0, y, z - 1.0)),
                lerp(
                    u,
                    g(ab + 1, x, y - 1.0, z - 1.0),
                    g(bb + 1, x - 1.0, y - 1.0, z - 1.0),
                ),
            ),
        );
        ((r + 1.0) * 0.5).clamp(0.0, 1.0)
    }

    pub fn d1(&self, x: f64) -> f64 {
        self.valor(x, 0.3719, 0.7311)
    }

    pub fn d2(&self, x: f64, y: f64) -> f64 {
        self.valor(x, y, 0.7311)
    }
}

fn suave(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

pub fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

fn grad(hash: u8, x: f64, y: f64, z: f64) -> f64 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn aleatorio_repete_com_a_mesma_semente_e_fica_em_0_a_1() {
        let a = Aleatorio::novo();
        a.semear(42.0);
        let s1: Vec<f64> = (0..100).map(|_| a.proximo()).collect();
        a.semear(42.0);
        let s2: Vec<f64> = (0..100).map(|_| a.proximo()).collect();
        assert_eq!(s1, s2);
        assert!(s1.iter().all(|v| (0.0..1.0).contains(v)));
        a.semear(43.0);
        assert_ne!(s1[0], a.proximo());
        let media = s1.iter().sum::<f64>() / 100.0;
        assert!((0.35..0.65).contains(&media), "média {media}");
    }

    #[test]
    fn ruido_e_estavel_suave_e_depende_da_semente() {
        let r = Ruido::novo();
        assert_eq!(r.d2(3.3, 4.4), r.d2(3.3, 4.4));
        let mut maior_salto = 0.0_f64;
        let (mut min, mut max) = (1.0_f64, 0.0_f64);
        let mut ant = r.d1(0.0);
        for i in 1..2000 {
            let v = r.d1(i as f64 * 0.01);
            assert!((0.0..=1.0).contains(&v));
            maior_salto = maior_salto.max((v - ant).abs());
            (min, max) = (min.min(v), max.max(v));
            ant = v;
        }
        assert!(maior_salto < 0.05, "ruído não é suave: salto {maior_salto}");
        assert!(max - min > 0.3, "ruído quase constante: {min}..{max}");
        let antes = r.d2(1.5, 2.5);
        r.semear(7.0);
        assert_ne!(antes, r.d2(1.5, 2.5));
    }

    #[test]
    fn ruido_aguenta_valores_estranhos() {
        let r = Ruido::novo();
        assert_eq!(r.d1(f64::NAN), 0.5);
        assert_eq!(r.d2(f64::INFINITY, 1.0), 0.5);
        let v = r.d1(-123456.789);
        assert!((0.0..=1.0).contains(&v));
        assert!((0.0..=1.0).contains(&r.d1(1e12)));
    }
}
