//! Armas prontas (`estado.armas`): à distância (balas, espingarda) e corpo a corpo (espada), com dano, knockback,
//! cadência, munição e recarga. Quem usa é o objeto com o componente `Armas`; o ataque vem da ação `atacar`
//! (`estado.acoes`) e a troca de arma, da ação `trocar_arma`.
//!
//! ```json
//! "armas": {
//!   "espada":  {"nome": "Espada", "tipo": "corpo", "dano": 2, "knockback": 260, "cadencia": 0.4, "alcance": 46, "arco": 120,
//!               "feedback": {"tremer": 3, "hit_stop": 0.05}, "som_disparo": "golpe", "som_acerto": "batida"},
//!   "pistola": {"nome": "Pistola", "tipo": "distancia", "dano": 1, "knockback": 140, "cadencia": 0.3,
//!               "municao": 12, "recarga": 1.2,
//!               "projetil": {"velocidade": 420, "alcance": 380, "tamanho": 6, "cor": [255, 230, 120]}},
//!   "espingarda": {"tipo": "distancia", "dano": 1, "knockback": 220, "cadencia": 0.9, "municao": 6, "recarga": 1.8,
//!               "projetil": {"quantidade": 5, "espalhamento": 28, "velocidade": 360, "alcance": 220}}
//! }
//! ```
//! ```json
//! {"nome": "jogador", ..., "Armas": {"tem": ["espada", "pistola"], "atual": "espada"}}
//! ```
//! - Campos comuns: `nome`, `tipo` (`corpo` ou `distancia`), `dano` (0 a 1000, padrão 1), `knockback` (empurrão em
//!   pixels por segundo, 0 a 2000, padrão 0), `cadencia` (segundos entre ataques, 0,05 a 10, padrão 0,4), `som_disparo`,
//!   `som_acerto`, `som_vazio` (nomes de `estado.sons`), `feedback` (`tremer`: força 0 a 30, `hit_stop`: segundos até 0,3,
//!   ao acertar).
//! - `corpo`: `alcance` (10 a 300 px, padrão 40) e `arco` (10 a 360 graus, padrão 120): acerta todos os alvos à frente.
//! - `distancia`: `municao` (1 a 999; sem o campo = infinita), `recarga` (segundos, padrão 1; recarrega sozinha ao
//!   esvaziar) e `projetil`: `velocidade` (50 a 2000), `alcance` (20 a 3000 px), `tamanho` (2 a 40), `cor`, `quantidade`
//!   (1 a 12 balas por tiro), `espalhamento` (0 a 180 graus), `atravessa` (a bala passa pelos alvos) e `modelo` (nome de
//!   um objeto da cena para clonar como bala, ex. com `Sprite`; sem ele a bala é um quadradinho colorido).
//! - `na_mao`: o desenho da arma na mão de quem a usa, virado para a mira: `imagem` (PNG a olhar para a direita),
//!   `distancia` (do meio do objeto ao meio do desenho, 0 a 200, padrão 14), `altura` (sobe com número negativo, -200 a
//!   200), `escala` (0,05 a 20) e `giro` (graus, para um PNG que não olha para a direita: espada em pé = 90). A espada
//!   varre o arco no golpe e a arma de fogo recua no tiro. Quem mira para cima fica à frente da arma.
//! - Armas livres (qualquer portador, `mira`, `disparo`, comandos `armas.*`, arma como objeto com `Arma`): veja
//!   `docs/GUIA-RAPIDO.md`, "Armas livres".
//! - Alvo = objeto com o componente `vida`. Dano é `vida.dano` (não machuca aliado, respeita `invencivel`); quando
//!   `atual` chega a 0 sai `vida.morreu` para as regras. A bala some ao bater numa parede ou num corpo parado.
//! - Variáveis (declaradas sozinhas): `arma_atual` (id), `arma_nome`, `arma_municao`, `arma_max`, `arma_infinita`,
//!   `arma_recarregando`, e `botao_atacar`/`botao_trocar_arma` (as ações com esses nomes).
//! - Eventos para as regras (`{"evento": "componente", "nome": ...}`): `arma.disparou`, `arma.acertou` (`a` = quem foi
//!   atingido), `arma.vazia`, `arma.recarregou`, `arma.trocou`. Dá para ligar som, partícula e efeito por regra.
//! - O knockback vale sobre o `Velocity` do alvo por ~0,18 s (vence a IA nesse tempo). A direção do ataque é a do
//!   último movimento apertado (teclado, direcional ou joystick); começa para a direita.
use crate::componentes::Chamada;
use crate::efeitos::{self, Efeito};
use crate::pacote::Visual;
use crate::render::Cor;
use crate::tempo::Pedido;
use runtime_core::Cena;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

const MAX_ARMAS: usize = 128;
const MAX_PROJETEIS: usize = 600;
const DUR_EMPURRAO: f64 = 0.18;

#[derive(Debug, Clone, PartialEq)]
pub enum Tipo {
    Corpo {
        alcance: f64,
        arco: f64,
    },
    Distancia {
        municao: Option<u32>,
        recarga: f64,
        projetil: Projetil,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Projetil {
    pub velocidade: f64,
    pub alcance: f64,
    pub tamanho: f64,
    pub cor: Cor,
    pub quantidade: u32,
    pub espalhamento: f64,
    pub atravessa: bool,
    pub modelo: Option<String>,
    /// A bala de `modelo` gira para apontar para onde vai (o sprite do modelo deve olhar para a direita).
    pub alinhar: bool,
}

/// O desenho da arma na mão (`na_mao`).
#[derive(Debug, Clone, PartialEq)]
pub struct NaMao {
    pub imagem: String,
    pub distancia: f64,
    pub altura: f64,
    pub escala: f64,
    /// Radianos.
    pub giro: f64,
}

/// Onde desenhar a arma de um portador, em relação a ele.
#[derive(Debug, Clone, PartialEq)]
pub struct Empunhada {
    pub imagem: String,
    pub dx: f64,
    pub dy: f64,
    pub escala: f64,
    pub rot: f64,
    /// De cabeça para baixo antes de girar: a mirar para a esquerda, a arma não fica ao contrário.
    pub flip_y: bool,
    pub atras: bool,
}

const DUR_GOLPE: f64 = 0.16;
const DUR_RECUO: f64 = 0.1;
const RECUO: f64 = 5.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Arma {
    pub nome: String,
    pub tipo: Tipo,
    pub dano: f64,
    pub knockback: f64,
    pub cadencia: f64,
    pub som_disparo: Option<String>,
    pub som_acerto: Option<String>,
    pub som_vazio: Option<String>,
    pub tremer: f64,
    pub hit_stop: f64,
    pub na_mao: Option<NaMao>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Catalogo(BTreeMap<String, Arma>);

fn id_valido(n: &str) -> bool {
    let mut c = n.chars();
    c.next().is_some_and(|p| p.is_ascii_lowercase())
        && n.len() <= 24
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn num(
    o: &Map<String, Value>,
    k: &str,
    onde: &str,
    min: f64,
    max: f64,
    padrao: f64,
) -> Result<f64, String> {
    match o.get(k) {
        None => Ok(padrao),
        Some(v) => v
            .as_f64()
            .filter(|x| (min..=max).contains(x))
            .ok_or_else(|| format!("{onde}: `{k}` vai de {min} a {max}")),
    }
}

fn texto(o: &Map<String, Value>, k: &str, onde: &str) -> Result<Option<String>, String> {
    match o.get(k) {
        None => Ok(None),
        Some(Value::String(s)) if !s.is_empty() && s.len() <= 40 => Ok(Some(s.clone())),
        Some(_) => Err(format!("{onde}: `{k}` é um nome de texto curto")),
    }
}

fn so_estas(o: &Map<String, Value>, ok: &[&str], onde: &str) -> Result<(), String> {
    match o.keys().find(|k| !ok.contains(&k.as_str())) {
        Some(k) => Err(format!(
            "{onde}: chave desconhecida \"{k}\" ({})",
            ok.join(", ")
        )),
        None => Ok(()),
    }
}

fn ler_projetil(v: Option<&Value>, onde: &str) -> Result<Projetil, String> {
    let vazio = Map::new();
    let o = match v {
        None => &vazio,
        Some(v) => v
            .as_object()
            .ok_or_else(|| format!("{onde}: `projetil` precisa ser um objeto"))?,
    };
    let onde = format!("{onde}.projetil");
    so_estas(
        o,
        &[
            "velocidade",
            "alcance",
            "tamanho",
            "cor",
            "quantidade",
            "espalhamento",
            "atravessa",
            "modelo",
            "alinhar",
        ],
        &onde,
    )?;
    let cor = match o.get("cor") {
        None => Cor(255, 230, 120),
        Some(c) => {
            let a = c
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or_else(|| format!("{onde}: `cor` é [r, g, b]"))?;
            let f = |i: usize| {
                a[i].as_u64()
                    .filter(|n| *n <= 255)
                    .map(|n| n as u8)
                    .ok_or_else(|| format!("{onde}: `cor` usa inteiros de 0 a 255"))
            };
            Cor(f(0)?, f(1)?, f(2)?)
        }
    };
    let atravessa = match o.get("atravessa") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("{onde}: `atravessa` é true ou false")),
    };
    let alinhar = match o.get("alinhar") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("{onde}: `alinhar` é true ou false")),
    };
    Ok(Projetil {
        velocidade: num(o, "velocidade", &onde, 50.0, 2000.0, 400.0)?,
        alcance: num(o, "alcance", &onde, 20.0, 3000.0, 400.0)?,
        tamanho: num(o, "tamanho", &onde, 2.0, 40.0, 6.0)?,
        cor,
        quantidade: num(o, "quantidade", &onde, 1.0, 12.0, 1.0)?.round() as u32,
        espalhamento: num(o, "espalhamento", &onde, 0.0, 180.0, 0.0)?,
        atravessa,
        modelo: texto(o, "modelo", &onde)?,
        alinhar,
    })
}

fn ler_na_mao(v: Option<&Value>, onde: &str) -> Result<Option<NaMao>, String> {
    let Some(v) = v else { return Ok(None) };
    let o = v
        .as_object()
        .ok_or_else(|| format!("{onde}: `na_mao` precisa ser um objeto"))?;
    let onde = format!("{onde}.na_mao");
    so_estas(
        o,
        &["imagem", "distancia", "altura", "escala", "giro"],
        &onde,
    )?;
    let imagem = match o.get("imagem").and_then(Value::as_str) {
        // Ainda sem imagem escolhida: não há o que desenhar.
        None | Some("") => return Ok(None),
        Some(i) => i,
    };
    runtime_core::sprite::validar_caminho(imagem).map_err(|e| format!("{onde}: imagem: {e}"))?;
    Ok(Some(NaMao {
        imagem: imagem.to_string(),
        distancia: num(o, "distancia", &onde, 0.0, 200.0, 14.0)?,
        altura: num(o, "altura", &onde, -200.0, 200.0, 0.0)?,
        escala: num(o, "escala", &onde, 0.05, 20.0, 1.0)?,
        giro: num(o, "giro", &onde, -360.0, 360.0, 0.0)?.to_radians(),
    }))
}

/// Lê `estado.armas`. Ausente = sem armas.
pub fn ler(estado: &Value) -> Result<Catalogo, String> {
    let Some(a) = estado.get("armas") else {
        return Ok(Catalogo::default());
    };
    let o = a
        .as_object()
        .filter(|o| !o.is_empty() && o.len() <= MAX_ARMAS)
        .ok_or_else(|| format!("estado.armas precisa ser um objeto com 1 a {MAX_ARMAS} armas"))?;
    let mut cat = BTreeMap::new();
    for (id, v) in o {
        let onde = format!("estado.armas.{id}");
        if !id_valido(id) {
            return Err(format!(
                "{onde}: id inválido (letras minúsculas, números e _, até 24)"
            ));
        }
        let m = v
            .as_object()
            .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
        let tipo_nome = m
            .get("tipo")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{onde}: falta `tipo` (\"corpo\" ou \"distancia\")"))?;
        let comuns = [
            "nome",
            "tipo",
            "dano",
            "knockback",
            "cadencia",
            "som_disparo",
            "som_acerto",
            "som_vazio",
            "feedback",
            "na_mao",
        ];
        let tipo = match tipo_nome {
            "corpo" => {
                so_estas(m, &[&comuns[..], &["alcance", "arco"]].concat(), &onde)?;
                Tipo::Corpo {
                    alcance: num(m, "alcance", &onde, 10.0, 300.0, 40.0)?,
                    arco: num(m, "arco", &onde, 10.0, 360.0, 120.0)?,
                }
            }
            "distancia" => {
                so_estas(
                    m,
                    &[&comuns[..], &["municao", "recarga", "projetil"]].concat(),
                    &onde,
                )?;
                let municao = match m.get("municao") {
                    None => None,
                    Some(v) => Some(v.as_u64().filter(|n| (1..=999).contains(n)).ok_or_else(
                        || format!("{onde}: `municao` vai de 1 a 999 (sem o campo = infinita)"),
                    )? as u32),
                };
                Tipo::Distancia {
                    municao,
                    recarga: num(m, "recarga", &onde, 0.0, 10.0, 1.0)?,
                    projetil: ler_projetil(m.get("projetil"), &onde)?,
                }
            }
            outro => {
                return Err(format!(
                    "{onde}: `tipo` \"{outro}\" desconhecido (corpo, distancia)"
                ))
            }
        };
        let (mut tremer, mut hit_stop) = (0.0, 0.0);
        if let Some(f) = m.get("feedback") {
            let fo = f
                .as_object()
                .ok_or_else(|| format!("{onde}: `feedback` precisa ser um objeto"))?;
            let fonde = format!("{onde}.feedback");
            so_estas(fo, &["tremer", "hit_stop"], &fonde)?;
            tremer = num(fo, "tremer", &fonde, 0.0, 30.0, 0.0)?;
            hit_stop = num(fo, "hit_stop", &fonde, 0.0, 0.3, 0.0)?;
        }
        cat.insert(
            id.clone(),
            Arma {
                nome: texto(m, "nome", &onde)?.unwrap_or_else(|| id.clone()),
                tipo,
                dano: num(m, "dano", &onde, 0.0, 1000.0, 1.0)?,
                knockback: num(m, "knockback", &onde, 0.0, 2000.0, 0.0)?,
                cadencia: num(m, "cadencia", &onde, 0.05, 10.0, 0.4)?,
                som_disparo: texto(m, "som_disparo", &onde)?,
                som_acerto: texto(m, "som_acerto", &onde)?,
                som_vazio: texto(m, "som_vazio", &onde)?,
                tremer,
                hit_stop,
                na_mao: ler_na_mao(m.get("na_mao"), &onde)?,
            },
        );
    }
    Ok(Catalogo(cat))
}

impl Catalogo {
    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }

    /// Imagens das armas na mão.
    pub fn imagens(&self) -> Vec<String> {
        self.0
            .values()
            .filter_map(|a| Some(a.na_mao.as_ref()?.imagem.clone()))
            .collect()
    }
}

/// Antes de ler a cena: declara as variáveis de que o sistema precisa.
pub fn preparar(json: &mut Value) -> Result<(), String> {
    // Armas definidas por objetos do mapa (componente `Arma`) entram no catálogo.
    let mut achadas: Vec<(String, Value)> = Vec::new();
    if let Some(ents) = json.get("entidades").and_then(Value::as_array) {
        for e in ents {
            let Some(arma) = e.get("Arma") else { continue };
            let nome = e.get("nome").and_then(Value::as_str).unwrap_or("");
            let onde = format!("objeto \"{nome}\": Arma");
            let o = arma
                .as_object()
                .ok_or_else(|| format!("{onde} precisa ser um objeto"))?;
            let id = id_da_arma(nome, arma).ok_or_else(|| {
                format!("{onde}: dê um `id` (letras minúsculas, números e _, até 24)")
            })?;
            let mut def = o.clone();
            def.remove("id");
            achadas.push((id, Value::Object(def)));
        }
    }
    if !achadas.is_empty() {
        let estado = json
            .as_object_mut()
            .ok_or("a cena precisa ser um objeto")?
            .entry("estado")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("estado precisa ser um objeto")?;
        let armas = estado
            .entry("armas")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("estado.armas precisa ser um objeto")?;
        for (id, def) in achadas {
            match armas.get(&id) {
                None => {
                    armas.insert(id, def);
                }
                Some(x) if *x == def => {}
                Some(_) => {
                    return Err(format!(
                        "a arma \"{id}\" está definida duas vezes com valores diferentes (estado.armas e/ou objetos com `Arma`)"
                    ))
                }
            }
        }
    }
    let Some(estado) = json.get_mut("estado").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    if estado.get("armas").is_none() {
        return Ok(());
    }
    let vars = estado
        .entry("vars")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or("estado.vars precisa ser um objeto")?;
    for (k, v) in [
        ("arma_atual", json!("")),
        ("arma_nome", json!("")),
        ("arma_municao", json!(0)),
        ("arma_max", json!(0)),
        ("arma_infinita", json!(true)),
        ("arma_recarregando", json!(false)),
        ("botao_atacar", json!(false)),
        ("botao_trocar_arma", json!(false)),
    ] {
        vars.entry(k).or_insert(v);
    }
    Ok(())
}

/// Confere os objetos com `Armas` (ids que existem) e exige o catálogo a quem já tem alguma.
pub fn validar(cena: &Cena, cat: &Catalogo) -> Result<(), String> {
    let donos = cena.query(&["Armas"]);
    if donos.is_empty() {
        return Ok(());
    }
    if cat.vazio() {
        // Sem armas no jogo e sem armas no objeto não há o que conferir: o jogo abre (ainda não as criaram).
        let nenhuma = |id: &u64| {
            cena.get(*id)
                .and_then(|e| e.componente("Armas"))
                .is_some_and(|c| c["tem"].as_array().is_some_and(Vec::is_empty))
        };
        return if donos.iter().all(nenhuma) {
            Ok(())
        } else {
            Err("`Armas` precisa de `estado.armas`".into())
        };
    }
    for id in donos {
        let Some(e) = cena.get(id) else { continue };
        let c = e.componente("Armas").unwrap_or(Value::Null);
        let quem = if e.nome.is_empty() {
            format!("entidade {id}")
        } else {
            format!("\"{}\"", e.nome)
        };
        let o = c
            .as_object()
            .ok_or_else(|| format!("{quem}: Armas precisa ser um objeto"))?;
        so_estas(
            o,
            &["tem", "atual", "controle", "mira", "disparo", "botoes"],
            &format!("{quem}: Armas"),
        )?;
        let tem = o.get("tem").and_then(Value::as_array).ok_or_else(|| {
            format!("{quem}: Armas.tem é a lista de armas (ex. [\"espada\"], ou [] para começar sem arma)")
        })?;
        let cfg = ler_config(o, true, &format!("{quem}: Armas"))?;
        let vars = cena.estado.get("vars");
        let declarada = |n: &str| vars.and_then(|v| v.get(n)).is_some();
        let mut usadas: Vec<&str> = vec![&cfg.btn_atacar, &cfg.btn_trocar];
        match &cfg.mira {
            FonteMira::Variaveis { x, y, ativo } | FonteMira::Ponto { x, y, ativo } => {
                usadas.extend([x.as_str(), y.as_str()]);
                usadas.extend(ativo.as_deref());
            }
            FonteMira::Angulo { variavel, ativo } => {
                usadas.push(variavel);
                usadas.extend(ativo.as_deref());
            }
            _ => {}
        }
        if let Some(n) = usadas.into_iter().find(|n| !declarada(n)) {
            return Err(format!(
                "{quem}: Armas usa a variável \"{n}\", que não existe em estado.vars (declare-a)"
            ));
        }
        for a in tem {
            let a = a.as_str().unwrap_or("");
            if !cat.0.contains_key(a) {
                return Err(format!(
                    "{quem}: Armas.tem usa \"{a}\", que não está em estado.armas"
                ));
            }
        }
        if let Some(at) = o.get("atual").and_then(Value::as_str) {
            if !tem.iter().any(|t| t.as_str() == Some(at)) {
                return Err(format!(
                    "{quem}: Armas.atual \"{at}\" precisa estar em Armas.tem"
                ));
            }
        }
    }
    Ok(())
}

/// De onde vem a direção da mira de um portador.
#[derive(Debug, Clone, PartialEq)]
enum FonteMira {
    /// A última direção de movimento (padrão).
    Movimento,
    /// Variáveis do jogo (joystick de mira, mouse ou script): `x`/`y` e, se quiser, `ativo`.
    Variaveis {
        x: String,
        y: String,
        ativo: Option<String>,
    },
    /// Um ponto do mundo guardado em variáveis (ex. `mouse_x`/`mouse_y`): a mira vai do portador até ele.
    Ponto {
        x: String,
        y: String,
        ativo: Option<String>,
    },
    /// Uma variável com o ângulo em graus (0 = direita, 90 = baixo).
    Angulo {
        variavel: String,
        ativo: Option<String>,
    },
    /// O alvo (objeto com `vida`) mais próximo.
    MaisProximo {
        etiqueta: Option<String>,
        alcance: f64,
    },
}

/// Quando o portador ataca.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Disparo {
    /// Só com o botão de atacar (padrão).
    Botao,
    /// Enquanto estiver mirando (e com o botão).
    Mira,
    /// Ao soltar a mira (e com o botão).
    Soltar,
    /// Sempre que houver alvo na mira (torres, inimigos).
    Automatico,
}

#[derive(Debug, Clone, PartialEq)]
struct Config {
    jogador: bool,
    mira: FonteMira,
    disparo: Disparo,
    btn_atacar: String,
    btn_trocar: String,
}

impl Config {
    fn padrao(jogador: bool) -> Self {
        Self {
            jogador,
            mira: FonteMira::Movimento,
            disparo: Disparo::Botao,
            btn_atacar: "botao_atacar".into(),
            btn_trocar: "botao_trocar_arma".into(),
        }
    }
}

/// Lê os campos de controle do componente `Armas` (todos opcionais).
fn ler_config(c: &Map<String, Value>, jogador_padrao: bool, onde: &str) -> Result<Config, String> {
    let mut cfg = Config::padrao(jogador_padrao);
    match c.get("controle") {
        None => {}
        Some(Value::String(s)) if s == "jogador" => cfg.jogador = true,
        Some(Value::String(s)) if s == "nenhum" => cfg.jogador = false,
        Some(_) => return Err(format!("{onde}: `controle` é \"jogador\" ou \"nenhum\"")),
    }
    match c.get("mira") {
        None => {}
        Some(Value::String(s)) if s == "movimento" => {}
        Some(Value::Object(m)) => {
            let onde = format!("{onde}.mira");
            so_estas(m, &["variaveis", "ponto", "angulo", "mais_proximo"], &onde)?;
            if m.len() != 1 {
                return Err(format!(
                    "{onde}: use uma fonte só (variaveis, ponto, angulo ou mais_proximo)"
                ));
            }
            let (nome, v) = m.iter().next().expect("len 1");
            let o = v
                .as_object()
                .ok_or_else(|| format!("{onde}.{nome}: precisa ser um objeto"))?;
            let onde = format!("{onde}.{nome}");
            cfg.mira = match nome.as_str() {
                "variaveis" => {
                    so_estas(o, &["x", "y", "ativo"], &onde)?;
                    FonteMira::Variaveis {
                        x: texto(o, "x", &onde)?
                            .ok_or_else(|| format!("{onde}: falta `x` (nome da variável)"))?,
                        y: texto(o, "y", &onde)?
                            .ok_or_else(|| format!("{onde}: falta `y` (nome da variável)"))?,
                        ativo: texto(o, "ativo", &onde)?,
                    }
                }
                "ponto" => {
                    so_estas(o, &["x", "y", "ativo"], &onde)?;
                    FonteMira::Ponto {
                        x: texto(o, "x", &onde)?
                            .ok_or_else(|| format!("{onde}: falta `x` (nome da variável)"))?,
                        y: texto(o, "y", &onde)?
                            .ok_or_else(|| format!("{onde}: falta `y` (nome da variável)"))?,
                        ativo: texto(o, "ativo", &onde)?,
                    }
                }
                "angulo" => {
                    so_estas(o, &["variavel", "ativo"], &onde)?;
                    FonteMira::Angulo {
                        variavel: texto(o, "variavel", &onde)?
                            .ok_or_else(|| format!("{onde}: falta `variavel` (ângulo em graus)"))?,
                        ativo: texto(o, "ativo", &onde)?,
                    }
                }
                _ => {
                    so_estas(o, &["etiqueta", "alcance"], &onde)?;
                    FonteMira::MaisProximo {
                        etiqueta: texto(o, "etiqueta", &onde)?,
                        alcance: num(o, "alcance", &onde, 10.0, 3000.0, 240.0)?,
                    }
                }
            };
        }
        Some(_) => {
            return Err(format!(
                "{onde}: `mira` é \"movimento\" ou um objeto com variaveis, ponto, angulo ou mais_proximo"
            ))
        }
    }
    match c.get("disparo") {
        None => {}
        Some(Value::String(s)) => {
            cfg.disparo = match s.as_str() {
                "botao" => Disparo::Botao,
                "mira" => Disparo::Mira,
                "soltar" => Disparo::Soltar,
                "automatico" => Disparo::Automatico,
                outro => {
                    return Err(format!(
                    "{onde}: `disparo` \"{outro}\" desconhecido (botao, mira, soltar, automatico)"
                ))
                }
            };
        }
        Some(_) => return Err(format!("{onde}: `disparo` é um nome de texto")),
    }
    if cfg.disparo != Disparo::Botao && cfg.mira == FonteMira::Movimento {
        return Err(format!(
            "{onde}: `disparo` \"{}\" precisa de `mira` com variaveis, ponto, angulo ou mais_proximo",
            match cfg.disparo {
                Disparo::Mira => "mira",
                Disparo::Soltar => "soltar",
                _ => "automatico",
            }
        ));
    }
    if let Some(b) = c.get("botoes") {
        let o = b
            .as_object()
            .ok_or_else(|| format!("{onde}: `botoes` é {{\"atacar\": ..., \"trocar\": ...}}"))?;
        let bonde = format!("{onde}.botoes");
        so_estas(o, &["atacar", "trocar"], &bonde)?;
        if let Some(n) = texto(o, "atacar", &bonde)? {
            cfg.btn_atacar = n;
        }
        if let Some(n) = texto(o, "trocar", &bonde)? {
            cfg.btn_trocar = n;
        }
    }
    Ok(cfg)
}

#[derive(Debug)]
struct Bala {
    id: u64,
    dono: u64,
    arma: String,
    origem: (f64, f64),
    acertou: HashSet<u64>,
}

/// Pedidos feitos por comandos (`armas.atacar`, `armas.trocar`...) para o próximo passo.
#[derive(Debug, Default)]
struct Pedidos {
    atacar: bool,
    trocar: bool,
    recarregar: bool,
    mirar: Option<(f64, f64)>,
}

/// Estado de quem porta armas (qualquer objeto com o componente `Armas`).
#[derive(Debug)]
struct Portador {
    cfg: Config,
    tem: Vec<String>,
    atual: usize,
    municao: HashMap<String, u32>,
    cooldown: f64,
    recarga: f64,
    /// Segundos desde o último ataque.
    ataque: f64,
    mira: (f64, f64),
    trocar_antes: bool,
    mirando_antes: bool,
    pedidos: Pedidos,
}

#[derive(Debug, Default)]
pub struct Armas {
    portadores: BTreeMap<u64, Portador>,
    balas: Vec<Bala>,
    empurroes: HashMap<u64, (f64, f64, f64)>,
    iniciado: bool,
    passos: u64,
    avisou_sem_jogador: bool,
    /// Eventos e erros dos comandos, entregues no próximo passo.
    eventos_pend: Vec<(String, Value)>,
    erros_pend: Vec<String>,
}

/// O que um quadro de armas pede ao jogo.
#[derive(Debug, Default)]
pub struct Saida {
    pub chamadas: Vec<Chamada>,
    pub eventos: Vec<(String, Value)>,
    pub emitidos: Vec<String>,
    pub efeitos: Vec<Efeito>,
    pub tempo: Vec<Pedido>,
    /// Balas novas: `(id, de onde vem o visual)`.
    pub criados: Vec<(u64, Origem)>,
    /// Giro (radianos) a somar à rotação do desenho de um objeto: bala de sprite apontando para onde vai.
    pub rotacoes: Vec<(u64, f64)>,
    /// Alguma entidade foi destruída (o jogo precisa limpar os visuais).
    pub destruiu: bool,
    pub erros: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub enum Origem {
    /// Clone de um objeto da cena (o visual é o dele).
    Modelo(u64),
    /// Quadradinho colorido.
    Cor(Visual),
}

fn pos(cena: &Cena, id: u64) -> Option<(f64, f64)> {
    Some((
        cena.numero(id, "Transform", "x")?,
        cena.numero(id, "Transform", "y")?,
    ))
}

fn meia_caixa(cena: &Cena, id: u64) -> f64 {
    let Some(b) = cena.get(id).and_then(|e| e.componente("Body")) else {
        return 8.0;
    };
    if let Some(r) = b.get("raio").and_then(Value::as_f64) {
        return r;
    }
    let w = b.get("w").and_then(Value::as_f64).unwrap_or(16.0);
    let h = b.get("h").and_then(Value::as_f64).unwrap_or(16.0);
    w.max(h) / 2.0
}

fn unit(x: f64, y: f64) -> (f64, f64) {
    let n = x.hypot(y);
    if n < 1e-9 {
        (1.0, 0.0)
    } else {
        (x / n, y / n)
    }
}

/// Os comandos `armas.*` que o sistema entende (para regras e coletáveis validarem na carga).
pub fn comando_valido(c: &str) -> bool {
    matches!(
        c,
        "armas.atacar"
            | "armas.trocar"
            | "armas.recarregar"
            | "armas.mirar"
            | "armas.dar"
            | "armas.tirar"
            | "armas.equipar"
    )
}

/// Argumentos obrigatórios de um comando `armas.*` (`armas.mirar` pede `x` e `y` ou `angulo`, conferido ao rodar).
pub fn parametros(c: &str) -> &'static [&'static str] {
    match c {
        "armas.dar" | "armas.tirar" | "armas.equipar" => &["arma"],
        _ => &[],
    }
}

/// Id da arma de um objeto com o componente `Arma`: o campo `id` ou, sem ele, o nome do objeto.
pub fn id_da_arma(nome: &str, arma: &Value) -> Option<String> {
    let id = arma
        .get("id")
        .and_then(Value::as_str)
        .map_or_else(|| nome.to_string(), str::to_string);
    id_valido(&id).then_some(id)
}

fn tags_de(cena: &Cena, id: u64) -> Vec<String> {
    cena.get(id)
        .and_then(|e| e.componente("Etiquetas"))
        .and_then(|t| {
            t.as_array().map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
        })
        .unwrap_or_default()
}

fn equipe_de(cena: &Cena, id: u64) -> String {
    cena.get(id)
        .and_then(|e| e.componente("basico"))
        .and_then(|b| b.get("equipe").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default()
}

impl Armas {
    pub fn novo() -> Self {
        Self::default()
    }

    pub fn existe(cena: &Cena) -> bool {
        !cena.query(&["Armas"]).is_empty()
    }

    /// Registra os portadores que ainda não conhecemos (os da cena e os que nasceram por clone).
    fn registrar(&mut self, cena: &Cena, cat: &Catalogo, erros: &mut Vec<String>) {
        self.iniciado = true;
        let donos = cena.query(&["Armas"]);
        let unico = donos.len() == 1;
        for id in donos {
            if !self.portadores.contains_key(&id) {
                self.registrar_um(cena, cat, id, unico, erros);
            }
        }
        if !self.avisou_sem_jogador
            && self.portadores.len() > 1
            && !self.portadores.values().any(|p| p.cfg.jogador)
        {
            self.avisou_sem_jogador = true;
            erros.push(
                "armas: há vários portadores e nenhum é o jogador: o botão de atacar não vale para ninguém. \
                 Dê a etiqueta \"jogador\" ao seu personagem ou escreva \"controle\": \"jogador\" em Armas"
                    .into(),
            );
        }
    }

    fn registrar_um(
        &mut self,
        cena: &Cena,
        cat: &Catalogo,
        id: u64,
        unico: bool,
        erros: &mut Vec<String>,
    ) {
        let Some(e) = cena.get(id) else { return };
        let c = e.componente("Armas").unwrap_or(Value::Null);
        let Some(o) = c.as_object() else { return };
        let jogador_padrao = unico || tags_de(cena, id).iter().any(|t| t == "jogador");
        let cfg =
            ler_config(o, jogador_padrao, &format!("\"{}\": Armas", e.nome)).unwrap_or_else(|m| {
                erros.push(format!("armas: {m}"));
                Config::padrao(jogador_padrao)
            });
        let tem: Vec<String> = o
            .get("tem")
            .and_then(Value::as_array)
            .map(|t| {
                t.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let atual = o
            .get("atual")
            .and_then(Value::as_str)
            .and_then(|a| tem.iter().position(|t| t == a))
            .unwrap_or(0);
        let mut municao = HashMap::new();
        for t in &tem {
            if let Some(Arma {
                tipo: Tipo::Distancia {
                    municao: Some(m), ..
                },
                ..
            }) = cat.0.get(t)
            {
                municao.insert(t.clone(), *m);
            }
        }
        self.portadores.insert(
            id,
            Portador {
                cfg,
                tem,
                atual,
                municao,
                cooldown: 0.0,
                recarga: 0.0,
                ataque: f64::INFINITY,
                mira: (1.0, 0.0),
                trocar_antes: false,
                mirando_antes: false,
                pedidos: Pedidos::default(),
            },
        );
    }

    /// Logo depois da IA e antes da física: aplica o knockback por cima da velocidade.
    pub fn antes(&mut self, cena: &mut Cena, dt: f64) {
        let mut fim = Vec::new();
        for (&id, (dx, dy, t)) in &mut self.empurroes {
            *t -= dt;
            if *t <= 0.0 || cena.get(id).is_none() {
                fim.push(id);
                continue;
            }
            let k = *t / DUR_EMPURRAO;
            cena.definir_numero(id, "Velocity", "vx", *dx * k);
            cena.definir_numero(id, "Velocity", "vy", *dy * k);
        }
        for id in fim {
            self.empurroes.remove(&id);
        }
    }

    /// Comando `armas.*` chamado por regra, script ou coletável. Vale a partir do próximo passo.
    ///
    /// - `armas.atacar`: ataca (como apertar o botão por um passo).
    /// - `armas.trocar`: passa para a próxima arma.
    /// - `armas.recarregar`: começa a recarga.
    /// - `armas.mirar` `{x, y}` ou `{angulo}` (graus): aponta a mira naquela direção.
    /// - `armas.dar` `{arma, equipar?, municao?}`: dá a arma (ou munição, se já tiver). Pelo menos o objeto precisa
    ///   ter o componente `Armas` (pode ser `{"tem": []}`).
    /// - `armas.tirar` `{arma}`: tira a arma.
    /// - `armas.equipar` `{arma}`: passa a usar a arma que já tem.
    pub fn pedir(&mut self, cena: &Cena, cat: &Catalogo, ch: &Chamada) {
        let comando = ch.comando.strip_prefix("armas.").unwrap_or("");
        if !self.portadores.contains_key(&ch.alvo) {
            let mut erros = Vec::new();
            self.registrar_um(cena, cat, ch.alvo, false, &mut erros);
            self.erros_pend.extend(erros);
        }
        let Some(p) = self.portadores.get_mut(&ch.alvo) else {
            if cena.get(ch.alvo).is_some() {
                self.erros_pend.push(format!(
                    "armas: {}: o objeto precisa do componente `Armas` (pode ser {{\"tem\": []}})",
                    ch.comando
                ));
            }
            return;
        };
        let num = |k: &str| ch.args.get(k).and_then(Value::as_f64);
        let arma = ch.args.get("arma").and_then(Value::as_str);
        match comando {
            "atacar" => p.pedidos.atacar = true,
            "trocar" => p.pedidos.trocar = true,
            "recarregar" => p.pedidos.recarregar = true,
            "mirar" => {
                if let (Some(x), Some(y)) = (num("x"), num("y")) {
                    p.pedidos.mirar = Some(unit(x, y));
                } else if let Some(a) = num("angulo") {
                    let r = a.to_radians();
                    p.pedidos.mirar = Some((r.cos(), r.sin()));
                } else {
                    self.erros_pend
                        .push("armas: armas.mirar precisa de `x` e `y` ou de `angulo`".into());
                }
            }
            "dar" | "tirar" | "equipar" => {
                let Some(arma) = arma else {
                    self.erros_pend
                        .push(format!("armas: armas.{comando} precisa de `arma`"));
                    return;
                };
                let Some(def) = cat.0.get(arma) else {
                    self.erros_pend.push(format!(
                        "armas: armas.{comando}: \"{arma}\" não existe (estado.armas ou objeto com `Arma`)"
                    ));
                    return;
                };
                let pos_arma = p.tem.iter().position(|t| t == arma);
                let ev = |nome: &str| {
                    (
                        "componente".to_string(),
                        json!({"nome": nome, "entidade": ch.alvo, "arma": arma}),
                    )
                };
                match (comando, pos_arma) {
                    ("dar", None) => {
                        p.tem.push(arma.to_string());
                        if let Tipo::Distancia {
                            municao: Some(m), ..
                        } = &def.tipo
                        {
                            let ini = num("municao").map_or(*m, |n| (n.max(0.0) as u32).min(*m));
                            p.municao.insert(arma.to_string(), ini);
                        }
                        if ch.args.get("equipar").and_then(Value::as_bool) != Some(false) {
                            p.atual = p.tem.len() - 1;
                            p.recarga = 0.0;
                        }
                        self.eventos_pend.push(ev("arma.pegou"));
                    }
                    ("dar", Some(_)) => {
                        // Já tem a arma: vira munição.
                        if let Tipo::Distancia {
                            municao: Some(m), ..
                        } = &def.tipo
                        {
                            let atual = p.municao.get(arma).copied().unwrap_or(0);
                            let novo = num("municao")
                                .map_or(*m, |n| atual.saturating_add(n.max(0.0) as u32).min(*m));
                            p.municao.insert(arma.to_string(), novo);
                            self.eventos_pend.push(ev("arma.pegou"));
                        }
                    }
                    ("tirar", Some(i)) => {
                        let era_atual = p.atual == i;
                        p.tem.remove(i);
                        p.municao.remove(arma);
                        if p.atual >= p.tem.len() || p.atual > i {
                            p.atual = p.atual.saturating_sub(1).min(p.tem.len().saturating_sub(1));
                        }
                        if era_atual {
                            p.recarga = 0.0;
                        }
                        self.eventos_pend.push(ev("arma.perdeu"));
                    }
                    ("equipar", Some(i)) if p.atual != i => {
                        p.atual = i;
                        p.recarga = 0.0;
                        p.cooldown = 0.2;
                        self.eventos_pend.push(ev("arma.trocou"));
                    }
                    ("tirar" | "equipar", None) => self.erros_pend.push(format!(
                        "armas: armas.{comando}: o objeto não tem a arma \"{arma}\""
                    )),
                    _ => {}
                }
            }
            outro => self.erros_pend.push(format!(
                "armas: comando \"armas.{outro}\" desconhecido (atacar, trocar, recarregar, mirar, dar, tirar, equipar)"
            )),
        }
    }

    /// Um passo, depois da física e antes das regras. `evs` são os eventos do passo (`gatilho` das balas).
    pub fn passo(
        &mut self,
        cena: &mut Cena,
        cat: &Catalogo,
        dt: f64,
        evs: &[(String, Value)],
        parado: bool,
    ) -> Saida {
        let mut s = Saida {
            eventos: std::mem::take(&mut self.eventos_pend),
            erros: std::mem::take(&mut self.erros_pend),
            ..Saida::default()
        };
        // Portadores novos (clones) entram a cada ~0,17 s; os que sumiram saem na hora.
        if !self.iniciado || self.passos.is_multiple_of(10) {
            let mut erros = Vec::new();
            self.registrar(cena, cat, &mut erros);
            s.erros.extend(erros);
        }
        self.passos += 1;
        self.portadores.retain(|id, _| cena.get(*id).is_some());
        let ids: Vec<u64> = self.portadores.keys().copied().collect();
        for id in ids {
            let Some(mut p) = self.portadores.remove(&id) else {
                continue;
            };
            self.passo_portador(cena, cat, id, &mut p, dt, parado, &mut s);
            self.portadores.insert(id, p);
        }
        self.tratar_balas(cena, cat, evs, &mut s);
        s
    }

    /// O desenho da arma de cada portador (só os que têm `na_mao`).
    pub fn na_mao(&self, cat: &Catalogo) -> HashMap<u64, Empunhada> {
        self.portadores
            .iter()
            .filter_map(|(id, p)| {
                let arma = cat.0.get(p.tem.get(p.atual)?)?;
                let m = arma.na_mao.as_ref()?;
                let flip_y = p.mira.0 < -1e-6;
                let lado = if flip_y { -1.0 } else { 1.0 };
                let mut ang = p.mira.1.atan2(p.mira.0);
                let mut dist = m.distancia;
                match arma.tipo {
                    Tipo::Corpo { arco, .. } => {
                        let dur = DUR_GOLPE.min(arma.cadencia);
                        if p.ataque < dur {
                            let meio = arco.min(200.0).to_radians() / 2.0;
                            ang += lado * meio * (2.0 * p.ataque / dur - 1.0);
                        }
                    }
                    Tipo::Distancia { .. } => {
                        dist -= RECUO.min(m.distancia) * (1.0 - p.ataque / DUR_RECUO).max(0.0);
                    }
                }
                Some((
                    *id,
                    Empunhada {
                        imagem: m.imagem.clone(),
                        dx: ang.cos() * dist,
                        dy: ang.sin() * dist + m.altura,
                        escala: m.escala,
                        rot: ang + lado * m.giro,
                        flip_y,
                        atras: p.mira.1 < -0.5,
                    },
                ))
            })
            .collect()
    }

    /// Direção da fonte de mira, se ela está ativa neste passo.
    fn ler_fonte(
        &self,
        cena: &mut Cena,
        id: u64,
        cfg: &Config,
        de: (f64, f64),
    ) -> Option<(f64, f64)> {
        let var_f = |cena: &mut Cena, n: &str| cena.var_ler(n).ok().and_then(|v| v.as_f64());
        let var_b = |cena: &mut Cena, n: &str| cena.var_ler(n).ok().and_then(|v| v.as_bool());
        match &cfg.mira {
            FonteMira::Movimento => None,
            FonteMira::Variaveis { x, y, ativo } => {
                let (vx, vy) = (var_f(cena, x)?, var_f(cena, y)?);
                let on = match ativo {
                    Some(a) => var_b(cena, a).unwrap_or(false),
                    None => vx.hypot(vy) > 0.3,
                };
                (on && vx.hypot(vy) > 1e-6).then(|| unit(vx, vy))
            }
            FonteMira::Ponto { x, y, ativo } => {
                let (px, py) = (var_f(cena, x)?, var_f(cena, y)?);
                let on = ativo
                    .as_ref()
                    .is_none_or(|n| var_b(cena, n).unwrap_or(false));
                let (dx, dy) = (px - de.0, py - de.1);
                (on && dx.hypot(dy) > 1.0).then(|| unit(dx, dy))
            }
            FonteMira::Angulo { variavel, ativo } => {
                let a = var_f(cena, variavel)?.to_radians();
                let on = ativo
                    .as_ref()
                    .is_none_or(|n| var_b(cena, n).unwrap_or(false));
                on.then(|| (a.cos(), a.sin()))
            }
            FonteMira::MaisProximo { etiqueta, alcance } => {
                let minha = equipe_de(cena, id);
                let mut melhor: Option<(f64, (f64, f64))> = None;
                for alvo in cena.query(&["vida", "Transform"]) {
                    if alvo == id {
                        continue;
                    }
                    // Distância primeiro (barata); só os que passam leem JSON de componente.
                    let Some(t) = pos(cena, alvo) else { continue };
                    let d = (t.0 - de.0).hypot(t.1 - de.1);
                    if d > *alcance || melhor.is_some_and(|(m, _)| m <= d) {
                        continue;
                    }
                    let vivo = cena
                        .get(alvo)
                        .and_then(|e| e.componente("vida"))
                        .and_then(|v| v.get("atual").and_then(Value::as_f64))
                        .is_none_or(|a| a > 0.0);
                    if !vivo {
                        continue;
                    }
                    if !minha.is_empty() && minha == equipe_de(cena, alvo) {
                        continue;
                    }
                    if let Some(tag) = etiqueta {
                        if !tags_de(cena, alvo).iter().any(|x| x == tag) {
                            continue;
                        }
                    }
                    melhor = Some((d, (t.0 - de.0, t.1 - de.1)));
                }
                melhor.map(|(_, (dx, dy))| unit(dx, dy))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn passo_portador(
        &mut self,
        cena: &mut Cena,
        cat: &Catalogo,
        dono: u64,
        p: &mut Portador,
        dt: f64,
        parado: bool,
        s: &mut Saida,
    ) {
        let dt = dt * cena.ritmo(dono);
        p.cooldown = (p.cooldown - dt).max(0.0);
        p.ataque += dt;
        let Some(de) = pos(cena, dono) else { return };
        // Mira: 1) a última direção de movimento (não a velocidade, que um empurrão também muda);
        // 2) um `armas.mirar`; 3) a fonte configurada, quando ativa.
        if p.cfg.jogador {
            let (ex, ey) = cena.entrada;
            if ex.hypot(ey) > 0.3 {
                p.mira = unit(ex, ey);
            }
        } else if !self.empurroes.contains_key(&dono) {
            let vx = cena.numero(dono, "Velocity", "vx").unwrap_or(0.0);
            let vy = cena.numero(dono, "Velocity", "vy").unwrap_or(0.0);
            if vx.hypot(vy) > 8.0 {
                p.mira = unit(vx, vy);
            }
        }
        if let Some(d) = p.pedidos.mirar.take() {
            p.mira = d;
        }
        let fonte = self.ler_fonte(cena, dono, &p.cfg, de);
        if let Some(d) = fonte {
            p.mira = d;
        }
        let ativa = fonte.is_some();
        let soltou = p.mirando_antes && !ativa;
        p.mirando_antes = ativa;

        let id_atual = p.tem.get(p.atual).cloned().unwrap_or_default();
        let arma = cat.0.get(&id_atual).cloned();
        // recarga em andamento
        if p.recarga > 0.0 {
            p.recarga -= dt;
            if p.recarga <= 0.0 {
                p.recarga = 0.0;
                if let Some(Arma {
                    tipo:
                        Tipo::Distancia {
                            municao: Some(m), ..
                        },
                    ..
                }) = &arma
                {
                    p.municao.insert(id_atual.clone(), *m);
                }
                s.eventos.push((
                    "componente".into(),
                    json!({"nome": "arma.recarregou", "entidade": dono}),
                ));
            }
        }
        let ler_bool = |cena: &mut Cena, v: &str| {
            cena.var_ler(v)
                .ok()
                .and_then(|x| x.as_bool())
                .unwrap_or(false)
        };
        let pede_atacar = std::mem::take(&mut p.pedidos.atacar);
        let pede_trocar = std::mem::take(&mut p.pedidos.trocar);
        let pede_recarga = std::mem::take(&mut p.pedidos.recarregar);
        let botao = p.cfg.jogador && ler_bool(cena, &p.cfg.btn_atacar);
        let botao_trocar = p.cfg.jogador && ler_bool(cena, &p.cfg.btn_trocar);
        let atacar = !parado
            && (botao
                || pede_atacar
                || match p.cfg.disparo {
                    Disparo::Botao => false,
                    Disparo::Mira | Disparo::Automatico => ativa,
                    Disparo::Soltar => soltou,
                });
        let trocar = !parado && ((botao_trocar && !p.trocar_antes) || pede_trocar);
        p.trocar_antes = botao_trocar;
        if trocar && p.tem.len() > 1 {
            p.atual = (p.atual + 1) % p.tem.len();
            p.recarga = 0.0;
            p.cooldown = 0.2;
            s.eventos.push((
                "componente".into(),
                json!({"nome": "arma.trocou", "entidade": dono}),
            ));
        }
        let id_atual = p.tem.get(p.atual).cloned().unwrap_or_default();
        let Some(arma) = cat.0.get(&id_atual).cloned() else {
            if p.cfg.jogador {
                Self::vars_sem_arma(cena);
            }
            return;
        };
        if pede_recarga && !parado {
            self.iniciar_recarga(p, &id_atual, &arma);
        }
        if atacar && p.cooldown <= 0.0 && p.recarga <= 0.0 {
            self.atacar(cena, dono, p, &id_atual, &arma, s);
        }
        if p.cfg.jogador {
            Self::atualizar_vars(cena, p, &id_atual, &arma);
        }
    }

    fn atacar(
        &mut self,
        cena: &mut Cena,
        dono: u64,
        p: &mut Portador,
        id: &str,
        arma: &Arma,
        s: &mut Saida,
    ) {
        let Some(origem) = pos(cena, dono) else {
            return;
        };
        let (mx, my) = p.mira;
        match &arma.tipo {
            Tipo::Corpo { alcance, arco } => {
                p.cooldown = arma.cadencia;
                p.ataque = 0.0;
                s.eventos.push((
                    "componente".into(),
                    json!({"nome": "arma.disparou", "entidade": dono}),
                ));
                if let Some(n) = &arma.som_disparo {
                    s.emitidos.push(n.clone());
                }
                let meio = arco.to_radians() / 2.0;
                for alvo in cena.query(&["vida", "Transform"]) {
                    if alvo == dono {
                        continue;
                    }
                    let Some(t) = pos(cena, alvo) else { continue };
                    let (dx, dy) = (t.0 - origem.0, t.1 - origem.1);
                    let d = dx.hypot(dy);
                    if d > alcance + meia_caixa(cena, alvo) {
                        continue;
                    }
                    let (ux, uy) = unit(dx, dy);
                    let ang = (ux * mx + uy * my).clamp(-1.0, 1.0).acos();
                    if d > 1.0 && ang > meio {
                        continue;
                    }
                    self.acertar(cena, dono, alvo, arma, (ux, uy), s);
                }
            }
            Tipo::Distancia {
                municao, projetil, ..
            } => {
                if municao.is_some() && p.municao.get(id).copied().unwrap_or(0) == 0 {
                    p.cooldown = arma.cadencia;
                    s.eventos.push((
                        "componente".into(),
                        json!({"nome": "arma.vazia", "entidade": dono}),
                    ));
                    if let Some(n) = &arma.som_vazio {
                        s.emitidos.push(n.clone());
                    }
                    self.iniciar_recarga(p, id, arma);
                    return;
                }
                if self.balas.len() + projetil.quantidade as usize > MAX_PROJETEIS {
                    return;
                }
                p.cooldown = arma.cadencia;
                p.ataque = 0.0;
                if municao.is_some() {
                    let m = p.municao.entry(id.to_string()).or_insert(0);
                    *m = m.saturating_sub(1);
                }
                let folga = meia_caixa(cena, dono) + projetil.tamanho / 2.0 + 2.0;
                let base = my.atan2(mx);
                for i in 0..projetil.quantidade {
                    let desvio = if projetil.quantidade == 1 {
                        0.0
                    } else {
                        let f = f64::from(i) / f64::from(projetil.quantidade - 1) - 0.5;
                        f * projetil.espalhamento.to_radians()
                    };
                    let a = base + desvio;
                    let (ux, uy) = (a.cos(), a.sin());
                    let (x, y) = (origem.0 + ux * folga, origem.1 + uy * folga);
                    let (vx, vy) = (ux * projetil.velocidade, uy * projetil.velocidade);
                    match self.criar_bala(cena, projetil, (x, y), (vx, vy)) {
                        Ok((novo, origem_visual)) => {
                            s.criados.push((novo, origem_visual));
                            if projetil.alinhar && matches!(origem_visual, Origem::Modelo(_)) {
                                s.rotacoes.push((novo, a));
                            }
                            self.balas.push(Bala {
                                id: novo,
                                dono,
                                arma: id.to_string(),
                                origem: (x, y),
                                acertou: HashSet::new(),
                            });
                        }
                        Err(e) => s.erros.push(format!("armas: {e}")),
                    }
                }
                s.eventos.push((
                    "componente".into(),
                    json!({"nome": "arma.disparou", "entidade": dono}),
                ));
                if let Some(n) = &arma.som_disparo {
                    s.emitidos.push(n.clone());
                }
                if municao.is_some() && p.municao.get(id).copied().unwrap_or(0) == 0 {
                    self.iniciar_recarga(p, id, arma);
                }
            }
        }
    }

    /// Só recarrega arma com munição limitada e pente que não está cheio.
    fn iniciar_recarga(&self, p: &mut Portador, id: &str, arma: &Arma) {
        if let Tipo::Distancia {
            recarga,
            municao: Some(max),
            ..
        } = &arma.tipo
        {
            if p.recarga <= 0.0 && p.municao.get(id).copied().unwrap_or(0) < *max {
                p.recarga = recarga.max(0.01);
            }
        }
    }

    fn criar_bala(
        &self,
        cena: &mut Cena,
        p: &Projetil,
        (x, y): (f64, f64),
        (vx, vy): (f64, f64),
    ) -> Result<(u64, Origem), String> {
        if let Some(m) = &p.modelo {
            let origem = cena
                .find(m)
                .map(|e| e.id)
                .ok_or_else(|| format!("projetil.modelo \"{m}\" não existe na cena"))?;
            let novo = cena
                .clonar(origem, &json!({"x": x, "y": y}))
                .map_err(|e| format!("não consegui clonar \"{m}\": {e:?}"))?;
            cena.definir_numero(novo, "Velocity", "vx", vx);
            cena.definir_numero(novo, "Velocity", "vy", vy);
            return Ok((novo, Origem::Modelo(origem)));
        }
        let t = p.tamanho;
        let novo = cena
            .create(&json!({
                "nome": "_bala", "Transform": {"x": x, "y": y}, "Velocity": {"vx": vx, "vy": vy},
                "Body": {"raio": t / 2.0, "massa": 1, "sensor": true, "semGravidade": true, "amortecimento": 0},
                "Retangulo": {"w": t, "h": t, "cor": [p.cor.0, p.cor.1, p.cor.2]},
                "Etiquetas": ["projetil"]
            }))
            .map_err(|e| format!("não consegui criar a bala: {e:?}"))?;
        let w = t.round() as u32;
        Ok((
            novo,
            Origem::Cor(Visual {
                w,
                h: w,
                cor: p.cor,
            }),
        ))
    }

    fn acertar(
        &mut self,
        cena: &mut Cena,
        dono: u64,
        alvo: u64,
        arma: &Arma,
        dir: (f64, f64),
        s: &mut Saida,
    ) {
        let mut args = Map::new();
        args.insert("valor".into(), json!(arma.dano));
        s.chamadas.push(Chamada {
            alvo,
            origem: dono,
            comando: "vida.dano".into(),
            args,
        });
        if arma.knockback > 0.0
            && cena
                .get(alvo)
                .and_then(|e| e.componente("Velocity"))
                .is_some()
        {
            self.empurroes.insert(
                alvo,
                (dir.0 * arma.knockback, dir.1 * arma.knockback, DUR_EMPURRAO),
            );
        }
        s.eventos.push((
            "componente".into(),
            json!({"nome": "arma.acertou", "entidade": alvo}),
        ));
        if let Some(n) = &arma.som_acerto {
            s.emitidos.push(n.clone());
        }
        if arma.tremer > 0.0 {
            if let Ok(e) = efeitos::ler_efeito(
                &json!({"tipo": "tremer", "forca": arma.tremer, "duracao": 0.15}),
                "arma",
            ) {
                s.efeitos.push(e);
            }
        }
        if arma.hit_stop > 0.0 {
            s.tempo.push(Pedido::HitStop(arma.hit_stop));
        }
    }

    fn tratar_balas(
        &mut self,
        cena: &mut Cena,
        cat: &Catalogo,
        evs: &[(String, Value)],
        s: &mut Saida,
    ) {
        let mut remover: Vec<u64> = Vec::new();
        let mut toques: Vec<(u64, u64)> = Vec::new();
        for (nome, d) in evs {
            if nome != "gatilho" {
                continue;
            }
            if let (Some(p), Some(o)) = (
                d.get("para").and_then(Value::as_u64),
                d.get("outro").and_then(Value::as_u64),
            ) {
                toques.push((p, o));
            }
        }
        let balas = std::mem::take(&mut self.balas);
        let mut vivas = Vec::new();
        for mut b in balas {
            if cena.get(b.id).is_none() {
                continue;
            }
            let Some(arma) = cat.0.get(&b.arma).cloned() else {
                remover.push(b.id);
                continue;
            };
            let Tipo::Distancia { projetil, .. } = &arma.tipo else {
                remover.push(b.id);
                continue;
            };
            let mut morreu = false;
            if let Some(p) = pos(cena, b.id) {
                if (p.0 - b.origem.0).hypot(p.1 - b.origem.1) >= projetil.alcance {
                    morreu = true;
                }
            }
            for &(para, outro) in &toques {
                if para != b.id || outro == b.dono || morreu {
                    continue;
                }
                let e = match cena.get(outro) {
                    Some(e) => e,
                    None => continue,
                };
                if e.componente("vida").is_some() {
                    if b.acertou.insert(outro) {
                        let dir = match (pos(cena, b.id), pos(cena, outro)) {
                            (Some(a), Some(t)) => unit(t.0 - a.0, t.1 - a.1),
                            _ => (1.0, 0.0),
                        };
                        self.acertar(cena, b.dono, outro, &arma, dir, s);
                    }
                    if !projetil.atravessa {
                        morreu = true;
                    }
                } else if e.componente("Etiquetas").is_some_and(|t| {
                    t.as_array()
                        .is_some_and(|a| a.iter().any(|x| x == "projetil"))
                }) {
                    // bala contra bala: nada
                } else if let Some(body) = e.componente("Body") {
                    let sensor = body.get("sensor").and_then(Value::as_bool).unwrap_or(false);
                    let massa = body.get("massa").and_then(Value::as_f64).unwrap_or(1.0);
                    if !sensor && massa == 0.0 {
                        morreu = true; // parede, tile ou tronco
                    }
                }
            }
            if morreu {
                remover.push(b.id);
            } else {
                vivas.push(b);
            }
            b = Bala {
                id: 0,
                dono: 0,
                arma: String::new(),
                origem: (0.0, 0.0),
                acertou: HashSet::new(),
            };
            let _ = &b;
        }
        self.balas = vivas;
        if !remover.is_empty() {
            for id in remover {
                cena.destroy(id);
            }
            cena.flush();
            s.destruiu = true;
        }
    }

    fn atualizar_vars(cena: &mut Cena, p: &Portador, id: &str, arma: &Arma) {
        let (m, max, inf) = match &arma.tipo {
            Tipo::Distancia {
                municao: Some(max), ..
            } => (p.municao.get(id).copied().unwrap_or(0), *max, false),
            _ => (0, 0, true),
        };
        let mut def = |k: &str, v: Value| {
            let _ = cena.var_definir(k, &v);
        };
        def("arma_atual", json!(id));
        def("arma_nome", json!(arma.nome));
        def("arma_municao", json!(m));
        def("arma_max", json!(max));
        def("arma_infinita", json!(inf));
        def("arma_recarregando", json!(p.recarga > 0.0));
    }

    fn vars_sem_arma(cena: &mut Cena) {
        for (k, v) in [
            ("arma_atual", json!("")),
            ("arma_nome", json!("")),
            ("arma_municao", json!(0)),
            ("arma_max", json!(0)),
            ("arma_infinita", json!(true)),
            ("arma_recarregando", json!(false)),
        ] {
            let _ = cena.var_definir(k, &v);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn estado() -> Value {
        json!({"armas": {
            "espada": {"tipo": "corpo", "dano": 2, "knockback": 200, "cadencia": 0.2, "alcance": 50, "arco": 120},
            "pistola": {"tipo": "distancia", "dano": 1, "cadencia": 0.1, "municao": 2, "recarga": 0.5,
                        "projetil": {"velocidade": 300, "alcance": 200, "tamanho": 6}},
            "espingarda": {"tipo": "distancia", "cadencia": 0.5,
                        "projetil": {"quantidade": 3, "espalhamento": 40, "alcance": 100}}}})
    }

    #[test]
    fn le_o_catalogo_com_padroes() {
        let c = ler(&estado()).unwrap();
        assert_eq!(c.0.len(), 3);
        let e = &c.0["espada"];
        assert_eq!(e.dano, 2.0);
        assert!(
            matches!(e.tipo, Tipo::Corpo { alcance, arco } if alcance == 50.0 && arco == 120.0)
        );
        let Tipo::Distancia {
            municao, projetil, ..
        } = &c.0["espingarda"].tipo
        else {
            panic!()
        };
        assert_eq!(*municao, None, "sem o campo a munição é infinita");
        assert_eq!(projetil.quantidade, 3);
        assert!(ler(&json!({})).unwrap().vazio());
    }

    #[test]
    fn erros_claros_do_catalogo() {
        let ruim = |a: Value| ler(&json!({"armas": a})).unwrap_err();
        assert!(ruim(json!({})).contains("1 a 128"));
        assert!(ruim(json!({"Mau": {"tipo": "corpo"}})).contains("id inválido"));
        assert!(ruim(json!({"a": {"dano": 1}})).contains("falta `tipo`"));
        assert!(ruim(json!({"a": {"tipo": "laser"}})).contains("desconhecido"));
        assert!(ruim(json!({"a": {"tipo": "corpo", "municao": 3}})).contains("chave desconhecida"));
        assert!(
            ruim(json!({"a": {"tipo": "distancia", "alcance": 3}})).contains("chave desconhecida")
        );
        assert!(ruim(json!({"a": {"tipo": "corpo", "dano": -1}})).contains("dano"));
        assert!(ruim(json!({"a": {"tipo": "corpo", "cadencia": 0}})).contains("cadencia"));
        assert!(ruim(json!({"a": {"tipo": "distancia", "municao": 0}})).contains("municao"));
        assert!(
            ruim(json!({"a": {"tipo": "distancia", "projetil": {"quantidade": 50}}}))
                .contains("quantidade")
        );
        assert!(
            ruim(json!({"a": {"tipo": "distancia", "projetil": {"cor": [1, 2]}}})).contains("cor")
        );
        assert!(
            ruim(json!({"a": {"tipo": "corpo", "feedback": {"hit_stop": 5}}})).contains("hit_stop")
        );
    }

    fn cena_com(armas: &[&str], atual: &str) -> (Cena, Catalogo) {
        let mut est = estado();
        est["vars"] = json!({});
        let mut j = json!({"estado": est, "entidades": []});
        preparar(&mut j).unwrap();
        let mut c = Cena::nova();
        c.estado = j["estado"].clone();
        c.create(&json!({"nome": "heroi", "Transform": {"x": 100, "y": 100}, "Velocity": {"vx": 50, "vy": 0},
            "Body": {"w": 14, "h": 10, "massa": 1}, "Armas": {"tem": armas, "atual": atual}}))
            .unwrap();
        let cat = ler(&c.estado).unwrap();
        (c, cat)
    }

    fn alvo(c: &mut Cena, x: f64, y: f64) -> u64 {
        c.create(
            &json!({"nome": "lobo", "Transform": {"x": x, "y": y}, "Velocity": {"vx": 0, "vy": 0},
            "Body": {"w": 16, "h": 12, "massa": 1}, "vida": {"atual": 3}}),
        )
        .unwrap()
    }

    #[test]
    fn valida_portador() {
        let (c, cat) = cena_com(&["espada"], "espada");
        validar(&c, &cat).unwrap();
        let (c, cat) = cena_com(&["laser"], "laser");
        assert!(validar(&c, &cat).unwrap_err().contains("laser"));
        let (c, cat) = cena_com(&["espada"], "pistola");
        assert!(validar(&c, &cat).unwrap_err().contains("Armas.atual"));
    }

    #[test]
    fn golpe_de_espada_acerta_so_quem_esta_a_frente_e_empurra() {
        let (mut c, cat) = cena_com(&["espada"], "espada");
        let frente = alvo(&mut c, 130.0, 100.0);
        let tras = alvo(&mut c, 70.0, 100.0);
        let longe = alvo(&mut c, 220.0, 100.0);
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let mut a = Armas::novo();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        let alvos: Vec<u64> = s.chamadas.iter().map(|x| x.alvo).collect();
        assert_eq!(
            alvos,
            vec![frente],
            "{alvos:?} (trás={tras}, longe={longe})"
        );
        assert_eq!(s.chamadas[0].comando, "vida.dano");
        assert_eq!(s.chamadas[0].args["valor"], json!(2.0));
        assert!(s
            .eventos
            .iter()
            .any(|(_, d)| d["nome"] == "arma.acertou" && d["entidade"] == frente));
        a.antes(&mut c, 1.0 / 60.0);
        assert!(
            c.numero(frente, "Velocity", "vx").unwrap() > 150.0,
            "empurrado para a direita"
        );
        // cadência: o segundo golpe só depois de 0,2 s
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert!(s.chamadas.is_empty());
        for _ in 0..20 {
            a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        }
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert!(!s.chamadas.is_empty() || a.portadores.values().any(|p| p.cooldown > 0.0));
    }

    #[test]
    fn empurrao_acaba_e_a_velocidade_volta_a_ser_da_ia() {
        let (mut c, cat) = cena_com(&["espada"], "espada");
        let lobo = alvo(&mut c, 130.0, 100.0);
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let mut a = Armas::novo();
        a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        c.var_definir("botao_atacar", &json!(false)).unwrap();
        for _ in 0..20 {
            a.antes(&mut c, 1.0 / 60.0);
        }
        c.definir_numero(lobo, "Velocity", "vx", 7.0);
        a.antes(&mut c, 1.0 / 60.0);
        assert_eq!(
            c.numero(lobo, "Velocity", "vx"),
            Some(7.0),
            "empurrão já terminou"
        );
    }

    #[test]
    fn pistola_gasta_municao_recarrega_e_a_bala_acerta() {
        let (mut c, cat) = cena_com(&["pistola"], "pistola");
        let lobo = alvo(&mut c, 160.0, 100.0);
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let mut a = Armas::novo();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert_eq!(s.criados.len(), 1);
        assert_eq!(c.var_ler("arma_municao").unwrap(), json!(1));
        let bala = s.criados[0].0;
        assert!(c.numero(bala, "Velocity", "vx").unwrap() > 299.0);
        // a bala toca o lobo
        let ev = vec![("gatilho".to_string(), json!({"para": bala, "outro": lobo}))];
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &ev, false);
        assert_eq!(s.chamadas.len(), 1);
        assert!(s.destruiu);
        assert!(c.get(bala).is_none(), "a bala some ao acertar");
        // 2º tiro esvazia e começa a recarga
        for _ in 0..8 {
            a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        }
        assert_eq!(c.var_ler("arma_municao").unwrap(), json!(0));
        assert_eq!(c.var_ler("arma_recarregando").unwrap(), json!(true));
        c.var_definir("botao_atacar", &json!(false)).unwrap();
        for _ in 0..40 {
            a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        }
        assert_eq!(c.var_ler("arma_municao").unwrap(), json!(2));
        assert_eq!(c.var_ler("arma_recarregando").unwrap(), json!(false));
    }

    #[test]
    fn espingarda_atira_varias_balas_em_leque_e_bala_some_no_alcance() {
        let (mut c, cat) = cena_com(&["espingarda"], "espingarda");
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let mut a = Armas::novo();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert_eq!(s.criados.len(), 3);
        let vys: Vec<f64> = s
            .criados
            .iter()
            .map(|(id, _)| c.numero(*id, "Velocity", "vy").unwrap())
            .collect();
        assert!(
            vys[0] < -1.0 && vys[2] > 1.0 && vys[1].abs() < 1.0,
            "{vys:?}"
        );
        c.var_definir("botao_atacar", &json!(false)).unwrap();
        let ids: Vec<u64> = s.criados.iter().map(|x| x.0).collect();
        for _ in 0..400 {
            c.avancar(1.0 / 60.0, (800.0, 450.0)).unwrap();
            a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        }
        assert!(
            ids.iter().all(|i| c.get(*i).is_none()),
            "passou do alcance de 100 px"
        );
    }

    #[test]
    fn bala_para_em_corpo_parado_e_atravessa_quando_configurada() {
        let (mut c, cat) = cena_com(&["pistola"], "pistola");
        let parede = c
            .create(&json!({"nome": "p", "Transform": {"x": 140, "y": 100}, "Body": {"w": 10, "h": 40, "massa": 0}}))
            .unwrap();
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let mut a = Armas::novo();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        let bala = s.criados[0].0;
        let ev = vec![(
            "gatilho".to_string(),
            json!({"para": bala, "outro": parede}),
        )];
        c.var_definir("botao_atacar", &json!(false)).unwrap();
        a.passo(&mut c, &cat, 1.0 / 60.0, &ev, false);
        assert!(c.get(bala).is_none());
        // atravessa: a bala continua e não acerta o mesmo alvo duas vezes
        let mut est = estado();
        est["armas"]["pistola"]["projetil"]["atravessa"] = json!(true);
        c.estado["armas"] = est["armas"].clone();
        let cat = ler(&c.estado).unwrap();
        let lobo = alvo(&mut c, 150.0, 100.0);
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let mut a = Armas::novo();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        let bala = s.criados[0].0;
        let ev = vec![("gatilho".to_string(), json!({"para": bala, "outro": lobo}))];
        c.var_definir("botao_atacar", &json!(false)).unwrap();
        let s1 = a.passo(&mut c, &cat, 1.0 / 60.0, &ev, false);
        let s2 = a.passo(&mut c, &cat, 1.0 / 60.0, &ev, false);
        assert_eq!(s1.chamadas.len(), 1);
        assert_eq!(s2.chamadas.len(), 0, "mesmo alvo só uma vez");
        assert!(c.get(bala).is_some());
    }

    #[test]
    fn arma_na_mao_segue_a_mira_varre_no_golpe_e_recua_no_tiro() {
        let (mut c, _) = cena_com(&["espada", "pistola"], "espada");
        for (a, giro) in [("espada", 90), ("pistola", 0)] {
            c.estado["armas"][a]["na_mao"] =
                json!({"imagem": "sprites/a.png", "distancia": 20, "giro": giro});
        }
        let cat = ler(&c.estado).unwrap();
        assert_eq!(cat.imagens().len(), 2);
        let id = c.find("heroi").unwrap().id;
        let mut a = Armas::novo();
        let passo = |a: &mut Armas, c: &mut Cena| {
            a.passo(c, &cat, 1.0 / 60.0, &[], false);
            a.na_mao(&cat)[&id].clone()
        };
        c.entrada = (1.0, 0.0);
        let m = passo(&mut a, &mut c);
        assert!((m.dx - 20.0).abs() < 1e-9 && m.dy.abs() < 1e-9 && !m.flip_y);
        assert!((m.rot - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // Para a esquerda, vira sem ficar ao contrário.
        c.entrada = (-1.0, 0.0);
        let m = passo(&mut a, &mut c);
        assert!((m.dx + 20.0).abs() < 1e-9 && m.flip_y);
        assert!((m.rot - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // Golpe: começa em cima e acaba embaixo.
        c.entrada = (1.0, 0.0);
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let comeco = passo(&mut a, &mut c);
        c.var_definir("botao_atacar", &json!(false)).unwrap();
        let mut fim = comeco.clone();
        for _ in 0..8 {
            fim = passo(&mut a, &mut c);
        }
        assert!(comeco.dy < -10.0 && fim.dy > 10.0, "{comeco:?} {fim:?}");
        for _ in 0..20 {
            fim = passo(&mut a, &mut c);
        }
        assert!(fim.dy.abs() < 1e-9, "volta ao lugar");
        // Tiro: recua e volta.
        c.var_definir("botao_trocar_arma", &json!(true)).unwrap();
        for _ in 0..20 {
            passo(&mut a, &mut c);
        }
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        assert!(passo(&mut a, &mut c).dx < 16.0);
        c.var_definir("botao_atacar", &json!(false)).unwrap();
        for _ in 0..10 {
            fim = passo(&mut a, &mut c);
        }
        assert!((fim.dx - 20.0).abs() < 1e-9);
        // Sem imagem não desenha; chave errada e caminho de fora são erros.
        let com = |m: Value| ler(&json!({"armas": {"a": {"tipo": "corpo", "na_mao": m}}}));
        assert!(com(json!({})).unwrap().imagens().is_empty());
        assert!(com(json!({"imagem": "../x.png"})).is_err());
        assert!(com(json!({"imagem": "a.png", "cor": 1})).is_err());
    }

    #[test]
    fn troca_de_arma_e_parado_nao_ataca() {
        let (mut c, cat) = cena_com(&["espada", "pistola"], "espada");
        let mut a = Armas::novo();
        c.var_definir("botao_trocar_arma", &json!(true)).unwrap();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert!(s.eventos.iter().any(|(_, d)| d["nome"] == "arma.trocou"));
        assert_eq!(c.var_ler("arma_atual").unwrap(), json!("pistola"));
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert!(
            s.eventos.iter().all(|(_, d)| d["nome"] != "arma.trocou"),
            "segurar não troca de novo"
        );
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], true);
        assert!(s.criados.is_empty(), "com diálogo ou menu aberto não ataca");
    }

    // ---- armas livres: portadores quaisquer, mira e disparo configuráveis, comandos e armas-objeto ----

    fn cena_livre(vars: Value, portadores: Vec<Value>) -> (Cena, Catalogo, Vec<u64>) {
        let mut est = estado();
        est["vars"] = vars;
        let mut j = json!({"estado": est, "entidades": []});
        preparar(&mut j).unwrap();
        let mut c = Cena::nova();
        c.estado = j["estado"].clone();
        let ids = portadores.iter().map(|p| c.create(p).unwrap()).collect();
        let cat = ler(&c.estado).unwrap();
        validar(&c, &cat).unwrap();
        (c, cat, ids)
    }

    fn passos(a: &mut Armas, c: &mut Cena, cat: &Catalogo, n: usize) -> Vec<Saida> {
        (0..n)
            .map(|_| a.passo(c, cat, 1.0 / 60.0, &[], false))
            .collect()
    }

    fn heroi(extra: Value) -> Value {
        let mut h = json!({"nome": "heroi", "Transform": {"x": 100, "y": 100}, "Velocity": {"vx": 0, "vy": 0},
            "Body": {"w": 14, "h": 10, "massa": 1}, "Etiquetas": ["jogador"],
            "Armas": {"tem": ["pistola"], "atual": "pistola"}});
        for (k, v) in extra.as_object().unwrap() {
            h["Armas"][k] = v.clone();
        }
        h
    }

    #[test]
    fn joystick_de_mira_aponta_e_dispara_enquanto_mira() {
        let vars = json!({"mira_x": 0, "mira_y": 0, "mirando": false});
        let (mut c, cat, _) = cena_livre(
            vars,
            vec![heroi(json!({
                "mira": {"variaveis": {"x": "mira_x", "y": "mira_y", "ativo": "mirando"}},
                "disparo": "mira"}))],
        );
        let mut a = Armas::novo();
        assert!(passos(&mut a, &mut c, &cat, 3)
            .iter()
            .all(|s| s.criados.is_empty()));
        c.var_definir("mira_x", &json!(0.0)).unwrap();
        c.var_definir("mira_y", &json!(1.0)).unwrap();
        c.var_definir("mirando", &json!(true)).unwrap();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert_eq!(s.criados.len(), 1, "atira sem apertar botão");
        let b = s.criados[0].0;
        assert!(c.numero(b, "Velocity", "vy").unwrap() > 299.0);
        assert!(c.numero(b, "Velocity", "vx").unwrap().abs() < 1.0);
    }

    #[test]
    fn disparo_soltar_atira_so_ao_soltar_a_mira() {
        let vars = json!({"mx": 0, "my": 0, "mirando": false});
        let (mut c, cat, _) = cena_livre(
            vars,
            vec![heroi(json!({
                "mira": {"variaveis": {"x": "mx", "y": "my", "ativo": "mirando"}},
                "disparo": "soltar"}))],
        );
        let mut a = Armas::novo();
        c.var_definir("mx", &json!(-1.0)).unwrap();
        c.var_definir("mirando", &json!(true)).unwrap();
        let s = passos(&mut a, &mut c, &cat, 10);
        assert!(s.iter().all(|s| s.criados.is_empty()), "mirando não atira");
        c.var_definir("mirando", &json!(false)).unwrap();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert_eq!(s.criados.len(), 1);
        assert!(c.numero(s.criados[0].0, "Velocity", "vx").unwrap() < -299.0);
    }

    #[test]
    fn mira_por_ponto_do_mouse() {
        let vars = json!({"mouse_x": 100, "mouse_y": 100, "mouse_apertado": false});
        let (mut c, cat, _) = cena_livre(
            vars,
            vec![heroi(json!({
                "mira": {"ponto": {"x": "mouse_x", "y": "mouse_y", "ativo": "mouse_apertado"}},
                "disparo": "mira"}))],
        );
        let mut a = Armas::novo();
        c.var_definir("mouse_x", &json!(100.0)).unwrap();
        c.var_definir("mouse_y", &json!(40.0)).unwrap();
        assert!(passos(&mut a, &mut c, &cat, 3)
            .iter()
            .all(|s| s.criados.is_empty()));
        c.var_definir("mouse_apertado", &json!(true)).unwrap();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert!(
            c.numero(s.criados[0].0, "Velocity", "vy").unwrap() < -299.0,
            "para cima, onde está o mouse"
        );
    }

    #[test]
    fn inimigo_com_arma_ataca_por_comando_e_mira_no_mais_proximo() {
        let inimigo = json!({"nome": "torre", "Transform": {"x": 300, "y": 100}, "Velocity": {"vx": 0, "vy": 0},
            "Body": {"w": 14, "h": 10, "massa": 0}, "basico": {"equipe": "mal"},
            "Armas": {"tem": ["pistola"], "controle": "nenhum",
                      "mira": {"mais_proximo": {"alcance": 300}}, "disparo": "automatico"}});
        let (mut c, cat, ids) = cena_livre(
            json!({}),
            vec![heroi(json!({"controle": "nenhum"})), inimigo],
        );
        let (heroi, torre) = (ids[0], ids[1]);
        c.create(&json!({"nome": "lobo", "Transform": {"x": 180, "y": 100}, "vida": {"atual": 3}, "basico": {"equipe": "mal"}}))
            .unwrap();
        c.create(
            &json!({"nome": "cobaia", "Transform": {"x": 200, "y": 100}, "vida": {"atual": 3}}),
        )
        .unwrap();
        let mut a = Armas::novo();
        // O botão de atacar só vale para quem é "jogador": o herói (controle nenhum) não atira para a direita;
        // a torre atira sozinha na "cobaia" (outra equipe, 100 px à esquerda), ignorando o lobo aliado.
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert_eq!(s.criados.len(), 1, "só a torre atira");
        assert!(c.numero(s.criados[0].0, "Velocity", "vx").unwrap() < -299.0);
        let _ = (heroi, torre);
    }

    #[test]
    fn comandos_atacar_mirar_trocar_e_dar() {
        let (mut c, cat, ids) = cena_livre(
            json!({}),
            vec![
                json!({"nome": "npc", "Transform": {"x": 50, "y": 50}, "Velocity": {"vx": 0, "vy": 0},
                "Body": {"w": 14, "h": 10, "massa": 1}, "Armas": {"tem": [], "controle": "nenhum"}}),
            ],
        );
        let npc = ids[0];
        let mut a = Armas::novo();
        let ch = |comando: &str, args: Value| Chamada {
            alvo: npc,
            origem: 0,
            comando: comando.into(),
            args: args.as_object().unwrap().clone(),
        };
        a.pedir(&c, &cat, &ch("armas.atacar", json!({})));
        assert!(
            passos(&mut a, &mut c, &cat, 2)
                .iter()
                .all(|s| s.criados.is_empty()),
            "sem arma não atira"
        );
        a.pedir(&c, &cat, &ch("armas.dar", json!({"arma": "pistola"})));
        a.pedir(&c, &cat, &ch("armas.mirar", json!({"angulo": 270})));
        a.pedir(&c, &cat, &ch("armas.atacar", json!({})));
        let s = passos(&mut a, &mut c, &cat, 1).remove(0);
        assert!(s
            .eventos
            .iter()
            .any(|(_, d)| d["nome"] == "arma.pegou" && d["entidade"] == npc));
        assert_eq!(s.criados.len(), 1);
        assert!(
            c.numero(s.criados[0].0, "Velocity", "vy").unwrap() < -299.0,
            "270° = para cima"
        );
        // já tem a pistola: dar de novo vira munição
        a.pedir(
            &c,
            &cat,
            &ch("armas.dar", json!({"arma": "pistola", "municao": 5})),
        );
        // arma inexistente e comando desconhecido viram erro
        a.pedir(&c, &cat, &ch("armas.dar", json!({"arma": "laser"})));
        a.pedir(&c, &cat, &ch("armas.voar", json!({})));
        let s = passos(&mut a, &mut c, &cat, 1).remove(0);
        assert_eq!(s.erros.len(), 2, "{:?}", s.erros);
        // tirar
        a.pedir(&c, &cat, &ch("armas.tirar", json!({"arma": "pistola"})));
        passos(&mut a, &mut c, &cat, 1);
        a.pedir(&c, &cat, &ch("armas.atacar", json!({})));
        assert!(passos(&mut a, &mut c, &cat, 30)
            .iter()
            .all(|s| s.criados.is_empty()));
    }

    #[test]
    fn dar_arma_ja_equipada_recarrega_municao_e_dois_portadores_sao_independentes() {
        let outro = json!({"nome": "amigo", "Transform": {"x": 10, "y": 10}, "Velocity": {"vx": 0, "vy": 0},
            "Body": {"w": 14, "h": 10, "massa": 1}, "Armas": {"tem": ["pistola"], "controle": "nenhum"}});
        let (mut c, cat, ids) = cena_livre(json!({}), vec![heroi(json!({})), outro]);
        let mut a = Armas::novo();
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert_eq!(s.criados.len(), 1, "só o jogador atira com o botão");
        assert_eq!(c.var_ler("arma_municao").unwrap(), json!(1));
        let ch = Chamada {
            alvo: ids[0],
            origem: 0,
            comando: "armas.dar".into(),
            args: json!({"arma": "pistola", "municao": 1})
                .as_object()
                .unwrap()
                .clone(),
        };
        a.pedir(&c, &cat, &ch);
        c.var_definir("botao_atacar", &json!(false)).unwrap();
        a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert_eq!(
            c.var_ler("arma_municao").unwrap(),
            json!(2),
            "1 + 1 de munição"
        );
    }

    #[test]
    fn bala_de_modelo_gira_para_onde_vai() {
        let mut est = estado();
        est["armas"]["pistola"]["projetil"]["modelo"] = json!("bala_modelo");
        let mut j = json!({"estado": est, "entidades": []});
        preparar(&mut j).unwrap();
        let mut c = Cena::nova();
        c.estado = j["estado"].clone();
        c.create(&json!({"nome": "bala_modelo", "Transform": {"x": -500, "y": 0}, "Velocity": {"vx": 0, "vy": 0},
            "Body": {"raio": 3, "massa": 1, "sensor": true, "semGravidade": true}}))
            .unwrap();
        c.create(&heroi(json!({}))).unwrap();
        let cat = ler(&c.estado).unwrap();
        c.var_definir("botao_atacar", &json!(true)).unwrap();
        let mut a = Armas::novo();
        let s = a.passo(&mut c, &cat, 1.0 / 60.0, &[], false);
        assert_eq!(s.rotacoes.len(), 1);
        assert!(s.rotacoes[0].1.abs() < 1e-9, "para a direita = 0 rad");
    }

    #[test]
    fn objetos_com_arma_entram_no_catalogo_e_conflito_e_erro() {
        let mut j = json!({"entidades": [
            {"nome": "lanca", "Arma": {"tipo": "corpo", "dano": 3, "alcance": 80}},
            {"nome": "x", "Arma": {"id": "arco", "tipo": "distancia", "projetil": {"velocidade": 500}}}]});
        preparar(&mut j).unwrap();
        let cat = ler(&j["estado"]).unwrap();
        assert_eq!(cat.0.len(), 2);
        assert_eq!(cat.0["lanca"].dano, 3.0);
        assert!(cat.0.contains_key("arco"));
        // mesma definição repetida (duas lanças no chão) é aceita; definições diferentes, não
        let mut j = json!({"entidades": [
            {"nome": "lanca", "Arma": {"tipo": "corpo"}}, {"nome": "lanca", "Arma": {"tipo": "corpo"}}]});
        preparar(&mut j).unwrap();
        let mut j = json!({"entidades": [
            {"nome": "lanca", "Arma": {"tipo": "corpo"}}, {"nome": "lanca", "Arma": {"tipo": "corpo", "dano": 9}}]});
        assert!(preparar(&mut j).unwrap_err().contains("duas vezes"));
        let mut j = json!({"entidades": [{"nome": "Lança Longa", "Arma": {"tipo": "corpo"}}]});
        assert!(preparar(&mut j).unwrap_err().contains("`id`"));
    }

    #[test]
    fn contrato_ruim_do_portador() {
        let ruim = |extra: Value, vars: Value| {
            let mut est = estado();
            est["vars"] = vars;
            let mut j = json!({"estado": est, "entidades": []});
            preparar(&mut j).unwrap();
            let mut c = Cena::nova();
            c.estado = j["estado"].clone();
            c.create(&heroi(extra)).unwrap();
            let cat = ler(&c.estado).unwrap();
            validar(&c, &cat).unwrap_err()
        };
        assert!(ruim(json!({"disparo": "mira"}), json!({})).contains("precisa de `mira`"));
        assert!(ruim(json!({"disparo": "rajada"}), json!({})).contains("rajada"));
        assert!(ruim(json!({"controle": "bot"}), json!({})).contains("controle"));
        assert!(ruim(
            json!({"mira": {"variaveis": {"x": "a", "y": "b"}}}),
            json!({"a": 0})
        )
        .contains("\"b\""));
        assert!(
            ruim(json!({"mira": {"variaveis": {"x": "a"}}}), json!({"a": 0})).contains("falta `y`")
        );
        assert!(ruim(
            json!({"mira": {"ponto": {"x": "a", "y": "b"}, "angulo": {"variavel": "a"}}}),
            json!({})
        )
        .contains("uma fonte só"));
        assert!(ruim(json!({"botoes": {"atacar": "meu_btn"}}), json!({})).contains("meu_btn"));
        assert!(ruim(json!({"tem": ["pistola", "laser"]}), json!({})).contains("laser"));
    }

    #[test]
    fn recarregar_so_vale_com_municao_limitada_e_pente_nao_cheio() {
        let (mut c, cat, ids) = cena_livre(
            json!({}),
            vec![heroi(
                json!({"tem": ["espingarda", "pistola"], "atual": "espingarda"}),
            )],
        );
        let mut a = Armas::novo();
        let ch = |comando: &str, args: Value| Chamada {
            alvo: ids[0],
            origem: 0,
            comando: comando.into(),
            args: args.as_object().unwrap().clone(),
        };
        // espingarda do teste tem munição infinita: recarregar não trava nada
        a.pedir(&c, &cat, &ch("armas.recarregar", json!({})));
        passos(&mut a, &mut c, &cat, 2);
        assert_eq!(c.var_ler("arma_recarregando").unwrap(), json!(false));
        // pistola de pente cheio também não
        a.pedir(&c, &cat, &ch("armas.equipar", json!({"arma": "pistola"})));
        a.pedir(&c, &cat, &ch("armas.recarregar", json!({})));
        passos(&mut a, &mut c, &cat, 2);
        assert_eq!(c.var_ler("arma_recarregando").unwrap(), json!(false));
        // tirar/equipar arma que não tem vira erro
        a.pedir(&c, &cat, &ch("armas.tirar", json!({"arma": "espada"})));
        let s = passos(&mut a, &mut c, &cat, 1).remove(0);
        assert!(
            s.erros.iter().any(|e| e.contains("não tem a arma")),
            "{:?}",
            s.erros
        );
    }

    #[test]
    fn avisa_quando_ha_varios_portadores_e_nenhum_jogador() {
        let sem_tag = |nome: &str| {
            json!({"nome": nome, "Transform": {"x": 10, "y": 10}, "Velocity": {"vx": 0, "vy": 0},
            "Body": {"w": 14, "h": 10, "massa": 1}, "Armas": {"tem": ["pistola"]}})
        };
        let (mut c, cat, _) = cena_livre(json!({}), vec![sem_tag("a"), sem_tag("b")]);
        let mut a = Armas::novo();
        let s = passos(&mut a, &mut c, &cat, 1).remove(0);
        assert!(
            s.erros.iter().any(|e| e.contains("nenhum é o jogador")),
            "{:?}",
            s.erros
        );
        let s = passos(&mut a, &mut c, &cat, 25);
        assert!(s.iter().all(|s| s.erros.is_empty()), "avisa uma vez só");
    }
}
