//! Propriedades universais e transições (tween): uma única forma de mudar, aos poucos ou de uma vez, qualquer valor
//! do jogo. Sem SDL.
//!
//! ```json
//! {"interpolar": {"alvo": "a", "prop": "Sprite.alfa", "para": 0, "duracao": 0.5, "curva": "suave"}}
//! {"interpolar": {"alvo": "a", "prop": "Sprite.cor", "de": [255,255,255], "para": [255,60,60], "duracao": 0.3, "vai_e_volta": true}}
//! {"interpolar": {"prop": "estado.camera.zoom", "para": 1.4, "duracao": 0.6, "curva": "sai", "ao_terminar": "zoom_pronto"}}
//! {"interpolar": {"prop": "vida_barra", "para": 0, "duracao": 2}}
//! ```
//! No script: `e.interpolar("Sprite.alfa", 0.0, 0.5)` ou `e.interpolar("Sprite.cor", [255, 60, 60], 0.3, #{vai_e_volta: true})`.
//!
//! **Caminho de propriedade** (`prop`):
//! - `Sprite.cor` (multiplica o desenho, `[r, g, b]` 0 a 255, padrão branco), `Sprite.alfa` (0 a 1), `Sprite.rot` (giro
//!   extra em radianos) e `Sprite.escala` (multiplicador, 1 = normal): vão direto para o desenho, em qualquer objeto
//!   (o giro e a escala valem para objetos com imagem). `Sprite.largura` e `Sprite.altura` são o tamanho do desenho em
//!   pixels, cada um por si; a hitbox não muda.
//! - `Componente.campo` (ex. `Transform.x`, `vida.atual`, `Body.raio`): um número que o objeto já tem.
//! - `estado.caminho.até.o.numero` (ex. `estado.camera.zoom`): um número que já existe em `estado`.
//! - Qualquer outro nome (com ou sem `vars.` na frente) é uma variável do jogo.
//!
//! - `Aparencia.cor`, `Aparencia.cobrir` (cores), `Aparencia.forca`, `Aparencia.arco_iris`, `Aparencia.alfa`,
//!   `Aparencia.rot`, `Aparencia.escala`: ver `aparencia.rs`. Atalhos: `colorir`, `cobrir` e `arco_iris`.
//! - `ui.<id>.<campo>` (ex. `ui.vida.opacidade`, `ui.botao.estilo.cor`, `ui.titulo.texto`): um elemento da interface.
//!   Números e cores aceitam `duracao`; textos e o resto mudam na hora.
//!
//! **Opções:** `para` (obrigatório), `de` (padrão: o valor de agora), `duracao` (segundos; 0 ou sem o campo = muda na
//! hora), `curva` (`linear`, `suave`, `entra`, `sai`, `entra_sai`, `quica`, `elastico`), `repetir` (número de idas, ou
//! `"sempre"`), `vai_e_volta` (volta ao valor de partida) e `ao_terminar` (nome: sai o evento `transicao.<nome>`, `a` =
//! o objeto). Pedir de novo a mesma propriedade do mesmo objeto troca a transição anterior.
use runtime_core::Cena;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const DUR_MAX: f64 = 600.0;
const MAX_ATIVAS: usize = 512;
const LADO_MAX: f64 = 10_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curva {
    Linear,
    Suave,
    Entra,
    Sai,
    EntraSai,
    Quica,
    Elastico,
}

impl Curva {
    fn nome(s: &str) -> Option<Self> {
        Some(match s {
            "linear" => Self::Linear,
            "suave" => Self::Suave,
            "entra" => Self::Entra,
            "sai" => Self::Sai,
            "entra_sai" => Self::EntraSai,
            "quica" => Self::Quica,
            "elastico" => Self::Elastico,
            _ => return None,
        })
    }

    /// Fração do caminho (0 a 1) na fração de tempo `t` (0 a 1). Quica e elástico passam um pouco do alvo.
    pub fn aplicar(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::Suave => t * t * (3.0 - 2.0 * t),
            Self::Entra => t * t,
            Self::Sai => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EntraSai => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Self::Quica => {
                let (n1, d1) = (7.5625, 2.75);
                if t < 1.0 / d1 {
                    n1 * t * t
                } else if t < 2.0 / d1 {
                    let t = t - 1.5 / d1;
                    n1 * t * t + 0.75
                } else if t < 2.5 / d1 {
                    let t = t - 2.25 / d1;
                    n1 * t * t + 0.9375
                } else {
                    let t = t - 2.625 / d1;
                    n1 * t * t + 0.984375
                }
            }
            Self::Elastico => {
                if t <= 0.0 || t >= 1.0 {
                    t
                } else {
                    let c = (2.0 * std::f64::consts::PI) / 3.0;
                    2f64.powf(-10.0 * t) * ((t * 10.0 - 0.75) * c).sin() + 1.0
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Campo {
    Cor,
    Alfa,
    Rot,
    Escala,
    /// `Sprite.largura` e `Sprite.altura`: tamanho do desenho em pixels (a hitbox fica).
    Largura,
    Altura,
    /// `Aparencia.cor`: a cor do objeto (modo `pintar`).
    Propria,
    /// `Aparencia.cobrir`: a cor que cobre o desenho (modo `cobrir`).
    Cobrir,
    Forca,
    ArcoIris,
    Ligado,
    /// `Contorno.grossura`, `Contorno.cor` e `Contorno.ligado`.
    TracoGrossura,
    TracoCor,
    TracoLigado,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Caminho {
    Visual(Campo),
    Comp(String, String),
    Estado(Vec<String>),
    Var(String),
    /// Elemento da interface: id e caminho do campo.
    Ui(String, Vec<String>),
}

/// Campos de um elemento que não mudam em jogo (mudariam a árvore ou a identidade dele).
const UI_FIXOS: [&str; 5] = ["id", "tipo", "filhos", "itens", "modelo"];

impl Caminho {
    /// Só precisa de um objeto alvo quem é `Visual` ou `Comp`.
    pub fn precisa_alvo(&self) -> bool {
        matches!(self, Self::Visual(_) | Self::Comp(..))
    }

    /// O valor é uma cor `[r, g, b]`?
    fn e_cor(&self) -> bool {
        match self {
            Self::Visual(c) => matches!(
                c,
                Campo::Cor | Campo::Propria | Campo::Cobrir | Campo::TracoCor
            ),
            Self::Ui(_, p) => p.last().is_some_and(|c| c.starts_with("cor")),
            _ => false,
        }
    }

    pub fn ler(texto: &str, onde: &str) -> Result<Self, String> {
        let t = texto.trim();
        if t.is_empty() || t.len() > 80 {
            return Err(format!(
                "{onde}: `prop` é um caminho curto (ex. \"Sprite.alfa\")"
            ));
        }
        let partes: Vec<&str> = t.split('.').collect();
        if partes.iter().any(|p| p.is_empty()) {
            return Err(format!("{onde}: `prop` \"{t}\" tem um pedaço vazio"));
        }
        Ok(match partes.as_slice() {
            ["Sprite", "cor"] => Self::Visual(Campo::Cor),
            ["Sprite", "alfa"] => Self::Visual(Campo::Alfa),
            ["Sprite", "rot"] => Self::Visual(Campo::Rot),
            ["Sprite", "escala"] => Self::Visual(Campo::Escala),
            ["Sprite", "largura"] => Self::Visual(Campo::Largura),
            ["Sprite", "altura"] => Self::Visual(Campo::Altura),
            ["Transform", "escala"] => {
                return Err(format!(
                    "{onde}: Transform.escala o núcleo não deixa mudar ao vivo; use Sprite.escala"
                ))
            }
            ["Contorno", campo] => Self::Visual(match *campo {
                "grossura" => Campo::TracoGrossura,
                "cor" => Campo::TracoCor,
                "ligado" => Campo::TracoLigado,
                outro => {
                    return Err(format!(
                        "{onde}: Contorno.{outro} não muda em jogo (grossura, cor ou ligado)"
                    ))
                }
            }),
            ["Aparencia", campo] => Self::Visual(match *campo {
                "cor" => Campo::Propria,
                "cobrir" => Campo::Cobrir,
                "forca" => Campo::Forca,
                "arco_iris" => Campo::ArcoIris,
                "alfa" => Campo::Alfa,
                "rot" => Campo::Rot,
                "escala" => Campo::Escala,
                "ligado" => Campo::Ligado,
                outro => {
                    return Err(format!(
                        "{onde}: Aparencia.{outro} não existe (cor, cobrir, forca, arco_iris, alfa, rot, escala ou ligado)"
                    ))
                }
            }),
            ["ui", id, campo @ ..] if !campo.is_empty() && campo.len() <= 3 => {
                if UI_FIXOS.contains(&campo[0]) {
                    return Err(format!("{onde}: `{}` de um elemento não muda em jogo", campo[0]));
                }
                Self::Ui(
                    (*id).to_string(),
                    campo.iter().map(|s| (*s).to_string()).collect(),
                )
            }
            ["ui", ..] => {
                return Err(format!(
                    "{onde}: `prop` da interface é ui.<id>.<campo> (ex. \"ui.botao.estilo.cor\")"
                ))
            }
            ["Sprite", outro] => {
                return Err(format!(
                    "{onde}: Sprite.{outro} não existe (cor, alfa, rot, escala, largura ou altura)"
                ))
            }
            ["estado", resto @ ..] if !resto.is_empty() => {
                Self::Estado(resto.iter().map(|s| (*s).to_string()).collect())
            }
            ["vars", nome] => Self::Var((*nome).to_string()),
            [nome] => Self::Var((*nome).to_string()),
            [comp, campo] => Self::Comp((*comp).to_string(), (*campo).to_string()),
            _ => {
                return Err(format!(
                    "{onde}: `prop` \"{t}\" não é reconhecida (Sprite.cor, Componente.campo, estado.a.b ou uma variável)"
                ))
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Num(f64),
    Cor([f64; 3]),
    /// Texto, booleano ou objeto (só na interface): muda na hora.
    Outro(Value),
}

impl Valor {
    fn misturar(a: &Self, b: &Self, k: f64) -> Self {
        match (a, b) {
            (Self::Num(a), Self::Num(b)) => Self::Num(a + (b - a) * k),
            (Self::Cor(a), Self::Cor(b)) => Self::Cor([
                a[0] + (b[0] - a[0]) * k,
                a[1] + (b[1] - a[1]) * k,
                a[2] + (b[2] - a[2]) * k,
            ]),
            (_, b) => b.clone(),
        }
    }
}

/// Teto de magnitude dos números (evita infinito/NaN na mistura).
const LIMITE_NUM: f64 = 1e9;

fn valor_de(v: &Value, cor: bool, onde: &str, campo: &str) -> Result<Valor, String> {
    if cor {
        if let Some(c) = v.as_str().and_then(crate::aparencia::cor_hex) {
            return Ok(Valor::Cor(c.map(f64::from)));
        }
        let a = v
            .as_array()
            .filter(|a| a.len() == 3)
            .ok_or_else(|| format!("{onde}: `{campo}` é uma cor [r, g, b]"))?;
        let mut c = [0.0; 3];
        for (i, x) in a.iter().enumerate() {
            c[i] = x
                .as_f64()
                .filter(|n| (0.0..=255.0).contains(n))
                .ok_or_else(|| format!("{onde}: `{campo}` usa números de 0 a 255"))?;
        }
        Ok(Valor::Cor(c))
    } else {
        v.as_f64()
            .filter(|n| n.is_finite() && n.abs() <= LIMITE_NUM)
            .map(Valor::Num)
            .ok_or_else(|| format!("{onde}: `{campo}` é um número"))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pedido {
    pub caminho: Caminho,
    pub de: Option<Valor>,
    pub para: Valor,
    pub duracao: f64,
    pub curva: Curva,
    /// Número de idas (0 = sempre).
    pub repetir: u32,
    pub vai_e_volta: bool,
    pub ao_terminar: Option<String>,
}

/// Lê o corpo de `interpolar` (sem o `alvo`, que quem chama já tratou).
pub fn ler(m: &Map<String, Value>, onde: &str) -> Result<Pedido, String> {
    if let Some(k) = m.keys().find(|k| {
        ![
            "alvo",
            "prop",
            "de",
            "para",
            "duracao",
            "curva",
            "repetir",
            "vai_e_volta",
            "ao_terminar",
        ]
        .contains(&k.as_str())
    }) {
        return Err(format!("{onde}: interpolar não tem a chave \"{k}\""));
    }
    let prop = m
        .get("prop")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{onde}: interpolar precisa de `prop`"))?;
    let caminho = Caminho::ler(prop, onde)?;
    let cor = caminho.e_cor();
    let v = m
        .get("para")
        .ok_or_else(|| format!("{onde}: interpolar precisa de `para`"))?;
    let para = match &caminho {
        Caminho::Ui(..) if !cor && !v.is_number() => Valor::Outro(v.clone()),
        // Uma cor `#RRGGBB` cai no caso de baixo; `ligado` vira 0 ou 1.
        Caminho::Visual(Campo::Ligado | Campo::TracoLigado) => Valor::Num(f64::from(u8::from(
            v.as_bool()
                .ok_or_else(|| format!("{onde}: `ligado` é true ou false"))?,
        ))),
        _ => valor_de(v, cor, onde, "para")?,
    };
    let de = m
        .get("de")
        .map(|v| valor_de(v, cor, onde, "de"))
        .transpose()?;
    let duracao = match m.get("duracao") {
        None => 0.0,
        Some(v) => v
            .as_f64()
            .filter(|d| d.is_finite() && (0.0..=DUR_MAX).contains(d))
            .ok_or_else(|| format!("{onde}: `duracao` vai de 0 a {DUR_MAX} segundos"))?,
    };
    if duracao > 0.0
        && matches!(
            (&para, &caminho),
            (Valor::Outro(_), _) | (_, Caminho::Visual(Campo::Ligado | Campo::TracoLigado))
        )
    {
        return Err(format!(
            "{onde}: só números e cores mudam aos poucos; tire a `duracao`"
        ));
    }
    let curva = match m.get("curva") {
        None => Curva::Suave,
        Some(v) => v.as_str().and_then(Curva::nome).ok_or_else(|| {
            format!("{onde}: `curva` é linear, suave, entra, sai, entra_sai, quica ou elastico")
        })?,
    };
    let repetir = match m.get("repetir") {
        None => 1,
        Some(Value::String(s)) if s == "sempre" => 0,
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=1000).contains(n))
            .ok_or_else(|| format!("{onde}: `repetir` é um número de 1 a 1000 ou \"sempre\""))?
            as u32,
    };
    let vai_e_volta = match m.get("vai_e_volta") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("{onde}: `vai_e_volta` é true ou false")),
    };
    let ao_terminar = match m.get("ao_terminar") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .filter(|s| !s.is_empty() && s.len() <= 40)
                .ok_or_else(|| format!("{onde}: `ao_terminar` é um nome curto"))?
                .to_string(),
        ),
    };
    if (repetir != 1 || vai_e_volta) && duracao <= 0.0 {
        return Err(format!(
            "{onde}: `repetir` e `vai_e_volta` precisam de `duracao` maior que 0"
        ));
    }
    Ok(Pedido {
        caminho,
        de,
        para,
        duracao,
        curva,
        repetir,
        vai_e_volta,
        ao_terminar,
    })
}

/// Como o desenho de um objeto está alterado agora.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aparencia {
    pub cor: [f64; 3],
    pub alfa: f64,
    pub rot: f64,
    pub escala: f64,
    /// Largura e altura do desenho em pixels; `None` = a do objeto. `escala` multiplica por cima.
    pub lados: [Option<f64>; 2],
    /// Cor própria (`Aparencia.cor`); `None` = a do desenho.
    pub propria: Option<[f64; 3]>,
    /// A cor própria cobre o desenho em vez de o multiplicar.
    pub cobrir: bool,
    pub forca: f64,
    /// Segundos por volta na roda de cores (0 = desligado).
    pub arco_iris: f64,
    /// Desligada: guarda tudo, mas o objeto é desenhado como se não tivesse nada disto.
    pub desligada: bool,
    /// Contorno do desenho (`Contorno`); vale mesmo com a aparência desligada.
    pub traco: Option<crate::contorno::Contorno>,
}

impl Default for Aparencia {
    fn default() -> Self {
        Self {
            cor: [255.0; 3],
            alfa: 1.0,
            rot: 0.0,
            escala: 1.0,
            lados: [None; 2],
            propria: None,
            cobrir: false,
            forca: 1.0,
            arco_iris: 0.0,
            desligada: false,
            traco: None,
        }
    }
}

impl Aparencia {
    /// Tamanho do desenho, dado o do objeto.
    pub fn tamanho(&self, w: f32, h: f32) -> (f32, f32) {
        let k = self.escala as f32;
        let lado = |i: usize, n: f32| self.lados[i].map_or(n, |x| x as f32) * k;
        (lado(0, w), lado(1, h))
    }

    /// Cor própria no instante `t` (o arco-íris anda com o tempo).
    pub fn cor_agora(&self, t: f64) -> Option<[f64; 3]> {
        if self.arco_iris > 0.0 {
            Some(crate::aparencia::arco_iris(t, self.arco_iris))
        } else {
            self.propria
        }
    }
}

#[derive(Debug, Clone)]
struct Ativa {
    id: Option<u64>,
    ped: Pedido,
    de: Valor,
    t: f64,
}

#[derive(Debug, Default)]
pub struct Transicoes {
    ativas: Vec<Ativa>,
    visual: HashMap<u64, Aparencia>,
    /// Componente `Aparencia` de cada objeto: o ponto de partida, quando nada mudou em jogo.
    bases: HashMap<u64, crate::aparencia::Base>,
    /// Tamanho sem mudanças de quem mudou `Sprite.largura` ou `Sprite.altura`.
    naturais: HashMap<u64, [f64; 2]>,
    /// Interface antes das mudanças deste quadro, para desfazer se o resultado não valer.
    ui_antes: Option<(Option<Value>, Option<Value>)>,
    /// Imagens que o jogo tem, para recusar na hora uma que não existe (`None` = não confere).
    imagens: Option<std::collections::HashSet<String>>,
    /// `ao_terminar` de mudanças imediatas, entregues no próximo `avancar`.
    fim: Vec<(String, Option<u64>)>,
}

fn ler_estado<'a>(cena: &'a Cena, caminho: &[String]) -> Option<&'a Value> {
    let mut v = &cena.estado;
    for p in caminho {
        v = v.get(p)?;
    }
    Some(v)
}

/// Escreve um número em `estado`, só se o caminho já existir e for um número.
fn escrever_estado(cena: &mut Cena, caminho: &[String], n: f64) -> bool {
    let mut v = &mut cena.estado;
    for p in caminho {
        match v.get_mut(p) {
            Some(x) => v = x,
            None => return false,
        }
    }
    if v.is_number() {
        *v = json!(n);
        true
    } else {
        false
    }
}

fn cor_do_retangulo(cena: &Cena, id: u64) -> Option<[f64; 3]> {
    let r = cena.get(id)?.componente("Retangulo")?;
    match valor_de(r.get("cor")?, true, "", "") {
        Ok(Valor::Cor(c)) => Some(c),
        _ => None,
    }
}

/// O elemento `id` na interface fixa ou nas nomeadas, em qualquer nível.
fn achar_ui<'a>(estado: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    fn na_lista<'a>(l: &'a mut [Value], id: &str) -> Option<&'a mut Value> {
        for e in l {
            if e.get("id").and_then(Value::as_str) == Some(id) {
                return Some(e);
            }
            if let Some(f) = e.get_mut("filhos").and_then(Value::as_array_mut) {
                if let Some(x) = na_lista(f, id) {
                    return Some(x);
                }
            }
        }
        None
    }
    let m = estado.as_object_mut()?;
    let mut listas: Vec<&mut Value> = Vec::new();
    for (k, v) in m.iter_mut() {
        match k.as_str() {
            "interface" => listas.push(v),
            "interfaces" => listas.extend(
                v.as_object_mut()?
                    .values_mut()
                    .filter_map(|i| i.get_mut("elementos")),
            ),
            _ => {}
        }
    }
    listas
        .into_iter()
        .filter_map(Value::as_array_mut)
        .find_map(|l| na_lista(l, id))
}

/// Escreve em `e.a.b.c`, criando os objetos do caminho que faltarem.
fn escrever_em(e: &mut Value, caminho: &[String], v: Value) -> Result<(), String> {
    let (ultimo, meio) = caminho.split_last().ok_or("caminho vazio")?;
    let mut alvo = e;
    for k in meio {
        alvo = alvo
            .as_object_mut()
            .ok_or_else(|| format!("`{k}` não é um grupo de campos"))?
            .entry(k.clone())
            .or_insert_with(|| json!({}));
    }
    alvo.as_object_mut()
        .ok_or_else(|| format!("`{ultimo}` não cabe aí"))?
        .insert(ultimo.clone(), v);
    Ok(())
}

/// Atalhos de regra e de script: viram o mesmo pedido de `interpolar`.
/// `colorir`/`cobrir`: `{cor, duracao}`; `arco_iris`: `{segundos}` (0 desliga); `mudar_ui`: `{id, campo, valor, duracao}`;
/// `ligar`/`desligar`: `{o_que}` do objeto, ou com `id`, de um elemento da interface.
pub fn atalho(nome: &str, m: &Map<String, Value>, onde: &str) -> Result<Pedido, String> {
    let aceitas: &[&str] = match nome {
        "colorir" | "cobrir" => &["alvo", "cor", "duracao"],
        "arco_iris" => &["alvo", "segundos"],
        "ligar" | "desligar" => &["alvo", "id", "o_que"],
        _ => &["id", "campo", "valor", "duracao"],
    };
    if let Some(k) = m.keys().find(|k| !aceitas.contains(&k.as_str())) {
        return Err(format!("{onde}: {nome} não tem a chave \"{k}\""));
    }
    let texto = |k: &str| {
        m.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{onde}: {nome} precisa de `{k}`"))
    };
    if let "ligar" | "desligar" = nome {
        let parte = texto("o_que")?.to_ascii_lowercase();
        let prop = match (m.get("id").and_then(Value::as_str), parte.as_str()) {
            (None, "aparencia" | "appearance") => "Aparencia.ligado".to_string(),
            (None, "contorno" | "stroke") => "Contorno.ligado".to_string(),
            (Some(id), "contorno" | "stroke") => format!("ui.{id}.estilo.contorno.ligado"),
            (Some(id), "sombra" | "shadow") => format!("ui.{id}.estilo.sombra.ligado"),
            (Some(id), "borda" | "border") => format!("ui.{id}.estilo.borda.ligado"),
            (Some(id), "imagem" | "image") => format!("ui.{id}.estilo.imagem.ligado"),
            (None, _) => {
                return Err(format!(
                    "{onde}: {nome} \"{parte}\" não existe num objeto (aparencia ou contorno)"
                ))
            }
            _ => {
                return Err(format!(
                    "{onde}: {nome} \"{parte}\" não existe na interface (sombra, borda, imagem ou contorno)"
                ))
            }
        };
        let mut c = Map::new();
        c.insert("prop".into(), prop.into());
        c.insert("para".into(), (nome == "ligar").into());
        return ler(&c, onde);
    }
    let (prop, chave) = match nome {
        "colorir" => ("Aparencia.cor".to_string(), "cor"),
        "cobrir" => ("Aparencia.cobrir".to_string(), "cor"),
        "arco_iris" => ("Aparencia.arco_iris".to_string(), "segundos"),
        _ => (format!("ui.{}.{}", texto("id")?, texto("campo")?), "valor"),
    };
    let mut c = Map::new();
    c.insert("prop".into(), prop.into());
    c.insert(
        "para".into(),
        m.get(chave)
            .cloned()
            .ok_or_else(|| format!("{onde}: {nome} precisa de `{chave}`"))?,
    );
    if let Some(d) = m.get("duracao") {
        c.insert("duracao".into(), d.clone());
    }
    ler(&c, onde)
}

impl Transicoes {
    pub fn limpar(&mut self) {
        self.ativas.clear();
        self.visual.clear();
        self.naturais.clear();
        self.fim.clear();
        self.ui_antes = None;
    }

    /// Troca as bases (cena nova).
    pub fn definir_bases(&mut self, bases: HashMap<u64, crate::aparencia::Base>) {
        self.bases = bases;
    }

    pub fn definir_imagens(&mut self, imagens: std::collections::HashSet<String>) {
        self.imagens = Some(imagens);
    }

    /// A interface, como está agora, vale?
    fn conferir_ui(&self, cena: &Cena) -> Result<(), String> {
        let c = crate::interfaces::ler(&cena.estado)?;
        let Some(tem) = &self.imagens else {
            return Ok(());
        };
        let falta = c
            .listas()
            .flat_map(crate::ui::imagens_usadas)
            .find(|i| !tem.contains(i) && !crate::recursos::e_embutido(i));
        match falta {
            Some(i) => Err(format!(
                "interface: imagem ausente {i} (ponha a imagem em estado.sprites_extra para usá-la num script)"
            )),
            None => Ok(()),
        }
    }

    pub fn base(&self, id: u64) -> Option<&crate::aparencia::Base> {
        let b = self.bases.get(&id)?;
        let agora = self.visual.get(&id).unwrap_or(&b.visual);
        (!agora.desligada).then_some(b)
    }

    pub fn definir_base(&mut self, id: u64, b: crate::aparencia::Base) {
        self.bases.insert(id, b);
    }

    /// `trocar_sprite` num objeto sem `Sprite`: o `Retangulo` passa a mostrar esta imagem.
    pub fn definir_imagem(&mut self, id: u64, arquivo: &str) {
        self.bases.entry(id).or_default().imagem = Some(arquivo.to_string());
    }

    /// Com o jogo parado por uma interface: só as transições de `ui.*` andam. Devolve nomes de eventos e erros.
    pub fn avancar_ui(&mut self, cena: &mut Cena, dt: f64) -> (Vec<String>, Vec<String>) {
        let da_ui = |a: &Ativa| matches!(a.ped.caminho, Caminho::Ui(..));
        if !self.ativas.iter().any(da_ui) {
            return (Vec::new(), Vec::new());
        }
        let (ui, jogo): (Vec<_>, Vec<_>) = std::mem::take(&mut self.ativas)
            .into_iter()
            .partition(da_ui);
        let fim = std::mem::take(&mut self.fim);
        self.ativas = ui;
        let (evs, erros) = self.avancar(cena, dt);
        self.ativas.extend(jogo);
        self.fim = fim;
        let nomes = evs
            .into_iter()
            .filter_map(|(_, v)| v.get("nome")?.as_str().map(str::to_string))
            .collect();
        (nomes, erros)
    }

    /// Para as transições da interface (a mudança que elas pedem não vale).
    pub fn parar_ui(&mut self) {
        self.ativas
            .retain(|a| !matches!(a.ped.caminho, Caminho::Ui(..)));
    }

    /// Objeto criado por `clonar`: nasce com a aparência do modelo.
    pub fn clonar_base(&mut self, novo: u64, modelo: u64) {
        if let Some(b) = self.bases.get(&modelo).cloned() {
            self.bases.insert(novo, b);
        }
    }

    fn inicial(&self, id: u64) -> Aparencia {
        self.bases.get(&id).map(|b| b.visual).unwrap_or_default()
    }

    /// Algum elemento da interface mudou desde a última vez? Devolve a interface de antes (`interface`, `interfaces`).
    pub fn tomar_ui(&mut self) -> Option<(Option<Value>, Option<Value>)> {
        self.ui_antes.take()
    }

    pub fn vazio(&self) -> bool {
        self.ativas.is_empty() && self.visual.is_empty() && self.fim.is_empty()
    }

    /// Como o desenho do objeto está alterado (`None` = normal).
    pub fn aparencia(&self, id: u64) -> Option<&Aparencia> {
        if self.visual.is_empty() && self.bases.is_empty() {
            return None;
        }
        self.visual
            .get(&id)
            .or_else(|| self.bases.get(&id).map(|b| &b.visual))
            .filter(|a| !a.desligada)
    }

    /// Tamanho em pixels do desenho do objeto sem mudanças: de onde parte uma transição de `Sprite.largura`/`altura`.
    pub fn definir_natural(&mut self, id: u64, w: f32, h: f32) {
        self.naturais.insert(id, [f64::from(w), f64::from(h)]);
    }

    /// `[opacidade, tamanho, giro, largura, altura]`, para os scripts lerem: quem não está no normal (1, 1, 0) e
    /// quem tem o tamanho em `naturais`.
    pub fn visuais(
        &self,
        naturais: impl Iterator<Item = (u64, f32, f32)>,
    ) -> HashMap<u64, [f64; 5]> {
        let mut v: HashMap<u64, [f64; 5]> = self
            .bases
            .iter()
            .map(|(id, b)| (id, &b.visual))
            .chain(&self.visual)
            .map(|(id, a)| {
                let [w, h] = a.lados.map(|l| l.unwrap_or(0.0));
                (*id, [a.alfa, a.escala, a.rot, w, h])
            })
            .collect();
        for (id, w, h) in naturais {
            let e = v.entry(id).or_insert([1.0, 1.0, 0.0, 0.0, 0.0]);
            let lados = self
                .visual
                .get(&id)
                .or_else(|| self.bases.get(&id).map(|b| &b.visual))
                .map_or([None; 2], |a| a.lados);
            e[3] = lados[0].unwrap_or(f64::from(w));
            e[4] = lados[1].unwrap_or(f64::from(h));
        }
        v
    }

    /// Contorno do objeto, se tem um ligado.
    pub fn contorno(&self, id: u64) -> Option<crate::contorno::Contorno> {
        self.visual
            .get(&id)
            .or_else(|| self.bases.get(&id).map(|b| &b.visual))?
            .traco
            .filter(|t| t.ligado && t.grossura >= 0.25)
    }

    /// Valor de agora de uma propriedade (para o `de` automático e para testes).
    pub fn ler(&self, cena: &mut Cena, id: Option<u64>, c: &Caminho) -> Option<Valor> {
        match c {
            Caminho::Visual(campo) => {
                let a = id.map_or_else(Aparencia::default, |i| {
                    self.visual
                        .get(&i)
                        .copied()
                        .unwrap_or_else(|| self.inicial(i))
                });
                Some(match campo {
                    Campo::Propria | Campo::Cobrir => Valor::Cor(
                        a.propria
                            .or_else(|| cor_do_retangulo(cena, id?))
                            .unwrap_or([255.0; 3]),
                    ),
                    Campo::Forca => Valor::Num(a.forca),
                    Campo::ArcoIris => Valor::Num(a.arco_iris),
                    Campo::Ligado => Valor::Num(f64::from(u8::from(!a.desligada))),
                    Campo::TracoGrossura => Valor::Num(a.traco.map_or(0.0, |t| t.grossura)),
                    Campo::TracoCor => Valor::Cor(a.traco.unwrap_or_default().cor),
                    Campo::TracoLigado => {
                        Valor::Num(f64::from(u8::from(a.traco.is_some_and(|t| t.ligado))))
                    }
                    Campo::Cor => Valor::Cor(a.cor),
                    Campo::Alfa => Valor::Num(a.alfa),
                    Campo::Rot => Valor::Num(a.rot),
                    Campo::Escala => Valor::Num(a.escala),
                    Campo::Largura | Campo::Altura => {
                        let i = usize::from(*campo == Campo::Altura);
                        Valor::Num(a.lados[i].or_else(|| Some(self.naturais.get(&id?)?[i]))?)
                    }
                })
            }
            Caminho::Comp(comp, campo) => cena.numero(id?, comp, campo).map(Valor::Num),
            Caminho::Estado(p) => ler_estado(cena, p)?.as_f64().map(Valor::Num),
            Caminho::Var(n) => cena.var_ler(n).ok()?.as_f64().map(Valor::Num),
            Caminho::Ui(id, p) => {
                let e = achar_ui(&mut cena.estado, id)?;
                let v = p.iter().try_fold(&*e, |v, k| v.get(k));
                match v {
                    Some(v) if c.e_cor() => valor_de(v, true, "", "").ok(),
                    Some(v) => v.as_f64().map(Valor::Num),
                    // Campos que o elemento não escreveu valem o padrão do player.
                    None if c.e_cor() => Some(Valor::Cor([255.0; 3])),
                    None if ["opacidade", "alfa"].contains(&p.last()?.as_str()) => {
                        Some(Valor::Num(1.0))
                    }
                    None => Some(Valor::Num(0.0)),
                }
            }
        }
    }

    /// Aplica um valor. `Err` = a propriedade não existe ou não aceita o valor (vira erro do jogo).
    fn escrever(
        &mut self,
        cena: &mut Cena,
        id: Option<u64>,
        c: &Caminho,
        v: Valor,
    ) -> Result<(), String> {
        match (c, v) {
            (Caminho::Visual(campo), v) => {
                let id = id.ok_or("Sprite.* precisa de um objeto")?;
                let inicial = self.inicial(id);
                let a = self.visual.entry(id).or_insert(inicial);
                match (campo, v) {
                    (Campo::Cor, Valor::Cor(c)) => a.cor = c,
                    (Campo::Alfa, Valor::Num(n)) => a.alfa = n.clamp(0.0, 1.0),
                    (Campo::Rot, Valor::Num(n)) => a.rot = n,
                    (Campo::Escala, Valor::Num(n)) => a.escala = n.clamp(0.0, 100.0),
                    (Campo::Largura, Valor::Num(n)) => a.lados[0] = Some(n.clamp(0.0, LADO_MAX)),
                    (Campo::Altura, Valor::Num(n)) => a.lados[1] = Some(n.clamp(0.0, LADO_MAX)),
                    (Campo::Propria, Valor::Cor(c)) => {
                        (a.propria, a.cobrir, a.arco_iris) = (Some(c), false, 0.0)
                    }
                    (Campo::Cobrir, Valor::Cor(c)) => {
                        (a.propria, a.cobrir, a.arco_iris) = (Some(c), true, 0.0)
                    }
                    (Campo::Forca, Valor::Num(n)) => a.forca = n.clamp(0.0, 1.0),
                    (Campo::ArcoIris, Valor::Num(n)) => a.arco_iris = n.clamp(0.0, 600.0),
                    (Campo::Ligado, Valor::Num(n)) => a.desligada = n < 0.5,
                    // Mudar o contorno de quem não tem um cria-o com o resto padrão.
                    (Campo::TracoGrossura, Valor::Num(n)) => {
                        a.traco.get_or_insert_default().grossura =
                            n.clamp(0.0, crate::contorno::GROSSURA_MAX);
                    }
                    (Campo::TracoCor, Valor::Cor(c)) => a.traco.get_or_insert_default().cor = c,
                    (Campo::TracoLigado, Valor::Num(n)) => {
                        a.traco.get_or_insert_default().ligado = n >= 0.5;
                    }
                    _ => return Err("tipo de valor errado para a propriedade".into()),
                }
                if *a == inicial {
                    self.visual.remove(&id);
                }
                Ok(())
            }
            (Caminho::Comp(comp, campo), Valor::Num(n)) => {
                let id = id.ok_or("a propriedade precisa de um objeto")?;
                let posicao = |c: &str| cena.numero(id, "Transform", c).unwrap_or(0.0);
                let mudou = match (comp.as_str(), campo.as_str()) {
                    ("Transform", "x") => cena.mover_para(id, n, posicao("y")),
                    ("Transform", "y") => cena.mover_para(id, posicao("x"), n),
                    _ => cena.definir_numero(id, comp, campo, n),
                };
                if mudou {
                    Ok(())
                } else {
                    Err(format!(
                        "o objeto não tem o número {comp}.{campo} (ou o núcleo não deixa mudá-lo, como Transform.escala: use Sprite.escala)"
                    ))
                }
            }
            (Caminho::Estado(p), Valor::Num(n)) => {
                if escrever_estado(cena, p, n) {
                    Ok(())
                } else {
                    Err(format!(
                        "estado.{} não existe ou não é um número",
                        p.join(".")
                    ))
                }
            }
            (Caminho::Ui(id, p), v) => {
                let antes = || {
                    (
                        cena.estado.get("interface").cloned(),
                        cena.estado.get("interfaces").cloned(),
                    )
                };
                let copia = self.ui_antes.is_none().then(antes);
                let e = achar_ui(&mut cena.estado, id)
                    .ok_or_else(|| format!("a interface não tem o elemento \"{id}\""))?;
                let v = match v {
                    Valor::Num(n) => json!(n),
                    Valor::Cor(c) => json!(c.map(|n| n.round() as u8)),
                    Valor::Outro(v) => v,
                };
                escrever_em(e, p, v)?;
                if copia.is_some() {
                    self.ui_antes = copia;
                }
                Ok(())
            }
            (Caminho::Var(nome), Valor::Num(n)) => cena
                .var_definir(nome, &json!(n))
                .map(|_| ())
                .map_err(|e| format!("variável \"{nome}\": {e:?}")),
            _ => Err("tipo de valor errado para a propriedade".into()),
        }
    }

    /// Começa uma transição. Duração 0 muda na hora. Devolve o erro, se houver.
    pub fn pedir(&mut self, cena: &mut Cena, id: Option<u64>, ped: Pedido) -> Result<(), String> {
        if !matches!(ped.caminho, Caminho::Ui(..)) {
            return self.aceitar(cena, id, ped);
        }
        // Interface: confere o destino e a partida já aqui. Um pedido errado não desfaz nem para os outros.
        let antes: Vec<(&str, Value)> = ["interface", "interfaces"]
            .into_iter()
            .filter_map(|k| Some((k, cena.estado.get(k)?.clone())))
            .collect();
        let voltar = |cena: &mut Cena| {
            for (k, v) in &antes {
                cena.estado[*k] = v.clone();
            }
        };
        let (ui_antes, ativas, fim) = (self.ui_antes.clone(), self.ativas.clone(), self.fim.len());
        let r = self
            .escrever(cena, None, &ped.caminho, ped.para.clone())
            .and_then(|()| self.conferir_ui(cena))
            .and_then(|()| {
                voltar(cena);
                self.aceitar(cena, id, ped)
            })
            .and_then(|()| self.conferir_ui(cena));
        if r.is_err() {
            voltar(cena);
            self.ui_antes = ui_antes;
            self.ativas = ativas;
            self.fim.truncate(fim);
        }
        r
    }

    fn aceitar(&mut self, cena: &mut Cena, id: Option<u64>, ped: Pedido) -> Result<(), String> {
        if ped.caminho.precisa_alvo() && id.is_none_or(|i| cena.get(i).is_none()) {
            return Ok(()); // objeto que já morreu: ignora em silêncio
        }
        let mut ped = ped;
        // Cobrir aos poucos um desenho que não estava coberto: a cor entra pela força, de 0 até a de agora.
        if ped.caminho == Caminho::Visual(Campo::Cobrir) && ped.duracao > 0.0 && ped.de.is_none() {
            let a = id
                .and_then(|i| self.aparencia(i).copied())
                .unwrap_or_default();
            if !a.cobrir {
                self.escrever(cena, id, &ped.caminho, ped.para)?;
                self.ativas
                    .retain(|x| x.id != id || x.ped.caminho != Caminho::Visual(Campo::Cobrir));
                ped.caminho = Caminho::Visual(Campo::Forca);
                ped.de = Some(Valor::Num(0.0));
                ped.para = Valor::Num(if a.forca > 0.0 { a.forca } else { 1.0 });
            }
        }
        let de = match ped.de.clone() {
            Some(d) => d,
            // Mudança na hora na interface não parte de lugar nenhum (e um texto não tem "valor de agora").
            None if ped.duracao <= 0.0 && matches!(ped.caminho, Caminho::Ui(..)) => ped.para.clone(),
            None => self
                .ler(cena, id, &ped.caminho)
                .ok_or_else(|| {
                    format!(
                        "não achei o valor atual de {:?} (o objeto, a variável ou o campo numérico não existe; dê um `de`?)",
                        ped.caminho
                    )
                })?,
        };
        // A mesma propriedade do mesmo objeto: a nova troca a antiga (só depois de a nova ser válida).
        let antiga = self
            .ativas
            .iter()
            .position(|a| a.id == id && a.ped.caminho == ped.caminho);
        if ped.duracao <= 0.0 {
            self.escrever(cena, id, &ped.caminho, ped.para)?;
            if let Some(i) = antiga {
                self.ativas.remove(i);
            }
            if let Some(n) = &ped.ao_terminar {
                self.fim.push((n.clone(), id));
            }
            return Ok(());
        }
        if self.ativas.len() - usize::from(antiga.is_some()) >= MAX_ATIVAS {
            return Err(format!(
                "transições demais ao mesmo tempo (máx. {MAX_ATIVAS})"
            ));
        }
        self.escrever(cena, id, &ped.caminho, de.clone())?;
        if let Some(i) = antiga {
            self.ativas.remove(i);
        }
        self.ativas.push(Ativa {
            id,
            ped,
            de,
            t: 0.0,
        });
        Ok(())
    }

    /// Anda `dt` segundos. Devolve os eventos `ao_terminar` e os erros.
    pub fn avancar(&mut self, cena: &mut Cena, dt: f64) -> (Vec<(String, Value)>, Vec<String>) {
        let dt = dt.clamp(0.0, 0.25);
        let mut eventos = Vec::new();
        let mut erros = Vec::new();
        for (n, id) in std::mem::take(&mut self.fim) {
            eventos.push(Self::evento(&n, id));
        }
        self.visual.retain(|i, _| cena.get(*i).is_some());
        self.bases.retain(|i, _| cena.get(*i).is_some());
        let mut ativas = std::mem::take(&mut self.ativas);
        ativas.retain_mut(|a| {
            if a.id.is_some_and(|i| cena.get(i).is_none()) {
                if let Some(i) = a.id {
                    self.visual.remove(&i);
                }
                return false;
            }
            a.t += dt;
            let d = a.ped.duracao;
            let ciclo = if a.ped.vai_e_volta { 2.0 * d } else { d };
            let total = if a.ped.repetir == 0 {
                f64::INFINITY
            } else {
                ciclo * f64::from(a.ped.repetir)
            };
            let acabou = a.t >= total;
            let fase = if acabou { ciclo } else { a.t % ciclo };
            let k = if fase <= d {
                a.ped.curva.aplicar(fase / d)
            } else {
                a.ped.curva.aplicar(1.0 - (fase - d) / d)
            };
            let v = Valor::misturar(&a.de, &a.ped.para, k);
            if let Err(e) = self.escrever(cena, a.id, &a.ped.caminho, v) {
                erros.push(format!("interpolar {:?}: {e}", a.ped.caminho));
                return false;
            }
            if acabou {
                if let Some(n) = &a.ped.ao_terminar {
                    eventos.push(Self::evento(n, a.id));
                }
                return false;
            }
            true
        });
        self.ativas = ativas;
        (eventos, erros)
    }

    fn evento(nome: &str, id: Option<u64>) -> (String, Value) {
        (
            "componente".to_string(),
            json!({"nome": format!("transicao.{nome}"), "entidade": id.unwrap_or(0)}),
        )
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cena() -> (Cena, u64) {
        let mut c = Cena::nova();
        c.estado = json!({"vars": {"nivel": 0, "nome": "x"}, "camera": {"zoom": 1.0}});
        let id = c
            .create(&json!({"nome": "o", "Transform": {"x": 10, "y": 0}, "vida": {"atual": 5}}))
            .unwrap();
        (c, id)
    }

    fn pedido(v: Value) -> Pedido {
        ler(v.as_object().unwrap(), "t").unwrap()
    }

    fn rodar(t: &mut Transicoes, c: &mut Cena, seg: f64) -> Vec<(String, Value)> {
        let mut evs = Vec::new();
        let mut restante = seg;
        while restante > 1e-9 {
            let d = restante.min(0.1);
            let (e, erros) = t.avancar(c, d);
            assert!(erros.is_empty(), "{erros:?}");
            evs.extend(e);
            restante -= d;
        }
        evs
    }

    #[test]
    fn numeros_enormes_sao_recusados_e_pedido_invalido_nao_apaga_o_anterior() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        let v = json!({"prop": "nivel", "para": 1e300, "duracao": 1});
        assert!(ler(v.as_object().unwrap(), "t").is_err());
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Transform.x", "para": 50, "duracao": 1})),
        )
        .unwrap();
        // `de` inexistente não existe aqui; força erro com objeto sem o campo.
        let r = t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Transform.x", "de": 0, "para": 9, "duracao": 1})),
        );
        assert!(r.is_ok());
        assert_eq!(t.ativas.len(), 1, "a nova troca a antiga");
        // Uma troca que falha (campo inexistente) não derruba a outra transição.
        let r = t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Transform.nao_existe", "para": 9, "duracao": 1})),
        );
        assert!(r.is_err());
        assert_eq!(t.ativas.len(), 1);
    }

    #[test]
    fn aparencia_de_objeto_destruido_some_mesmo_sem_transicao_ativa() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.alfa", "para": 0, "duracao": 0.2})),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.5);
        assert!(t.aparencia(id).is_some());
        c.destroy(id);
        c.flush();
        rodar(&mut t, &mut c, 0.1);
        assert!(t.aparencia(id).is_none());
    }

    #[test]
    fn curvas_comecam_em_0_e_terminam_em_1() {
        for c in [
            Curva::Linear,
            Curva::Suave,
            Curva::Entra,
            Curva::Sai,
            Curva::EntraSai,
            Curva::Quica,
            Curva::Elastico,
        ] {
            assert!(c.aplicar(0.0).abs() < 1e-9, "{c:?}");
            assert!((c.aplicar(1.0) - 1.0).abs() < 1e-9, "{c:?}");
        }
        assert!((Curva::Linear.aplicar(0.25) - 0.25).abs() < 1e-9);
        assert!(Curva::Entra.aplicar(0.5) < 0.5 && Curva::Sai.aplicar(0.5) > 0.5);
    }

    #[test]
    fn variavel_campo_de_componente_e_estado() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(
            &mut c,
            None,
            pedido(json!({"prop": "nivel", "para": 10, "duracao": 1, "curva": "linear"})),
        )
        .unwrap();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Transform.x", "para": 110, "duracao": 1, "curva": "linear"})),
        )
        .unwrap();
        t.pedir(
            &mut c,
            None,
            pedido(
                json!({"prop": "estado.camera.zoom", "para": 2, "duracao": 1, "curva": "linear"}),
            ),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.5);
        assert!((c.var_ler("nivel").unwrap().as_f64().unwrap() - 5.0).abs() < 1e-6);
        assert!((c.numero(id, "Transform", "x").unwrap() - 60.0).abs() < 1e-6);
        assert!((c.estado["camera"]["zoom"].as_f64().unwrap() - 1.5).abs() < 1e-6);
        rodar(&mut t, &mut c, 0.6);
        assert_eq!(c.var_ler("nivel").unwrap().as_f64().unwrap(), 10.0);
        assert_eq!(c.numero(id, "Transform", "x").unwrap(), 110.0);
        assert_eq!(c.estado["camera"]["zoom"].as_f64().unwrap(), 2.0);
        assert!(t.vazio());
    }

    #[test]
    fn duracao_zero_muda_na_hora_e_avisa_ao_terminar() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "vida.atual", "para": 1, "ao_terminar": "pronto"})),
        )
        .unwrap();
        assert_eq!(c.numero(id, "vida", "atual"), Some(1.0));
        let (ev, _) = t.avancar(&mut c, 0.016);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].1["nome"], "transicao.pronto");
        assert_eq!(ev[0].1["entidade"], id);
    }

    #[test]
    fn largura_e_altura_partem_do_tamanho_do_objeto_e_mudam_cada_uma_por_si() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.definir_natural(id, 40.0, 20.0);
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.largura", "para": 100, "duracao": 1, "curva": "linear"})),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.5);
        let (w, h) = t.aparencia(id).unwrap().tamanho(40.0, 20.0);
        assert!((w - 70.0).abs() < 1e-3, "{w}");
        assert_eq!(h, 20.0);
        rodar(&mut t, &mut c, 0.6);
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.altura", "para": 5})),
        )
        .unwrap();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.escala", "para": 2})),
        )
        .unwrap();
        assert_eq!(
            t.aparencia(id).unwrap().tamanho(40.0, 20.0),
            (200.0, 10.0),
            "a escala multiplica por cima"
        );
        let v = t.visuais([(id, 40.0, 20.0), (99, 8.0, 9.0)].into_iter());
        assert_eq!(v[&id], [1.0, 2.0, 0.0, 100.0, 5.0]);
        assert_eq!(v[&99], [1.0, 1.0, 0.0, 8.0, 9.0]);
    }

    #[test]
    fn cor_e_alfa_vao_e_voltam_sem_deixar_rastro() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(&mut c, Some(id), pedido(json!({"prop": "Sprite.cor", "para": [255, 0, 0], "duracao": 1, "curva": "linear", "vai_e_volta": true})))
            .unwrap();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.alfa", "para": 0.5, "duracao": 0.5, "curva": "linear"})),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.5);
        let a = t.aparencia(id).unwrap();
        assert!((a.cor[1] - 127.5).abs() < 1.0 && (a.cor[0] - 255.0).abs() < 1e-6);
        assert!((a.alfa - 0.5).abs() < 1e-6);
        rodar(&mut t, &mut c, 1.6);
        let a = t.aparencia(id).unwrap();
        assert!((a.cor[1] - 255.0).abs() < 1.0, "voltou ao branco: {a:?}");
        // alfa ficou em 0.5; volta a 1 e a tabela esvazia
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.alfa", "para": 1})),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.1);
        assert!(t.aparencia(id).is_none(), "tudo normal: sai da tabela");
    }

    #[test]
    fn repetir_sempre_e_substituicao() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(&mut c, Some(id), pedido(json!({"prop": "Sprite.rot", "para": 1, "duracao": 0.5, "repetir": "sempre", "vai_e_volta": true, "curva": "linear"})))
            .unwrap();
        rodar(&mut t, &mut c, 10.0);
        assert!(!t.vazio(), "repete para sempre");
        // pedir de novo a mesma propriedade troca a anterior
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.rot", "para": 0, "duracao": 0.2})),
        )
        .unwrap();
        assert_eq!(t.ativas.len(), 1);
        rodar(&mut t, &mut c, 0.5);
        assert!(t.vazio() || t.aparencia(id).is_none_or(|a| a.rot.abs() < 1e-9));
        // repetir 2 idas
        t.pedir(
            &mut c,
            None,
            pedido(
                json!({"prop": "nivel", "para": 4, "duracao": 1, "repetir": 2, "curva": "linear"}),
            ),
        )
        .unwrap();
        rodar(&mut t, &mut c, 1.5);
        assert!(
            c.var_ler("nivel").unwrap().as_f64().unwrap() < 4.0,
            "na 2ª ida"
        );
        rodar(&mut t, &mut c, 1.0);
        assert!(t.ativas.is_empty());
        assert_eq!(c.var_ler("nivel").unwrap().as_f64().unwrap(), 4.0);
    }

    #[test]
    fn objeto_morto_cancela_e_erros_de_caminho_aparecem() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.alfa", "para": 0, "duracao": 2})),
        )
        .unwrap();
        c.destroy(id);
        c.flush();
        rodar(&mut t, &mut c, 0.3);
        assert!(t.vazio());
        // objeto que não existe: ignora; propriedade inexistente: erro claro
        t.pedir(
            &mut c,
            Some(999),
            pedido(json!({"prop": "Sprite.alfa", "para": 0})),
        )
        .unwrap();
        let (mut c, id) = cena();
        assert!(t
            .pedir(
                &mut c,
                Some(id),
                pedido(json!({"prop": "vida.nada", "para": 1}))
            )
            .is_err());
        assert!(t
            .pedir(
                &mut c,
                None,
                pedido(json!({"prop": "estado.camera.nada", "para": 1}))
            )
            .is_err());
        assert!(ler(
            json!({"prop": "Transform.escala", "para": 2})
                .as_object()
                .unwrap(),
            "t"
        )
        .unwrap_err()
        .contains("Sprite.escala"));
    }

    #[test]
    fn contrato_ruim() {
        let ruim = |v: Value| ler(v.as_object().unwrap(), "t").unwrap_err();
        assert!(ruim(json!({"para": 1})).contains("`prop`"));
        assert!(ruim(json!({"prop": "x"})).contains("`para`"));
        assert!(ruim(json!({"prop": "x", "para": 1, "curva": "pulo"})).contains("curva"));
        assert!(ruim(json!({"prop": "x", "para": 1, "duracao": -1})).contains("duracao"));
        assert!(ruim(json!({"prop": "x", "para": 1, "repetir": 2})).contains("duracao"));
        assert!(ruim(json!({"prop": "Sprite.cor", "para": 1})).contains("cor"));
        assert!(ruim(json!({"prop": "Sprite.cor", "para": [1, 2, 300]})).contains("0 a 255"));
        assert!(ruim(json!({"prop": "Sprite.brilho", "para": 1})).contains("Sprite.brilho"));
        assert!(ruim(json!({"prop": "a..b", "para": 1})).contains("vazio"));
        assert!(ruim(json!({"prop": "x", "para": 1, "voar": 1})).contains("voar"));
        assert!(ruim(json!({"prop": "x", "para": "dez"})).contains("número"));
    }

    fn com_aparencia() -> (Cena, u64, Transicoes) {
        let mut c = Cena::nova();
        c.estado = json!({"interface": [
            {"id": "p", "tipo": "painel", "w": 9, "h": 9, "filhos": [
                {"id": "t", "tipo": "texto", "texto": "a", "cor": [0, 0, 0]}]}],
            "interfaces": {"loja": {"elementos": [{"id": "b", "tipo": "botao", "w": 9, "h": 9}]}}});
        let id = c
            .create(&json!({"nome": "o", "Transform": {"x": 0, "y": 0},
                "Retangulo": {"w": 9, "h": 9, "cor": [10, 20, 30]}, "Aparencia": {"alfa": 0.5}}))
            .unwrap();
        let mut t = Transicoes::default();
        t.definir_bases(crate::aparencia::bases(&c).unwrap());
        (c, id, t)
    }

    #[test]
    fn colorir_parte_da_cor_do_objeto_e_chega_exata() {
        let (mut c, id, mut t) = com_aparencia();
        assert_eq!(t.aparencia(id).unwrap().alfa, 0.5, "vale o componente");
        let ped = |v: Value| atalho("colorir", v.as_object().unwrap(), "t").unwrap();
        t.pedir(
            &mut c,
            Some(id),
            ped(json!({"cor": [110, 120, 130], "duracao": 1})),
        )
        .unwrap();
        assert_eq!(t.aparencia(id).unwrap().propria, Some([10.0, 20.0, 30.0]));
        rodar(&mut t, &mut c, 0.5);
        assert_eq!(t.aparencia(id).unwrap().propria, Some([60.0, 70.0, 80.0]));
        rodar(&mut t, &mut c, 0.6);
        let a = *t.aparencia(id).unwrap();
        assert_eq!(
            (a.propria, a.alfa, a.cobrir),
            (Some([110.0, 120.0, 130.0]), 0.5, false)
        );
    }

    #[test]
    fn cobrir_aos_poucos_entra_pela_forca_e_arco_iris_liga_e_desliga() {
        let (mut c, id, mut t) = com_aparencia();
        let ped = |n: &str, v: Value| atalho(n, v.as_object().unwrap(), "t").unwrap();
        t.pedir(
            &mut c,
            Some(id),
            ped("cobrir", json!({"cor": [255, 255, 255], "duracao": 1})),
        )
        .unwrap();
        let a = *t.aparencia(id).unwrap();
        assert!(a.cobrir && a.forca == 0.0);
        rodar(&mut t, &mut c, 1.1);
        assert_eq!(t.aparencia(id).unwrap().forca, 1.0);
        t.pedir(&mut c, Some(id), ped("arco_iris", json!({"segundos": 6})))
            .unwrap();
        assert_eq!(
            t.aparencia(id).unwrap().cor_agora(2.0),
            Some([0.0, 255.0, 0.0])
        );
        t.pedir(&mut c, Some(id), ped("colorir", json!({"cor": [1, 2, 3]})))
            .unwrap();
        let a = *t.aparencia(id).unwrap();
        assert!(!a.cobrir && a.arco_iris == 0.0 && a.propria == Some([1.0, 2.0, 3.0]));
    }

    #[test]
    fn desligar_guarda_tudo_e_ligar_traz_de_volta() {
        let (mut c, id, mut t) = com_aparencia();
        let ped = |n: &str, v: Value| atalho(n, v.as_object().unwrap(), "t").unwrap();
        t.pedir(&mut c, Some(id), ped("colorir", json!({"cor": "#010203"})))
            .unwrap();
        t.pedir(
            &mut c,
            Some(id),
            ped("desligar", json!({"o_que": "aparencia"})),
        )
        .unwrap();
        assert!(t.aparencia(id).is_none() && t.base(id).is_none());
        t.pedir(
            &mut c,
            Some(id),
            ped("ligar", json!({"o_que": "aparencia"})),
        )
        .unwrap();
        let a = t.aparencia(id).unwrap();
        assert_eq!((a.propria, a.alfa), (Some([1.0, 2.0, 3.0]), 0.5));
        t.pedir(
            &mut c,
            None,
            ped(
                "mudar_ui",
                json!({"id": "b", "campo": "estilo.sombra.alfa", "valor": 0.3}),
            ),
        )
        .unwrap();
        t.pedir(
            &mut c,
            None,
            ped("desligar", json!({"id": "b", "o_que": "sombra"})),
        )
        .unwrap();
        assert_eq!(
            c.estado["interfaces"]["loja"]["elementos"][0]["estilo"]["sombra"],
            json!({"alfa": 0.3, "ligado": false})
        );
        let lido = crate::interfaces::ler(&c.estado).unwrap();
        assert!(lido.nomeadas[0].elementos[0].estilo.sombra.is_none());
        assert!(atalho(
            "desligar",
            json!({"o_que": "corpo"}).as_object().unwrap(),
            "t"
        )
        .is_err());
    }

    #[test]
    fn mudar_ui_errado_nao_para_as_outras_mudancas() {
        let (mut c, _, mut t) = com_aparencia();
        t.definir_imagens(["tem.png".to_string()].into());
        let ped = |v: Value| atalho("mudar_ui", v.as_object().unwrap(), "t").unwrap();
        t.pedir(
            &mut c,
            None,
            ped(json!({"id": "t", "campo": "cor", "valor": [200, 100, 0], "duracao": 1})),
        )
        .unwrap();
        for ruim in [
            json!({"id": "b", "campo": "estilo.imagem.arquivo", "valor": "nao.png"}),
            json!({"id": "p", "campo": "w", "valor": "texto"}),
            json!({"id": "p", "campo": "w", "valor": -5, "duracao": 1}),
        ] {
            let era = c.estado.clone();
            assert!(t.pedir(&mut c, None, ped(ruim.clone())).is_err(), "{ruim}");
            assert_eq!(c.estado, era, "{ruim}");
        }
        t.pedir(
            &mut c,
            None,
            ped(json!({"id": "b", "campo": "estilo.imagem.arquivo", "valor": "tem.png"})),
        )
        .unwrap();
        rodar(&mut t, &mut c, 1.1);
        assert_eq!(
            c.estado["interface"][0]["filhos"][0]["cor"],
            json!([200, 100, 0])
        );
        crate::interfaces::ler(&c.estado).unwrap();
    }

    #[test]
    fn mudar_ui_em_qualquer_nivel_e_nas_nomeadas() {
        let (mut c, _, mut t) = com_aparencia();
        let ped = |v: Value| atalho("mudar_ui", v.as_object().unwrap(), "t");
        assert!(t.tomar_ui().is_none());
        t.pedir(
            &mut c,
            None,
            ped(json!({"id": "t", "campo": "texto", "valor": "oi"})).unwrap(),
        )
        .unwrap();
        t.pedir(
            &mut c,
            None,
            ped(json!({"id": "t", "campo": "cor", "valor": [200, 100, 0], "duracao": 1})).unwrap(),
        )
        .unwrap();
        t.pedir(
            &mut c,
            None,
            ped(json!({"id": "b", "campo": "estilo.imagem.arquivo", "valor": "motor/bola.png"}))
                .unwrap(),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.5);
        assert_eq!(c.estado["interface"][0]["filhos"][0]["texto"], "oi");
        assert_eq!(
            c.estado["interface"][0]["filhos"][0]["cor"],
            json!([100, 50, 0])
        );
        assert_eq!(
            c.estado["interfaces"]["loja"]["elementos"][0]["estilo"]["imagem"]["arquivo"],
            "motor/bola.png"
        );
        let antes = t.tomar_ui().expect("mudou");
        assert_eq!(
            antes.0.unwrap()[0]["filhos"][0]["texto"],
            "a",
            "guarda a de antes"
        );
        crate::interfaces::ler(&c.estado).expect("continua válida");
        // Com o jogo parado só a interface anda.
        let (_, er) = t.avancar_ui(&mut c, 0.25);
        assert!(er.is_empty());
        assert_eq!(
            c.estado["interface"][0]["filhos"][0]["cor"],
            json!([169, 84, 0])
        );
        assert!(t
            .pedir(
                &mut c,
                None,
                ped(json!({"id": "nada", "campo": "x", "valor": 1})).unwrap()
            )
            .is_err());
        for ruim in [
            json!({"id": "t", "campo": "filhos", "valor": 1}),
            json!({"id": "t", "campo": "texto", "valor": "x", "duracao": 1}),
            json!({"id": "t", "campo": "cor", "valor": 3}),
            json!({"campo": "cor", "valor": 3}),
        ] {
            assert!(ped(ruim.clone()).is_err(), "{ruim}");
        }
    }
}
