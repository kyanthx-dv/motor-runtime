//! Interface do jogo (`estado.interface`): painéis, textos e barras em árvore, com estilo (cor, gradiente, borda, cantos
//! arredondados, sombra, opacidade) e recorte dos filhos. Sem SDL: a leitura, o layout e a lista de comandos de
//! desenho são testáveis sozinhos.
//!
//! ```json
//! "interface": [
//!   {"id": "loja", "tipo": "painel", "ancora": "centro", "x": 0, "y": 0, "w": 420, "h": 260,
//!    "estilo": {"cor": [40,52,110], "cor2": [18,24,60], "gradiente": "vertical", "raio": 14,
//!               "borda": {"largura": 2, "cor": [255,214,64]},
//!               "sombra": {"x": 0, "y": 6, "cor": [0,0,0], "alfa": 0.5}},
//!    "recorta": true,
//!    "filhos": [
//!      {"tipo": "texto", "texto": "Loja  (moedas: {pontos})", "ancora": "topo", "y": 12,
//!       "fonte": "fontes/X.ttf", "tamanho": 26, "cor": [255,255,255]},
//!      {"tipo": "barra", "valor": "vida", "max": 100, "ancora": "base", "y": -14, "w": 360, "h": 16,
//!       "estilo": {"cor": [20,20,30], "raio": 8}, "preenchimento": {"cor": [255,90,90], "cor2": [200,30,30]}}
//!    ]}
//! ]
//! ```
//! - Posição: `ancora` (`topo_esq` padrão, `topo`, `topo_dir`, `esq`, `centro`, `dir`, `base_esq`, `base`,
//!   `base_dir`) liga o mesmo ponto do elemento ao ponto do PAI (a tela, para elementos da raiz); `x` e `y` são o
//!   deslocamento em pixels a partir dali. `w` e `h` em pixels; painel e barra precisam deles, texto abraça o conteúdo
//!   (largura e altura da linha) se faltarem.
//! - `visivel` (padrão true), `se` (condições de `estado.vars`, como no HUD) e `opacidade` (0 a 1, vale também para
//!   os filhos) controlam o que aparece. `recorta: true` corta tudo o que os filhos desenharem fora da caixa.
//! - `estilo` (painel, barra): `cor`, `cor2` (gradiente de `cor` até `cor2`, `gradiente` vertical ou horizontal),
//!   `raio` (cantos, até 256), `borda` (`largura`, `cor`) e `sombra` (`x`, `y`, `cor`, `alfa`).
//! - `texto`: `{variavel}` vira o valor de `estado.vars`; `fonte` (TTF em `assets/`) com `tamanho`, ou a fonte de
//!   pixels com `escala` (1 a 8); `alinhar` (`esq`, `centro`, `dir`) dentro da caixa (vale quando há `w`); `cor`.
//! - `barra`: `valor` (variável ou número), `max` (variável ou número), `direcao` do enchimento (`direita` padrão,
//!   `esquerda`, `cima`, `baixo`) e `preenchimento` (mesmas chaves de `estilo`; sem `raio` usa o do estilo).
//! - Limites: 256 elementos e 6 níveis de filhos.
use crate::forma::{self, Direcao, Gradiente};
use crate::hud_jogo::{self, Parte};
use crate::regras::{self, Condicao};
use crate::render::{Cor, RetF};
use crate::texto_ttf::{Fonte, TextoTtf};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const MAX_ELEMENTOS: usize = 256;
pub const MAX_NIVEIS: usize = 6;

#[derive(Debug, Clone, PartialEq)]
pub struct Sombra {
    pub x: f32,
    pub y: f32,
    pub cor: Cor,
    pub alfa: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Estilo {
    pub cor: Option<Cor>,
    pub cor2: Option<Cor>,
    pub direcao: Option<Direcao>,
    pub raio: Option<f32>,
    pub borda: Option<(f32, Cor)>,
    pub sombra: Option<Sombra>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alinhar {
    Esq,
    Centro,
    Dir,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextoUi {
    partes: Vec<Parte>,
    pub fonte: Option<String>,
    pub tamanho: f32,
    pub escala: i32,
    pub cor: Cor,
    pub alinhar: Alinhar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enche {
    Direita,
    Esquerda,
    Cima,
    Baixo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Numero {
    Fixo(f64),
    Var(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarraUi {
    pub valor: Numero,
    pub max: Numero,
    pub enche: Enche,
    pub preenchimento: Estilo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tipo {
    Painel,
    Texto(TextoUi),
    Barra(BarraUi),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Elemento {
    pub id: Option<String>,
    pub tipo: Tipo,
    pub x: f32,
    pub y: f32,
    pub ancora: (f32, f32),
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub visivel: bool,
    se: Vec<Condicao>,
    pub opacidade: f32,
    pub recorta: bool,
    pub estilo: Estilo,
    pub filhos: Vec<Elemento>,
    /// Posição do elemento na árvore (ordem de leitura), usada para ligar o mouse ao elemento.
    pub indice: usize,
    /// Reage ao mouse e ao toque (eventos `entrou`, `saiu` e `clicou`).
    pub clicavel: bool,
    pub hover: Option<Variante>,
    pub pressionado: Option<Variante>,
}

/// Mudanças de aparência enquanto o mouse está em cima (`hover`) ou apertando (`pressionado`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Variante {
    pub estilo: Estilo,
    pub opacidade: Option<f32>,
}

/// Um comando de desenho, na ordem em que deve ser executado.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Retângulo com cor e opacidade (0 a 255).
    Ret(Cor, u8, RetF),
    /// Texto com fonte TTF.
    Texto(TextoTtf, u8),
    /// Liga (`Some`) ou desliga (`None`) o recorte: nada é desenhado fora do retângulo.
    Recorte(Option<RetF>),
}

const CHAVES: &[&str] = &[
    "id",
    "tipo",
    "x",
    "y",
    "ancora",
    "w",
    "h",
    "visivel",
    "se",
    "opacidade",
    "recorta",
    "estilo",
    "filhos",
    "clicavel",
    "hover",
    "pressionado",
    "texto",
    "fonte",
    "tamanho",
    "escala",
    "cor",
    "alinhar",
    "valor",
    "max",
    "direcao",
    "preenchimento",
];

fn num(v: &Value, onde: &str, k: &str, min: f64, max: f64) -> Result<f32, String> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= min && *n <= max)
        .map(|n| n as f32)
        .ok_or_else(|| format!("{onde}: `{k}` precisa ser um número de {min} a {max}"))
}

fn cor_de(v: &Value, onde: &str, k: &str) -> Result<Cor, String> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{onde}: `{k}` é [r, g, b]"))?;
    let c = |i: usize| {
        a[i].as_u64()
            .filter(|n| *n <= 255)
            .map(|n| n as u8)
            .ok_or_else(|| format!("{onde}: `{k}` usa inteiros de 0 a 255"))
    };
    Ok(Cor(c(0)?, c(1)?, c(2)?))
}

fn estilo_de(v: &Value, onde: &str) -> Result<Estilo, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    for k in m.keys() {
        if !["cor", "cor2", "gradiente", "raio", "borda", "sombra"].contains(&k.as_str()) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let mut e = Estilo::default();
    if let Some(c) = m.get("cor") {
        e.cor = Some(cor_de(c, onde, "cor")?);
    }
    if let Some(c) = m.get("cor2") {
        if e.cor.is_none() {
            return Err(format!(
                "{onde}: `cor2` precisa de `cor` (o gradiente vai de uma à outra)"
            ));
        }
        e.cor2 = Some(cor_de(c, onde, "cor2")?);
    }
    e.direcao = match m.get("gradiente").map(Value::as_str) {
        None => None,
        Some(Some("vertical")) => Some(Direcao::Vertical),
        Some(Some("horizontal")) => Some(Direcao::Horizontal),
        _ => {
            return Err(format!(
                "{onde}: `gradiente` é \"vertical\" ou \"horizontal\""
            ))
        }
    };
    if let Some(r) = m.get("raio") {
        e.raio = Some(num(r, onde, "raio", 0.0, f64::from(forma::RAIO_MAX))?);
    }
    if let Some(b) = m.get("borda") {
        let bm = b
            .as_object()
            .ok_or_else(|| format!("{onde}.borda: precisa ser um objeto (largura, cor)"))?;
        for k in bm.keys() {
            if k != "largura" && k != "cor" {
                return Err(format!("{onde}.borda: chave desconhecida \"{k}\""));
            }
        }
        let l = num(
            bm.get("largura").unwrap_or(&Value::from(1)),
            &format!("{onde}.borda"),
            "largura",
            1.0,
            32.0,
        )?;
        let c = bm
            .get("cor")
            .map(|c| cor_de(c, &format!("{onde}.borda"), "cor"))
            .transpose()?
            .unwrap_or(Cor(255, 255, 255));
        e.borda = Some((l, c));
    }
    if let Some(s) = m.get("sombra") {
        let sm = s
            .as_object()
            .ok_or_else(|| format!("{onde}.sombra: precisa ser um objeto"))?;
        let o = format!("{onde}.sombra");
        for k in sm.keys() {
            if !["x", "y", "cor", "alfa"].contains(&k.as_str()) {
                return Err(format!("{o}: chave desconhecida \"{k}\""));
            }
        }
        let get = |k: &str, min: f64, max: f64, pad: f64| -> Result<f32, String> {
            sm.get(k)
                .map_or(Ok(pad as f32), |v| num(v, &o, k, min, max))
        };
        e.sombra = Some(Sombra {
            x: get("x", -200.0, 200.0, 0.0)?,
            y: get("y", -200.0, 200.0, 4.0)?,
            alfa: get("alfa", 0.0, 1.0, 0.5)?,
            cor: sm
                .get("cor")
                .map(|c| cor_de(c, &o, "cor"))
                .transpose()?
                .unwrap_or(Cor(0, 0, 0)),
        });
    }
    Ok(e)
}

fn ancora_de(v: Option<&Value>, onde: &str) -> Result<(f32, f32), String> {
    let Some(v) = v else { return Ok((0.0, 0.0)) };
    Ok(match v.as_str() {
        Some("topo_esq") => (0.0, 0.0),
        Some("topo") => (0.5, 0.0),
        Some("topo_dir") => (1.0, 0.0),
        Some("esq") => (0.0, 0.5),
        Some("centro") => (0.5, 0.5),
        Some("dir") => (1.0, 0.5),
        Some("base_esq") => (0.0, 1.0),
        Some("base") => (0.5, 1.0),
        Some("base_dir") => (1.0, 1.0),
        _ => {
            return Err(format!(
                "{onde}: `ancora` é topo_esq, topo, topo_dir, esq, centro, dir, base_esq, base ou base_dir"
            ))
        }
    })
}

fn numero_ou_var(v: Option<&Value>, onde: &str, k: &str, vars: &Value) -> Result<Numero, String> {
    match v {
        Some(Value::String(n)) => match vars.get(n) {
            Some(Value::Number(_)) => Ok(Numero::Var(n.clone())),
            Some(_) => Err(format!(
                "{onde}: variável \"{n}\" de `{k}` precisa ser numérica"
            )),
            None => Err(format!(
                "{onde}: variável \"{n}\" de `{k}` não existe em estado.vars"
            )),
        },
        Some(x) => num(x, onde, k, -1.0e12, 1.0e12).map(|n| Numero::Fixo(f64::from(n))),
        None => Err(format!(
            "{onde}: `{k}` é obrigatório (número ou nome de variável)"
        )),
    }
}

fn elemento(
    v: &Value,
    onde: &str,
    nivel: usize,
    estado: &Value,
    ids: &mut HashSet<String>,
    total: &mut usize,
) -> Result<Elemento, String> {
    let indice = *total;
    *total += 1;
    if *total > MAX_ELEMENTOS {
        return Err(format!(
            "estado.interface: no máximo {MAX_ELEMENTOS} elementos"
        ));
    }
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    for k in m.keys() {
        if !CHAVES.contains(&k.as_str()) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let id = match m.get("id") {
        None => None,
        Some(i) => {
            let i = i
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("{onde}: `id` precisa ser texto não vazio"))?;
            if !ids.insert(i.to_string()) {
                return Err(format!("{onde}: id \"{i}\" repetido"));
            }
            Some(i.to_string())
        }
    };
    let onde = match &id {
        Some(i) => format!("{onde} (\"{i}\")"),
        None => onde.to_string(),
    };
    let vars = estado.get("vars").cloned().unwrap_or(Value::Null);
    let tipo_nome = m
        .get("tipo")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{onde}: `tipo` é obrigatório (painel, texto ou barra)"))?;
    let g = |k: &str, min: f64, max: f64, pad: f64| -> Result<f32, String> {
        m.get(k)
            .map_or(Ok(pad as f32), |v| num(v, &onde, k, min, max))
    };
    let dim = |k: &str| -> Result<Option<f32>, String> {
        m.get(k).map(|v| num(v, &onde, k, 1.0, 10000.0)).transpose()
    };
    let (w, h) = (dim("w")?, dim("h")?);
    let tipo = match tipo_nome {
        "painel" => Tipo::Painel,
        "texto" => {
            let texto = m
                .get("texto")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{onde}: texto precisa de `texto`"))?;
            let partes = hud_jogo::analisar_texto(texto).map_err(|e| format!("{onde}: {e}"))?;
            for p in &partes {
                if let Parte::Var(n) = p {
                    if vars.get(n).is_none() {
                        return Err(format!(
                            "{onde}: variável \"{n}\" não existe em estado.vars"
                        ));
                    }
                }
            }
            let fonte = match m.get("fonte") {
                None => None,
                Some(f) => {
                    let f = f
                        .as_str()
                        .ok_or_else(|| format!("{onde}: `fonte` é o caminho de um .ttf/.otf"))?;
                    runtime_core::sprite::validar_caminho(f)
                        .map_err(|e| format!("{onde}: fonte: {e}"))?;
                    let min = f.to_ascii_lowercase();
                    if !(min.ends_with(".ttf") || min.ends_with(".otf")) {
                        return Err(format!("{onde}: `fonte` precisa terminar em .ttf ou .otf"));
                    }
                    Some(f.to_string())
                }
            };
            let escala = match m.get("escala") {
                None => 1,
                Some(v) => v
                    .as_i64()
                    .filter(|n| (1..=8).contains(n))
                    .ok_or_else(|| format!("{onde}: `escala` é um inteiro de 1 a 8"))?
                    as i32,
            };
            let alinhar = match m.get("alinhar").map(Value::as_str) {
                None | Some(Some("esq")) => Alinhar::Esq,
                Some(Some("centro")) => Alinhar::Centro,
                Some(Some("dir")) => Alinhar::Dir,
                _ => return Err(format!("{onde}: `alinhar` é esq, centro ou dir")),
            };
            Tipo::Texto(TextoUi {
                partes,
                fonte,
                tamanho: g("tamanho", 6.0, 200.0, 20.0)?,
                escala,
                cor: m
                    .get("cor")
                    .map(|c| cor_de(c, &onde, "cor"))
                    .transpose()?
                    .unwrap_or(Cor(255, 255, 255)),
                alinhar,
            })
        }
        "barra" => {
            if w.is_none() || h.is_none() {
                return Err(format!("{onde}: barra precisa de `w` e `h`"));
            }
            let enche = match m.get("direcao").map(Value::as_str) {
                None | Some(Some("direita")) => Enche::Direita,
                Some(Some("esquerda")) => Enche::Esquerda,
                Some(Some("cima")) => Enche::Cima,
                Some(Some("baixo")) => Enche::Baixo,
                _ => {
                    return Err(format!(
                        "{onde}: `direcao` é direita, esquerda, cima ou baixo"
                    ))
                }
            };
            let pre = match m.get("preenchimento") {
                None => Estilo {
                    cor: Some(Cor(80, 200, 120)),
                    ..Estilo::default()
                },
                Some(p) => estilo_de(p, &format!("{onde}.preenchimento"))?,
            };
            Tipo::Barra(BarraUi {
                valor: numero_ou_var(m.get("valor"), &onde, "valor", &vars)?,
                max: numero_ou_var(m.get("max"), &onde, "max", &vars)?,
                enche,
                preenchimento: pre,
            })
        }
        outro => {
            return Err(format!(
                "{onde}: tipo \"{outro}\" desconhecido (painel, texto ou barra)"
            ))
        }
    };
    if matches!(tipo, Tipo::Painel) && (w.is_none() || h.is_none()) {
        return Err(format!("{onde}: painel precisa de `w` e `h`"));
    }
    let estilo = match m.get("estilo") {
        None => Estilo::default(),
        Some(s) => estilo_de(s, &format!("{onde}.estilo"))?,
    };
    let variante = |k: &str| -> Result<Option<Variante>, String> {
        let Some(v) = m.get(k) else { return Ok(None) };
        let o = format!("{onde}.{k}");
        let mut obj = v
            .as_object()
            .cloned()
            .ok_or_else(|| format!("{o}: precisa ser um objeto"))?;
        let opacidade = obj
            .remove("opacidade")
            .map(|x| num(&x, &o, "opacidade", 0.0, 1.0))
            .transpose()?;
        Ok(Some(Variante {
            estilo: estilo_de(&Value::Object(obj), &o)?,
            opacidade,
        }))
    };
    let (hover, pressionado) = (variante("hover")?, variante("pressionado")?);
    let clicavel = match m.get("clicavel") {
        None => hover.is_some() || pressionado.is_some(),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{onde}: `clicavel` é true ou false"))?,
    };
    if clicavel && id.is_none() {
        return Err(format!(
            "{onde}: elemento clicável precisa de `id` (é o nome usado nas regras)"
        ));
    }
    let filhos = match m.get("filhos") {
        None => Vec::new(),
        Some(f) => {
            if nivel + 1 >= MAX_NIVEIS {
                return Err(format!("{onde}: no máximo {MAX_NIVEIS} níveis de filhos"));
            }
            let l = f
                .as_array()
                .ok_or_else(|| format!("{onde}: `filhos` precisa ser uma lista"))?;
            let mut v = Vec::with_capacity(l.len());
            for (i, c) in l.iter().enumerate() {
                v.push(elemento(
                    c,
                    &format!("{onde}.filhos[{i}]"),
                    nivel + 1,
                    estado,
                    ids,
                    total,
                )?);
            }
            v
        }
    };
    Ok(Elemento {
        id,
        tipo,
        x: g("x", -10000.0, 10000.0, 0.0)?,
        y: g("y", -10000.0, 10000.0, 0.0)?,
        ancora: ancora_de(m.get("ancora"), &onde)?,
        w,
        h,
        visivel: match m.get("visivel") {
            None => true,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("{onde}: `visivel` é true ou false"))?,
        },
        se: regras::ler_condicoes(m.get("se"), &onde, &vars)?,
        opacidade: g("opacidade", 0.0, 1.0, 1.0)?,
        recorta: match m.get("recorta") {
            None => false,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("{onde}: `recorta` é true ou false"))?,
        },
        estilo,
        filhos,
        indice,
        clicavel,
        hover,
        pressionado,
    })
}

/// Lê `estado.interface`. Ausente = sem interface.
pub fn ler(estado: &Value) -> Result<Vec<Elemento>, String> {
    let Some(v) = estado.get("interface") else {
        return Ok(Vec::new());
    };
    let lista = v
        .as_array()
        .ok_or_else(|| "estado.interface: precisa ser uma lista de elementos".to_string())?;
    let mut ids = HashSet::new();
    let mut total = 0;
    lista
        .iter()
        .enumerate()
        .map(|(i, e)| {
            elemento(
                e,
                &format!("interface[{i}]"),
                0,
                estado,
                &mut ids,
                &mut total,
            )
        })
        .collect()
}

/// Fontes TTF que a interface usa (para o pacote carregar), sem repetição.
pub fn fontes_usadas(elementos: &[Elemento]) -> Vec<String> {
    fn rec(e: &[Elemento], v: &mut Vec<String>) {
        for x in e {
            if let Tipo::Texto(TextoUi { fonte: Some(f), .. }) = &x.tipo {
                if !v.contains(f) {
                    v.push(f.clone());
                }
            }
            rec(&x.filhos, v);
        }
    }
    let mut v = Vec::new();
    rec(elementos, &mut v);
    v
}

fn interseccao(a: RetF, b: RetF) -> Option<RetF> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    (x1 > x0 && y1 > y0).then_some(RetF {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

fn alfa8(a: f32) -> u8 {
    (a.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn pecas_para_cmds(pecas: Vec<forma::Peca>, origem: (f32, f32), opac: f32, saida: &mut Vec<Cmd>) {
    let a = alfa8(opac);
    if a == 0 {
        return;
    }
    for p in pecas {
        saida.push(Cmd::Ret(
            p.cor,
            a,
            RetF {
                x: origem.0 + p.x,
                y: origem.1 + p.y,
                w: p.w,
                h: p.h,
            },
        ));
    }
}

fn gradiente_de(e: &Estilo) -> Option<Gradiente> {
    match (e.cor, e.cor2) {
        (Some(a), Some(b)) => Some(Gradiente {
            de: a,
            ate: b,
            direcao: e.direcao.unwrap_or(Direcao::Vertical),
        }),
        _ => None,
    }
}

/// Desenha a forma de um estilo (sombra, preenchimento e borda) dentro de `r`.
fn desenhar_forma(e: &Estilo, r: RetF, opac: f32, saida: &mut Vec<Cmd>) {
    let raio = e.raio.unwrap_or(0.0);
    if let Some(s) = &e.sombra {
        let p = forma::preencher(r.w, r.h, raio, s.cor, None);
        pecas_para_cmds(p, (r.x + s.x, r.y + s.y), opac * s.alfa, saida);
    }
    if let Some(c) = e.cor {
        let (largura_borda, cor_borda) = e.borda.unwrap_or((0.0, c));
        if largura_borda > 0.0 {
            // Borda e miolo não se sobrepõem: a opacidade vale igual nos dois.
            let bw = largura_borda.round().max(1.0);
            let miolo = forma::preencher(
                r.w - 2.0 * bw,
                r.h - 2.0 * bw,
                (raio - bw).max(0.0),
                c,
                gradiente_de(e),
            );
            pecas_para_cmds(miolo, (r.x + bw, r.y + bw), opac, saida);
            pecas_para_cmds(
                forma::anel(r.w, r.h, raio, bw, cor_borda),
                (r.x, r.y),
                opac,
                saida,
            );
        } else {
            pecas_para_cmds(
                forma::preencher(r.w, r.h, raio, c, gradiente_de(e)),
                (r.x, r.y),
                opac,
                saida,
            );
        }
    } else if let Some((l, cb)) = e.borda {
        pecas_para_cmds(forma::anel(r.w, r.h, raio, l, cb), (r.x, r.y), opac, saida);
    }
}

/// Tudo o que o desenho precisa saber do jogo.
pub struct Contexto<'a> {
    pub estado: &'a Value,
    pub fontes: &'a HashMap<String, Arc<Fonte>>,
}

fn valor(n: &Numero, estado: &Value) -> f64 {
    match n {
        Numero::Fixo(x) => *x,
        Numero::Var(v) => estado
            .get("vars")
            .and_then(|vs| vs.get(v))
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
    }
}

fn desenhar_texto(t: &TextoUi, caixa: RetF, opac: f32, ctx: &Contexto, saida: &mut Vec<Cmd>) {
    let texto = hud_jogo::expandir(&t.partes, ctx.estado);
    if texto.is_empty() {
        return;
    }
    let a = alfa8(opac);
    if a == 0 {
        return;
    }
    if let Some(nome) = &t.fonte {
        let Some(f) = ctx.fontes.get(nome) else {
            return;
        };
        let Some((x0, x1, _, _)) = crate::menu::caixa_ttf(f, &texto, t.tamanho) else {
            return;
        };
        let (_, _, h_topo, h_base) =
            crate::menu::caixa_ttf(f, "H", t.tamanho).unwrap_or((0.0, 0.0, 0.0, t.tamanho));
        let largura = x1 - x0;
        let x = match t.alinhar {
            Alinhar::Esq => caixa.x,
            Alinhar::Centro => caixa.x + (caixa.w - largura) / 2.0,
            Alinhar::Dir => caixa.x + caixa.w - largura,
        } - x0;
        let y = caixa.y + caixa.h / 2.0 - (h_topo + h_base) / 2.0;
        saida.push(Cmd::Texto(
            TextoTtf {
                fonte: nome.clone(),
                texto,
                x,
                y,
                tamanho: t.tamanho,
                cor: t.cor,
            },
            a,
        ));
    } else {
        let mut tmp = Vec::new();
        crate::fonte::retangulos(&texto, 0, 0, t.escala, &mut tmp);
        let largura = crate::fonte::largura(&texto, t.escala) as f32;
        let altura = (crate::fonte::ALTURA_CELULA * t.escala) as f32;
        let x = match t.alinhar {
            Alinhar::Esq => caixa.x,
            Alinhar::Centro => caixa.x + (caixa.w - largura) / 2.0,
            Alinhar::Dir => caixa.x + caixa.w - largura,
        };
        let y = caixa.y + (caixa.h - altura) / 2.0;
        for (rx, ry, rw, rh) in tmp {
            saida.push(Cmd::Ret(
                t.cor,
                a,
                RetF {
                    x: x + rx as f32,
                    y: y + ry as f32,
                    w: rw as f32,
                    h: rh as f32,
                },
            ));
        }
    }
}

fn desenhar_barra(
    b: &BarraUi,
    e: &Elemento,
    caixa: RetF,
    opac: f32,
    ctx: &Contexto,
    saida: &mut Vec<Cmd>,
) {
    let max = valor(&b.max, ctx.estado);
    let v = valor(&b.valor, ctx.estado);
    let frac = if max > 0.0 && max.is_finite() && v.is_finite() {
        (v / max).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    if frac <= 0.0 {
        return;
    }
    let raio = b.preenchimento.raio.or(e.estilo.raio).unwrap_or(0.0);
    let (largura, altura, dx, dy) = match b.enche {
        Enche::Direita => (caixa.w * frac, caixa.h, 0.0, 0.0),
        Enche::Esquerda => (caixa.w * frac, caixa.h, caixa.w * (1.0 - frac), 0.0),
        Enche::Baixo => (caixa.w, caixa.h * frac, 0.0, 0.0),
        Enche::Cima => (caixa.w, caixa.h * frac, 0.0, caixa.h * (1.0 - frac)),
    };
    let est = Estilo {
        raio: Some(raio),
        sombra: None,
        ..b.preenchimento.clone()
    };
    desenhar_forma(
        &est,
        RetF {
            x: caixa.x + dx,
            y: caixa.y + dy,
            w: largura,
            h: altura,
        },
        opac,
        saida,
    );
}

fn largura_texto(t: &TextoUi, ctx: &Contexto) -> Option<f32> {
    let texto = hud_jogo::expandir(&t.partes, ctx.estado);
    match &t.fonte {
        Some(nome) => {
            let (x0, x1, _, _) = crate::menu::caixa_ttf(ctx.fontes.get(nome)?, &texto, t.tamanho)?;
            Some((x1 - x0).max(1.0))
        }
        None => Some(crate::fonte::largura(&texto, t.escala).max(1) as f32),
    }
}

struct Passo<'a> {
    ctx: &'a Contexto<'a>,
    inter: &'a Interacao,
    alvos: Vec<Alvo>,
}

fn sobrepor(base: &Estilo, o: &Estilo) -> Estilo {
    Estilo {
        cor: o.cor.or(base.cor),
        cor2: o.cor2.or(base.cor2),
        direcao: o.direcao.or(base.direcao),
        raio: o.raio.or(base.raio),
        borda: o.borda.or(base.borda),
        sombra: o.sombra.clone().or_else(|| base.sombra.clone()),
    }
}

fn percorrer(
    elementos: &[Elemento],
    pai: RetF,
    opac_pai: f32,
    recorte: Option<RetF>,
    passo: &mut Passo,
    saida: &mut Vec<Cmd>,
) {
    let ctx = passo.ctx;
    for e in elementos
        .iter()
        .filter(|e| e.visivel && regras::avaliar(&e.se, ctx.estado))
    {
        let (altura_padrao, w_padrao) = match &e.tipo {
            // Texto sem `w`: a caixa abraça o texto, para a âncora posicionar o texto de verdade.
            Tipo::Texto(t) => (
                if t.fonte.is_some() {
                    t.tamanho * 1.3
                } else {
                    (crate::fonte::ALTURA_LINHA * t.escala) as f32
                },
                largura_texto(t, ctx).unwrap_or(pai.w),
            ),
            _ => (pai.h, pai.w),
        };
        let (w, h) = (e.w.unwrap_or(w_padrao), e.h.unwrap_or(altura_padrao));
        let caixa = RetF {
            x: pai.x + e.ancora.0 * (pai.w - w) + e.x,
            y: pai.y + e.ancora.1 * (pai.h - h) + e.y,
            w,
            h,
        };
        // Hover e clique trocam estilo e opacidade só deste elemento (os filhos seguem o estilo deles).
        let sobre = passo.inter.sobre == Some(e.indice);
        let variante = if sobre && passo.inter.pressionado == Some(e.indice) {
            e.pressionado.as_ref().or(e.hover.as_ref())
        } else if sobre {
            e.hover.as_ref()
        } else {
            None
        };
        let estilo = match variante {
            Some(v) => sobrepor(&e.estilo, &v.estilo),
            None => e.estilo.clone(),
        };
        let opac = opac_pai * variante.and_then(|v| v.opacidade).unwrap_or(e.opacidade);
        if e.clicavel {
            let area = match recorte {
                Some(r) => interseccao(r, caixa),
                None => Some(caixa),
            };
            if let Some(area) = area {
                passo.alvos.push(Alvo {
                    indice: e.indice,
                    id: e.id.clone().unwrap_or_default(),
                    area,
                });
            }
        }
        desenhar_forma(&estilo, caixa, opac, saida);
        match &e.tipo {
            Tipo::Painel => {}
            Tipo::Texto(t) => desenhar_texto(t, caixa, opac, ctx, saida),
            Tipo::Barra(b) => desenhar_barra(b, e, caixa, opac, ctx, saida),
        }
        if e.filhos.is_empty() {
            continue;
        }
        if e.recorta {
            let novo = match recorte {
                Some(r) => interseccao(r, caixa),
                None => Some(caixa),
            };
            let Some(novo) = novo else { continue };
            saida.push(Cmd::Recorte(Some(novo)));
            percorrer(&e.filhos, caixa, opac, Some(novo), passo, saida);
            saida.push(Cmd::Recorte(recorte));
        } else {
            percorrer(&e.filhos, caixa, opac, recorte, passo, saida);
        }
    }
}

/// Um elemento clicável na tela neste quadro (já recortado pelos pais).
#[derive(Debug, Clone, PartialEq)]
pub struct Alvo {
    pub indice: usize,
    pub id: String,
    pub area: RetF,
}

/// Quem está sob o ponteiro e quem está sendo apertado (para os estilos `hover` e `pressionado`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Interacao {
    pub sobre: Option<usize>,
    pub pressionado: Option<usize>,
}

pub struct Montagem {
    pub cmds: Vec<Cmd>,
    pub alvos: Vec<Alvo>,
}

/// Monta os comandos de desenho da interface para a tela de `area` pixels lógicos.
pub fn montar(
    elementos: &[Elemento],
    ctx: &Contexto,
    area: (f32, f32),
    inter: &Interacao,
) -> Montagem {
    let mut cmds = Vec::new();
    let tela = RetF {
        x: 0.0,
        y: 0.0,
        w: area.0,
        h: area.1,
    };
    let mut passo = Passo {
        ctx,
        inter,
        alvos: Vec::new(),
    };
    percorrer(elementos, tela, 1.0, None, &mut passo, &mut cmds);
    Montagem {
        cmds,
        alvos: passo.alvos,
    }
}

/// Estado do ponteiro sobre a interface: devolve os eventos `entrou`, `saiu` e `clicou` de cada elemento.
#[derive(Debug, Default)]
pub struct Ponteiro {
    pub alvos: Vec<Alvo>,
    pub inter: Interacao,
    id_sobre: Option<String>,
    id_apertado: Option<String>,
}

pub type EventoUi = (String, &'static str);

impl Ponteiro {
    fn achar(&self, p: (f32, f32)) -> Option<&Alvo> {
        // O último desenhado fica por cima.
        self.alvos.iter().rev().find(|a| {
            p.0 >= a.area.x
                && p.0 < a.area.x + a.area.w
                && p.1 >= a.area.y
                && p.1 < a.area.y + a.area.h
        })
    }

    /// Mouse (ou dedo) passou por `p`.
    pub fn mover(&mut self, p: (f32, f32)) -> Vec<EventoUi> {
        let novo = self.achar(p).map(|a| (a.indice, a.id.clone()));
        let mut ev = Vec::new();
        if novo.as_ref().map(|n| &n.1) != self.id_sobre.as_ref() {
            if let Some(antigo) = self.id_sobre.take() {
                ev.push((antigo, "saiu"));
            }
            if let Some((_, id)) = &novo {
                ev.push((id.clone(), "entrou"));
            }
        }
        self.id_sobre = novo.as_ref().map(|n| n.1.clone());
        self.inter.sobre = novo.map(|n| n.0);
        ev
    }

    /// Botão apertado em `p`.
    pub fn apertar(&mut self, p: (f32, f32)) -> Vec<EventoUi> {
        let ev = self.mover(p);
        self.inter.pressionado = self.inter.sobre;
        self.id_apertado = self.id_sobre.clone();
        ev
    }

    /// Botão solto em `p`: é clique se soltou sobre o mesmo elemento em que apertou.
    pub fn soltar(&mut self, p: (f32, f32)) -> Vec<EventoUi> {
        let mut ev = self.mover(p);
        let apertado = self.id_apertado.take();
        self.inter.pressionado = None;
        if let (Some(a), Some(s)) = (apertado, &self.id_sobre) {
            if &a == s {
                ev.push((a, "clicou"));
            }
        }
        ev
    }

    /// Nada fica em cima nem apertado (dedo levantado, menu aberto, troca de cena).
    pub fn limpar(&mut self) -> Vec<EventoUi> {
        let ev = self
            .id_sobre
            .take()
            .map(|i| (i, "saiu"))
            .into_iter()
            .collect();
        self.id_apertado = None;
        self.inter = Interacao::default();
        self.alvos.clear();
        ev
    }

    /// O dedo saiu da tela: só o `sobre` some (o clique já foi decidido no `soltar`).
    pub fn limpar_sobre(&mut self) -> Vec<EventoUi> {
        self.inter.sobre = None;
        self.id_sobre
            .take()
            .map(|i| (i, "saiu"))
            .into_iter()
            .collect()
    }

    /// Há algum elemento clicável sob o ponteiro (cursor de mãozinha).
    pub fn sobre_algo(&self) -> bool {
        self.id_sobre.is_some()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn estado(interface: Value) -> Value {
        json!({"vars": {"pontos": 7, "vida": 40, "vida_max": 80, "nome": "ana"}, "interface": interface})
    }

    fn montar_json(interface: Value) -> Vec<Cmd> {
        let e = estado(interface);
        let els = ler(&e).unwrap();
        let fontes = HashMap::new();
        montar(
            &els,
            &Contexto {
                estado: &e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &Interacao::default(),
        )
        .cmds
    }

    fn rets(c: &[Cmd]) -> Vec<(Cor, u8, RetF)> {
        c.iter()
            .filter_map(|c| match c {
                Cmd::Ret(cor, a, r) => Some((*cor, *a, *r)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn sem_interface_nada() {
        assert!(ler(&json!({})).unwrap().is_empty());
    }

    #[test]
    fn painel_liso_vira_um_retangulo_na_ancora_certa() {
        let c = montar_json(json!([
            {"tipo":"painel","ancora":"centro","w":200,"h":100,"estilo":{"cor":[10,20,30]}}]));
        assert_eq!(
            rets(&c),
            vec![(
                Cor(10, 20, 30),
                255,
                RetF {
                    x: 300.0,
                    y: 175.0,
                    w: 200.0,
                    h: 100.0
                }
            )]
        );
        let c = montar_json(json!([
            {"tipo":"painel","ancora":"base_dir","x":-10,"y":-10,"w":50,"h":20,"estilo":{"cor":[1,1,1]}}]));
        assert_eq!(
            rets(&c)[0].2,
            RetF {
                x: 740.0,
                y: 420.0,
                w: 50.0,
                h: 20.0
            }
        );
    }

    #[test]
    fn filhos_se_ancoram_no_pai() {
        let c = montar_json(json!([
            {"tipo":"painel","x":100,"y":50,"w":200,"h":100,"estilo":{"cor":[1,1,1]},
             "filhos":[{"tipo":"painel","ancora":"base","y":-5,"w":40,"h":10,"estilo":{"cor":[2,2,2]}}]}]));
        let r = rets(&c);
        assert_eq!(
            r[1].2,
            RetF {
                x: 180.0,
                y: 135.0,
                w: 40.0,
                h: 10.0
            }
        );
    }

    #[test]
    fn opacidade_do_pai_vale_para_os_filhos() {
        let c = montar_json(json!([
            {"tipo":"painel","w":10,"h":10,"opacidade":0.5,"estilo":{"cor":[1,1,1]},
             "filhos":[{"tipo":"painel","w":10,"h":10,"opacidade":0.5,"estilo":{"cor":[2,2,2]}}]}]));
        let r = rets(&c);
        assert_eq!(r[0].1, 128);
        assert_eq!(r[1].1, 64);
    }

    #[test]
    fn invisivel_e_condicao_escondem_o_elemento_e_os_filhos() {
        let c = montar_json(json!([
            {"tipo":"painel","w":10,"h":10,"visivel":false,"estilo":{"cor":[1,1,1]},
             "filhos":[{"tipo":"painel","w":5,"h":5,"estilo":{"cor":[2,2,2]}}]},
            {"tipo":"painel","w":10,"h":10,"se":[{"variavel":"pontos","op":">","valor":100}],"estilo":{"cor":[3,3,3]}},
            {"tipo":"painel","w":10,"h":10,"se":[{"variavel":"pontos","op":"==","valor":7}],"estilo":{"cor":[4,4,4]}}]));
        let r = rets(&c);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0, Cor(4, 4, 4));
    }

    #[test]
    fn gradiente_borda_e_sombra_geram_camadas_na_ordem() {
        let c = montar_json(json!([
            {"tipo":"painel","w":100,"h":40,"estilo":{"cor":[0,0,0],"cor2":[255,255,255],"raio":8,
              "borda":{"largura":2,"cor":[255,0,0]},"sombra":{"x":0,"y":4,"alfa":0.5}}}]));
        let r = rets(&c);
        // Primeiro a sombra (preta, meio transparente), depois o miolo em gradiente, por último a borda.
        assert_eq!(r[0].0, Cor(0, 0, 0));
        assert_eq!(r[0].1, 128);
        assert!(r[0].2.y >= 4.0);
        let borda_ini = r.iter().position(|x| x.0 == Cor(255, 0, 0)).unwrap();
        assert!(borda_ini > 1);
        let miolo: Vec<_> = r[1..borda_ini].iter().map(|x| x.0 .0).collect();
        assert!(miolo.windows(2).all(|w| w[1] >= w[0]), "gradiente cresce");
        assert!(miolo.len() > 4);
        assert!(r[borda_ini..].iter().all(|x| x.0 == Cor(255, 0, 0)));
    }

    #[test]
    fn barra_enche_pela_fracao_em_cada_direcao() {
        let barra = |dir: &str| {
            montar_json(json!([
                {"tipo":"barra","valor":"vida","max":"vida_max","direcao":dir,"w":100,"h":20,
                 "preenchimento":{"cor":[9,9,9]}}]))
        };
        assert_eq!(
            rets(&barra("direita"))[0].2,
            RetF {
                x: 0.0,
                y: 0.0,
                w: 50.0,
                h: 20.0
            }
        );
        assert_eq!(
            rets(&barra("esquerda"))[0].2,
            RetF {
                x: 50.0,
                y: 0.0,
                w: 50.0,
                h: 20.0
            }
        );
        assert_eq!(
            rets(&barra("baixo"))[0].2,
            RetF {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 10.0
            }
        );
        assert_eq!(
            rets(&barra("cima"))[0].2,
            RetF {
                x: 0.0,
                y: 10.0,
                w: 100.0,
                h: 10.0
            }
        );
        // Vazia ou com max inválido: nada de enchimento.
        let vazia = montar_json(json!([
            {"tipo":"barra","valor":0,"max":10,"w":100,"h":20}]));
        assert!(rets(&vazia).is_empty());
        let max0 = montar_json(json!([{"tipo":"barra","valor":5,"max":0,"w":100,"h":20}]));
        assert!(rets(&max0).is_empty());
        // Mais que o máximo trava em 100%.
        let cheia = montar_json(json!([{"tipo":"barra","valor":500,"max":10,"w":100,"h":20}]));
        assert_eq!(rets(&cheia)[0].2.w, 100.0);
    }

    #[test]
    fn texto_de_pixels_expande_variaveis_e_alinha() {
        let c = montar_json(json!([
            {"tipo":"painel","w":400,"h":50,"filhos":[
              {"tipo":"texto","texto":"Oi {nome} {pontos}","w":400,"alinhar":"centro","cor":[5,6,7]}]}]));
        let r = rets(&c);
        assert!(!r.is_empty() && r.iter().all(|x| x.0 == Cor(5, 6, 7)));
        let (min_x, max_x) = r.iter().fold((f32::MAX, f32::MIN), |a, x| {
            (a.0.min(x.2.x), a.1.max(x.2.x + x.2.w))
        });
        let meio = (min_x + max_x) / 2.0;
        assert!((meio - 200.0).abs() < 8.0, "centrado: {meio}");
        // Mais variáveis, mais largura.
        let esq = montar_json(json!([
            {"tipo":"texto","texto":"abc","w":800,"alinhar":"esq"}]));
        assert!(rets(&esq).iter().all(|x| x.2.x < 30.0));
        let dir = montar_json(json!([
            {"tipo":"texto","texto":"abc","w":800,"alinhar":"dir"}]));
        assert!(rets(&dir).iter().all(|x| x.2.x > 700.0));
    }

    #[test]
    fn texto_sem_largura_abraca_o_texto_e_a_ancora_funciona() {
        let c = montar_json(json!([
            {"tipo":"painel","w":400,"h":50,"filhos":[
              {"tipo":"texto","texto":"abc","ancora":"dir","x":-10}]}]));
        let r = rets(&c);
        let max_x = r.iter().map(|x| x.2.x + x.2.w).fold(0.0, f32::max);
        assert!((max_x - 390.0).abs() < 8.0, "{max_x}");
    }

    #[test]
    fn recorte_liga_e_desliga_e_nao_sai_do_pai() {
        let c = montar_json(json!([
            {"tipo":"painel","x":100,"y":100,"w":200,"h":100,"recorta":true,"filhos":[
              {"tipo":"painel","x":150,"w":200,"h":50,"estilo":{"cor":[1,1,1]}}]}]));
        assert_eq!(
            c[0],
            Cmd::Recorte(Some(RetF {
                x: 100.0,
                y: 100.0,
                w: 200.0,
                h: 100.0
            }))
        );
        assert!(matches!(c[1], Cmd::Ret(..)));
        assert_eq!(c[2], Cmd::Recorte(None));
        // Recortes aninhados se interseccionam e o fim volta ao recorte do pai.
        let c = montar_json(json!([
            {"tipo":"painel","w":100,"h":100,"recorta":true,"filhos":[
              {"tipo":"painel","x":60,"y":60,"w":100,"h":100,"recorta":true,"filhos":[
                {"tipo":"painel","w":10,"h":10,"estilo":{"cor":[1,1,1]}}]}]}]));
        assert_eq!(
            c[1],
            Cmd::Recorte(Some(RetF {
                x: 60.0,
                y: 60.0,
                w: 40.0,
                h: 40.0
            }))
        );
        assert_eq!(
            c[3],
            Cmd::Recorte(Some(RetF {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 100.0
            }))
        );
        assert_eq!(c[4], Cmd::Recorte(None));
        // Filho recortável totalmente fora do pai não desenha nada.
        let c = montar_json(json!([
            {"tipo":"painel","w":100,"h":100,"recorta":true,"filhos":[
              {"tipo":"painel","x":500,"y":500,"w":50,"h":50,"recorta":true,"filhos":[
                {"tipo":"painel","w":10,"h":10,"estilo":{"cor":[1,1,1]}}]}]}]));
        assert_eq!(c.len(), 2, "só o recorte do pai: {c:?}");
    }

    #[test]
    fn contrato_ruim_e_recusado_com_mensagem() {
        let ruim = |i: Value| ler(&estado(i)).unwrap_err();
        assert!(ruim(json!({})).contains("lista"));
        assert!(ruim(json!([1])).contains("objeto"));
        assert!(ruim(json!([{"tipo":"botao","w":1,"h":1}])).contains("botao"));
        assert!(ruim(json!([{"w":1,"h":1}])).contains("tipo"));
        assert!(ruim(json!([{"tipo":"painel"}])).contains("`w` e `h`"));
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"cor":[1,2,3],"raio":2}])).contains("raio")
        );
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"ancora":"meio"}])).contains("ancora"));
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"opacidade":2}])).contains("opacidade"));
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"estilo":{"cor2":[1,2,3]}}])).contains("cor2")
        );
        assert!(ruim(
            json!([{"tipo":"painel","w":1,"h":1,"estilo":{"cor":[1,2,3],"gradiente":"x"}}])
        )
        .contains("gradiente"));
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"estilo":{"raio":257}}])).contains("raio")
        );
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"estilo":{"borda":{"largura":0}}}]))
                .contains("largura")
        );
        assert!(ruim(json!([{"tipo":"texto","texto":"{nada}"}])).contains("nada"));
        assert!(ruim(json!([{"tipo":"texto"}])).contains("texto"));
        assert!(ruim(json!([{"tipo":"texto","texto":"a","fonte":"x.png"}])).contains(".ttf"));
        assert!(ruim(json!([{"tipo":"texto","texto":"a","alinhar":"meio"}])).contains("alinhar"));
        assert!(ruim(json!([{"tipo":"barra","valor":"vida","max":10}])).contains("`w` e `h`"));
        assert!(
            ruim(json!([{"tipo":"barra","valor":"nada","max":10,"w":1,"h":1}])).contains("nada")
        );
        assert!(
            ruim(json!([{"tipo":"barra","valor":"nome","max":10,"w":1,"h":1}]))
                .contains("numérica")
        );
        assert!(ruim(json!([{"tipo":"barra","max":10,"w":1,"h":1}])).contains("valor"));
        assert!(ruim(
            json!([{"id":"a","tipo":"painel","w":1,"h":1},{"id":"a","tipo":"painel","w":1,"h":1}])
        )
        .contains("repetido"));
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"filhos":1}])).contains("lista"));
    }

    #[test]
    fn limites_de_elementos_e_de_niveis() {
        let muitos: Vec<Value> = (0..257)
            .map(|_| json!({"tipo":"painel","w":1,"h":1}))
            .collect();
        assert!(ler(&estado(json!(muitos))).unwrap_err().contains("256"));
        let mut e = json!({"tipo":"painel","w":1,"h":1});
        for _ in 0..MAX_NIVEIS {
            e = json!({"tipo":"painel","w":1,"h":1,"filhos":[e]});
        }
        assert!(ler(&estado(json!([e]))).unwrap_err().contains("níveis"));
        let mut ok = json!({"tipo":"painel","w":1,"h":1});
        for _ in 0..MAX_NIVEIS - 1 {
            ok = json!({"tipo":"painel","w":1,"h":1,"filhos":[ok]});
        }
        assert!(ler(&estado(json!([ok]))).is_ok());
    }

    #[test]
    fn fontes_usadas_sem_repeticao() {
        let e = estado(json!([
            {"tipo":"texto","texto":"a","fonte":"fontes/a.ttf"},
            {"tipo":"painel","w":1,"h":1,"filhos":[
              {"tipo":"texto","texto":"b","fonte":"fontes/b.ttf"},
              {"tipo":"texto","texto":"c","fonte":"fontes/a.ttf"},
              {"tipo":"texto","texto":"d"}]}]));
        assert_eq!(
            fontes_usadas(&ler(&e).unwrap()),
            vec!["fontes/a.ttf", "fontes/b.ttf"]
        );
    }

    #[test]
    fn estado_muda_o_desenho_sem_reler_o_json() {
        let mut e = estado(
            json!([{"tipo":"barra","valor":"vida","max":100,"w":100,"h":10,
            "preenchimento":{"cor":[1,2,3]}}]),
        );
        let els = ler(&e).unwrap();
        let fontes = HashMap::new();
        let a = montar(
            &els,
            &Contexto {
                estado: &e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &Interacao::default(),
        )
        .cmds;
        e["vars"]["vida"] = json!(100);
        let b = montar(
            &els,
            &Contexto {
                estado: &e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &Interacao::default(),
        )
        .cmds;
        assert_eq!(rets(&a)[0].2.w, 40.0);
        assert_eq!(rets(&b)[0].2.w, 100.0);
    }

    fn montar_com(e: &Value, inter: Interacao) -> Montagem {
        let els = ler(e).unwrap();
        let fontes = HashMap::new();
        montar(
            &els,
            &Contexto {
                estado: e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &inter,
        )
    }

    fn botoes() -> Value {
        estado(json!([
            {"id":"a","tipo":"painel","x":10,"y":10,"w":100,"h":40,"clicavel":true,
             "estilo":{"cor":[10,10,10]},
             "hover":{"cor":[20,20,20],"opacidade":0.5},
             "pressionado":{"cor":[30,30,30]}},
            {"id":"b","tipo":"painel","x":200,"y":10,"w":100,"h":40,"clicavel":true,
             "estilo":{"cor":[1,1,1]}},
            {"id":"lista","tipo":"painel","x":0,"y":100,"w":100,"h":50,"recorta":true,"filhos":[
              {"id":"item","tipo":"painel","y":40,"w":100,"h":50,"clicavel":true,"estilo":{"cor":[5,5,5]}}]}]))
    }

    #[test]
    fn hover_e_pressionado_trocam_estilo_so_do_elemento() {
        let e = botoes();
        let normal = montar_com(&e, Interacao::default());
        assert_eq!(rets(&normal.cmds)[0].0, Cor(10, 10, 10));
        assert_eq!(normal.alvos.len(), 3);
        let h = montar_com(
            &e,
            Interacao {
                sobre: Some(0),
                pressionado: None,
            },
        );
        assert_eq!(
            (rets(&h.cmds)[0].0, rets(&h.cmds)[0].1),
            (Cor(20, 20, 20), 128)
        );
        assert_eq!(rets(&h.cmds)[1].0, Cor(1, 1, 1));
        let p = montar_com(
            &e,
            Interacao {
                sobre: Some(0),
                pressionado: Some(0),
            },
        );
        assert_eq!(rets(&p.cmds)[0].0, Cor(30, 30, 30));
        // Apertou mas o ponteiro saiu: volta ao normal.
        let fora = montar_com(
            &e,
            Interacao {
                sobre: None,
                pressionado: Some(0),
            },
        );
        assert_eq!(rets(&fora.cmds)[0].0, Cor(10, 10, 10));
    }

    #[test]
    fn ponteiro_gera_entrou_saiu_e_clicou() {
        let e = botoes();
        let mut p = Ponteiro {
            alvos: montar_com(&e, Interacao::default()).alvos,
            ..Ponteiro::default()
        };
        assert!(p.mover((500.0, 400.0)).is_empty());
        assert_eq!(p.mover((20.0, 20.0)), vec![("a".to_string(), "entrou")]);
        assert!(p.sobre_algo());
        assert!(p.mover((30.0, 20.0)).is_empty());
        assert_eq!(
            p.mover((210.0, 20.0)),
            vec![("a".to_string(), "saiu"), ("b".to_string(), "entrou")]
        );
        // Clique completo.
        assert_eq!(p.apertar((20.0, 20.0)).len(), 2);
        assert_eq!(p.inter.pressionado, Some(0));
        assert_eq!(p.soltar((20.0, 20.0)), vec![("a".to_string(), "clicou")]);
        assert_eq!(p.inter.pressionado, None);
        // Apertou em um, soltou em outro: não é clique.
        p.apertar((20.0, 20.0));
        let ev = p.soltar((210.0, 20.0));
        assert!(ev.iter().all(|x| x.1 != "clicou"), "{ev:?}");
        // Soltar fora de tudo.
        p.apertar((20.0, 20.0));
        assert!(p.soltar((600.0, 400.0)).iter().all(|x| x.1 != "clicou"));
        assert!(!p.sobre_algo());
        // Limpar manda `saiu` se estava sobre algo.
        p.mover((20.0, 20.0));
        assert_eq!(p.limpar(), vec![("a".to_string(), "saiu")]);
    }

    #[test]
    fn parte_recortada_nao_recebe_clique() {
        let e = botoes();
        let mut p = Ponteiro {
            alvos: montar_com(&e, Interacao::default()).alvos,
            ..Ponteiro::default()
        };
        // O item começa em y=140 dentro da lista (100..150): só 140..150 é visível.
        assert!(p.mover((20.0, 160.0)).is_empty());
        assert_eq!(p.mover((20.0, 145.0)), vec![("item".to_string(), "entrou")]);
    }

    #[test]
    fn clicavel_exige_id_e_chaves_validas() {
        let ruim = |i: Value| ler(&estado(i)).unwrap_err();
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"clicavel":true}])).contains("id"));
        assert!(ruim(
            json!([{"id":"x","tipo":"painel","w":1,"h":1,"hover":{"cor":[1,1,1],"x":1}}])
        )
        .contains("hover"));
        assert!(ruim(json!([{"id":"x","tipo":"painel","w":1,"h":1,"hover":5}])).contains("objeto"));
        assert!(
            ruim(json!([{"id":"x","tipo":"painel","w":1,"h":1,"hover":{"opacidade":3}}]))
                .contains("opacidade")
        );
        // `hover` sozinho já torna o elemento clicável.
        let ok = ler(&estado(
            json!([{"id":"x","tipo":"painel","w":1,"h":1,"hover":{"cor":[1,1,1]}}]),
        ))
        .unwrap();
        assert!(ok[0].clicavel);
    }
}
