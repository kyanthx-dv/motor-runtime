//! Camadas com paralaxe (`estado.camadas`): fundo e primeiro plano feitos de formas, que andam em velocidades
//! diferentes da câmera. Sem SDL.
//!
//! ```json
//! "camadas": [
//!   {"id": "ceu", "fator": 0, "itens": [{"x":0,"y":0,"w":800,"h":450,"cor":[20,24,60]}]},
//!   {"id": "montes", "fator": [0.3, 0.1], "repetir": 900,
//!    "itens": [{"forma":"circulo","x":200,"y":420,"raio":160,"cor":[40,50,100]}]},
//!   {"id": "folhas", "fator": 1.4, "frente": true, "opacidade": 0.5, "itens": [...]}
//! ]
//! ```
//! - Ordem: as camadas desenham na ordem da lista, atrás do mundo; com `frente: true` desenham por cima dele.
//! - `fator`: número (x e y) ou `[fx, fy]`; cada valor pode ser o NOME de uma variável numérica de `estado.vars`,
//!   para mudar a paralaxe durante o jogo (por regra ou script).
//! - Desligar: `ativa: false` esconde a camada; `paralaxe: false` mantém a camada mas sem paralaxe (ela anda junto
//!   com o mundo, como `fator` 1); `se` (condições de `vars`, como nas regras) liga e desliga a camada em jogo.
//!   Também dá para desligar todas as camadas de uma vez com `"camadas_ativas": false` em `estado`.
//! - `fator` (detalhe): 1 acompanha o mundo; 0 fica parado na tela; 0,3 anda devagar (parece
//!   longe); acima de 1 anda mais rápido que o mundo (parece perto, só faz sentido na frente).
//! - `repetir`: largura (em unidades da camada) depois da qual o desenho se repete na horizontal, sem fim.
//! - `opacidade` da camada (0 a 1) multiplica o `alfa` de cada item.
//! - Itens: `forma` = `retangulo` (padrão: `x`, `y`, `w`, `h`), `arredondado` (idem + `raio`) ou `circulo`
//!   (`x`, `y` = centro, `raio`); `cor` [r,g,b]; `alfa` (0 a 1). `raio` vai até 256.
//! - Imagem: `{"forma": "imagem", "arquivo": "sprites/ceu.png", "x": 0, "y": 0, "w": 800, "h": 450}`. Com `repetir`
//!   igual a `w`, encaixa sem fim.
//! - `vento`: pixels por segundo que a camada anda sozinha para os lados (nuvens).
//! - Objetos: `"Camada": {"nome": "montes"}` põe o objeto (e os filhos) na camada com esse `id`: ele desenha junto com
//!   ela, por cima dos itens, com a mesma paralaxe e opacidade, e some quando ela some. Sem o componente, ou com um nome que não
//!   existe, fica no mundo. A paralaxe só muda o desenho: a física continua na posição verdadeira. Uma camada só para
//!   objetos não precisa de `itens`.
//! - Limites: 32 camadas, 64 itens por camada, 64 repetições visíveis por item.
use crate::camera_vista::VistaCamera;
use crate::forma;
use crate::regras::{self, Condicao};
use crate::render::{Cor, ItemDesenho, RetF, SpriteHandle};
use runtime_core::Cena;
use serde_json::Value;
use std::collections::HashMap;

pub const MAX_CAMADAS: usize = 32;
pub const MAX_ITENS: usize = 64;
const MAX_COPIAS: i64 = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum Forma {
    Retangulo,
    Arredondado(f32),
    /// Círculo: `w` e `h` são o diâmetro e (`x`, `y`) o canto da caixa.
    Circulo,
    /// PNG de `assets/`.
    Imagem(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub forma: Forma,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub cor: Cor,
    pub alfa: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fator {
    Fixo(f64),
    Var(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Camada {
    pub id: String,
    /// Pixels por segundo que anda sozinha.
    pub vento: f64,
    pub fator: (Fator, Fator),
    pub ativa: bool,
    pub paralaxe: bool,
    se: Vec<Condicao>,
    pub frente: bool,
    pub repetir: Option<f32>,
    pub opacidade: f32,
    pub itens: Vec<Item>,
}

fn numero(v: &Value, onde: &str, k: &str, min: f64, max: f64) -> Result<f64, String> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= min && *n <= max)
        .ok_or_else(|| format!("{onde}: `{k}` precisa ser um número de {min} a {max}"))
}

fn cor(v: &Value, onde: &str) -> Result<Cor, String> {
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

fn item(v: &Value, onde: &str) -> Result<Item, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    for k in m.keys() {
        if ![
            "forma", "x", "y", "w", "h", "raio", "cor", "alfa", "arquivo",
        ]
        .contains(&k.as_str())
        {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let g = |k: &str, min: f64, max: f64| -> Result<Option<f32>, String> {
        m.get(k)
            .map(|v| numero(v, onde, k, min, max).map(|n| n as f32))
            .transpose()
    };
    let x = g("x", -1.0e6, 1.0e6)?.ok_or_else(|| format!("{onde}: falta `x`"))?;
    let y = g("y", -1.0e6, 1.0e6)?.ok_or_else(|| format!("{onde}: falta `y`"))?;
    let raio = g("raio", 0.0, f64::from(forma::RAIO_MAX))?;
    let (forma, x, y, w, h) = match m.get("forma").map(Value::as_str) {
        None | Some(Some("retangulo")) => (
            Forma::Retangulo,
            x,
            y,
            g("w", 1.0, 1.0e5)?.ok_or_else(|| format!("{onde}: falta `w`"))?,
            g("h", 1.0, 1.0e5)?.ok_or_else(|| format!("{onde}: falta `h`"))?,
        ),
        Some(Some("arredondado")) => (
            Forma::Arredondado(
                raio.ok_or_else(|| format!("{onde}: arredondado precisa de `raio`"))?,
            ),
            x,
            y,
            g("w", 1.0, 1.0e5)?.ok_or_else(|| format!("{onde}: falta `w`"))?,
            g("h", 1.0, 1.0e5)?.ok_or_else(|| format!("{onde}: falta `h`"))?,
        ),
        Some(Some("circulo")) => {
            let r = raio
                .filter(|r| *r >= 1.0)
                .ok_or_else(|| format!("{onde}: círculo precisa de `raio` (1 a 256)"))?;
            (Forma::Circulo, x - r, y - r, 2.0 * r, 2.0 * r)
        }
        Some(Some("imagem")) => {
            let arq = m
                .get("arquivo")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{onde}: imagem precisa de `arquivo`"))?;
            runtime_core::sprite::validar_caminho(arq).map_err(|e| format!("{onde}: {e}"))?;
            (
                Forma::Imagem(arq.to_string()),
                x,
                y,
                g("w", 1.0, 1.0e5)?.ok_or_else(|| format!("{onde}: falta `w`"))?,
                g("h", 1.0, 1.0e5)?.ok_or_else(|| format!("{onde}: falta `h`"))?,
            )
        }
        _ => {
            return Err(format!(
                "{onde}: `forma` é \"retangulo\", \"arredondado\", \"circulo\" ou \"imagem\""
            ))
        }
    };
    let cor = match (&forma, m.get("cor")) {
        (Forma::Imagem(_), None) => Cor(255, 255, 255),
        (_, c) => cor(c.ok_or_else(|| format!("{onde}: falta `cor`"))?, onde)?,
    };
    Ok(Item {
        forma,
        x,
        y,
        w,
        h,
        cor,
        alfa: g("alfa", 0.0, 1.0)?.unwrap_or(1.0),
    })
}

/// Lê `estado.camadas`. Ausente = sem camadas.
pub fn ler(estado: &Value) -> Result<Vec<Camada>, String> {
    if let Some(v) = estado.get("camadas_ativas") {
        v.as_bool().ok_or("estado.camadas_ativas é true ou false")?;
    }
    let Some(v) = estado.get("camadas") else {
        return Ok(Vec::new());
    };
    let lista = v
        .as_array()
        .filter(|l| l.len() <= MAX_CAMADAS)
        .ok_or_else(|| format!("estado.camadas: lista de até {MAX_CAMADAS} camadas"))?;
    let mut saida = Vec::new();
    for (i, c) in lista.iter().enumerate() {
        let onde = format!("camadas[{i}]");
        let m = c
            .as_object()
            .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
        for k in m.keys() {
            if ![
                "id",
                "fator",
                "frente",
                "repetir",
                "opacidade",
                "itens",
                "ativa",
                "paralaxe",
                "se",
                "vento",
            ]
            .contains(&k.as_str())
            {
                return Err(format!("{onde}: chave desconhecida \"{k}\""));
            }
        }
        let vars = estado.get("vars").cloned().unwrap_or(Value::Null);
        let um = |v: &Value| -> Result<Fator, String> {
            match v.as_str() {
                Some(n) => match vars.get(n) {
                    Some(Value::Number(_)) => Ok(Fator::Var(n.to_string())),
                    _ => Err(format!(
                        "{onde}: `fator` \"{n}\" precisa ser uma variável numérica de estado.vars"
                    )),
                },
                None => numero(v, &onde, "fator", -10.0, 10.0).map(Fator::Fixo),
            }
        };
        let fator = match m.get("fator") {
            None => (Fator::Fixo(1.0), Fator::Fixo(1.0)),
            Some(Value::Array(a)) if a.len() == 2 => (um(&a[0])?, um(&a[1])?),
            Some(v @ Value::Array(_)) => {
                let _ = v;
                return Err(format!("{onde}: `fator` em lista é [fx, fy]"));
            }
            Some(v) => (um(v)?, um(v)?),
        };
        let booleano = |k: &str| -> Result<bool, String> {
            match m.get(k) {
                None => Ok(true),
                Some(v) => v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: `{k}` é true ou false")),
            }
        };
        let nada = Vec::new();
        let itens = match m.get("itens") {
            None => &nada,
            Some(v) => v
                .as_array()
                .filter(|l| l.len() <= MAX_ITENS)
                .ok_or_else(|| format!("{onde}: `itens` é uma lista de até {MAX_ITENS} itens"))?,
        };
        let itens = itens
            .iter()
            .enumerate()
            .map(|(j, it)| item(it, &format!("{onde}.itens[{j}]")))
            .collect::<Result<Vec<_>, _>>()?;
        saida.push(Camada {
            id: m
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            vento: m
                .get("vento")
                .map(|v| numero(v, &onde, "vento", -2000.0, 2000.0))
                .transpose()?
                .unwrap_or(0.0),
            fator,
            ativa: booleano("ativa")?,
            paralaxe: booleano("paralaxe")?,
            se: regras::ler_condicoes(m.get("se"), &onde, &vars)?,
            frente: match m.get("frente") {
                None => false,
                Some(v) => v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: `frente` é true ou false"))?,
            },
            repetir: m
                .get("repetir")
                .map(|v| numero(v, &onde, "repetir", 1.0, 1.0e6).map(|n| n as f32))
                .transpose()?,
            opacidade: m
                .get("opacidade")
                .map(|v| numero(v, &onde, "opacidade", 0.0, 1.0).map(|n| n as f32))
                .transpose()?
                .unwrap_or(1.0),
            itens,
        });
    }
    Ok(saida)
}

/// Imagens usadas pelas camadas.
pub fn imagens(camadas: &[Camada]) -> Vec<String> {
    let mut v: Vec<String> = camadas
        .iter()
        .flat_map(|c| &c.itens)
        .filter_map(|i| match &i.forma {
            Forma::Imagem(a) => Some(a.clone()),
            _ => None,
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Em que camada está cada objeto que não está no mundo (o índice em `camadas`). Os filhos seguem o pai.
pub fn dos_objetos(camadas: &[Camada], cena: &Cena) -> HashMap<u64, usize> {
    let proprias: HashMap<u64, Option<usize>> = cena
        .query(&["Camada"])
        .into_iter()
        .filter_map(|id| {
            let nome = cena.get(id)?.componente("Camada")?;
            let nome = nome.get("nome")?.as_str()?.to_string();
            Some((
                id,
                camadas
                    .iter()
                    .position(|c| !nome.is_empty() && c.id == nome),
            ))
        })
        .collect();
    if proprias.values().all(Option::is_none) {
        return HashMap::new();
    }
    cena.ids()
        .into_iter()
        .filter_map(|id| {
            let mut quem = id;
            for _ in 0..16 {
                if let Some(c) = proprias.get(&quem) {
                    return c.map(|c| (id, c));
                }
                quem = crate::parentes::pai(cena, quem)?;
            }
            None
        })
        .collect()
}

/// Uma camada pronta para o quadro.
#[derive(Debug)]
pub struct Pronta {
    /// Por onde ela (e os objetos dela) são vistos.
    pub vista: VistaCamera,
    pub visivel: bool,
    pub frente: bool,
    pub itens: Vec<ItemDesenho>,
}

/// As camadas para a câmera de agora, na ordem da lista. `t` = segundos de jogo (vento); `textura` acha a imagem.
pub fn desenhar(
    camadas: &[Camada],
    cam: &VistaCamera,
    tela: (f32, f32),
    estado: &Value,
    t: f64,
    textura: impl Fn(&str) -> Option<SpriteHandle>,
) -> Vec<Pronta> {
    let ligadas = estado.get("camadas_ativas").and_then(Value::as_bool) != Some(false);
    let mut saida = Vec::with_capacity(camadas.len());
    let valor = |f: &Fator| match f {
        Fator::Fixo(n) => *n,
        Fator::Var(v) => estado
            .get("vars")
            .and_then(|vs| vs.get(v))
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .unwrap_or(1.0)
            .clamp(-10.0, 10.0),
    };
    for c in camadas {
        let visivel = ligadas && c.ativa && regras::avaliar(&c.se, estado);
        let (fx, fy) = if c.paralaxe {
            (valor(&c.fator.0), valor(&c.fator.1))
        } else {
            (1.0, 1.0)
        };
        let vista = cam.paralaxe(fx, fy);
        let mut itens = Vec::new();
        if !visivel {
            saida.push(Pronta {
                vista,
                visivel,
                frente: c.frente,
                itens,
            });
            continue;
        }
        // Com `repetir`, uma volta inteira cai no mesmo lugar: o número não cresce sem fim.
        let andou = match c.repetir {
            Some(p) => (c.vento * t) % f64::from(p),
            None => c.vento * t,
        } as f32;
        // Fundo parado que cobre a base (céu) também cobre o que a tela ganhou no celular ou em `expandir`.
        let mundo = crate::tela::base_da_tela((f64::from(tela.0), f64::from(tela.1)));
        let (esticar_x, esticar_y) = (cam.parada() || fx == 0.0, cam.parada() || fy == 0.0);
        let alvo = &mut itens;
        for it in &c.itens {
            let mut base = vista.retangulo(RetF {
                x: it.x + andou,
                y: it.y,
                w: it.w,
                h: it.h,
            });
            let antes = base;
            if matches!(it.forma, Forma::Retangulo | Forma::Imagem(_)) {
                if esticar_x && c.repetir.is_none() {
                    ate_a_borda(&mut base.x, &mut base.w, (it.x, it.w), mundo.0, tela.0);
                }
                if esticar_y {
                    ate_a_borda(&mut base.y, &mut base.h, (it.y, it.h), mundo.1, tela.1);
                }
            }
            let mut cresceu = 1.0;
            // Uma imagem cresce por igual (não fica esticada) até cobrir o que a tela ganhou.
            if matches!(it.forma, Forma::Imagem(_)) && antes.w > 0.0 && antes.h > 0.0 {
                let k = (base.w / antes.w).max(base.h / antes.h);
                let (w, h) = (antes.w * k, antes.h * k);
                cresceu = k;
                base = RetF {
                    x: base.x + (base.w - w) / 2.0,
                    y: base.y + (base.h - h) / 2.0,
                    w,
                    h,
                };
            }
            let (px, py, pw, ph) = (base.x, base.y, base.w, base.h);
            if !(pw >= 1.0 && ph >= 1.0) || py > tela.1 || py + ph < 0.0 {
                continue;
            }
            // Cópias na horizontal: o período na tela é `repetir` * zoom da camada.
            let periodo = c.repetir.map(|r| {
                let r2 = vista.retangulo(RetF {
                    x: it.x + andou + r,
                    y: it.y,
                    w: 1.0,
                    h: 1.0,
                });
                ((r2.x - antes.x) * cresceu).max(1.0)
            });
            let (k0, k1) = match periodo {
                None => (0, 0),
                Some(p) => {
                    let k0 = (-(px + pw) / p).ceil() as i64;
                    let k1 = ((tela.0 - px) / p).floor() as i64;
                    (k0, k1.min(k0 + MAX_COPIAS - 1))
                }
            };
            let raio = match &it.forma {
                Forma::Retangulo | Forma::Imagem(_) => 0.0,
                Forma::Arredondado(r) => r * (pw / it.w),
                Forma::Circulo => pw.min(ph) / 2.0,
            };
            let a = ((it.alfa * c.opacidade).clamp(0.0, 1.0) * 255.0).round() as u8;
            if a == 0 {
                continue;
            }
            let pecas = if raio <= 0.0 {
                None
            } else {
                Some(forma::preencher(pw, ph, raio, it.cor, None))
            };
            if let Forma::Imagem(arq) = &it.forma {
                let Some(handle) = textura(arq) else { continue };
                for k in k0..=k1 {
                    let dx = periodo.map_or(0.0, |p| p * k as f32);
                    if px + dx > tela.0 || px + dx + pw < 0.0 {
                        continue;
                    }
                    alvo.push(ItemDesenho::SpriteCor {
                        cor: it.cor,
                        alfa: a,
                        capa: None,
                        handle,
                        recorte: None,
                        destino: RetF {
                            x: px + dx,
                            y: py,
                            w: pw,
                            h: ph,
                        },
                        rotacao: 0.0,
                        flip_x: false,
                        flip_y: false,
                    });
                }
                continue;
            }
            for k in k0..=k1 {
                let dx = periodo.map_or(0.0, |p| p * k as f32);
                if px + dx > tela.0 || px + dx + pw < 0.0 {
                    continue;
                }
                match &pecas {
                    None => alvo.push(poe(
                        it.cor,
                        a,
                        RetF {
                            x: px + dx,
                            y: py,
                            w: pw,
                            h: ph,
                        },
                    )),
                    Some(ps) => {
                        for p in ps {
                            alvo.push(poe(
                                p.cor,
                                a,
                                RetF {
                                    x: px + dx + p.x,
                                    y: py + p.y,
                                    w: p.w,
                                    h: p.h,
                                },
                            ));
                        }
                    }
                }
            }
        }
        saida.push(Pronta {
            vista,
            visivel,
            frente: c.frente,
            itens,
        });
    }
    saida
}

/// Leva cada ponta de um item até a borda da tela, se no jogo ela já encostava na borda da base.
fn ate_a_borda(ini: &mut f32, tam: &mut f32, item: (f32, f32), base: f64, tela: f32) {
    let mut fim = *ini + *tam;
    if item.0 <= 0.0 {
        *ini = ini.min(0.0);
    }
    if f64::from(item.0 + item.1) >= base {
        fim = fim.max(tela);
    }
    *tam = fim - *ini;
}

fn poe(cor: Cor, alfa: u8, r: RetF) -> ItemDesenho {
    if alfa == 255 {
        ItemDesenho::Cor(cor, r)
    } else {
        ItemDesenho::CorAlfa(cor, alfa, r)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    const TELA: (f64, f64) = (800.0, 450.0);

    /// (atrás, na frente), como o jogo põe em volta do mundo.
    fn desenhar(
        c: &[Camada],
        cam: &VistaCamera,
        tela: (f32, f32),
        e: &Value,
    ) -> (Vec<ItemDesenho>, Vec<ItemDesenho>) {
        let (mut atras, mut frente) = (Vec::new(), Vec::new());
        for p in super::desenhar(c, cam, tela, e, 0.0, |_| None) {
            if p.frente { &mut frente } else { &mut atras }.extend(p.itens);
        }
        (atras, frente)
    }

    fn estado_cam(x: f64) -> Value {
        json!({"camera": {"x": x, "y": 225, "zoom": 1}})
    }

    fn retangulos(v: &[ItemDesenho]) -> Vec<RetF> {
        v.iter()
            .map(|i| match i {
                ItemDesenho::Cor(_, r) | ItemDesenho::CorAlfa(_, _, r) => *r,
                _ => panic!("só cores"),
            })
            .collect()
    }

    fn camadas(j: Value) -> Vec<Camada> {
        ler(&json!({"camadas": j})).unwrap()
    }

    #[test]
    fn paralaxe_move_a_camada_pela_fracao_da_camera() {
        let c = camadas(json!([
            {"fator": 0, "itens": [{"x":300,"y":0,"w":10,"h":10,"cor":[1,1,1]}]},
            {"fator": 0.5, "itens": [{"x":300,"y":0,"w":10,"h":10,"cor":[1,1,1]}]},
            {"fator": 1, "itens": [{"x":300,"y":0,"w":10,"h":10,"cor":[1,1,1]}]}]));
        // Câmera parada no centro (400): ninguém se desloca.
        let cam0 = VistaCamera::ler(&estado_cam(400.0), 1.0, TELA);
        let (a, _) = desenhar(&c, &cam0, (800.0, 450.0), &json!({}));
        assert!(retangulos(&a).iter().all(|r| (r.x - 300.0).abs() < 0.01));
        // Câmera andou 200 para a direita.
        let cam = VistaCamera::ler(&estado_cam(600.0), 1.0, TELA);
        let (a, _) = desenhar(&c, &cam, (800.0, 450.0), &json!({}));
        let xs: Vec<f32> = retangulos(&a).iter().map(|r| r.x).collect();
        assert!((xs[0] - 300.0).abs() < 0.01, "fator 0 não anda: {xs:?}");
        assert!((xs[1] - 200.0).abs() < 0.01, "fator 0,5 anda 100: {xs:?}");
        assert!((xs[2] - 100.0).abs() < 0.01, "fator 1 anda 200: {xs:?}");
    }

    #[test]
    fn frente_e_fundo_vao_para_listas_diferentes() {
        let c = camadas(json!([
            {"itens": [{"x":0,"y":0,"w":10,"h":10,"cor":[1,1,1]}]},
            {"frente": true, "opacidade": 0.5, "itens": [{"x":0,"y":0,"w":10,"h":10,"cor":[2,2,2]}]}]));
        let cam = VistaCamera::identidade(TELA);
        let (atras, frente) = desenhar(&c, &cam, (800.0, 450.0), &json!({}));
        assert_eq!(atras.len(), 1);
        assert!(matches!(atras[0], ItemDesenho::Cor(..)));
        assert!(matches!(frente[0], ItemDesenho::CorAlfa(_, 128, _)));
    }

    #[test]
    fn repetir_cobre_a_tela_sem_fim() {
        let c = camadas(json!([
            {"fator": 1, "repetir": 300, "itens": [{"x":0,"y":0,"w":50,"h":50,"cor":[1,1,1]}]}]));
        for cx in [400.0, 5000.0, -3000.0] {
            let cam = VistaCamera::ler(&estado_cam(cx), 1.0, TELA);
            let (a, _) = desenhar(&c, &cam, (800.0, 450.0), &json!({}));
            let r = retangulos(&a);
            // Em 800 px com período 300 sempre aparecem 2 ou 3 cópias, espaçadas de 300.
            assert!((2..=3).contains(&r.len()), "cx {cx}: {}", r.len());
            assert!(r.windows(2).all(|w| (w[1].x - w[0].x - 300.0).abs() < 0.01));
        }
    }

    #[test]
    fn circulo_e_arredondado_viram_faixas_dentro_da_caixa() {
        let c = camadas(json!([
            {"itens": [{"forma":"circulo","x":100,"y":100,"raio":40,"cor":[9,9,9]}]},
            {"itens": [{"forma":"arredondado","x":300,"y":50,"w":100,"h":60,"raio":20,"cor":[9,9,9]}]}]));
        let cam = VistaCamera::identidade(TELA);
        let (a, _) = desenhar(&c, &cam, (800.0, 450.0), &json!({}));
        let r = retangulos(&a);
        assert!(r.len() > 20);
        let (circ, arr): (Vec<&RetF>, Vec<&RetF>) = r.iter().partition(|r| r.x < 200.0);
        assert!(circ
            .iter()
            .all(|r| r.x >= 60.0 - 0.01 && r.x + r.w <= 140.0 + 0.01));
        assert!(circ
            .iter()
            .all(|r| r.y >= 60.0 - 0.01 && r.y + r.h <= 140.0 + 0.01));
        let area: f32 = circ.iter().map(|r| r.w * r.h).sum();
        let esperado = std::f32::consts::PI * 40.0 * 40.0;
        assert!(
            (area - esperado).abs() / esperado < 0.06,
            "{area} vs {esperado}"
        );
        let area2: f32 = arr.iter().map(|r| r.w * r.h).sum();
        assert!(area2 < 6000.0 && area2 > 5500.0);
    }

    #[test]
    fn fator_por_variavel_desligar_e_sem_paralaxe() {
        let base = json!({"vars": {"vel": 0.5, "ligada": 1}, "camadas": [
            {"fator": "vel", "itens": [{"x":300,"y":0,"w":10,"h":10,"cor":[1,1,1]}]}]});
        let c = ler(&base).unwrap();
        let cam = VistaCamera::ler(&estado_cam(600.0), 1.0, TELA);
        let x = |e: &Value, c: &[Camada]| retangulos(&desenhar(c, &cam, (800.0, 450.0), e).0)[0].x;
        assert!((x(&base, &c) - 200.0).abs() < 0.01);
        // Mudar a variável muda a paralaxe sem reler nada.
        let mut e2 = base.clone();
        e2["vars"]["vel"] = json!(0.0);
        assert!((x(&e2, &c) - 300.0).abs() < 0.01);
        // `paralaxe: false`: anda junto com o mundo.
        let sem = ler(
            &json!({"vars": {}, "camadas": [{"fator": 0, "paralaxe": false,
            "itens": [{"x":300,"y":0,"w":10,"h":10,"cor":[1,1,1]}]}]}),
        )
        .unwrap();
        assert!((x(&json!({}), &sem) - 100.0).abs() < 0.01);
        // `ativa: false`, `se` e `camadas_ativas`.
        let off = ler(&json!({"vars": {"ligada": 1}, "camadas": [
            {"ativa": false, "itens": [{"x":300,"y":0,"w":10,"h":10,"cor":[1,1,1]}]},
            {"se": [{"variavel":"ligada","op":"==","valor":1}],
             "itens": [{"x":300,"y":0,"w":10,"h":10,"cor":[1,1,1]}]}]}))
        .unwrap();
        let mut e = json!({"vars": {"ligada": 1}});
        assert_eq!(desenhar(&off, &cam, (800.0, 450.0), &e).0.len(), 1);
        e["vars"]["ligada"] = json!(0);
        assert_eq!(desenhar(&off, &cam, (800.0, 450.0), &e).0.len(), 0);
        e["vars"]["ligada"] = json!(1);
        e["camadas_ativas"] = json!(false);
        assert_eq!(desenhar(&off, &cam, (800.0, 450.0), &e).0.len(), 0);
        // Variável inexistente ou não numérica é recusada na carga.
        assert!(ler(&json!({"vars": {}, "camadas": [{"fator": "nada",
            "itens": [{"x":0,"y":0,"w":1,"h":1,"cor":[1,1,1]}]}]}))
        .unwrap_err()
        .contains("nada"));
    }

    #[test]
    fn fora_da_tela_nao_gera_nada() {
        let c = camadas(
            json!([{"itens": [{"x":5000,"y":0,"w":10,"h":10,"cor":[1,1,1]},
            {"x":0,"y":900,"w":10,"h":10,"cor":[1,1,1]}]}]),
        );
        let (a, _) = desenhar(
            &c,
            &VistaCamera::identidade(TELA),
            (800.0, 450.0),
            &json!({}),
        );
        assert!(a.is_empty());
    }

    #[test]
    fn contrato_ruim_e_recusado() {
        let ruim = |j: Value| ler(&json!({"camadas": j})).unwrap_err();
        let it = json!({"x":0,"y":0,"w":1,"h":1,"cor":[1,1,1]});
        assert!(ruim(json!(1)).contains("lista"));
        assert!(ruim(json!([{"itens":1}])).contains("itens"));
        assert!(ruim(json!([{"itens":[it.clone()],"fator":[1]}])).contains("fator"));
        assert!(ruim(json!([{"itens":[it.clone()],"fator":99}])).contains("fator"));
        assert!(ruim(json!([{"itens":[it.clone()],"x":1}])).contains("x"));
        assert!(ruim(json!([{"itens":[it.clone()],"repetir":0}])).contains("repetir"));
        assert!(ruim(json!([{"itens":[{"x":0,"y":0,"w":1,"h":1}]}])).contains("cor"));
        assert!(
            ruim(json!([{"itens":[{"forma":"estrela","x":0,"y":0,"cor":[1,1,1]}]}]))
                .contains("forma")
        );
        assert!(
            ruim(json!([{"itens":[{"forma":"circulo","x":0,"y":0,"cor":[1,1,1]}]}]))
                .contains("raio")
        );
        assert!(
            ruim(json!([{"itens":[{"x":0,"y":0,"w":1,"h":1,"cor":[1,1,300]}]}])).contains("cor")
        );
        assert!(
            ruim(json!([{"itens":[{"forma":"imagem","x":0,"y":0,"w":1,"h":1}]}]))
                .contains("arquivo")
        );
        let muitas: Vec<Value> = (0..33).map(|_| json!({"itens":[it.clone()]})).collect();
        assert!(ruim(json!(muitas)).contains("32"));
    }

    #[test]
    fn ceu_parado_cobre_a_tela_que_cresceu() {
        let e = json!({"camadas": [{"id": "ceu", "fator": 0, "itens": [
            {"x": 0, "y": 0, "w": 800, "h": 450, "cor": [1, 2, 3]},
            {"x": 100, "y": 100, "w": 50, "h": 50, "cor": [4, 5, 6]}]}]});
        let c = ler(&e).unwrap();
        for cam in [
            VistaCamera::identidade((1000.0, 450.0)),
            VistaCamera::ler(&estado_cam(700.0), 1.0, (1000.0, 450.0)),
        ] {
            let (a, _) = desenhar(&c, &cam, (1000.0, 450.0), &json!({}));
            let ItemDesenho::Cor(_, ceu) = &a[0] else {
                panic!("retângulo")
            };
            assert!(ceu.x <= 0.0 && ceu.x + ceu.w >= 1000.0, "{ceu:?}");
            let ItemDesenho::Cor(_, lua) = &a[1] else {
                panic!("retângulo")
            };
            assert_eq!(lua.w, 50.0, "o que não encosta na borda não estica");
        }
    }
}
