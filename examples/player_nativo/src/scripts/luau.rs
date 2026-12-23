//! Scripts em Luau (`.luau`). Usam a mesma fila de pedidos (`Cmd`) e os mesmos limites de jogo dos scripts Rhai:
//! aqui só muda como o script fala com o player. Um erro desliga só aquele script.

use super::{Cmd, Dados, Ent, Foto, MAX_OPERACOES};
use crate::matematica::{lerp, Aleatorio, Ruido};
use mlua::{
    Function, Lua, MultiValue, Table, UserData, UserDataFields, UserDataMethods, Value as L,
    VmState,
};
use serde_json::{json, Map, Value};
use std::cell::Cell;
use std::rc::Rc;

/// Teto de memória de todos os scripts Luau juntos.
const MEMORIA: usize = 16 * 1024 * 1024;

pub(super) struct Motor {
    lua: Lua,
    /// Passos (voltas de laço e chamadas) que a chamada atual ainda pode dar. Conta, não relógio: mesmo
    /// resultado em qualquer aparelho.
    resta: Rc<Cell<u64>>,
}

/// Um script carregado: o ambiente próprio dele, onde ficam as funções e variáveis globais que declarou.
pub(super) struct Script {
    env: Table,
    usa_dados: bool,
    usa_data: bool,
}

pub(super) enum Arg {
    Dt(f64),
    Outro(Value),
}

impl Script {
    pub(super) fn tem(&self, nome: &str) -> bool {
        matches!(self.env.raw_get::<L>(nome), Ok(L::Function(_)))
    }
}

impl Motor {
    pub(super) fn novo() -> mlua::Result<Motor> {
        let lua = Lua::new();
        lua.set_memory_limit(MEMORIA)?;
        let resta = Rc::new(Cell::new(MAX_OPERACOES));
        let r = Rc::clone(&resta);
        lua.set_interrupt(move |_| match r.get().checked_sub(1) {
            Some(n) => {
                r.set(n);
                Ok(VmState::Continue)
            }
            // Continua falhando depois do limite: `pcall` dentro do script não segura o laço.
            None => Err(mlua::Error::runtime(
                "o script passou do limite de operações",
            )),
        });
        preparar_globais(&lua)?;
        lua.sandbox(true)?;
        Ok(Motor { lua, resta })
    }

    pub(super) fn carregar(&self, caminho: &str, texto: &str) -> mlua::Result<Script> {
        let env = self.lua.create_table()?;
        let meta = self.lua.create_table()?;
        meta.set("__index", self.lua.globals())?;
        env.set_metatable(Some(meta))?;
        self.resta.set(MAX_OPERACOES);
        self.lua
            .load(texto)
            .set_name(format!("@{caminho}"))
            .set_environment(env.clone())
            .exec()?;
        Ok(Script {
            env,
            usa_dados: texto.contains("dados"),
            usa_data: texto.contains("data.") || texto.contains("data["),
        })
    }

    /// Libera a memória de um script desligado, para os outros não ficarem sem.
    pub(super) fn soltar(&self, script: &Script) {
        let _ = script.env.clear();
        let _ = self.lua.gc_collect();
    }

    /// Chama `funcao(e, arg)` do script.
    pub(super) fn chamar(
        &self,
        script: &Script,
        funcao: &str,
        ent: Ent,
        arg: Option<&Arg>,
        foto: &Foto,
    ) -> mlua::Result<()> {
        let f: Function = script.env.raw_get(funcao)?;
        self.resta.set(MAX_OPERACOES);
        if script.usa_dados || script.usa_data {
            let t = self.dados(foto)?;
            if script.usa_dados {
                script.env.raw_set("dados", t.clone())?;
            }
            if script.usa_data {
                script.env.raw_set("data", t)?;
            }
        }
        match arg {
            None => f.call::<()>(ent),
            Some(Arg::Dt(dt)) => f.call::<()>((ent, *dt)),
            Some(Arg::Outro(v)) => f.call::<()>((ent, para_lua(&self.lua, v, 0)?)),
        }
    }

    /// `estado.dados` como tabela somente leitura (listas começam em 1), refeita só quando muda.
    fn dados(&self, foto: &Foto) -> mlua::Result<L> {
        let mut f = foto.borrow_mut();
        if let Some(t) = &f.2 {
            return Ok(t.clone());
        }
        let t = para_lua(&self.lua, &f.0, 0)?;
        travar(&t);
        f.2 = Some(t.clone());
        Ok(t)
    }
}

fn travar(v: &L) {
    if let L::Table(t) = v {
        for par in t.pairs::<L, L>().flatten() {
            travar(&par.1);
        }
        t.set_readonly(true);
    }
}

/// Tira o que não pode existir num jogo e põe o `math` com sorteio repetível.
fn preparar_globais(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    for nome in [
        "os",
        "io",
        "require",
        "loadstring",
        "getfenv",
        "setfenv",
        "collectgarbage",
    ] {
        g.set(nome, L::Nil)?;
    }
    g.set(
        "print",
        lua.create_function(|_, a: MultiValue| {
            let t: Vec<String> = a
                .iter()
                .map(|v| v.to_string().unwrap_or_default())
                .collect();
            eprintln!("[script] {}", t.join(" "));
            Ok(())
        })?,
    )?;

    let math: Table = g.get("math")?;
    let rnd = Aleatorio::novo();
    let ruido = Ruido::novo();
    let r = rnd.clone();
    math.set(
        "random",
        lua.create_function(move |_, (a, b): (Option<f64>, Option<f64>)| {
            let x = r.proximo();
            Ok(match (a, b) {
                (Some(a), Some(b)) => a + (b - a) * x,
                (Some(max), None) => x * max,
                _ => x,
            })
        })?,
    )?;
    for nome in ["randomseed", "randomSeed"] {
        let r = rnd.clone();
        math.set(
            nome,
            lua.create_function(move |_, s: f64| {
                r.semear(s);
                Ok(())
            })?,
        )?;
    }
    let n = ruido.clone();
    math.set(
        "noise",
        lua.create_function(move |_, (x, y, z): (f64, Option<f64>, Option<f64>)| {
            Ok(match (y, z) {
                (None, _) => n.d1(x),
                (Some(y), None) => n.d2(x, y),
                (Some(y), Some(z)) => n.valor(x, y, z),
            })
        })?,
    )?;
    math.set(
        "noiseSeed",
        lua.create_function(move |_, s: f64| {
            ruido.semear(s);
            Ok(())
        })?,
    )?;
    math.set(
        "lerp",
        lua.create_function(|_, (a, b, t): (f64, f64, f64)| Ok(lerp(t, a, b)))?,
    )?;
    math.set(
        "dist",
        lua.create_function(|_, (x1, y1, x2, y2): (f64, f64, f64, f64)| {
            Ok((x2 - x1).hypot(y2 - y1))
        })?,
    )?;
    Ok(())
}

fn para_lua(lua: &Lua, v: &Value, prof: usize) -> mlua::Result<L> {
    if prof > 8 {
        return Ok(L::Nil);
    }
    Ok(match v {
        Value::Null => L::Nil,
        Value::Bool(b) => L::Boolean(*b),
        Value::Number(n) => L::Number(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => L::String(lua.create_string(s)?),
        Value::Array(l) => {
            let t = lua.create_table()?;
            for (i, x) in l.iter().enumerate() {
                t.raw_set(i + 1, para_lua(lua, x, prof + 1)?)?;
            }
            L::Table(t)
        }
        Value::Object(m) => {
            let t = lua.create_table()?;
            for (k, x) in m {
                t.raw_set(k.as_str(), para_lua(lua, x, prof + 1)?)?;
            }
            L::Table(t)
        }
    })
}

/// Número, texto ou booleano (o que cabe numa variável do jogo).
fn simples(v: &L) -> Option<Value> {
    match v {
        L::Boolean(b) => Some(Value::Bool(*b)),
        L::Integer(_) | L::Number(_) => numero(v)
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number),
        L::String(s) => s.to_str().ok().map(|s| Value::String(s.to_string())),
        _ => None,
    }
}

fn numero(v: &L) -> Option<f64> {
    match v {
        L::Integer(i) => Some(*i as f64),
        L::Number(n) => Some(*n),
        _ => None,
    }
}

/// Valor com listas e mapas (para `dados` e `interpolar`); `None` se tiver algo que não cabe.
fn completo(v: &L, prof: usize) -> Option<Value> {
    if prof > 8 {
        return None;
    }
    match v {
        L::Table(t) => {
            let n = t.raw_len();
            let pares: Vec<(L, L)> = t.pairs::<L, L>().collect::<mlua::Result<_>>().ok()?;
            if pares.len() > 1024 {
                return None;
            }
            if pares.len() == n {
                (1..=n)
                    .map(|i| completo(&t.raw_get::<L>(i).ok()?, prof + 1))
                    .collect::<Option<Vec<_>>>()
                    .map(Value::Array)
            } else {
                pares
                    .iter()
                    .map(|(k, x)| match k {
                        L::String(k) => {
                            Some((k.to_str().ok()?.to_string(), completo(x, prof + 1)?))
                        }
                        _ => None,
                    })
                    .collect::<Option<Map<_, _>>>()
                    .map(Value::Object)
            }
        }
        L::Integer(i) => Some(Value::from(*i)),
        L::Number(n) if n.fract() == 0.0 && n.abs() < 9e15 => Some(Value::from(*n as i64)),
        _ => simples(v),
    }
}

fn argumentos(t: Option<Table>) -> Map<String, Value> {
    t.map(|t| {
        t.pairs::<String, L>()
            .flatten()
            .filter_map(|(k, v)| simples(&v).map(|j| (k, j)))
            .collect()
    })
    .unwrap_or_default()
}

fn ler_interpolar(
    prop: &str,
    para: &L,
    dur: f64,
    opcoes: Option<Table>,
) -> mlua::Result<(Option<String>, crate::transicoes::Pedido)> {
    let erro = |m: String| mlua::Error::runtime(m);
    let mut m = Map::new();
    m.insert("prop".into(), Value::String(prop.to_string()));
    m.insert(
        "para".into(),
        completo(para, 0)
            .ok_or_else(|| erro("interpolar: `para` precisa ser número ou {r, g, b}".into()))?,
    );
    m.insert("duracao".into(), json!(dur));
    let mut alvo = None;
    if let Some(t) = opcoes {
        for par in t.pairs::<String, L>() {
            let (k, v) = par?;
            let v =
                completo(&v, 0).ok_or_else(|| erro(format!("interpolar: opção `{k}` inválida")))?;
            if k == "alvo" {
                alvo = v.as_str().map(str::to_string);
            } else {
                m.insert(k, v);
            }
        }
    }
    let p = crate::transicoes::ler(&m, "script: interpolar").map_err(erro)?;
    Ok((alvo, p))
}

fn pedir(e: &Ent, c: Cmd) {
    e.0.borrow_mut().cmds.push(c);
}

fn pedir_tempo(e: &Ent, r: Result<crate::tempo::Pedido, String>) {
    pedir(e, r.map_or_else(Cmd::Erro, Cmd::Tempo));
}

fn atributo(comps: Option<&Value>, attr: &str) -> Option<Value> {
    comps.and_then(|c| c.get(attr)).cloned()
}

/// Pai ou filho: os pedidos entram na fila do script que o obteve.
struct Objeto {
    dono: Ent,
    arvore: super::Arvore,
    id: u64,
}

fn objeto(lua: &Lua, dono: &Ent, arvore: &super::Arvore, id: Option<u64>) -> mlua::Result<L> {
    match id.filter(|i| arvore.contains_key(i)) {
        Some(id) => Ok(L::UserData(lua.create_userdata(Objeto {
            dono: dono.clone(),
            arvore: Rc::clone(arvore),
            id,
        })?)),
        None => Ok(L::Nil),
    }
}

/// `pai`, `filhos` e `filho` (por nome ou posição, começando em 1), iguais para `e` e para os parentes.
fn parentes<T: 'static, M: UserDataMethods<T>>(m: &mut M, de: fn(&T) -> (Ent, super::Arvore, u64)) {
    for nome in ["pai", "parent"] {
        m.add_method(nome, move |lua, s, ()| {
            let (dono, a, id) = de(s);
            objeto(lua, &dono, &a, a.get(&id).and_then(|n| n.pai))
        });
    }
    for nome in ["filhos", "children"] {
        m.add_method(nome, move |lua, s, ()| {
            let (dono, a, id) = de(s);
            let t = lua.create_table()?;
            for f in a.get(&id).map(|n| n.filhos.as_slice()).unwrap_or_default() {
                t.push(objeto(lua, &dono, &a, Some(*f))?)?;
            }
            Ok(t)
        });
    }
    for nome in ["filho", "child"] {
        m.add_method(nome, move |lua, s, qual: L| {
            let (dono, a, id) = de(s);
            let filhos = a.get(&id).map(|n| n.filhos.as_slice()).unwrap_or_default();
            let achado = match &qual {
                L::String(n) => {
                    let n = n.to_str()?;
                    filhos
                        .iter()
                        .copied()
                        .find(|f| a.get(f).is_some_and(|f| f.nome == *n))
                }
                v => numero(v)
                    .filter(|i| *i >= 1.0)
                    .and_then(|i| filhos.get(i as usize - 1).copied()),
            };
            objeto(lua, &dono, &a, achado)
        });
    }
}

impl UserData for Objeto {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("id", |_, o| Ok(o.id as f64));
        for nome in ["nome", "name"] {
            f.add_field_method_get(nome, |_, o| Ok(o.arvore[&o.id].nome.clone()));
        }
        f.add_field_method_get("x", |_, o| Ok(o.arvore[&o.id].x));
        f.add_field_method_get("y", |_, o| Ok(o.arvore[&o.id].y));
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        parentes(m, |o: &Objeto| (o.dono.clone(), Rc::clone(&o.arvore), o.id));
        for nome in ["atributo", "attr"] {
            m.add_method(nome, |lua, o, (comp, attr): (String, String)| {
                let v = atributo(o.arvore[&o.id].comps.get(&comp), &attr);
                para_lua(lua, &v.unwrap_or(Value::Null), 0)
            });
        }
        for nome in ["destruir", "destroy"] {
            m.add_method(nome, |_, o, ()| {
                pedir(&o.dono, Cmd::DestruirEm(o.id));
                Ok(())
            });
        }
        for nome in ["chamar", "invoke"] {
            m.add_method(nome, |_, o, (comando, args): (String, Option<Table>)| {
                pedir(&o.dono, Cmd::ChamarEm(o.id, comando, argumentos(args)));
                Ok(())
            });
        }
        m.add_method(
            "interpolar",
            |_, o, (prop, para, dur, opcoes): (String, L, f64, Option<Table>)| {
                let p = ler_interpolar(&prop, &para, dur, opcoes)?.1;
                pedir(&o.dono, Cmd::PropEm(o.id, Box::new(p)));
                Ok(())
            },
        );
    }
}

/// Registra o mesmo método com o nome em inglês e em português.
macro_rules! metodo {
    ($m:ident, $nomes:expr, $f:expr) => {
        for nome in $nomes {
            $m.add_method(nome, $f);
        }
    };
}

fn leitura(lua: &Lua, v: Option<&Value>) -> mlua::Result<L> {
    para_lua(lua, v.unwrap_or(&Value::Null), 0)
}

impl UserData for Ent {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("id", |_, e| Ok(e.0.borrow().id as f64));
        for nome in ["nome", "name"] {
            f.add_field_method_get(nome, |_, e| Ok(e.0.borrow().nome.clone()));
        }
        for nome in ["tempo", "time"] {
            f.add_field_method_get(nome, |_, e| Ok(e.0.borrow().tempo));
        }
        for nome in ["entrada_x", "input_x"] {
            f.add_field_method_get(nome, |_, e| Ok(e.0.borrow().entrada.0));
        }
        for nome in ["entrada_y", "input_y"] {
            f.add_field_method_get(nome, |_, e| Ok(e.0.borrow().entrada.1));
        }
        for nome in ["acao", "action"] {
            f.add_field_method_get(nome, |_, e| Ok(e.0.borrow().acao));
        }
        macro_rules! campo {
            ($nome:ident, $mudou:ident) => {
                f.add_field_method_get(stringify!($nome), |_, e| Ok(e.0.borrow().$nome));
                f.add_field_method_set(stringify!($nome), |_, e, v: L| {
                    if let Some(n) = numero(&v).filter(|n| n.is_finite()) {
                        let mut d: std::cell::RefMut<Dados> = e.0.borrow_mut();
                        d.$nome = n;
                        d.$mudou = true;
                    }
                    Ok(())
                });
            };
        }
        campo!(x, mudou_pos);
        campo!(y, mudou_pos);
        campo!(vx, mudou_vel);
        campo!(vy, mudou_vel);
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        parentes(m, |e: &Ent| {
            let d = e.0.borrow();
            (e.clone(), Rc::clone(&d.arvore), d.id)
        });
        metodo!(m, ["get", "ler"], |lua, e, n: String| leitura(
            lua,
            e.0.borrow().vars.get(&n)
        ));
        metodo!(m, ["set", "definir"], |_, e, (n, v): (String, L)| {
            if let Some(j) = simples(&v) {
                pedir(e, Cmd::Definir(n, j));
            }
            Ok(())
        });
        metodo!(m, ["add", "somar"], |_, e, (n, v): (String, f64)| {
            pedir(e, Cmd::Somar(n, v));
            Ok(())
        });
        metodo!(
            m,
            ["attr", "atributo"],
            |lua, e, (c, a): (String, String)| {
                let v = atributo(e.0.borrow().comps.get(&c), &a);
                leitura(lua, v.as_ref())
            }
        );
        metodo!(m, ["attr_of", "atributo_de"], |lua,
                                                e,
                                                (q, c, a): (
            String,
            String,
            String
        )| {
            let v = atributo(e.0.borrow().outros.get(&q).and_then(|o| o.get(&c)), &a);
            leitura(lua, v.as_ref())
        });
        metodo!(m, ["invoke", "chamar"], |_,
                                          e,
                                          (alvo, comando, args): (
            String,
            String,
            Option<Table>
        )| {
            let args = argumentos(args);
            pedir(
                e,
                Cmd::Chamar {
                    alvo,
                    comando,
                    args,
                },
            );
            Ok(())
        });
        metodo!(m, ["emit", "emitir"], |_, e, n: String| {
            pedir(e, Cmd::Emitir(n));
            Ok(())
        });
        metodo!(
            m,
            ["speed", "velocidade"],
            |_, e, (v, d): (f64, Option<f64>)| {
                let j = match d {
                    Some(d) => json!({"valor": v, "duracao": d}),
                    None => json!({"valor": v}),
                };
                pedir_tempo(e, crate::tempo::ler_velocidade(&j, "script"));
                Ok(())
            }
        );
        m.add_method("hit_stop", |_, e, d: f64| {
            pedir_tempo(
                e,
                crate::tempo::ler_hit_stop(&json!({"duracao": d}), "script"),
            );
            Ok(())
        });
        m.add_method("sortear", |_, e, (a, b): (f64, f64)| {
            let mut d = e.0.borrow_mut();
            let mut x = d.rng | 1;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            d.rng = x;
            let u = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64;
            Ok(a + (b - a) * u)
        });
        metodo!(m, ["clone", "clonar"], |_,
                                         e,
                                         (modelo, x, y, vx, vy): (
            String,
            f64,
            f64,
            Option<f64>,
            Option<f64>
        )| {
            let vel = vx.zip(vy);
            pedir(e, Cmd::Clonar { modelo, x, y, vel });
            Ok(())
        });
        metodo!(m, ["set_sprite", "trocar_sprite"], |_, e, a: String| {
            pedir(e, Cmd::Sprite(a));
            Ok(())
        });
        m.add_method("tingir", |_, e, (r, g, b, dur): (f64, f64, f64, f64)| {
            let c = |n: f64| n.clamp(0.0, 255.0) as u8;
            if dur.is_finite() {
                pedir(
                    e,
                    Cmd::Tinta(crate::tintas::Pedido::Tingir {
                        cor: crate::render::Cor(c(r), c(g), c(b)),
                        duracao: dur.clamp(crate::tintas::DUR_MIN, crate::tintas::DUR_MAX),
                    }),
                );
            }
            Ok(())
        });
        m.add_method("piscar", |_, e, dur: f64| {
            if dur.is_finite() {
                pedir(
                    e,
                    Cmd::Tinta(crate::tintas::Pedido::Piscar {
                        duracao: dur.clamp(crate::tintas::DUR_MIN, crate::tintas::DUR_MAX),
                        intervalo: 0.08,
                    }),
                );
            }
            Ok(())
        });
        m.add_method(
            "interpolar",
            |_, e, (prop, para, dur, opcoes): (String, L, f64, Option<Table>)| {
                let (alvo, p) = ler_interpolar(&prop, &para, dur, opcoes)?;
                pedir(e, Cmd::Prop(alvo, Box::new(p)));
                Ok(())
            },
        );
        metodo!(m, ["destroy", "destruir"], |_, e, ()| {
            pedir(e, Cmd::Destruir);
            Ok(())
        });
        metodo!(m, ["stop", "parar"], |_, e, ()| {
            pedir(e, Cmd::Parar);
            Ok(())
        });
        metodo!(m, ["save", "salvar"], |_, e, (k, v): (String, L)| {
            if let Some(j) = simples(&v) {
                let mut d = e.0.borrow_mut();
                // Mesmo teto dos scripts Rhai.
                if d.mem.len() < 64 || d.mem.contains_key(&k) {
                    d.mem.insert(k, j);
                }
            }
            Ok(())
        });
        metodo!(m, ["load", "obter"], |lua, e, k: String| leitura(
            lua,
            e.0.borrow().mem.get(&k)
        ));

        // Escrita em `estado.dados`; posições começam em 1, como as tabelas do Lua.
        let cmd = |e: &Ent, n: String, op: crate::dados::Op| pedir(e, Cmd::Dados(n, op));
        fn erro(e: &Ent, f: &str) {
            pedir(e, Cmd::Erro(format!("{f}: valor ou posição inválida")));
        }
        fn posicao(v: &L) -> Option<usize> {
            numero(v)
                .filter(|i| *i >= 1.0 && i.fract() == 0.0)
                .map(|i| i as usize - 1)
        }
        m.add_method("dados_empurrar", move |_, e, (n, v): (String, L)| {
            match completo(&v, 0) {
                Some(j) => cmd(e, n, crate::dados::Op::Empurrar(j)),
                None => erro(e, "dados_empurrar"),
            }
            Ok(())
        });
        m.add_method("dados_remover", move |_, e, (n, i): (String, L)| {
            match posicao(&i) {
                Some(p) => cmd(e, n, crate::dados::Op::Remover(p)),
                None => erro(e, "dados_remover"),
            }
            Ok(())
        });
        m.add_method("dados_limpar", move |_, e, n: String| {
            cmd(e, n, crate::dados::Op::Limpar);
            Ok(())
        });
        m.add_method("dados_definir", move |_, e, (n, k, v): (String, L, L)| {
            match (&k, completo(&v, 0)) {
                (L::String(k), Some(j)) => cmd(
                    e,
                    n,
                    crate::dados::Op::DefinirChave(k.to_str()?.to_string(), j),
                ),
                (k, Some(j)) => match posicao(k) {
                    Some(p) => cmd(e, n, crate::dados::Op::DefinirIndice(p, j)),
                    None => erro(e, "dados_definir"),
                },
                _ => erro(e, "dados_definir"),
            }
            Ok(())
        });
        m.add_method("dados_apagar", move |_, e, (n, k): (String, String)| {
            cmd(e, n, crate::dados::Op::Apagar(k));
            Ok(())
        });
        m.add_method(
            "dados_somar",
            move |_, e, (n, k, v): (String, String, f64)| {
                cmd(e, n, crate::dados::Op::Somar(k, v));
                Ok(())
            },
        );
    }
}

#[cfg(test)]
mod testes;
