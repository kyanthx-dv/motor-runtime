//! Formas de interface feitas só de retângulos: cantos arredondados, gradiente e borda, sem textura.
//! Sem SDL. Tudo é calculado em pixels inteiros: o desenho final é uma lista curta de retângulos coloridos.
//!
//! - `preencher`: um retângulo arredondado, com cor lisa ou gradiente (vertical ou horizontal).
//! - `anel`: só a borda (a diferença entre o retângulo de fora e o de dentro), sem sobrepor o miolo: com opacidade
//!   menor que 1 a borda e o miolo não se misturam.
use crate::render::Cor;

/// Raio máximo de canto (pixels).
pub const RAIO_MAX: f32 = 256.0;
/// Quantos degraus de cor tem um gradiente (mais que isso ninguém distingue em 8 bits).
const DEGRAUS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direcao {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gradiente {
    pub de: Cor,
    pub ate: Cor,
    pub direcao: Direcao,
}

/// Um retângulo colorido, relativo ao canto de cima à esquerda da forma.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Peca {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub cor: Cor,
}

fn mistura(a: Cor, b: Cor, k: f32) -> Cor {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * k).round() as u8;
    Cor(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Quanto a linha `y` (de `h`) entra para dentro por causa dos cantos (0 no meio).
fn recuo(y: u32, h: u32, r: u32) -> u32 {
    if r == 0 {
        return 0;
    }
    let dist = if y < r {
        r - y
    } else if y >= h.saturating_sub(r) {
        y + 1 - (h - r)
    } else {
        return 0;
    };
    // Círculo de raio r: na linha a `dist` do centro do canto, a metade da corda é sqrt(r² - (dist-0.5)²).
    let d = dist as f32 - 0.5;
    let corda = ((r * r) as f32 - d * d).max(0.0).sqrt();
    (r as f32 - corda).ceil().max(0.0) as u32
}

fn raio_valido(w: f32, h: f32, raio: f32) -> u32 {
    raio.clamp(0.0, RAIO_MAX).min(w / 2.0).min(h / 2.0).floor() as u32
}

fn cor_do_degrau(g: &Gradiente, indice: usize, total: usize) -> Cor {
    if total <= 1 {
        return g.de;
    }
    mistura(g.de, g.ate, indice as f32 / (total - 1) as f32)
}

/// Preenche `w` x `h` com cantos de `raio` pixels. `cor` vale quando não há gradiente.
pub fn preencher(w: f32, h: f32, raio: f32, cor: Cor, grad: Option<Gradiente>) -> Vec<Peca> {
    if !(w >= 1.0 && h >= 1.0) || !w.is_finite() || !h.is_finite() {
        return Vec::new();
    }
    let r = raio_valido(w, h, raio);
    match grad {
        Some(g) if g.direcao == Direcao::Horizontal => {
            // Mesma conta com os eixos trocados (o canto arredondado é simétrico).
            preencher_v(h, w, r, cor, Some(g))
                .into_iter()
                .map(|p| Peca {
                    x: p.y,
                    y: p.x,
                    w: p.h,
                    h: p.w,
                    cor: p.cor,
                })
                .collect()
        }
        g => preencher_v(w, h, r, cor, g),
    }
}

fn preencher_v(w: f32, h: f32, r: u32, cor: Cor, grad: Option<Gradiente>) -> Vec<Peca> {
    let altura = h.round().max(1.0) as u32;
    let degraus = match grad {
        Some(_) => DEGRAUS.min(altura as usize).max(1),
        None => 1,
    };
    let mut pecas: Vec<Peca> = Vec::new();
    // (recuo, degrau) iguais em linhas seguidas viram um retângulo só.
    let mut inicio = 0u32;
    let chave = |y: u32| {
        let grau = (y as usize * degraus / altura as usize).min(degraus - 1);
        (recuo(y, altura, r), grau)
    };
    let mut atual = chave(0);
    for y in 1..=altura {
        let fim = y == altura;
        let nova = if fim { atual } else { chave(y) };
        if fim || nova != atual {
            let (rec, grau) = atual;
            let c = match &grad {
                Some(g) => cor_do_degrau(g, grau, degraus),
                None => cor,
            };
            let largura = w - 2.0 * rec as f32;
            if largura > 0.0 {
                pecas.push(Peca {
                    x: rec as f32,
                    y: inicio as f32,
                    w: largura,
                    h: (y - inicio) as f32,
                    cor: c,
                });
            }
            inicio = y;
            atual = nova;
        }
    }
    pecas
}

/// Só a borda de `largura` pixels de um retângulo arredondado.
pub fn anel(w: f32, h: f32, raio: f32, largura: f32, cor: Cor) -> Vec<Peca> {
    if w.is_nan() || h.is_nan() || largura.is_nan() || w < 1.0 || h < 1.0 || largura < 1.0 {
        return Vec::new();
    }
    let bw = largura.round().min(w / 2.0).min(h / 2.0).max(1.0) as u32;
    let altura = h.round().max(1.0) as u32;
    let r = raio_valido(w, h, raio);
    let r_in = r.saturating_sub(bw);
    let largura_in = w - 2.0 * bw as f32;
    let altura_in = altura.saturating_sub(2 * bw);
    let mut pecas: Vec<Peca> = Vec::new();
    // Por linha: o vão de fora e (se a linha tem miolo) o vão de dentro; linhas iguais seguidas se juntam.
    let linha = |y: u32| -> (u32, Option<u32>) {
        let fora = recuo(y, altura, r);
        let dentro = (y >= bw && y < altura - bw && largura_in >= 1.0 && altura_in >= 1)
            .then(|| bw + recuo(y - bw, altura_in, r_in));
        (fora, dentro)
    };
    let mut inicio = 0u32;
    let mut atual = linha(0);
    for y in 1..=altura {
        let fim = y == altura;
        let nova = if fim { atual } else { linha(y) };
        if fim || nova != atual {
            let (fora, dentro) = atual;
            let alt = (y - inicio) as f32;
            let topo = inicio as f32;
            let x0 = fora as f32;
            let x1 = w - fora as f32;
            match dentro {
                None => {
                    if x1 > x0 {
                        pecas.push(Peca {
                            x: x0,
                            y: topo,
                            w: x1 - x0,
                            h: alt,
                            cor,
                        });
                    }
                }
                Some(d) => {
                    let (i0, i1) = (d as f32, w - d as f32);
                    if i0 > x0 {
                        pecas.push(Peca {
                            x: x0,
                            y: topo,
                            w: i0 - x0,
                            h: alt,
                            cor,
                        });
                    }
                    if x1 > i1 {
                        pecas.push(Peca {
                            x: i1,
                            y: topo,
                            w: x1 - i1,
                            h: alt,
                            cor,
                        });
                    }
                }
            }
            inicio = y;
            atual = nova;
        }
    }
    pecas
}

/// Pontos por pixel (por eixo) para medir quanto de um pixel da borda fica dentro do canto.
const AMOSTRAS: u32 = 4;

/// Pixels de borda dos cantos que `preencher`/`anel` deixam de fora, cada um com a fração coberta (0 a 1).
/// Desenhados por cima com essa opacidade, o canto deixa de ficar serrilhado. A cor segue o gradiente, se houver.
pub fn franja(w: f32, h: f32, raio: f32, cor: Cor, grad: Option<Gradiente>) -> Vec<(Peca, f32)> {
    if !(w >= 1.0 && h >= 1.0) || !w.is_finite() || !h.is_finite() {
        return Vec::new();
    }
    let r = raio_valido(w, h, raio);
    let altura = h.round().max(1.0) as u32;
    let mut saida = Vec::new();
    for y in 0..r.min(altura / 2) {
        let cheio = recuo(y, altura, r);
        for x in 0..cheio.min(r) {
            let mut dentro = 0;
            for sy in 0..AMOSTRAS {
                for sx in 0..AMOSTRAS {
                    let dx = r as f32 - (x as f32 + (sx as f32 + 0.5) / AMOSTRAS as f32);
                    let dy = r as f32 - (y as f32 + (sy as f32 + 0.5) / AMOSTRAS as f32);
                    if dx * dx + dy * dy <= (r * r) as f32 {
                        dentro += 1;
                    }
                }
            }
            if dentro == 0 {
                continue;
            }
            let cobertura = dentro as f32 / (AMOSTRAS * AMOSTRAS) as f32;
            // O mesmo pixel nos quatro cantos.
            let (direita, baixo) = (w - 1.0 - x as f32, (altura - 1 - y) as f32);
            for (px, py) in [
                (x as f32, y as f32),
                (direita, y as f32),
                (x as f32, baixo),
                (direita, baixo),
            ] {
                let c = match &grad {
                    Some(g) => {
                        let k = match g.direcao {
                            Direcao::Vertical => (py + 0.5) / altura as f32,
                            Direcao::Horizontal => (px + 0.5) / w,
                        };
                        mistura(g.de, g.ate, k.clamp(0.0, 1.0))
                    }
                    None => cor,
                };
                let peca = Peca {
                    x: px,
                    y: py,
                    w: 1.0,
                    h: 1.0,
                    cor: c,
                };
                saida.push((peca, cobertura));
            }
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn franja_suaviza_so_os_cantos_sem_repetir_o_miolo() {
        assert!(franja(100.0, 40.0, 0.0, BRANCO, None).is_empty());
        let cheias = preencher(60.0, 60.0, 30.0, BRANCO, None);
        let bordas = franja(60.0, 60.0, 30.0, BRANCO, None);
        assert!(!bordas.is_empty());
        for (b, cobertura) in &bordas {
            assert!(*cobertura > 0.0 && *cobertura <= 1.0);
            assert!(b.x >= 0.0 && b.x <= 59.0 && b.y >= 0.0 && b.y <= 59.0);
            let repetido = cheias
                .iter()
                .any(|p| b.x >= p.x && b.x < p.x + p.w && b.y >= p.y && b.y < p.y + p.h);
            assert!(!repetido, "{b:?}");
        }
    }

    const BRANCO: Cor = Cor(255, 255, 255);

    fn area(p: &[Peca]) -> f32 {
        p.iter().map(|p| p.w * p.h).sum()
    }

    #[test]
    fn retangulo_liso_e_uma_peca_so() {
        let p = preencher(100.0, 40.0, 0.0, BRANCO, None);
        assert_eq!(
            p,
            vec![Peca {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 40.0,
                cor: BRANCO
            }]
        );
    }

    #[test]
    fn canto_arredondado_tira_area_so_nos_cantos() {
        let reto = area(&preencher(100.0, 40.0, 0.0, BRANCO, None));
        let redondo = preencher(100.0, 40.0, 12.0, BRANCO, None);
        let a = area(&redondo);
        assert!(a < reto && a > reto - 4.0 * 12.0 * 12.0, "{a} de {reto}");
        // Um quarto de círculo: a perda total fica perto de (1 - pi/4) * r² por canto.
        let perda = reto - a;
        let esperado = 4.0 * (1.0 - std::f32::consts::FRAC_PI_4) * 144.0;
        assert!((perda - esperado).abs() < 40.0, "{perda} vs {esperado}");
        // A linha do meio é inteira; a de cima é mais estreita.
        assert!(redondo.iter().any(|p| p.w == 100.0));
        assert!(redondo[0].x > 0.0);
        // Simétrico: tudo é espelhado em x.
        for p in &redondo {
            assert!((p.x - (100.0 - p.x - p.w)).abs() < 1e-3, "{p:?}");
        }
    }

    #[test]
    fn raio_gigante_vira_no_maximo_meia_altura() {
        let p = preencher(100.0, 20.0, 500.0, BRANCO, None);
        assert!(area(&p) > 0.0);
        assert!(p
            .iter()
            .all(|p| p.x >= 0.0 && p.x + p.w <= 100.0 && p.y + p.h <= 20.0));
    }

    #[test]
    fn gradiente_vertical_vai_de_uma_cor_a_outra() {
        let g = Gradiente {
            de: Cor(0, 0, 0),
            ate: Cor(255, 255, 255),
            direcao: Direcao::Vertical,
        };
        let p = preencher(50.0, 64.0, 0.0, BRANCO, Some(g));
        assert_eq!(p.len(), DEGRAUS);
        assert_eq!(p[0].cor, Cor(0, 0, 0));
        assert_eq!(p[p.len() - 1].cor, Cor(255, 255, 255));
        assert!(p
            .windows(2)
            .all(|w| w[1].cor.0 >= w[0].cor.0 && w[1].y > w[0].y));
        assert!((area(&p) - 50.0 * 64.0).abs() < 1e-3);
    }

    #[test]
    fn gradiente_horizontal_troca_os_eixos() {
        let g = Gradiente {
            de: Cor(10, 0, 0),
            ate: Cor(200, 0, 0),
            direcao: Direcao::Horizontal,
        };
        let p = preencher(64.0, 30.0, 0.0, BRANCO, Some(g));
        assert!(p.iter().all(|p| p.h == 30.0 && p.y == 0.0));
        assert!(p
            .windows(2)
            .all(|w| w[1].x > w[0].x && w[1].cor.0 >= w[0].cor.0));
        assert!((area(&p) - 64.0 * 30.0).abs() < 1e-3);
        // Com canto arredondado a cobertura nunca sai da caixa.
        let q = preencher(64.0, 30.0, 10.0, BRANCO, Some(g));
        assert!(q
            .iter()
            .all(|p| p.x >= 0.0 && p.x + p.w <= 64.0 + 1e-3 && p.y + p.h <= 30.0 + 1e-3));
        assert!(area(&q) < 64.0 * 30.0);
    }

    #[test]
    fn formas_vazias_ou_doentes_nao_desenham() {
        assert!(preencher(0.0, 10.0, 0.0, BRANCO, None).is_empty());
        assert!(preencher(f32::NAN, 10.0, 0.0, BRANCO, None).is_empty());
        assert!(anel(10.0, 10.0, 0.0, 0.0, BRANCO).is_empty());
    }

    #[test]
    fn anel_reto_tem_a_area_da_borda() {
        let p = anel(100.0, 40.0, 0.0, 3.0, BRANCO);
        let esperado = 100.0 * 40.0 - 94.0 * 34.0;
        assert!(
            (area(&p) - esperado).abs() < 1e-3,
            "{} vs {esperado}",
            area(&p)
        );
    }

    #[test]
    fn anel_arredondado_nao_sobrepoe_o_miolo() {
        let (w, h, r, bw) = (120.0, 60.0, 14.0, 3.0);
        let borda = anel(w, h, r, bw, BRANCO);
        let miolo = preencher(w - 2.0 * bw, h - 2.0 * bw, r - bw, BRANCO, None);
        let total = preencher(w, h, r, BRANCO, None);
        // borda + miolo cobrem a forma de fora, quase sem sobra nem falta (a diferença é só de arredondamento).
        let soma = area(&borda) + area(&miolo);
        assert!(
            (soma - area(&total)).abs() < 0.04 * area(&total),
            "{soma} vs {}",
            area(&total)
        );
        // Nenhuma peça da borda cai no centro reto do miolo.
        for p in &borda {
            let dentro_x = p.x + p.w > bw + r && p.x < w - bw - r;
            let dentro_y = p.y + p.h > bw + r && p.y < h - bw - r;
            assert!(!(dentro_x && dentro_y), "{p:?}");
        }
    }

    #[test]
    fn borda_larga_demais_vira_forma_cheia() {
        let p = anel(20.0, 20.0, 0.0, 50.0, BRANCO);
        assert!((area(&p) - 400.0).abs() < 1e-3);
    }
}
