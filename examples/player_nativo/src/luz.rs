//! Luz: a cena escurece (`estado.luz`) e os objetos com `Luz` iluminam à volta deles. Sem SDL.
//!
//! ```json
//! "luz": {"escuro": 0.85, "cor": [18, 24, 60]}
//! "Luz": {"raio": 150, "cor": [255, 200, 120], "forca": 1, "tremor": 0.2}
//! ```
//! - `estado.luz.escuro`: 0 (dia, nada muda) a 1 (só se vê o que está iluminado), número ou nome de uma variável.
//!   `cor`: a cor do escuro. `ligada: false` desliga tudo.
//! - `Luz`: `raio` em pixels do mundo; `cor`; `forca` 0 a 2; `tremor` 0 a 1 (fogo); `dx`/`dy` afastam do centro;
//!   `ligada`. Com `abertura` (graus, 5 a 180) vira lanterna: aponta para `angulo` (graus, 0 = direita, 90 = baixo),
//!   mais o giro do objeto, ou, com `aponta: "anda"`, para onde o objeto (ou o pai dele) anda e, com `"mouse"`,
//!   para onde o jogador mira: o mouse no PC, o joystick no celular (`mira.rs`). O giro do pai também conta.
//! - Objeto com `Brilho` acende sozinho.
//!
//! É um mapa pequeno (um ponto a cada 8 pixels) que multiplica a imagem do mundo: não usa shader, por isso funciona em
//! qualquer aparelho. Não há sombras das paredes. A interface e os textos do mapa não escurecem.
use crate::camera_vista::VistaCamera;
use crate::render::RetF;
use runtime_core::Cena;
use serde_json::Value;
use std::collections::HashMap;

pub const COMPONENTE: &str = "Luz";
/// Pixels lógicos entre um ponto do mapa e o seguinte.
const PASSO: f32 = 8.0;
const RAIO_MAX: f64 = 2000.0;
/// Além disto as luzes mais fracas da lista ficam de fora.
const MAX_LUZES: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aponta {
    Fixa,
    Anda,
    Mouse,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Luz {
    pub raio: f64,
    pub cor: [f64; 3],
    pub forca: f64,
    pub tremor: f64,
    pub desvio: (f64, f64),
    /// Abertura do cone em graus; `None` = para todos os lados.
    pub abertura: Option<f64>,
    pub angulo: f64,
    pub aponta: Aponta,
    pub ligada: bool,
}

pub(crate) fn cor_de(v: &Value, onde: &str) -> Result<[f64; 3], String> {
    let l: Vec<f64> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .filter(|n| (0.0..=255.0).contains(n))
        .collect();
    l.try_into()
        .map_err(|_| format!("{onde}: `cor` é [r, g, b] com números de 0 a 255"))
}

pub(crate) fn numero(v: &Value, k: &str, min: f64, max: f64, onde: &str) -> Result<f64, String> {
    v.as_f64()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("{onde}: `{k}` vai de {min} a {max}"))
}

pub fn ler(v: &Value, onde: &str) -> Result<Luz, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto (raio, cor, forca...)"))?;
    let mut l = Luz {
        raio: 150.0,
        cor: [255.0, 220.0, 160.0],
        forca: 1.0,
        tremor: 0.0,
        desvio: (0.0, 0.0),
        abertura: None,
        angulo: 0.0,
        aponta: Aponta::Fixa,
        ligada: true,
    };
    for (k, v) in m {
        let n = |min, max| numero(v, k, min, max, onde);
        match k.as_str() {
            "raio" => l.raio = n(0.0, RAIO_MAX)?,
            "forca" => l.forca = n(0.0, 2.0)?,
            "tremor" => l.tremor = n(0.0, 1.0)?,
            "dx" => l.desvio.0 = n(-2000.0, 2000.0)?,
            "dy" => l.desvio.1 = n(-2000.0, 2000.0)?,
            "abertura" => l.abertura = Some(n(5.0, 180.0)?),
            "angulo" => l.angulo = n(-1.0e6, 1.0e6)?,
            "cor" => l.cor = cor_de(v, onde)?,
            "aponta" => {
                l.aponta = match v.as_str() {
                    Some("fixa") => Aponta::Fixa,
                    Some("anda") => Aponta::Anda,
                    Some("mouse") => Aponta::Mouse,
                    _ => return Err(format!("{onde}: `aponta` é fixa, anda ou mouse")),
                }
            }
            "ligada" => {
                l.ligada = v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: `ligada` é true ou false"))?;
            }
            _ => return Err(format!("{onde}: não tem o campo \"{k}\"")),
        }
    }
    Ok(l)
}

/// O escuro da cena: quanto (0 a 1) e a cor. `None` = tudo claro.
pub fn ambiente(estado: &Value) -> Result<Option<(f64, [f64; 3])>, String> {
    let Some(v) = estado.get("luz") else {
        return Ok(None);
    };
    let onde = "estado.luz";
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto com `escuro`"))?;
    let (mut escuro, mut cor, mut ligada) = (0.7, [18.0, 24.0, 60.0], true);
    for (k, v) in m {
        match k.as_str() {
            "escuro" => {
                escuro = match v.as_str() {
                    Some(n) => estado
                        .get("vars")
                        .and_then(|x| x.get(n)?.as_f64())
                        .ok_or_else(|| {
                            format!("{onde}: \"{n}\" não é uma variável numérica de estado.vars")
                        })?
                        .clamp(0.0, 1.0),
                    None => numero(v, "escuro", 0.0, 1.0, onde)?,
                }
            }
            "cor" => cor = cor_de(v, onde)?,
            "ligada" => {
                ligada = v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: `ligada` é true ou false"))?;
            }
            _ => return Err(format!("{onde}: não tem o campo \"{k}\"")),
        }
    }
    Ok((ligada && escuro > 0.0).then_some((escuro, cor)))
}

/// Confere `estado.luz` e a `Luz` e o `Brilho` de cada objeto, na carga.
pub fn conferir(cena: &Cena) -> Result<(), String> {
    ambiente(&cena.estado)?;
    for id in cena.ids() {
        let Some(e) = cena.get(id) else { continue };
        if let Some(v) = e.componente(COMPONENTE) {
            ler(&v, &format!("entidade {id}: Luz"))?;
        }
        if let Some(v) = e.componente(crate::brilho::COMPONENTE) {
            crate::brilho::ler(&v, &format!("entidade {id}: Brilho"), true)?;
        }
    }
    Ok(())
}

/// Uma luz já em pixels da tela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foco {
    pub x: f32,
    pub y: f32,
    pub raio: f32,
    pub cor: [f32; 3],
    pub forca: f32,
    /// Direção (radianos) e metade da abertura.
    pub cone: Option<(f32, f32)>,
}

/// Balanço da chama: de -1 a 1, sem repetir à vista. Cada objeto no seu ritmo.
fn chama(t: f64, id: u64) -> f64 {
    let f = id as f64 * 1.7;
    ((t * 9.1 + f).sin() + (t * 15.7 + f * 2.3).sin() * 0.6 + (t * 27.3 + f * 0.7).sin() * 0.4)
        / 2.0
}

/// Para onde cada lanterna que segue o movimento estava virada.
#[derive(Debug, Default)]
pub struct Lanternas(HashMap<u64, f64>);

impl Lanternas {
    pub fn limpar(&mut self) {
        self.0.clear();
    }

    /// As luzes acesas da cena. `vista` = câmera da camada do objeto (`None` = escondido); `giro` em radianos;
    /// `mira`: ver `mira.rs`.
    pub fn focos(
        &mut self,
        cena: &Cena,
        t: f64,
        mira: &crate::mira::Mira,
        vista: impl Fn(u64) -> Option<VistaCamera>,
        giro: impl Fn(u64) -> f64,
    ) -> Vec<Foco> {
        let mut saida = Vec::new();
        for id in cena.query(&["Transform", COMPONENTE]) {
            let Some(l) = cena
                .get(id)
                .and_then(|e| e.componente(COMPONENTE))
                .and_then(|v| ler(&v, "").ok())
                .filter(|l| l.ligada && l.forca > 0.0 && l.raio >= 1.0)
            else {
                continue;
            };
            let (Some(x), Some(y), Some(cam)) = (
                cena.numero(id, "Transform", "x"),
                cena.numero(id, "Transform", "y"),
                vista(id),
            ) else {
                continue;
            };
            let treme = 1.0 + chama(t, id) * l.tremor * 0.25;
            let p = cam.retangulo(RetF {
                x: (x + l.desvio.0) as f32,
                y: (y + l.desvio.1) as f32,
                w: (l.raio * treme) as f32,
                h: 1.0,
            });
            let cone = l.abertura.map(|a| {
                // Ele e os pais, do mais perto para o mais longe.
                let familia = std::iter::successors(Some(id), |f| {
                    cena.numero(*f, "Pai", "id").map(|p| p as u64)
                })
                .take(16);
                let mut anda = || {
                    let v = familia.clone().find_map(|f| {
                        Some((
                            cena.numero(f, "Velocity", "vx")?,
                            cena.numero(f, "Velocity", "vy")?,
                        ))
                    });
                    let antes = self.0.entry(id).or_insert_with(|| l.angulo.to_radians());
                    if let Some((vx, vy)) = v.filter(|v| v.0.hypot(v.1) > 5.0) {
                        *antes = vy.atan2(vx);
                    }
                    *antes
                };
                let base = match l.aponta {
                    Aponta::Fixa => l.angulo.to_radians() + familia.clone().map(&giro).sum::<f64>(),
                    Aponta::Mouse => mira
                        .angulo("", (x + l.desvio.0, y + l.desvio.1))
                        .unwrap_or_else(&mut anda),
                    Aponta::Anda => anda(),
                };
                (base as f32, (a.to_radians() / 2.0) as f32)
            });
            saida.push(Foco {
                x: p.x,
                y: p.y,
                raio: p.w,
                cor: l.cor.map(|c| c as f32),
                forca: (l.forca * (1.0 + chama(t + 3.1, id) * l.tremor * 0.3)) as f32,
                cone,
            });
        }
        saida
    }
}

/// O mapa pronto: colunas, linhas, tamanho que ocupa na tela e os pixels RGBA.
pub struct Mapa {
    pub w: u32,
    pub h: u32,
    pub destino: RetF,
    pub rgba: Vec<u8>,
}

/// Quanto a luz vale a `d` do centro (0 a 1 do raio): cheia no meio, some suave na borda.
fn queda(d: f32) -> f32 {
    let k = (1.0 - d * d).max(0.0);
    k * k
}

pub fn mapa(ambiente: (f64, [f64; 3]), focos: &[Foco], tela: (f32, f32)) -> Mapa {
    let (w, h) = (
        (tela.0 / PASSO).ceil().max(1.0) as usize + 1,
        (tela.1 / PASSO).ceil().max(1.0) as usize + 1,
    );
    let (escuro, cor) = ambiente;
    let base = cor.map(|c| ((1.0 - escuro) * 255.0 + escuro * c * (1.0 - escuro * 0.75)) as f32);
    let mut m = vec![base; w * h];
    // O centro do ponto (0, 0) cai no canto da tela.
    let mut acesos: Vec<&Foco> = focos
        .iter()
        .filter(|f| {
            f.raio >= 1.0
                && f.x + f.raio > 0.0
                && f.y + f.raio > 0.0
                && f.x - f.raio < tela.0
                && f.y - f.raio < tela.1
        })
        .collect();
    if acesos.len() > MAX_LUZES {
        acesos.sort_by(|a, b| (b.raio * b.forca).total_cmp(&(a.raio * a.forca)));
        acesos.truncate(MAX_LUZES);
    }
    for f in acesos {
        let faixa = |c: f32, n: usize| {
            let a = ((c - f.raio) / PASSO).floor().max(0.0) as usize;
            let b = ((c + f.raio) / PASSO).ceil().max(0.0) as usize;
            (a.min(n), (b + 1).min(n))
        };
        let ((x0, x1), (y0, y1)) = (faixa(f.x, w), faixa(f.y, h));
        for j in y0..y1 {
            for i in x0..x1 {
                let (dx, dy) = (i as f32 * PASSO - f.x, j as f32 * PASSO - f.y);
                let d = dx.hypot(dy);
                let mut a = queda(d / f.raio) * f.forca;
                if a <= 0.0 {
                    continue;
                }
                if let Some((dir, meia)) = f.cone {
                    let mut dif = (dy.atan2(dx) - dir).rem_euclid(std::f32::consts::TAU);
                    if dif > std::f32::consts::PI {
                        dif = std::f32::consts::TAU - dif;
                    }
                    // Borda do cone suave; colado ao objeto, ilumina para todos os lados.
                    let borda = ((meia * 1.15 - dif) / (meia * 0.35).max(0.05)).clamp(0.0, 1.0);
                    let perto = (1.0 - d / (PASSO * 5.0)).clamp(0.0, 1.0);
                    a *= borda.max(perto);
                }
                let p = &mut m[j * w + i];
                for (p, c) in p.iter_mut().zip(f.cor) {
                    *p += c * a;
                }
            }
        }
    }
    let rgba = m
        .iter()
        .flat_map(|p| {
            // Luz forte demais num canal passa para os outros: o centro fica branco, e não uma mancha de cor.
            let sobra: f32 = p.iter().map(|c| (c - 255.0).max(0.0)).sum::<f32>() * 0.25;
            let c = |i: usize| (p[i] + sobra).clamp(0.0, 255.0) as u8;
            [c(0), c(1), c(2), 255]
        })
        .collect();
    Mapa {
        w: w as u32,
        h: h as u32,
        destino: RetF {
            x: -PASSO / 2.0,
            y: -PASSO / 2.0,
            w: w as f32 * PASSO,
            h: h as f32 * PASSO,
        },
        rgba,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn em(m: &Mapa, x: f32, y: f32) -> [u8; 3] {
        let i = ((y / PASSO).round() as usize * m.w as usize + (x / PASSO).round() as usize) * 4;
        [m.rgba[i], m.rgba[i + 1], m.rgba[i + 2]]
    }

    fn foco(x: f32, y: f32, raio: f32) -> Foco {
        Foco {
            x,
            y,
            raio,
            cor: [255.0; 3],
            forca: 1.0,
            cone: None,
        }
    }

    #[test]
    fn dia_nao_tem_mapa_e_escuro_vem_de_variavel() {
        assert_eq!(ambiente(&json!({})).unwrap(), None);
        assert_eq!(ambiente(&json!({"luz": {"escuro": 0}})).unwrap(), None);
        assert_eq!(ambiente(&json!({"luz": {"ligada": false}})).unwrap(), None);
        let e = json!({"vars": {"noite": 0.5}, "luz": {"escuro": "noite", "cor": [0, 0, 0]}});
        assert_eq!(ambiente(&e).unwrap(), Some((0.5, [0.0; 3])));
        assert!(ambiente(&json!({"luz": {"escuro": "nada"}})).is_err());
        assert!(ambiente(&json!({"luz": {"x": 1}})).is_err());
    }

    #[test]
    fn ilumina_perto_e_deixa_escuro_longe() {
        let m = mapa(
            (1.0, [0.0; 3]),
            &[foco(400.0, 200.0, 100.0)],
            (800.0, 450.0),
        );
        assert_eq!(em(&m, 400.0, 200.0), [255; 3]);
        assert_eq!(em(&m, 400.0, 320.0), [0; 3]);
        let (perto, longe) = (em(&m, 432.0, 200.0)[0], em(&m, 472.0, 200.0)[0]);
        assert!(perto > longe && longe > 0, "{perto} {longe}");
        assert!((m.w as f32 - 1.0) * PASSO >= 800.0);
    }

    #[test]
    fn lanterna_so_ilumina_para_onde_aponta() {
        let f = Foco {
            cone: Some((0.0, 0.5)),
            ..foco(400.0, 200.0, 200.0)
        };
        let m = mapa((1.0, [0.0; 3]), &[f], (800.0, 450.0));
        assert!(em(&m, 480.0, 200.0)[0] > 100);
        assert_eq!(em(&m, 320.0, 200.0), [0; 3]);
        assert_eq!(em(&m, 400.0, 280.0), [0; 3]);
    }

    #[test]
    fn luz_fora_da_tela_e_fonte_no_canto_nao_estouram() {
        let l = [
            foco(-500.0, -500.0, 100.0),
            foco(0.0, 0.0, 60.0),
            foco(800.0, 450.0, 3000.0),
        ];
        assert_eq!(mapa((0.5, [0.0; 3]), &l, (800.0, 450.0)).rgba.len() % 4, 0);
    }

    #[test]
    fn le_e_recusa() {
        let l = ler(&json!({"raio": 80, "abertura": 60, "aponta": "anda"}), "x").unwrap();
        assert_eq!(
            (l.raio, l.abertura, l.aponta),
            (80.0, Some(60.0), Aponta::Anda)
        );
        for ruim in [
            json!({"raio": -1}),
            json!({"cor": [1, 2]}),
            json!({"aponta": "lua"}),
            json!({"brilho": 1}),
        ] {
            assert!(ler(&ruim, "x").is_err(), "{ruim}");
        }
    }
}
