//! Componentes: pacotes de atributos, comandos e gatilhos que o dev define em `estado.componentes` e liga a objetos.
//!
//! ```json
//! "estado": { "componentes": {
//!   "vida": {
//!     "atributos": {"max": 100, "atual": 100, "invencivel": false},
//!     "limites": {"atual": [0, "max"]},
//!     "comandos": {
//!       "dano": {"parametros": ["valor"],
//!                "se": [{"atributo": "invencivel", "op": "==", "valor": false}],
//!                "fazer": [ {"somar": {"atributo": "atual", "valor": "-$valor"}},
//!                           {"se": [{"atributo": "atual", "op": "<=", "valor": 0}], "gatilho": "morreu"} ]},
//!       "curar": {"parametros": ["valor"], "fazer": [{"somar": {"atributo": "atual", "valor": "$valor"}}]}
//!     },
//!     "gatilhos": ["morreu"] } } }
//! ```
//! - Já vem pronto o componente `vida` (atributos `max`, `atual`, `invencivel`; comandos `dano` (não machuca aliado),
//!   `curar`, `blindar`, `desblindar`; gatilho `morreu`): não precisa declarar. Declarar `vida` em `estado.componentes`
//!   troca o pronto pelo do jogo.
//! - O objeto usa o componente escrevendo o nome na entidade: `"vida": {"atual": 50}` (só o que muda; o resto vem dos
//!   padrões). Os atributos são número, booleano ou texto, e o tipo nunca muda.
//! - Chamar um comando: regra `{"chamar": {"alvo": "a|b|{nome}", "comando": "vida.dano", "args": {"valor": 10}}}` ou
//!   script `e.chamar("inimigo", "vida.dano", #{valor: 10})`. A chamada entra numa fila e vale no começo do próximo
//!   passo (ordem de chegada). Ler: `e.atributo("vida", "atual")` no script (do próprio objeto).
//! - Ações de um comando: `somar`, `definir`, `emitir` (som) e `gatilho` (evento `componente` para as regras:
//!   `{"quando": {"evento": "componente", "nome": "vida.morreu"}}`, com `a` = o objeto). Cada ação aceita `se`.
//! - `limites` seguram o valor (número fixo ou o nome de outro atributo). Erro em um comando nunca derruba o jogo:
//!   a chamada é ignorada e o erro vai para a lista de erros.
use runtime_core::Cena;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

const MAX_COMPONENTES: usize = 128;
const MAX_ATRIBUTOS: usize = 32;
const MAX_COMANDOS: usize = 16;
const MAX_ACOES: usize = 16;
/// Chamadas executadas por passo (o excedente é descartado, com erro): trava contra laços sem fim.
pub const MAX_CHAMADAS_PASSO: usize = 256;

#[derive(Debug, Clone, PartialEq)]
enum Lim {
    Sem,
    Num(f64),
    Attr(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Igual,
    Diferente,
    Menor,
    MenorIgual,
    Maior,
    MaiorIgual,
}

#[derive(Debug, Clone, PartialEq)]
struct Cond {
    atributo: String,
    op: Op,
    valor: Value,
}

#[derive(Debug, Clone, PartialEq)]
enum Val {
    Lit(Value),
    /// `$nome` ou `-$nome` (o segundo nega o número).
    Param(String, bool),
}

#[derive(Debug, Clone, PartialEq)]
enum Fazer {
    Somar(String, Val),
    Definir(String, Val),
    Emitir(String),
    Gatilho(String),
}

#[derive(Debug, Clone, PartialEq)]
struct Acao {
    se: Vec<Cond>,
    fazer: Fazer,
}

#[derive(Debug, Clone, PartialEq)]
struct Comando {
    /// Chamada de quem é da mesma equipe do alvo (e tem equipe) é ignorada: sem dano entre aliados.
    entre_equipes: bool,
    parametros: Vec<String>,
    se: Vec<Cond>,
    acoes: Vec<Acao>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Def {
    atributos: Map<String, Value>,
    limites: HashMap<String, (Lim, Lim)>,
    comandos: BTreeMap<String, Comando>,
    gatilhos: Vec<String>,
}

/// Todas as definições da cena, por nome de componente.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Defs(BTreeMap<String, Def>);

/// Uma chamada de comando já resolvida para uma entidade.
#[derive(Debug, Clone, PartialEq)]
pub struct Chamada {
    pub alvo: u64,
    /// Quem chamou (objeto do script, ou o outro objeto da colisão numa regra); 0 = ninguém.
    pub origem: u64,
    /// `"componente.comando"`.
    pub comando: String,
    pub args: Map<String, Value>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Saida {
    pub emitidos: Vec<String>,
    /// Eventos `("componente", {"nome": "vida.morreu", "entidade": id})` para as regras.
    pub eventos: Vec<(String, Value)>,
    pub erros: Vec<String>,
}

fn nome_valido(n: &str) -> bool {
    let mut c = n.chars();
    c.next().is_some_and(|p| p.is_ascii_lowercase())
        && n.len() <= 24
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn tipo(v: &Value) -> &'static str {
    match v {
        Value::Number(_) => "número",
        Value::Bool(_) => "booleano",
        Value::String(_) => "texto",
        _ => "outro",
    }
}

fn cond_de(v: Option<&Value>, onde: &str, attrs: &Map<String, Value>) -> Result<Vec<Cond>, String> {
    let Some(v) = v else { return Ok(Vec::new()) };
    let lista = v
        .as_array()
        .ok_or_else(|| format!("{onde}.se: precisa ser uma lista"))?;
    lista
        .iter()
        .map(|c| {
            let m = c
                .as_object()
                .ok_or_else(|| format!("{onde}.se: cada condição é um objeto"))?;
            let atributo = m
                .get("atributo")
                .and_then(Value::as_str)
                .filter(|a| attrs.contains_key(*a))
                .ok_or_else(|| {
                    format!("{onde}.se: `atributo` precisa ser um atributo do componente")
                })?;
            let op = match m.get("op").and_then(Value::as_str) {
                Some("==") => Op::Igual,
                Some("!=") => Op::Diferente,
                Some("<") => Op::Menor,
                Some("<=") => Op::MenorIgual,
                Some(">") => Op::Maior,
                Some(">=") => Op::MaiorIgual,
                _ => return Err(format!("{onde}.se: `op` é ==, !=, <, <=, > ou >=")),
            };
            let valor = m
                .get("valor")
                .cloned()
                .ok_or_else(|| format!("{onde}.se: falta `valor`"))?;
            let t = tipo(&attrs[atributo]);
            if tipo(&valor) != t {
                return Err(format!(
                    "{onde}.se: `valor` de \"{atributo}\" precisa ser {t}"
                ));
            }
            if t != "número" && !matches!(op, Op::Igual | Op::Diferente) {
                return Err(format!("{onde}.se: só números comparam com <, <=, > e >="));
            }
            Ok(Cond {
                atributo: atributo.to_string(),
                op,
                valor,
            })
        })
        .collect()
}

fn val_de(v: &Value, onde: &str, parametros: &[String], alvo_tipo: &str) -> Result<Val, String> {
    if let Some(t) = v
        .as_str()
        .filter(|t| t.starts_with('$') || t.starts_with("-$"))
    {
        let (neg, nome) = match t.strip_prefix('-') {
            Some(r) => (true, &r[1..]),
            None => (false, &t[1..]),
        };
        if !parametros.iter().any(|p| p == nome) {
            return Err(format!(
                "{onde}: o parâmetro \"{nome}\" não está em `parametros`"
            ));
        }
        if neg && alvo_tipo != "número" {
            return Err(format!("{onde}: só número pode ser negado"));
        }
        return Ok(Val::Param(nome.to_string(), neg));
    }
    if tipo(v) != alvo_tipo || v.as_f64().is_some_and(|n| !n.is_finite()) {
        return Err(format!(
            "{onde}: `valor` precisa ser {alvo_tipo} (o tipo do atributo)"
        ));
    }
    Ok(Val::Lit(v.clone()))
}

fn acao_de(
    a: &Value,
    onde: &str,
    attrs: &Map<String, Value>,
    parametros: &[String],
    gatilhos: &[String],
) -> Result<Acao, String> {
    let m = a
        .as_object()
        .ok_or_else(|| format!("{onde}: cada ação é um objeto"))?;
    let se = cond_de(m.get("se"), onde, attrs)?;
    let outras: Vec<_> = m.keys().filter(|k| *k != "se").collect();
    let [chave] = outras.as_slice() else {
        return Err(format!(
            "{onde}: cada ação tem uma chave (somar/definir/emitir/gatilho) e, se quiser, `se`"
        ));
    };
    let corpo = &m[*chave];
    let attr = |nome: &str| -> Result<String, String> {
        let n = corpo
            .get("atributo")
            .and_then(Value::as_str)
            .filter(|a| attrs.contains_key(*a))
            .ok_or_else(|| {
                format!("{onde}.{nome}: `atributo` precisa ser um atributo do componente")
            })?;
        Ok(n.to_string())
    };
    let fazer = match chave.as_str() {
        "somar" => {
            let a = attr("somar")?;
            if tipo(&attrs[&a]) != "número" {
                return Err(format!("{onde}.somar: \"{a}\" não é número"));
            }
            let v = corpo
                .get("valor")
                .ok_or_else(|| format!("{onde}.somar: falta `valor`"))?;
            Fazer::Somar(
                a,
                val_de(v, &format!("{onde}.somar"), parametros, "número")?,
            )
        }
        "definir" => {
            let a = attr("definir")?;
            let v = corpo
                .get("valor")
                .ok_or_else(|| format!("{onde}.definir: falta `valor`"))?;
            let t = tipo(&attrs[&a]);
            Fazer::Definir(a, val_de(v, &format!("{onde}.definir"), parametros, t)?)
        }
        "emitir" => Fazer::Emitir(
            corpo
                .as_str()
                .filter(|s| !s.is_empty() && s.chars().count() <= 60)
                .ok_or_else(|| format!("{onde}.emitir: precisa ser o nome do som (texto)"))?
                .to_string(),
        ),
        "gatilho" => {
            let n = corpo
                .as_str()
                .filter(|n| gatilhos.iter().any(|g| g == n))
                .ok_or_else(|| {
                    format!("{onde}.gatilho: precisa ser um nome de `gatilhos` do componente")
                })?;
            Fazer::Gatilho(n.to_string())
        }
        k => return Err(format!("{onde}: ação desconhecida \"{k}\"")),
    };
    Ok(Acao { se, fazer })
}

fn lim_de(v: &Value, onde: &str, attrs: &Map<String, Value>) -> Result<Lim, String> {
    match v {
        Value::Null => Ok(Lim::Sem),
        Value::Number(n) => n
            .as_f64()
            .filter(|n| n.is_finite())
            .map(Lim::Num)
            .ok_or_else(|| format!("{onde}: limite inválido")),
        Value::String(s) if attrs.get(s).is_some_and(Value::is_number) => Ok(Lim::Attr(s.clone())),
        _ => Err(format!(
            "{onde}: limite é um número, o nome de outro atributo numérico ou null"
        )),
    }
}

/// Componentes prontos e opcionais: o objeto só escreve o nome (`"vida": {"atual": 50}`). Um componente do jogo com o
/// mesmo nome substitui o pronto.
fn prontos() -> Value {
    serde_json::json!({
        // Vida: `dano` respeita `invencivel` e não age entre aliados (mesma equipe do `basico`); `morreu` dispara
        // quando `atual` chega a 0.
        "vida": {
            "atributos": {"max": 100, "atual": 100, "invencivel": false},
            "limites": {"atual": [0, "max"]},
            "gatilhos": ["morreu", "machucou"],
            "comandos": {
                "dano": {"parametros": ["valor"], "entre_equipes": true,
                    "se": [{"atributo": "invencivel", "op": "==", "valor": false}],
                    "fazer": [{"somar": {"atributo": "atual", "valor": "-$valor"}},
                              {"se": [{"atributo": "atual", "op": ">", "valor": 0}], "gatilho": "machucou"},
                              {"se": [{"atributo": "atual", "op": "<=", "valor": 0}], "gatilho": "morreu"}]},
                "curar": {"parametros": ["valor"],
                    "fazer": [{"somar": {"atributo": "atual", "valor": "$valor"}}]},
                "blindar": {"fazer": [{"definir": {"atributo": "invencivel", "valor": true}}]},
                "desblindar": {"fazer": [{"definir": {"atributo": "invencivel", "valor": false}}]}
            }
        }
    })
}

/// Lê `estado.componentes`. Ausente = nenhum.
pub fn ler(estado: &Value) -> Result<Defs, String> {
    // `basico` existe em todo jogo: a equipe do objeto (quem é da mesma equipe não causa dano um ao outro nos
    // comandos com `entre_equipes`). Objeto sem `basico` declarado vale como equipe "" (sem equipe).
    let embutido = serde_json::json!({"basico": {
        "atributos": {"equipe": ""},
        "comandos": {"mudar_equipe": {"parametros": ["nome"],
            "fazer": [{"definir": {"atributo": "equipe", "valor": "$nome"}}]}}}});
    let mut tudo = match estado.get("componentes") {
        None => Map::new(),
        Some(v) => v
            .as_object()
            .cloned()
            .ok_or("estado.componentes precisa ser um objeto (nome do componente → definição)")?,
    };
    if tudo.contains_key("basico") {
        return Err(
            "estado.componentes: \"basico\" já existe em todo objeto e não pode ser redefinido"
                .into(),
        );
    }
    let do_jogo = tudo.len();
    tudo.extend(embutido.as_object().cloned().unwrap_or_default());
    // Prontos opcionais: valem sem declarar, e o jogo que declara o mesmo nome em `estado.componentes` ganha deles.
    if let Some(p) = prontos().as_object() {
        for (nome, def) in p {
            tudo.entry(nome.clone()).or_insert_with(|| def.clone());
        }
    }
    let m = &tudo;
    if do_jogo > MAX_COMPONENTES {
        return Err(format!(
            "estado.componentes: no máximo {MAX_COMPONENTES} componentes"
        ));
    }
    let mut defs = BTreeMap::new();
    for (nome, d) in m {
        let onde = format!("componentes.{nome}");
        if !nome_valido(nome) {
            return Err(format!(
                "{onde}: nome com letras minúsculas, números e _ (até 24, começando por letra)"
            ));
        }
        let dm = d
            .as_object()
            .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
        if let Some(k) = dm
            .keys()
            .find(|k| !["atributos", "limites", "comandos", "gatilhos"].contains(&k.as_str()))
        {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
        let atributos = dm
            .get("atributos")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if atributos.len() > MAX_ATRIBUTOS {
            return Err(format!("{onde}: no máximo {MAX_ATRIBUTOS} atributos"));
        }
        for (a, v) in &atributos {
            if !nome_valido(a) || tipo(v) == "outro" || v.as_f64().is_some_and(|n| !n.is_finite()) {
                return Err(format!(
                    "{onde}.atributos.{a}: nome minúsculo e valor número, booleano ou texto"
                ));
            }
        }
        let mut limites = HashMap::new();
        if let Some(l) = dm.get("limites") {
            let lm = l
                .as_object()
                .ok_or_else(|| format!("{onde}.limites: precisa ser um objeto"))?;
            for (a, par) in lm {
                let o = format!("{onde}.limites.{a}");
                if !atributos.get(a).is_some_and(Value::is_number) {
                    return Err(format!("{o}: só atributo numérico tem limites"));
                }
                let [min, max] = par.as_array().map(Vec::as_slice).unwrap_or(&[]) else {
                    return Err(format!("{o}: é [mínimo, máximo]"));
                };
                limites.insert(
                    a.clone(),
                    (lim_de(min, &o, &atributos)?, lim_de(max, &o, &atributos)?),
                );
            }
        }
        let gatilhos: Vec<String> = match dm.get("gatilhos") {
            None => Vec::new(),
            Some(g) => g
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .map(|x| x.as_str().filter(|s| nome_valido(s)).map(str::to_string))
                        .collect()
                })
                .ok_or_else(|| format!("{onde}.gatilhos: lista de nomes minúsculos"))?,
        };
        let mut comandos = BTreeMap::new();
        if let Some(c) = dm.get("comandos") {
            let cm = c
                .as_object()
                .ok_or_else(|| format!("{onde}.comandos: precisa ser um objeto"))?;
            if cm.len() > MAX_COMANDOS {
                return Err(format!("{onde}: no máximo {MAX_COMANDOS} comandos"));
            }
            for (cn, cd) in cm {
                let o = format!("{onde}.comandos.{cn}");
                if !nome_valido(cn) {
                    return Err(format!("{o}: nome minúsculo (letras, números e _)"));
                }
                let cdm = cd
                    .as_object()
                    .ok_or_else(|| format!("{o}: precisa ser um objeto"))?;
                if let Some(k) = cdm
                    .keys()
                    .find(|k| !["parametros", "se", "fazer", "entre_equipes"].contains(&k.as_str()))
                {
                    return Err(format!("{o}: chave desconhecida \"{k}\""));
                }
                let parametros: Vec<String> = match cdm.get("parametros") {
                    None => Vec::new(),
                    Some(p) => p
                        .as_array()
                        .and_then(|a| {
                            a.iter()
                                .map(|x| x.as_str().filter(|s| nome_valido(s)).map(str::to_string))
                                .collect()
                        })
                        .ok_or_else(|| format!("{o}.parametros: lista de nomes minúsculos"))?,
                };
                let fazer = cdm
                    .get("fazer")
                    .and_then(Value::as_array)
                    .filter(|f| !f.is_empty() && f.len() <= MAX_ACOES)
                    .ok_or_else(|| {
                        format!("{o}: `fazer` precisa ser lista de 1 a {MAX_ACOES} ações")
                    })?;
                let acoes = fazer
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        acao_de(
                            a,
                            &format!("{o}.fazer[{i}]"),
                            &atributos,
                            &parametros,
                            &gatilhos,
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let entre_equipes = match cdm.get("entre_equipes") {
                    None => false,
                    Some(v) => v
                        .as_bool()
                        .ok_or_else(|| format!("{o}.entre_equipes: true ou false"))?,
                };
                comandos.insert(
                    cn.clone(),
                    Comando {
                        entre_equipes,
                        parametros,
                        se: cond_de(cdm.get("se"), &o, &atributos)?,
                        acoes,
                    },
                );
            }
        }
        defs.insert(
            nome.clone(),
            Def {
                atributos,
                limites,
                comandos,
                gatilhos,
            },
        );
    }
    Ok(Defs(defs))
}

impl Defs {
    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }

    pub fn nomes(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }

    /// O comando `"componente.comando"` existe? (conferido na carga das regras)
    pub fn tem_comando(&self, completo: &str) -> bool {
        completo
            .split_once('.')
            .is_some_and(|(c, n)| self.0.get(c).is_some_and(|d| d.comandos.contains_key(n)))
    }

    /// Parâmetros declarados de `"componente.comando"`.
    pub fn parametros(&self, completo: &str) -> Option<&[String]> {
        let (c, n) = completo.split_once('.')?;
        Some(&self.0.get(c)?.comandos.get(n)?.parametros)
    }

    pub fn tem_gatilho(&self, completo: &str) -> bool {
        completo.split_once('.').is_some_and(|(c, n)| {
            self.0
                .get(c)
                .is_some_and(|d| d.gatilhos.iter().any(|g| g == n))
        })
    }
}

/// Antes de criar as entidades: cada entidade que escreve o nome de um componente (`"vida": {"atual": 50}`) recebe os
/// atributos padrão que faltam; valor de tipo errado ou atributo que não existe é erro com o nome da entidade.
pub fn preparar(json: &mut Value) -> Result<(), String> {
    let Some(estado) = json.get("estado") else {
        return Ok(());
    };
    let defs = ler(estado)?;
    if defs.vazio() {
        return Ok(());
    }
    let Some(ents) = json.get_mut("entidades").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for (i, e) in ents.iter_mut().enumerate() {
        let Some(m) = e.as_object_mut() else { continue };
        let quem = m
            .get("nome")
            .and_then(Value::as_str)
            .map_or_else(|| format!("entidade {i}"), |n| format!("entidade \"{n}\""));
        for (nome, def) in &defs.0 {
            let Some(atual) = m.get_mut(nome) else {
                continue;
            };
            let Some(over) = atual.as_object() else {
                return Err(format!(
                    "{quem}: \"{nome}\" precisa ser um objeto com os atributos que mudam"
                ));
            };
            let mut inteiro = def.atributos.clone();
            for (k, v) in over {
                let Some(padrao) = def.atributos.get(k) else {
                    return Err(format!(
                        "{quem}: o componente \"{nome}\" não tem o atributo \"{k}\""
                    ));
                };
                if tipo(padrao) != tipo(v) || v.as_f64().is_some_and(|n| !n.is_finite()) {
                    return Err(format!(
                        "{quem}: \"{nome}.{k}\" precisa ser {}",
                        tipo(padrao)
                    ));
                }
                inteiro.insert(k.clone(), v.clone());
            }
            *atual = Value::Object(inteiro);
        }
    }
    Ok(())
}

fn comparar(atual: &Value, op: Op, valor: &Value) -> bool {
    match (atual.as_f64(), valor.as_f64()) {
        (Some(a), Some(b)) => match op {
            Op::Igual => a == b,
            Op::Diferente => a != b,
            Op::Menor => a < b,
            Op::MenorIgual => a <= b,
            Op::Maior => a > b,
            Op::MaiorIgual => a >= b,
        },
        _ => match op {
            Op::Igual => atual == valor,
            Op::Diferente => atual != valor,
            _ => false,
        },
    }
}

fn vale(conds: &[Cond], attrs: &Map<String, Value>) -> bool {
    conds.iter().all(|c| {
        attrs
            .get(&c.atributo)
            .is_some_and(|a| comparar(a, c.op, &c.valor))
    })
}

fn limitar(def: &Def, attrs: &Map<String, Value>, nome: &str, n: f64) -> f64 {
    let Some((min, max)) = def.limites.get(nome) else {
        return n;
    };
    let valor = |l: &Lim| match l {
        Lim::Sem => None,
        Lim::Num(x) => Some(*x),
        Lim::Attr(a) => attrs.get(a).and_then(Value::as_f64),
    };
    let mut n = n;
    if let Some(m) = valor(max) {
        n = n.min(m);
    }
    if let Some(m) = valor(min) {
        n = n.max(m);
    }
    n
}

fn resolver(v: &Val, args: &Map<String, Value>) -> Option<Value> {
    match v {
        Val::Lit(x) => Some(x.clone()),
        Val::Param(n, neg) => {
            let x = args.get(n)?;
            if *neg {
                let f = x.as_f64()?;
                serde_json::Number::from_f64(-f).map(Value::Number)
            } else {
                Some(x.clone())
            }
        }
    }
}

/// Executa as chamadas na ordem. Nunca falha: o que está errado vira erro em `Saida::erros` e a chamada é ignorada.
pub fn executar(defs: &Defs, cena: &mut Cena, chamadas: Vec<Chamada>) -> Saida {
    let mut saida = Saida::default();
    if chamadas.len() > MAX_CHAMADAS_PASSO {
        saida.erros.push(format!(
            "componentes: {} chamadas no mesmo passo; só as {MAX_CHAMADAS_PASSO} primeiras valem",
            chamadas.len()
        ));
    }
    for ch in chamadas.into_iter().take(MAX_CHAMADAS_PASSO) {
        let Some((cn, nome)) = ch.comando.split_once('.') else {
            saida.erros.push(format!(
                "componentes: comando \"{}\" não é \"componente.comando\"",
                ch.comando
            ));
            continue;
        };
        let Some(def) = defs.0.get(cn) else {
            saida
                .erros
                .push(format!("componentes: não existe o componente \"{cn}\""));
            continue;
        };
        let Some(cmd) = def.comandos.get(nome) else {
            saida.erros.push(format!(
                "componentes: \"{cn}\" não tem o comando \"{nome}\""
            ));
            continue;
        };
        let Some(Value::Object(mut attrs)) = cena.get(ch.alvo).and_then(|e| e.componente(cn))
        else {
            // Objeto destruído ou sem o componente: chamada ignorada em silêncio (acontece com inimigo que já morreu).
            continue;
        };
        if let Some(p) = cmd.parametros.iter().find(|p| !ch.args.contains_key(*p)) {
            saida.erros.push(format!(
                "componentes: {}: falta o parâmetro \"{p}\"",
                ch.comando
            ));
            continue;
        }
        if cmd.entre_equipes && ch.origem != 0 {
            let equipe = |id: u64| {
                cena.get(id)
                    .and_then(|e| e.componente("basico"))
                    .and_then(|b| b.get("equipe").and_then(Value::as_str).map(str::to_string))
                    .unwrap_or_default()
            };
            let minha = equipe(ch.origem);
            if !minha.is_empty() && minha == equipe(ch.alvo) {
                continue;
            }
        }
        if !vale(&cmd.se, &attrs) {
            continue;
        }
        for ac in &cmd.acoes {
            if !vale(&ac.se, &attrs) {
                continue;
            }
            match &ac.fazer {
                Fazer::Somar(a, v) => {
                    let (Some(atual), Some(x)) = (
                        attrs.get(a).and_then(Value::as_f64),
                        resolver(v, &ch.args).and_then(|x| x.as_f64()),
                    ) else {
                        saida.erros.push(format!(
                            "componentes: {}: `somar` em \"{a}\" precisa de números",
                            ch.comando
                        ));
                        continue;
                    };
                    let novo = limitar(def, &attrs, a, atual + x);
                    if let Some(n) = serde_json::Number::from_f64(novo) {
                        attrs.insert(a.clone(), Value::Number(n));
                    }
                }
                Fazer::Definir(a, v) => match resolver(v, &ch.args) {
                    Some(x) if tipo(&x) == tipo(&def.atributos[a]) => {
                        let x = match x.as_f64() {
                            Some(n) => serde_json::Number::from_f64(limitar(def, &attrs, a, n))
                                .map_or(x, Value::Number),
                            None => x,
                        };
                        attrs.insert(a.clone(), x);
                    }
                    _ => saida.erros.push(format!(
                        "componentes: {}: `definir` em \"{a}\" recebeu valor de tipo errado",
                        ch.comando
                    )),
                },
                Fazer::Emitir(n) => saida.emitidos.push(n.clone()),
                Fazer::Gatilho(n) => saida.eventos.push((
                    "componente".to_string(),
                    serde_json::json!({"nome": format!("{cn}.{n}"), "entidade": ch.alvo}),
                )),
            }
        }
        // Grava o que mudou (cada atributo já existia, com o mesmo tipo).
        for (k, v) in &attrs {
            cena.definir_valor(ch.alvo, cn, k, v);
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn jogo() -> Value {
        json!({"formato": 1,
          "estado": {"componentes": {"vida": {
            "atributos": {"max": 100, "atual": 100, "invencivel": false, "nome": "x"},
            "limites": {"atual": [0, "max"]},
            "gatilhos": ["morreu"],
            "comandos": {
              "dano": {"parametros": ["valor"],
                "se": [{"atributo": "invencivel", "op": "==", "valor": false}],
                "fazer": [{"somar": {"atributo": "atual", "valor": "-$valor"}},
                          {"emitir": "ai"},
                          {"se": [{"atributo": "atual", "op": "<=", "valor": 0}], "gatilho": "morreu"}]},
              "curar": {"parametros": ["valor"], "fazer": [{"somar": {"atributo": "atual", "valor": "$valor"}}]},
              "blindar": {"fazer": [{"definir": {"atributo": "invencivel", "valor": true}}]}
            }}}},
          "entidades": [
            {"id": 1, "nome": "inimigo", "vida": {"atual": 30}},
            {"id": 2, "nome": "outro", "vida": {}},
            {"id": 3, "nome": "sem"}]})
    }

    fn cena() -> (Defs, Cena) {
        let mut j = jogo();
        preparar(&mut j).unwrap();
        let defs = ler(&j["estado"]).unwrap();
        let mut c = Cena::nova();
        runtime_core::serializador::de_json(&mut c, &j).unwrap();
        (defs, c)
    }

    fn ch(alvo: u64, cmd: &str, args: Value) -> Chamada {
        Chamada {
            alvo,
            origem: 0,
            comando: cmd.into(),
            args: args.as_object().cloned().unwrap_or_default(),
        }
    }

    fn atual(c: &Cena, id: u64, a: &str) -> Value {
        c.get(id).unwrap().componente("vida").unwrap()[a].clone()
    }

    #[test]
    fn padroes_entram_e_so_o_que_mudou_e_do_objeto() {
        let (_, c) = cena();
        assert_eq!(atual(&c, 1, "atual"), json!(30));
        assert_eq!(atual(&c, 1, "max"), json!(100));
        assert_eq!(atual(&c, 2, "atual"), json!(100));
        assert!(c.get(3).unwrap().componente("vida").is_none());
    }

    #[test]
    fn comando_muda_atributo_com_limites_e_gera_som_e_gatilho() {
        let (d, mut c) = cena();
        let s = executar(&d, &mut c, vec![ch(1, "vida.dano", json!({"valor": 10}))]);
        assert_eq!(atual(&c, 1, "atual").as_f64(), Some(20.0));
        assert_eq!(s.emitidos, vec!["ai".to_string()]);
        assert!(s.eventos.is_empty() && s.erros.is_empty());
        let s = executar(&d, &mut c, vec![ch(1, "vida.dano", json!({"valor": 500}))]);
        assert_eq!(
            atual(&c, 1, "atual").as_f64(),
            Some(0.0),
            "não passa do mínimo"
        );
        assert_eq!(s.eventos[0].1["nome"], json!("vida.morreu"));
        assert_eq!(s.eventos[0].1["entidade"], json!(1));
        executar(
            &d,
            &mut c,
            vec![ch(1, "vida.curar", json!({"valor": 1000}))],
        );
        assert_eq!(
            atual(&c, 1, "atual").as_f64(),
            Some(100.0),
            "não passa do máximo"
        );
    }

    #[test]
    fn condicao_do_comando_e_definir_booleano() {
        let (d, mut c) = cena();
        executar(&d, &mut c, vec![ch(2, "vida.blindar", json!({}))]);
        assert_eq!(atual(&c, 2, "invencivel"), json!(true));
        let s = executar(&d, &mut c, vec![ch(2, "vida.dano", json!({"valor": 50}))]);
        assert_eq!(
            atual(&c, 2, "atual"),
            json!(100),
            "invencível não toma dano"
        );
        assert!(s.emitidos.is_empty());
    }

    #[test]
    fn erro_nunca_derruba_e_chamada_perdida_some_em_silencio() {
        let (d, mut c) = cena();
        let s = executar(
            &d,
            &mut c,
            vec![
                ch(1, "vida.dano", json!({})),
                ch(1, "vida.nada", json!({})),
                ch(1, "mana.x", json!({})),
                ch(1, "semponto", json!({})),
                ch(3, "vida.dano", json!({"valor": 1})),
                ch(99, "vida.dano", json!({"valor": 1})),
                ch(2, "vida.dano", json!({"valor": 1})),
            ],
        );
        assert_eq!(s.erros.len(), 4, "{:?}", s.erros);
        assert_eq!(
            atual(&c, 2, "atual").as_f64(),
            Some(99.0),
            "o resto da fila continua"
        );
    }

    #[test]
    fn excesso_de_chamadas_por_passo_e_cortado() {
        let (d, mut c) = cena();
        let muitas = (0..MAX_CHAMADAS_PASSO + 10)
            .map(|_| ch(2, "vida.dano", json!({"valor": 0.01})))
            .collect();
        let s = executar(&d, &mut c, muitas);
        assert!(s.erros.iter().any(|e| e.contains("só as")));
    }

    #[test]
    fn contrato_ruim_diz_onde() {
        let ruim = |comp: Value| ler(&json!({"componentes": {"vida": comp}})).unwrap_err();
        assert!(ruim(json!({"atributos": {"a": [1]}})).contains("atributos.a"));
        assert!(ruim(json!({"atributos": {"A": 1}})).contains("atributos.A"));
        assert!(ruim(json!({"atributos": {"n": 1}, "limites": {"n": [0]}})).contains("limites.n"));
        assert!(
            ruim(json!({"atributos": {"t": "x"}, "limites": {"t": [0, 1]}})).contains("numérico")
        );
        assert!(ruim(json!({"atributos": {"n": 1}, "comandos": {"c": {"fazer": [{"somar": {"atributo": "n", "valor": "$x"}}]}}})).contains("parâmetro"));
        assert!(ruim(
            json!({"atributos": {"n": 1}, "comandos": {"c": {"fazer": [{"gatilho": "x"}]}}})
        )
        .contains("gatilho"));
        assert!(ruim(json!({"atributos": {"n": 1}, "comandos": {"c": {"fazer": [{"somar": {"atributo": "z", "valor": 1}}]}}})).contains("atributo"));
        assert!(ruim(json!({"extra": 1})).contains("extra"));
        let mut j = jogo();
        j["entidades"][0]["vida"] = json!({"atual": "muito"});
        assert!(preparar(&mut j).unwrap_err().contains("inimigo"));
        let mut j = jogo();
        j["entidades"][0]["vida"] = json!({"mana": 1});
        assert!(preparar(&mut j).unwrap_err().contains("mana"));
    }

    #[test]
    fn regra_chama_comando_e_o_gatilho_dispara_outra_regra_que_destroi() {
        use crate::regras;
        let mut j = jogo();
        j["estado"]["regras"] = json!([
            {"quando": {"evento": "gatilho", "a": {"etiqueta": "tiro"}, "b": {"etiqueta": "alvo"}},
             "fazer": [{"chamar": {"alvo": "b", "comando": "vida.dano", "args": {"valor": 40}}},
                       {"destruir": {"alvo": "a"}}]},
            {"quando": {"evento": "componente", "nome": "vida.morreu", "a": {"etiqueta": "alvo"}},
             "fazer": [{"destruir": {"alvo": "a"}}]}]);
        j["entidades"] = json!([
            {"id": 1, "nome": "alvo", "Etiquetas": ["alvo"], "vida": {"atual": 30}},
            {"id": 2, "nome": "tiro", "Etiquetas": ["tiro"]}]);
        preparar(&mut j).unwrap();
        let defs = ler(&j["estado"]).unwrap();
        let mut c = Cena::nova();
        runtime_core::serializador::de_json(&mut c, &j).unwrap();
        let regras = regras::ler(&c.estado).unwrap();
        let et = regras::Etiquetas::de_cena(&c);
        let ev = vec![("gatilho".to_string(), json!({"para": 2, "outro": 1}))];
        let s = regras::aplicar(&regras, &mut c, &et, &ev).unwrap();
        assert_eq!(s.chamadas.len(), 1);
        let r = executar(&defs, &mut c, s.chamadas);
        assert_eq!(r.eventos.len(), 1);
        let s2 = regras::aplicar(&regras, &mut c, &et, &r.eventos).unwrap();
        assert_eq!(s2.destruidos, vec![1]);
    }

    #[test]
    fn vida_pronta_funciona_sem_declarar_e_o_jogo_pode_substitui_la() {
        use crate::regras;
        let mut j = json!({"formato": 1, "estado": {"regras": [
            {"quando": {"evento": "gatilho", "a": {"etiqueta": "tiro"}, "b": {"etiqueta": "alvo"}},
             "fazer": [{"chamar": {"alvo": "b", "comando": "vida.dano", "args": {"valor": 40}}}]},
            {"quando": {"evento": "componente", "nome": "vida.morreu", "a": {"etiqueta": "alvo"}},
             "fazer": [{"destruir": {"alvo": "a"}}]}]},
          "entidades": [
            {"id": 1, "nome": "alvo", "Etiquetas": ["alvo"], "vida": {"atual": 30}, "basico": {"equipe": "m"}},
            {"id": 2, "nome": "tiro", "Etiquetas": ["tiro"]},
            {"id": 3, "nome": "aliado", "Etiquetas": ["alvo"], "vida": {}, "basico": {"equipe": "m"}}]});
        preparar(&mut j).unwrap();
        let defs = ler(&j["estado"]).unwrap();
        let mut c = Cena::nova();
        runtime_core::serializador::de_json(&mut c, &j).unwrap();
        let regras = regras::ler(&c.estado).unwrap(); // `vida.dano` e `vida.morreu` existem sem declarar
        let et = regras::Etiquetas::de_cena(&c);
        let ev = vec![("gatilho".to_string(), json!({"para": 2, "outro": 1}))];
        let s = regras::aplicar(&regras, &mut c, &et, &ev).unwrap();
        let r = executar(&defs, &mut c, s.chamadas);
        assert_eq!(r.eventos.len(), 1, "40 de dano em 30 de vida: morreu");
        let vida =
            |c: &Cena, id: u64| c.get(id).unwrap().componente("vida").unwrap()["atual"].as_f64();
        assert_eq!(vida(&c, 1), Some(0.0));
        // Padrões do pronto: o aliado (id 3) tem 100 de vida.
        assert_eq!(vida(&c, 3), Some(100.0));
        // Aliado da mesma equipe do atacante não leva dano.
        let ch = Chamada {
            alvo: 3,
            origem: 1,
            comando: "vida.dano".into(),
            args: json!({"valor": 10}).as_object().cloned().unwrap(),
        };
        executar(&defs, &mut c, vec![ch]);
        assert_eq!(vida(&c, 3), Some(100.0));
        // O jogo que declara `vida` troca o pronto (aqui sem o comando `curar`).
        let mut k = json!({"estado": {"componentes": {"vida": {
            "atributos": {"atual": 5}, "comandos": {"dano": {"parametros": ["valor"],
                "fazer": [{"somar": {"atributo": "atual", "valor": "-$valor"}}]}}}}}});
        k["estado"]["componentes"]["vida"]["gatilhos"] = json!([]);
        let d2 = ler(&k["estado"]).unwrap();
        assert!(!d2.tem_gatilho("vida.morreu"));
    }

    #[test]
    fn regra_com_comando_ou_gatilho_inexistente_e_recusada_na_carga() {
        use crate::regras;
        let base = |q: Value, f: Value| {
            let mut j = jogo();
            j["estado"]["regras"] = json!([{"quando": q, "fazer": f}]);
            regras::ler(&j["estado"])
        };
        let ok = json!([{"chamar": {"alvo": "a", "comando": "vida.curar", "args": {"valor": 1}}}]);
        let col = json!({"evento": "gatilho", "a": {"etiqueta": "x"}, "b": {"etiqueta": "y"}});
        assert!(base(col.clone(), ok).is_ok());
        let e = |f: Value| base(col.clone(), f).unwrap_err();
        assert!(e(json!([{"chamar": {"alvo": "a", "comando": "vida.nada"}}])).contains("comando"));
        assert!(e(json!([{"chamar": {"alvo": "a", "comando": "vida.dano"}}])).contains("valor"));
        assert!(e(json!([{"chamar": {"alvo": "c", "comando": "vida.blindar"}}])).contains("alvo"));
        let q = json!({"evento": "componente", "nome": "vida.nunca"});
        assert!(base(q, json!([{"parar": {}}]))
            .unwrap_err()
            .contains("gatilho"));
        let ui = json!({"evento": "ui", "nome": "x"});
        assert!(base(
            ui,
            json!([{"chamar": {"alvo": "a", "comando": "vida.blindar"}}])
        )
        .is_err());
    }

    #[test]
    fn mesma_equipe_nao_causa_dano_com_entre_equipes_e_basico_e_embutido() {
        let mut j = jogo();
        j["estado"]["componentes"]["vida"]["comandos"]["dano"]["entre_equipes"] = json!(true);
        j["entidades"] = json!([
            {"id": 1, "nome": "a", "basico": {"equipe": "monstros"}, "vida": {}},
            {"id": 2, "nome": "b", "basico": {"equipe": "monstros"}, "vida": {}},
            {"id": 3, "nome": "c", "basico": {"equipe": "herois"}, "vida": {}},
            {"id": 4, "nome": "d", "vida": {}}]);
        preparar(&mut j).unwrap();
        let defs = ler(&j["estado"]).unwrap();
        let mut c = Cena::nova();
        runtime_core::serializador::de_json(&mut c, &j).unwrap();
        let de = |origem: u64, alvo: u64| Chamada {
            origem,
            ..ch(alvo, "vida.dano", json!({"valor": 10}))
        };
        executar(
            &defs,
            &mut c,
            vec![de(1, 2), de(3, 2), de(4, 4), de(0, 1), de(1, 4)],
        );
        assert_eq!(
            atual(&c, 2, "atual").as_f64(),
            Some(90.0),
            "só o herói machucou o monstro"
        );
        assert_eq!(
            atual(&c, 4, "atual").as_f64(),
            Some(80.0),
            "sem equipe não protege"
        );
        assert_eq!(
            atual(&c, 1, "atual").as_f64(),
            Some(90.0),
            "sem origem também vale"
        );
        // Trocar de equipe por comando embutido.
        executar(
            &defs,
            &mut c,
            vec![ch(3, "basico.mudar_equipe", json!({"nome": "monstros"}))],
        );
        assert_eq!(
            c.get(3).unwrap().componente("basico").unwrap()["equipe"],
            json!("monstros")
        );
        assert!(ler(&json!({"componentes": {"basico": {}}}))
            .unwrap_err()
            .contains("basico"));
    }
}
