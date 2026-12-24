//! Efeitos de tela e de câmera (tremer, flash, fade, pulso de zoom). Sem SDL: o contrato, o relógio dos efeitos e as
//! contas são testáveis sozinhos.
//!
//! Numa regra (`fazer`):
//! ```json
//! {"efeito": {"tipo": "tremer", "forca": 10, "duracao": 0.4}}
//! {"efeito": {"tipo": "flash", "cor": [255,255,255], "alfa": 0.8, "duracao": 0.25}}
//! {"efeito": {"tipo": "fade_saida", "cor": [0,0,0], "duracao": 0.5}}
//! {"efeito": {"tipo": "fade_entrada", "cor": [0,0,0], "duracao": 0.5}}
//! {"efeito": {"tipo": "zoom", "forca": 0.08, "duracao": 0.3}}
//! ```
//! {"efeito": {"tipo": "vinheta", "cor": [200,0,0], "alfa": 0.8, "duracao": 0.5}}
//! {"efeito": {"tipo": "tom", "cor": [255,120,0], "alfa": 0.4, "duracao": 1.5}}
//! - `vinheta`: as bordas da tela ficam na `cor` e voltam ao normal (dano: vermelho; cura: verde).
//! - `tom`: a tela inteira é tingida com a `cor`, sobe até `alfa` no meio e volta (efeito de poção, veneno, fogo).
//! - `tremer`: a câmera balança (`forca` em pixels da tela lógica, até 100) e vai se acalmando até o fim.
//! - `flash`: a tela clareia com a `cor` e volta ao normal (`alfa` de 0 a 1 no começo; padrão 0,8).
//! - `fade_saida`: a tela escurece até a `cor` e FICA assim (some quando a cena muda ou com `fade_entrada`).
//! - `fade_entrada`: a tela começa na `cor` e clareia até o normal.
//! - `zoom`: um pulso de aproximação (`forca` de 0 a 1, padrão 0,08) que volta ao normal.
//! - `duracao` em segundos, de 0,05 a 10. Tremer, flash e zoom só mexem no mundo (o HUD fica parado); flash e
//!   fades cobrem a tela toda.
//! - Troca de cena com transição: `{"ir_para":{"cena":"fase2","transicao":{"cor":[0,0,0],"duracao":0.4}}}` escurece
//!   a tela, troca a cena e clareia de volta (o jogo fica parado durante a saída).
//! - `transicao.tipo`: `fade` (padrão), `seco` (imediata), `cortina_esq`, `cortina_dir`, `cortina_cima`,
//!   `cortina_baixo` (um pano da `cor` cobre a tela andando naquele sentido, a cena troca coberta e o pano segue
//!   para fora) e `circulo` (a cor fecha em círculo até cobrir e abre depois). `duracao` vale para cada metade.
use crate::render::{Cor, RetF};
use serde_json::Value;

pub const DUR_MIN: f64 = 0.05;
pub const DUR_MAX: f64 = 10.0;
pub const MAX_ATIVOS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tipo {
    Tremer {
        forca: f64,
    },
    Flash {
        cor: Cor,
        alfa: f64,
    },
    FadeSaida {
        cor: Cor,
    },
    FadeEntrada {
        cor: Cor,
    },
    Zoom {
        forca: f64,
    },
    Vinheta {
        cor: Cor,
        alfa: f64,
    },
    Tom {
        cor: Cor,
        alfa: f64,
    },
    /// Metade de uma transição em cortina: `saida` cobre (e segura), senão descobre.
    Cortina {
        cor: Cor,
        sentido: Sentido,
        saida: bool,
    },
    /// Metade de uma transição em círculo.
    Circulo {
        cor: Cor,
        saida: bool,
    },
}

impl Tipo {
    /// Fica na tela no fim, até a cena trocar.
    fn segura(&self) -> bool {
        matches!(
            self,
            Tipo::FadeSaida { .. }
                | Tipo::Cortina { saida: true, .. }
                | Tipo::Circulo { saida: true, .. }
        )
    }

    /// Começo de cena: tira quem estava segurando a tela.
    fn descobre(&self) -> bool {
        matches!(
            self,
            Tipo::FadeEntrada { .. }
                | Tipo::Cortina { saida: false, .. }
                | Tipo::Circulo { saida: false, .. }
        )
    }
}

/// Para onde o pano da cortina anda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentido {
    Esq,
    Dir,
    Cima,
    Baixo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoTransicao {
    Fade,
    Seco,
    Cortina(Sentido),
    Circulo,
}

/// `ir_para.transicao`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transicao {
    pub tipo: TipoTransicao,
    pub cor: Cor,
    pub duracao: f64,
}

impl Transicao {
    fn metade(&self, saida: bool) -> Option<Efeito> {
        let cor = self.cor;
        let tipo = match self.tipo {
            TipoTransicao::Seco => return None,
            TipoTransicao::Fade if saida => Tipo::FadeSaida { cor },
            TipoTransicao::Fade => Tipo::FadeEntrada { cor },
            TipoTransicao::Cortina(sentido) => Tipo::Cortina {
                cor,
                sentido,
                saida,
            },
            TipoTransicao::Circulo => Tipo::Circulo { cor, saida },
        };
        Some(Efeito {
            tipo,
            duracao: self.duracao,
        })
    }

    /// Efeito que cobre a cena antes da troca (`None` = troca imediata).
    pub fn saida(&self) -> Option<Efeito> {
        self.metade(true)
    }

    /// Efeito que descobre a cena nova.
    pub fn entrada(&self) -> Option<Efeito> {
        self.metade(false)
    }
}

/// Altura das faixas que desenham o círculo (pixels lógicos).
const FAIXA: f32 = 4.0;

/// O pano da cortina em `k` (0 a 1) da sua metade.
fn pano(sentido: Sentido, saida: bool, k: f32, tela: (f32, f32)) -> RetF {
    let (w, h) = tela;
    // Borda que anda: distância percorrida no sentido do pano (inteira, para não sobrar fresta).
    let (x, y) = ((w * k).round(), (h * k).round());
    let (rx, ry, rw, rh) = match (sentido, saida) {
        (Sentido::Dir, true) => (0.0, 0.0, x, h),
        (Sentido::Dir, false) => (x, 0.0, w - x, h),
        (Sentido::Esq, true) => (w - x, 0.0, x, h),
        (Sentido::Esq, false) => (0.0, 0.0, w - x, h),
        (Sentido::Baixo, true) => (0.0, 0.0, w, y),
        (Sentido::Baixo, false) => (0.0, y, w, h - y),
        (Sentido::Cima, true) => (0.0, h - y, w, y),
        (Sentido::Cima, false) => (0.0, 0.0, w, h - y),
    };
    RetF {
        x: rx,
        y: ry,
        w: rw,
        h: rh,
    }
}

/// Tudo menos um buraco redondo de raio `r` no centro, em faixas horizontais.
fn fora_do_circulo(r: f32, tela: (f32, f32), v: &mut Vec<RetF>) {
    let (w, h) = tela;
    // Coordenadas inteiras: com frações sobrava uma coluna de pixels descoberta na borda.
    let (cx, cy) = ((w / 2.0).floor(), h / 2.0);
    let mut por = |x: f32, y: f32, w: f32, h: f32| {
        if w > 0.0 && h > 0.0 {
            v.push(RetF { x, y, w, h });
        }
    };
    let topo = (cy - r).floor().max(0.0);
    let base = (cy + r).ceil().min(h);
    if base <= topo {
        por(0.0, 0.0, w, h);
        return;
    }
    por(0.0, 0.0, w, topo);
    por(0.0, base, w, h - base);
    let mut y = topo;
    while y < base {
        let alt = FAIXA.min(base - y);
        let d = y + alt / 2.0 - cy;
        let meia = (r * r - d * d).max(0.0).sqrt().round();
        if meia <= 0.0 {
            por(0.0, y, w, alt);
        } else {
            por(0.0, y, cx - meia, alt);
            por(cx + meia, y, w - cx - meia, alt);
        }
        y += alt;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Efeito {
    pub tipo: Tipo,
    pub duracao: f64,
}

fn cor_de(v: Option<&Value>, onde: &str, padrao: Cor) -> Result<Cor, String> {
    let Some(v) = v else { return Ok(padrao) };
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{onde}: `cor` é [r, g, b]"))?;
    let c = |i: usize| {
        a[i].as_u64()
            .filter(|n| *n <= 255)
            .map(|n| n as u8)
            .ok_or_else(|| format!("{onde}: `cor` usa inteiros de 0 a 255"))
    };
    Ok(Cor(c(0)?, c(1)?, c(2)?))
}

fn numero(
    m: &serde_json::Map<String, Value>,
    k: &str,
    onde: &str,
    min: f64,
    max: f64,
) -> Result<Option<f64>, String> {
    match m.get(k) {
        None => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite() && *n >= min && *n <= max)
            .map(Some)
            .ok_or_else(|| format!("{onde}: `{k}` precisa ser um número de {min} a {max}")),
    }
}

/// Lê o corpo de `{"efeito": {...}}`.
pub fn ler_efeito(corpo: &Value, onde: &str) -> Result<Efeito, String> {
    let m = corpo
        .as_object()
        .ok_or_else(|| format!("{onde}: efeito precisa ser um objeto com `tipo`"))?;
    for k in m.keys() {
        if !["tipo", "forca", "cor", "alfa", "duracao"].contains(&k.as_str()) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let nome = m
        .get("tipo")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{onde}: efeito precisa de `tipo`"))?;
    let duracao = numero(m, "duracao", onde, DUR_MIN, DUR_MAX)?;
    let preto = Cor(0, 0, 0);
    let (tipo, padrao) = match nome {
        "tremer" => (
            Tipo::Tremer {
                forca: numero(m, "forca", onde, 0.0, 100.0)?.unwrap_or(8.0),
            },
            0.4,
        ),
        "flash" => (
            Tipo::Flash {
                cor: cor_de(m.get("cor"), onde, Cor(255, 255, 255))?,
                alfa: numero(m, "alfa", onde, 0.0, 1.0)?.unwrap_or(0.8),
            },
            0.25,
        ),
        "fade_saida" => (
            Tipo::FadeSaida {
                cor: cor_de(m.get("cor"), onde, preto)?,
            },
            0.5,
        ),
        "fade_entrada" => (
            Tipo::FadeEntrada {
                cor: cor_de(m.get("cor"), onde, preto)?,
            },
            0.5,
        ),
        "vinheta" => (
            Tipo::Vinheta {
                cor: cor_de(m.get("cor"), onde, Cor(200, 0, 0))?,
                alfa: numero(m, "alfa", onde, 0.0, 1.0)?.unwrap_or(0.8),
            },
            0.5,
        ),
        "tom" => (
            Tipo::Tom {
                cor: cor_de(m.get("cor"), onde, Cor(255, 160, 0))?,
                alfa: numero(m, "alfa", onde, 0.0, 1.0)?.unwrap_or(0.4),
            },
            1.0,
        ),
        "zoom" => (
            Tipo::Zoom {
                forca: numero(m, "forca", onde, 0.0, 1.0)?.unwrap_or(0.08),
            },
            0.3,
        ),
        outro => {
            return Err(format!(
                "{onde}: efeito desconhecido \"{outro}\" (tremer, flash, vinheta, tom, fade_saida, fade_entrada, zoom)"
            ))
        }
    };
    Ok(Efeito {
        tipo,
        duracao: duracao.unwrap_or(padrao),
    })
}

/// Lê `{"tipo":..,"cor":[..],"duracao":..}` de uma transição de cena.
pub fn ler_transicao(corpo: &Value, onde: &str) -> Result<Transicao, String> {
    let m = corpo
        .as_object()
        .ok_or_else(|| format!("{onde}: transicao precisa ser um objeto"))?;
    for k in m.keys() {
        if k != "tipo" && k != "cor" && k != "duracao" {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let tipo = match m.get("tipo").map(Value::as_str) {
        None | Some(Some("fade")) => TipoTransicao::Fade,
        Some(Some("seco")) => TipoTransicao::Seco,
        Some(Some("cortina_esq")) => TipoTransicao::Cortina(Sentido::Esq),
        Some(Some("cortina_dir")) => TipoTransicao::Cortina(Sentido::Dir),
        Some(Some("cortina_cima")) => TipoTransicao::Cortina(Sentido::Cima),
        Some(Some("cortina_baixo")) => TipoTransicao::Cortina(Sentido::Baixo),
        Some(Some("circulo")) => TipoTransicao::Circulo,
        _ => {
            return Err(format!(
                "{onde}: `tipo` é fade, seco, cortina_esq, cortina_dir, cortina_cima, cortina_baixo ou circulo"
            ))
        }
    };
    let cor = cor_de(m.get("cor"), onde, Cor(0, 0, 0))?;
    let duracao = numero(m, "duracao", onde, DUR_MIN, DUR_MAX)?.unwrap_or(0.4);
    Ok(Transicao { tipo, cor, duracao })
}

/// Tela ou câmera por cima do mundo, num quadro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Visual {
    /// Deslocamento da câmera, em pixels da tela lógica.
    pub dx: f64,
    pub dy: f64,
    /// Multiplicador do zoom.
    pub zoom: f64,
}

impl Default for Visual {
    fn default() -> Self {
        Self {
            dx: 0.0,
            dy: 0.0,
            zoom: 1.0,
        }
    }
}

#[derive(Debug, Default)]
pub struct Efeitos {
    ativos: Vec<(Efeito, f64)>,
    semente: u64,
}

impl Efeitos {
    pub fn iniciar(&mut self, e: Efeito) {
        // Cobrir a tela enquanto a entrada da cena ainda descobre: a entrada acaba na hora, senão ela tiraria o pano.
        if e.tipo.segura() {
            self.ativos.retain(|(a, _)| !a.tipo.descobre());
        }
        if self.ativos.len() >= MAX_ATIVOS {
            self.ativos.remove(0);
        }
        self.ativos.push((e, 0.0));
    }

    pub fn limpar(&mut self) {
        self.ativos.clear();
    }

    pub fn vazio(&self) -> bool {
        self.ativos.is_empty()
    }

    /// Passa o tempo. Os efeitos acabados saem; `fade_saida` fica no fim (tela cheia) até a cena mudar.
    pub fn avancar(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.25);
        for (e, t) in &mut self.ativos {
            *t = (*t + dt).min(e.duracao);
        }
        self.ativos
            .retain(|(e, t)| *t < e.duracao || e.tipo.segura());
        // Um `fade_entrada` novo tira o `fade_saida` que estava segurando a tela.
        if self.ativos.iter().any(|(e, _)| e.tipo.descobre()) {
            self.ativos.retain(|(e, _)| !e.tipo.segura());
        }
    }

    fn sorteio(&mut self) -> f64 {
        // xorshift: só precisa parecer aleatório, e ser o mesmo em toda máquina.
        let mut x = self.semente | 1;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.semente = x;
        (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    /// Câmera deste quadro: soma dos tremores e dos pulsos de zoom.
    pub fn visual(&mut self) -> Visual {
        let mut v = Visual::default();
        let itens: Vec<(Efeito, f64)> = self.ativos.clone();
        for (e, t) in itens {
            let k = (t / e.duracao).clamp(0.0, 1.0);
            match e.tipo {
                Tipo::Tremer { forca } => {
                    let amp = forca * (1.0 - k);
                    v.dx += self.sorteio() * amp;
                    v.dy += self.sorteio() * amp;
                }
                Tipo::Zoom { forca } => v.zoom *= 1.0 + forca * (std::f64::consts::PI * k).sin(),
                _ => {}
            }
        }
        v
    }

    /// Vinhetas deste quadro: (cor, força de 0 a 1), da mais velha para a mais nova.
    pub fn vinhetas(&self) -> Vec<(Cor, f32)> {
        self.ativos
            .iter()
            .filter_map(|(e, t)| match e.tipo {
                Tipo::Vinheta { cor, alfa } => {
                    let k = (t / e.duracao).clamp(0.0, 1.0);
                    let f = (alfa * (1.0 - k)) as f32;
                    (f > 0.0).then_some((cor, f))
                }
                _ => None,
            })
            .collect()
    }

    /// Retângulos opacos das transições em cortina e círculo, cobrindo a tela lógica `tela`.
    pub fn panos(&self, tela: (f32, f32)) -> Vec<(Cor, RetF)> {
        let mut v = Vec::new();
        for (e, t) in &self.ativos {
            let k = (t / e.duracao).clamp(0.0, 1.0) as f32;
            // Curva suave, a mesma das interfaces.
            let k = k * k * (3.0 - 2.0 * k);
            match e.tipo {
                Tipo::Cortina {
                    cor,
                    sentido,
                    saida,
                } => {
                    let r = pano(sentido, saida, k, tela);
                    if r.w > 0.0 && r.h > 0.0 {
                        v.push((cor, r));
                    }
                }
                Tipo::Circulo { cor, saida } => {
                    let max = (tela.0 / 2.0).hypot(tela.1 / 2.0);
                    let raio = max * if saida { 1.0 - k } else { k };
                    let mut faixas = Vec::new();
                    // Buraco do tamanho da tela inteira: nada a desenhar.
                    if raio < max {
                        fora_do_circulo(raio, tela, &mut faixas);
                    }
                    v.extend(faixas.into_iter().map(|r| (cor, r)));
                }
                _ => {}
            }
        }
        v
    }

    /// Camadas que cobrem a tela inteira (cor e opacidade 0 a 255), de baixo para cima.
    pub fn camadas(&self) -> Vec<(Cor, u8)> {
        let mut c = Vec::new();
        for (e, t) in &self.ativos {
            let k = (t / e.duracao).clamp(0.0, 1.0);
            let (cor, a) = match e.tipo {
                Tipo::Flash { cor, alfa } => (cor, alfa * (1.0 - k)),
                Tipo::FadeSaida { cor } => (cor, k),
                Tipo::FadeEntrada { cor } => (cor, 1.0 - k),
                // Sobe até o meio e volta (seno).
                Tipo::Tom { cor, alfa } => (cor, alfa * (std::f64::consts::PI * k).sin()),
                _ => continue,
            };
            let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            if a > 0 {
                c.push((cor, a));
            }
        }
        c
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn passar(f: &mut Efeitos, mut s: f64) {
        while s > 1e-12 {
            let d = s.min(0.25);
            f.avancar(d);
            s -= d;
        }
    }

    fn le(v: Value) -> Result<Efeito, String> {
        ler_efeito(&v, "t")
    }

    #[test]
    fn vinheta_some_com_o_tempo_e_tom_sobe_e_desce() {
        let v = le(json!({"tipo": "vinheta", "cor": [200, 0, 0], "alfa": 0.8, "duracao": 1.0}))
            .unwrap();
        assert!(matches!(v.tipo, Tipo::Vinheta { alfa, .. } if (alfa - 0.8).abs() < 1e-9));
        let mut f = Efeitos::default();
        f.iniciar(v);
        assert!((f.vinhetas()[0].1 - 0.8).abs() < 1e-6);
        passar(&mut f, 0.5);
        assert!((f.vinhetas()[0].1 - 0.4).abs() < 1e-6);
        passar(&mut f, 0.6);
        assert!(f.vinhetas().is_empty() && f.vazio());
        // Tom: 0 no começo, `alfa` no meio, 0 no fim.
        let mut f = Efeitos::default();
        f.iniciar(
            le(json!({"tipo": "tom", "cor": [255, 0, 0], "alfa": 0.5, "duracao": 2.0})).unwrap(),
        );
        assert!(f.camadas().is_empty(), "começa sem cor");
        passar(&mut f, 1.0);
        assert_eq!(f.camadas(), vec![(Cor(255, 0, 0), 128)]);
        assert!(le(json!({"tipo": "vinheta", "alfa": 2})).is_err());
    }

    #[test]
    fn padroes_de_cada_tipo() {
        assert_eq!(
            le(json!({"tipo":"tremer"})).unwrap(),
            Efeito {
                tipo: Tipo::Tremer { forca: 8.0 },
                duracao: 0.4
            }
        );
        assert_eq!(
            le(json!({"tipo":"flash"})).unwrap(),
            Efeito {
                tipo: Tipo::Flash {
                    cor: Cor(255, 255, 255),
                    alfa: 0.8
                },
                duracao: 0.25
            }
        );
        assert!(matches!(
            le(json!({"tipo":"fade_saida","cor":[1,2,3],"duracao":1})).unwrap(),
            Efeito {
                tipo: Tipo::FadeSaida { cor: Cor(1, 2, 3) },
                ..
            }
        ));
        assert_eq!(le(json!({"tipo":"zoom"})).unwrap().duracao, 0.3);
        assert_eq!(le(json!({"tipo":"fade_entrada"})).unwrap().duracao, 0.5);
    }

    #[test]
    fn rejeita_efeito_ruim() {
        for v in [
            json!(1),
            json!({}),
            json!({"tipo":"explodir"}),
            json!({"tipo":"tremer","forca":101}),
            json!({"tipo":"tremer","forca":-1}),
            json!({"tipo":"tremer","duracao":0}),
            json!({"tipo":"tremer","duracao":11}),
            json!({"tipo":"flash","cor":[1,2]}),
            json!({"tipo":"flash","cor":[1,2,256]}),
            json!({"tipo":"flash","alfa":2}),
            json!({"tipo":"zoom","forca":"x"}),
            json!({"tipo":"zoom","raio":3}),
        ] {
            assert!(le(v.clone()).is_err(), "{v}");
        }
    }

    #[test]
    fn transicao() {
        let fade = |cor, duracao| Transicao {
            tipo: TipoTransicao::Fade,
            cor,
            duracao,
        };
        assert_eq!(
            ler_transicao(&json!({}), "t").unwrap(),
            fade(Cor(0, 0, 0), 0.4)
        );
        assert_eq!(
            ler_transicao(&json!({"cor":[9,9,9],"duracao":1.5}), "t").unwrap(),
            fade(Cor(9, 9, 9), 1.5)
        );
        assert!(ler_transicao(&json!({"duracao":0}), "t").is_err());
        assert!(ler_transicao(&json!({"x":1}), "t").is_err());
        assert!(ler_transicao(&json!(3), "t").is_err());
    }

    #[test]
    fn tremor_acalma_e_acaba() {
        let mut f = Efeitos::default();
        f.iniciar(le(json!({"tipo":"tremer","forca":20,"duracao":1})).unwrap());
        let inicio = f.visual();
        assert!(inicio.dx.abs() <= 20.0 && inicio.dy.abs() <= 20.0);
        assert!(inicio.dx != 0.0 || inicio.dy != 0.0);
        passar(&mut f, 0.5);
        let meio = f.visual();
        assert!(meio.dx.abs() <= 10.0 + 1e-9 && meio.dy.abs() <= 10.0 + 1e-9);
        passar(&mut f, 0.6);
        assert!(f.vazio());
        assert_eq!(f.visual(), Visual::default());
    }

    #[test]
    fn mesmo_tremor_em_toda_maquina() {
        let mut a = Efeitos::default();
        let mut b = Efeitos::default();
        for f in [&mut a, &mut b] {
            f.iniciar(le(json!({"tipo":"tremer"})).unwrap());
        }
        assert_eq!(a.visual(), b.visual());
    }

    #[test]
    fn zoom_sobe_e_volta() {
        let mut f = Efeitos::default();
        f.iniciar(le(json!({"tipo":"zoom","forca":0.2,"duracao":1})).unwrap());
        assert!((f.visual().zoom - 1.0).abs() < 1e-9);
        passar(&mut f, 0.5);
        assert!((f.visual().zoom - 1.2).abs() < 1e-9);
        passar(&mut f, 0.25);
        let z = f.visual().zoom;
        assert!(z > 1.0 && z < 1.2);
        passar(&mut f, 0.5);
        assert!(f.vazio());
    }

    #[test]
    fn flash_comeca_forte_e_some() {
        let mut f = Efeitos::default();
        f.iniciar(le(json!({"tipo":"flash","alfa":1,"duracao":1,"cor":[255,0,0]})).unwrap());
        assert_eq!(f.camadas(), vec![(Cor(255, 0, 0), 255)]);
        passar(&mut f, 0.5);
        let a = f.camadas()[0].1;
        assert!((126..=129).contains(&a), "{a}");
        passar(&mut f, 0.5);
        assert!(f.camadas().is_empty() && f.vazio());
    }

    #[test]
    fn camadas_do_flash_e_dos_fades() {
        let mut f = Efeitos::default();
        f.iniciar(le(json!({"tipo":"fade_entrada","duracao":1,"cor":[0,0,0]})).unwrap());
        assert_eq!(f.camadas(), vec![(Cor(0, 0, 0), 255)]);
        passar(&mut f, 0.5);
        let a = f.camadas()[0].1;
        assert!((126..=129).contains(&a), "{a}");
        passar(&mut f, 0.5);
        assert!(f.camadas().is_empty());
        assert!(f.vazio());
    }

    #[test]
    fn fade_saida_segura_a_tela_ate_a_entrada() {
        let mut f = Efeitos::default();
        f.iniciar(le(json!({"tipo":"fade_saida","duracao":0.5,"cor":[10,20,30]})).unwrap());
        passar(&mut f, 0.25);
        let a = f.camadas()[0].1;
        assert!((126..=129).contains(&a), "{a}");
        passar(&mut f, 5.0);
        assert_eq!(f.camadas(), vec![(Cor(10, 20, 30), 255)]);
        assert!(!f.vazio(), "continua segurando a tela");
        f.iniciar(le(json!({"tipo":"fade_entrada","duracao":0.5,"cor":[10,20,30]})).unwrap());
        f.avancar(0.0);
        assert_eq!(f.camadas(), vec![(Cor(10, 20, 30), 255)]);
        assert_eq!(f.ativos.len(), 1, "o fade de saída foi embora");
    }

    #[test]
    fn limite_de_efeitos_e_limpar() {
        let mut f = Efeitos::default();
        for _ in 0..40 {
            f.iniciar(le(json!({"tipo":"zoom"})).unwrap());
        }
        assert_eq!(f.ativos.len(), MAX_ATIVOS);
        f.limpar();
        assert!(f.vazio());
    }

    #[test]
    fn tempo_enorme_de_um_quadro_nao_pula_o_efeito() {
        let mut f = Efeitos::default();
        f.iniciar(le(json!({"tipo":"tremer","duracao":1})).unwrap());
        f.avancar(100.0); // um engasgo de 100 s vale só 0,25 s de efeito
        assert!(!f.vazio());
    }

    fn transicao_de(tipo: &str) -> Transicao {
        ler_transicao(&json!({"tipo": tipo, "duracao": 1.0}), "t").unwrap()
    }

    fn area_coberta(v: &[(Cor, RetF)]) -> f32 {
        v.iter().map(|(_, r)| r.w * r.h).sum()
    }

    #[test]
    fn tipos_de_transicao() {
        for t in [
            "fade",
            "seco",
            "cortina_esq",
            "cortina_dir",
            "cortina_cima",
            "cortina_baixo",
            "circulo",
        ] {
            let x = transicao_de(t);
            assert_eq!(x.saida().is_none(), t == "seco");
            assert_eq!(x.entrada().is_none(), t == "seco");
        }
        assert!(ler_transicao(&json!({"tipo": "girar"}), "t")
            .unwrap_err()
            .contains("cortina_esq"));
    }

    #[test]
    fn cortina_no_comeco_meio_e_fim() {
        let r = |x: f32, y: f32, w: f32, h: f32| RetF { x, y, w, h };
        // (tipo, cobrindo no meio, descobrindo no meio)
        for (tipo, cobre, descobre) in [
            (
                "cortina_esq",
                r(400.0, 0.0, 400.0, 450.0),
                r(0.0, 0.0, 400.0, 450.0),
            ),
            (
                "cortina_dir",
                r(0.0, 0.0, 400.0, 450.0),
                r(400.0, 0.0, 400.0, 450.0),
            ),
            (
                "cortina_cima",
                r(0.0, 225.0, 800.0, 225.0),
                r(0.0, 0.0, 800.0, 225.0),
            ),
            (
                "cortina_baixo",
                r(0.0, 0.0, 800.0, 225.0),
                r(0.0, 225.0, 800.0, 225.0),
            ),
        ] {
            let t = transicao_de(tipo);
            let tela = (800.0, 450.0);
            let inteira = r(0.0, 0.0, 800.0, 450.0);
            let mut f = Efeitos::default();
            f.iniciar(t.saida().unwrap());
            assert!(f.panos(tela).is_empty(), "{tipo}");
            passar(&mut f, 0.5);
            assert_eq!(f.panos(tela), vec![(Cor(0, 0, 0), cobre)], "{tipo}");
            passar(&mut f, 0.7);
            assert_eq!(f.panos(tela), vec![(Cor(0, 0, 0), inteira)], "{tipo}");
            f.limpar();
            f.iniciar(t.entrada().unwrap());
            assert_eq!(f.panos(tela), vec![(Cor(0, 0, 0), inteira)], "{tipo}");
            passar(&mut f, 0.5);
            assert_eq!(f.panos(tela), vec![(Cor(0, 0, 0), descobre)], "{tipo}");
            passar(&mut f, 0.7);
            assert!(f.vazio(), "{tipo}");
        }
    }

    #[test]
    fn circulo_fecha_ate_cobrir_tudo_e_abre() {
        for tela in [(800.0, 450.0), (450.0, 800.0), (975.0, 450.0)] {
            let total = tela.0 * tela.1;
            let t = transicao_de("circulo");
            let mut f = Efeitos::default();
            f.iniciar(t.saida().unwrap());
            assert!(f.panos(tela).is_empty());
            passar(&mut f, 0.5);
            let meio = area_coberta(&f.panos(tela));
            assert!(meio > total * 0.2 && meio < total * 0.9, "{meio}");
            // O centro segue descoberto no meio do caminho.
            let centro = (tela.0 / 2.0, tela.1 / 2.0);
            assert!(!f.panos(tela).iter().any(|(_, r)| centro.0 > r.x
                && centro.0 < r.x + r.w
                && centro.1 > r.y
                && centro.1 < r.y + r.h));
            passar(&mut f, 0.7);
            assert!((area_coberta(&f.panos(tela)) - total).abs() < 1.0);
            f.limpar();
            f.iniciar(t.entrada().unwrap());
            assert!((area_coberta(&f.panos(tela)) - total).abs() < 1.0);
            passar(&mut f, 1.2);
            assert!(f.vazio());
        }
    }

    #[test]
    fn cobrir_durante_a_entrada_nao_perde_o_pano() {
        let ef = |tipo| Efeito { tipo, duracao: 1.0 };
        let preto = Cor(0, 0, 0);
        let mut f = Efeitos::default();
        f.iniciar(ef(Tipo::FadeEntrada { cor: preto }));
        f.avancar(0.2);
        f.iniciar(ef(Tipo::FadeSaida { cor: preto }));
        for _ in 0..8 {
            f.avancar(0.2);
        }
        assert!(!f.vazio(), "a tela continua coberta até a cena trocar");
        assert!(f.ativos.iter().all(|(e, _)| e.tipo.segura()));
    }
}
