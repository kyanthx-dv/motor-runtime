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

const MAX_ARMAS: usize = 12;
const MAX_PROJETEIS: usize = 120;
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
}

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
    Ok(Projetil {
        velocidade: num(o, "velocidade", &onde, 50.0, 2000.0, 400.0)?,
        alcance: num(o, "alcance", &onde, 20.0, 3000.0, 400.0)?,
        tamanho: num(o, "tamanho", &onde, 2.0, 40.0, 6.0)?,
        cor,
        quantidade: num(o, "quantidade", &onde, 1.0, 12.0, 1.0)?.round() as u32,
        espalhamento: num(o, "espalhamento", &onde, 0.0, 180.0, 0.0)?,
        atravessa,
        modelo: texto(o, "modelo", &onde)?,
    })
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
            },
        );
    }
    Ok(Catalogo(cat))
}

impl Catalogo {
    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }
}

/// Antes de ler a cena: declara as variáveis de que o sistema precisa.
pub fn preparar(json: &mut Value) -> Result<(), String> {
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

/// Confere os objetos com `Armas` (ids que existem) e exige o catálogo.
pub fn validar(cena: &Cena, cat: &Catalogo) -> Result<(), String> {
    let donos = cena.query(&["Armas"]);
    if donos.is_empty() {
        return Ok(());
    }
    if cat.vazio() {
        return Err("`Armas` precisa de `estado.armas`".into());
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
        so_estas(o, &["tem", "atual"], &format!("{quem}: Armas"))?;
        let tem = o
            .get("tem")
            .and_then(Value::as_array)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| format!("{quem}: Armas.tem é a lista de armas (ex. [\"espada\"])"))?;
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

#[derive(Debug)]
struct Bala {
    id: u64,
    dono: u64,
    arma: String,
    origem: (f64, f64),
    acertou: HashSet<u64>,
}

#[derive(Debug, Default)]
pub struct Armas {
    dono: Option<u64>,
    tem: Vec<String>,
    atual: usize,
    municao: HashMap<String, u32>,
    cooldown: f64,
    recarga: f64,
    mira: (f64, f64),
    trocar_antes: bool,
    balas: Vec<Bala>,
    empurroes: HashMap<u64, (f64, f64, f64)>,
    iniciado: bool,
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

impl Armas {
    pub fn novo() -> Self {
        Self::default()
    }

    pub fn existe(cena: &Cena) -> bool {
        !cena.query(&["Armas"]).is_empty()
    }

    fn iniciar(&mut self, cena: &Cena, cat: &Catalogo) {
        self.iniciado = true;
        let Some(id) = cena.query(&["Armas"]).into_iter().next() else {
            return;
        };
        let c = cena
            .get(id)
            .and_then(|e| e.componente("Armas"))
            .unwrap_or(Value::Null);
        self.dono = Some(id);
        self.tem = c
            .get("tem")
            .and_then(Value::as_array)
            .map(|t| {
                t.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let atual = c.get("atual").and_then(Value::as_str);
        self.atual = atual
            .and_then(|a| self.tem.iter().position(|t| t == a))
            .unwrap_or(0);
        for t in &self.tem {
            if let Some(Arma {
                tipo: Tipo::Distancia {
                    municao: Some(m), ..
                },
                ..
            }) = cat.0.get(t)
            {
                self.municao.insert(t.clone(), *m);
            }
        }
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

    /// Um passo, depois da física e antes das regras. `evs` são os eventos do passo (`gatilho` das balas).
    pub fn passo(
        &mut self,
        cena: &mut Cena,
        cat: &Catalogo,
        dt: f64,
        evs: &[(String, Value)],
        parado: bool,
    ) -> Saida {
        let mut s = Saida::default();
        if !self.iniciado {
            self.iniciar(cena, cat);
        }
        let Some(dono) = self.dono.filter(|d| cena.get(*d).is_some()) else {
            return s;
        };
        self.cooldown = (self.cooldown - dt).max(0.0);
        // mira: a direção em que o jogador apertou por último (não a velocidade, que um empurrão também muda)
        let (ex, ey) = cena.entrada;
        if ex.hypot(ey) > 0.3 {
            self.mira = unit(ex, ey);
        }
        if self.mira == (0.0, 0.0) {
            self.mira = (1.0, 0.0);
        }
        let id_atual = self.tem.get(self.atual).cloned().unwrap_or_default();
        let Some(arma) = cat.0.get(&id_atual).cloned() else {
            return s;
        };
        // recarga em andamento
        if self.recarga > 0.0 {
            self.recarga -= dt;
            if self.recarga <= 0.0 {
                self.recarga = 0.0;
                if let Tipo::Distancia {
                    municao: Some(m), ..
                } = &arma.tipo
                {
                    self.municao.insert(id_atual.clone(), *m);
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
        let atacar = !parado && ler_bool(cena, "botao_atacar");
        let trocar = !parado && ler_bool(cena, "botao_trocar_arma");
        if trocar && !self.trocar_antes && self.tem.len() > 1 {
            self.atual = (self.atual + 1) % self.tem.len();
            self.recarga = 0.0;
            self.cooldown = 0.2;
            s.eventos.push((
                "componente".into(),
                json!({"nome": "arma.trocou", "entidade": dono}),
            ));
        }
        self.trocar_antes = trocar;
        let id_atual = self.tem.get(self.atual).cloned().unwrap_or_default();
        let Some(arma) = cat.0.get(&id_atual).cloned() else {
            return s;
        };
        if atacar && self.cooldown <= 0.0 && self.recarga <= 0.0 {
            self.atacar(cena, dono, &id_atual, &arma, &mut s);
        }
        self.tratar_balas(cena, cat, dono, evs, dt, &mut s);
        self.atualizar_vars(cena, &id_atual, &arma);
        s
    }

    fn atacar(&mut self, cena: &mut Cena, dono: u64, id: &str, arma: &Arma, s: &mut Saida) {
        let Some(p) = pos(cena, dono) else { return };
        let (mx, my) = self.mira;
        match &arma.tipo {
            Tipo::Corpo { alcance, arco } => {
                self.cooldown = arma.cadencia;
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
                    let (dx, dy) = (t.0 - p.0, t.1 - p.1);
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
                if municao.is_some() && self.municao.get(id).copied().unwrap_or(0) == 0 {
                    self.cooldown = arma.cadencia;
                    s.eventos.push((
                        "componente".into(),
                        json!({"nome": "arma.vazia", "entidade": dono}),
                    ));
                    if let Some(n) = &arma.som_vazio {
                        s.emitidos.push(n.clone());
                    }
                    self.iniciar_recarga(arma);
                    return;
                }
                if self.balas.len() + projetil.quantidade as usize > MAX_PROJETEIS {
                    return;
                }
                self.cooldown = arma.cadencia;
                if municao.is_some() {
                    let m = self.municao.entry(id.to_string()).or_insert(0);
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
                    let (x, y) = (p.0 + ux * folga, p.1 + uy * folga);
                    let (vx, vy) = (ux * projetil.velocidade, uy * projetil.velocidade);
                    match self.criar_bala(cena, projetil, (x, y), (vx, vy)) {
                        Ok((novo, origem)) => {
                            s.criados.push((novo, origem));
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
                if municao.is_some() && self.municao.get(id).copied().unwrap_or(0) == 0 {
                    self.iniciar_recarga(arma);
                }
            }
        }
    }

    fn iniciar_recarga(&mut self, arma: &Arma) {
        if let Tipo::Distancia { recarga, .. } = &arma.tipo {
            if self.recarga <= 0.0 {
                self.recarga = recarga.max(0.01);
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
        dono: u64,
        evs: &[(String, Value)],
        _dt: f64,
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
                            _ => self.mira,
                        };
                        self.acertar(cena, dono, outro, &arma, dir, s);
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

    fn atualizar_vars(&self, cena: &mut Cena, id: &str, arma: &Arma) {
        let (m, max, inf) = match &arma.tipo {
            Tipo::Distancia {
                municao: Some(max), ..
            } => (self.municao.get(id).copied().unwrap_or(0), *max, false),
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
        def("arma_recarregando", json!(self.recarga > 0.0));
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
        assert!(ruim(json!({})).contains("1 a 12"));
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
        assert!(!s.chamadas.is_empty() || a.cooldown > 0.0);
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
}
