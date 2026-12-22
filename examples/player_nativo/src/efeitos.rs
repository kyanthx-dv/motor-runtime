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
use crate::render::Cor;
use serde_json::Value;

pub const DUR_MIN: f64 = 0.05;
pub const DUR_MAX: f64 = 10.0;
pub const MAX_ATIVOS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tipo {
    Tremer { forca: f64 },
    Flash { cor: Cor, alfa: f64 },
    FadeSaida { cor: Cor },
    FadeEntrada { cor: Cor },
    Zoom { forca: f64 },
    Vinheta { cor: Cor, alfa: f64 },
    Tom { cor: Cor, alfa: f64 },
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

/// Lê `{"cor":[..],"duracao":..}` de uma transição de cena.
pub fn ler_transicao(corpo: &Value, onde: &str) -> Result<(Cor, f64), String> {
    let m = corpo
        .as_object()
        .ok_or_else(|| format!("{onde}: transicao precisa ser um objeto"))?;
    for k in m.keys() {
        if k != "cor" && k != "duracao" {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let cor = cor_de(m.get("cor"), onde, Cor(0, 0, 0))?;
    let d = numero(m, "duracao", onde, DUR_MIN, DUR_MAX)?.unwrap_or(0.4);
    Ok((cor, d))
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
            .retain(|(e, t)| *t < e.duracao || matches!(e.tipo, Tipo::FadeSaida { .. }));
        // Um `fade_entrada` novo tira o `fade_saida` que estava segurando a tela.
        if self
            .ativos
            .iter()
            .any(|(e, _)| matches!(e.tipo, Tipo::FadeEntrada { .. }))
        {
            self.ativos
                .retain(|(e, _)| !matches!(e.tipo, Tipo::FadeSaida { .. }));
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
        assert_eq!(ler_transicao(&json!({}), "t").unwrap(), (Cor(0, 0, 0), 0.4));
        assert_eq!(
            ler_transicao(&json!({"cor":[9,9,9],"duracao":1.5}), "t").unwrap(),
            (Cor(9, 9, 9), 1.5)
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
}
