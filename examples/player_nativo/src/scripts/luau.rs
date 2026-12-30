//! Scripts em Luau (`.luau`). Usam a mesma fila de pedidos (`Cmd`) e os mesmos limites de jogo dos scripts Rhai:
//! aqui só muda como o script fala com o player. Um erro desliga só aquele script.

use super::eventos::Gancho;
use super::{Cmd, Dados, Ent, Foto, MAX_OPERACOES};
use crate::interfaces::{Acao, Pedido};
use crate::matematica::{lerp, Aleatorio, Ruido};
use crate::pedidos;
use mlua::{
    AnyUserData, FromLua, Function, Lua, MultiValue, Table, Thread, ThreadStatus, UserData,
    UserDataFields, UserDataMethods, Value as L, VmState,
};
use serde_json::{json, Map, Value};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Teto de memória de cada arquivo de script (cada um tem o seu Lua: um não derruba o outro).
const MEMORIA: usize = 16 * 1024 * 1024;
/// Rede de segurança para o que a contagem de passos não vê (ex.: juntar textos enormes em laço).
const PRAZO: Duration = Duration::from_millis(500);
/// Maior texto que um script entrega ao player (o mesmo teto dos scripts Rhai).
const MAX_TEXTO: usize = 4096;
/// Maior quantidade de pedidos numa chamada.
const MAX_PEDIDOS: usize = 4096;
/// Bytes somados de todos os pedidos de uma chamada.
const MAX_PESO: usize = 256 * 1024;
/// Maior lista/mapa (somando tudo que há dentro) e total de texto numa conversão para o player.
const MAX_NOS: usize = 4096;
const MAX_BYTES: usize = 64 * 1024;
/// Maiores resultados de `table.move` e `string.rep`, que não passam pela contagem de passos.
const MAX_MOVER: i64 = 10_000;
const MAX_REP: usize = 1024 * 1024;

/// Um script carregado, com o Lua dele.
pub(super) struct Script {
    lua: Lua,
    env: Table,
    /// Passos (voltas de laço e chamadas) que a chamada atual ainda pode dar. Conta, não relógio: mesmo
    /// resultado em qualquer aparelho.
    resta: Rc<Cell<u64>>,
    prazo: Rc<Cell<Instant>>,
    ganchos: Vec<(Gancho, Function)>,
    /// O nome da função de todo passo, já como texto do Lua.
    passo: mlua::String,
}

/// `quando`/`a_cada` do arquivo, na ordem; `None` depois da carga (registrar no meio do jogo é erro).
struct Registro(Option<Vec<(Gancho, Function)>>);

/// O objeto da chamada atual, para `jogo.x` e `e.vars.x`.
struct Ativo(Option<Ent>);

/// Mais ganchos que isto num arquivo é engano (um `quando` dentro de laço, por exemplo).
const MAX_GANCHOS: usize = 256;

/// Uma função parada em `esperar`.
pub(super) struct Parada {
    linha: Thread,
    ud: AnyUserData,
    ent: Ent,
}

impl Parada {
    /// Os dados do objeto são trocados pelos de agora antes de continuar: o `e` do script é sempre o mesmo.
    pub(super) fn ent(&self) -> &Ent {
        &self.ent
    }
}

/// `esperar` e companhia são Lua puro: só assim a função pode parar no meio e voltar depois.
const ESPERAS: &str = r#"
local yield, podeParar, erro, tipo = coroutine.yield, coroutine.isyieldable, error, type
local function parar(s)
    if not podeParar() then
        erro("esperar não funciona aqui: use dentro de um quando(...), a_cada(...), ao_iniciar ou ao_colidir", 3)
    end
    return yield(s)
end
local function esperar(s)
    if tipo(s) ~= "number" or s ~= s or s < 0 or s > 86400 then
        erro("esperar(segundos): use um número de 0 a 86400", 2)
    end
    parar(s)
end
local function esperar_quadro() parar(0) end
local function esperar_ate(f, max)
    if tipo(f) ~= "function" then
        erro("esperar_ate(função): falta a função que responde true quando acabar", 2)
    end
    local t = 0
    while not f() do
        if max and t >= max then return false end
        t += parar(0) or 0
    end
    return true
end
return esperar, esperar_quadro, esperar_ate
"#;

const FALAS: &str = r#"
local abrir, ler, quadro = ...
local function esperarCaixa() while ler("dialogo_aberto") do quadro() end end
local function falar(quem, texto)
    esperarCaixa()
    abrir(quem, texto)
    quadro()
    esperarCaixa()
end
local function perguntar(quem, texto, ...)
    esperarCaixa()
    abrir(quem, texto, ...)
    quadro()
    esperarCaixa()
    return ler("dialogo_resposta") or 0
end
return falar, perguntar
"#;

/// `dados` da chamada atual, convertido só se o script pedir.
struct Atual {
    foto: Foto,
    pronto: Option<(Rc<()>, L)>,
}

/// Objetos entregues ao script na chamada atual; morrem quando ela termina.
#[derive(Default)]
struct Vivos(Vec<AnyUserData>);

pub(super) enum Arg {
    Dt(f64),
    Outro(Value),
}

impl Script {
    pub(super) fn carregar(caminho: &str, texto: &str) -> mlua::Result<Script> {
        let lua = Lua::new();
        lua.set_memory_limit(MEMORIA)?;
        let resta = Rc::new(Cell::new(MAX_OPERACOES));
        let prazo = Rc::new(Cell::new(Instant::now() + PRAZO));
        let (r, p) = (Rc::clone(&resta), Rc::clone(&prazo));
        lua.set_interrupt(move |_| match r.get().checked_sub(1) {
            Some(n) if Instant::now() < p.get() => {
                r.set(n);
                Ok(VmState::Continue)
            }
            // Continua falhando depois do limite: `pcall` dentro do script não segura o laço.
            _ => {
                r.set(0);
                Err(mlua::Error::runtime(
                    "o script passou do limite de operações",
                ))
            }
        });
        preparar_globais(&lua)?;
        preparar_eventos(&lua)?;
        // Antes do `sandbox`, que esconde a tabela atrás de outra.
        let globais = lua.create_table()?;
        for par in lua.globals().pairs::<L, L>() {
            let (k, v) = par?;
            globais.raw_set(k, v)?;
        }
        lua.sandbox(true)?;
        lua.set_app_data(Vivos::default());
        lua.set_app_data(Ativo(None));
        lua.set_app_data(Registro(Some(Vec::new())));

        // Os nomes do Lua (`math`, `quando`...) vêm direto da tabela; só um nome que lá não está chega à função.
        let dinamico = lua.create_table()?;
        dinamico.set(
            "__index",
            lua.create_function(|lua, (_, k): (Table, L)| match &k {
                L::String(n) if matches!(n.to_str().as_deref(), Ok("dados" | "data")) => dados(lua),
                _ => Ok(L::Nil),
            })?,
        )?;
        dinamico.set("__metatable", false)?;
        globais.set_metatable(Some(dinamico))?;
        globais.set_readonly(true);
        let env = lua.create_table()?;
        let meta = lua.create_table()?;
        meta.set("__index", globais)?;
        env.set_metatable(Some(meta))?;
        lua.load(texto)
            .set_name(format!("@{caminho}"))
            .set_environment(env.clone())
            .exec()?;
        let ganchos = lua
            .app_data_mut::<Registro>()
            .and_then(|mut r| r.0.take())
            .unwrap_or_default();
        Ok(Script {
            passo: lua.create_string("a_cada_passo")?,
            lua,
            env,
            resta,
            prazo,
            ganchos,
        })
    }

    pub(super) fn ganchos(&self) -> Vec<Gancho> {
        self.ganchos.iter().map(|(g, _)| g.clone()).collect()
    }

    pub(super) fn tem(&self, nome: &str) -> bool {
        matches!(self.env.raw_get::<L>(nome), Ok(L::Function(_)))
    }

    fn preparar(&self, ent: &Ent, foto: &Foto) {
        match self.lua.app_data_mut::<Atual>() {
            Some(mut a) => a.foto = Rc::clone(foto),
            None => {
                self.lua.set_app_data(Atual {
                    foto: Rc::clone(foto),
                    pronto: None,
                });
            }
        }
        self.lua.set_app_data(Ativo(Some(ent.clone())));
        self.resta.set(MAX_OPERACOES);
        self.prazo.set(Instant::now() + PRAZO);
    }

    /// Chama `funcao(e, arg)` do script; ela não pode esperar.
    pub(super) fn chamar(
        &self,
        funcao: &str,
        ent: Ent,
        arg: Option<&Arg>,
        foto: &Foto,
    ) -> mlua::Result<()> {
        let f: Function = if funcao == "a_cada_passo" {
            self.env.raw_get(&self.passo)?
        } else {
            self.env.raw_get(funcao)?
        };
        self.direto(&f, ent, arg, foto)
    }

    /// Como `chamar`, para o gancho número `i`.
    pub(super) fn chamar_gancho(
        &self,
        i: usize,
        ent: Ent,
        arg: Option<&Arg>,
        foto: &Foto,
    ) -> mlua::Result<()> {
        self.direto(&self.ganchos[i].1, ent, arg, foto)
    }

    fn direto(&self, f: &Function, ent: Ent, arg: Option<&Arg>, foto: &Foto) -> mlua::Result<()> {
        self.preparar(&ent, foto);
        let ud = self.lua.create_userdata(ent.clone())?;
        let r = self.argumento(arg).and_then(|a| f.call::<()>((&ud, a)));
        self.encerrar(&ud, &ent);
        r
    }

    fn argumento(&self, arg: Option<&Arg>) -> mlua::Result<L> {
        match arg {
            None => Ok(L::Nil),
            Some(Arg::Dt(dt)) => Ok(L::Number(*dt)),
            Some(Arg::Outro(v)) => para_lua(&self.lua, v, 0),
        }
    }

    /// Começa uma função que pode esperar. `Some` = parou; o número são os segundos pedidos.
    pub(super) fn iniciar(
        &self,
        qual: Result<usize, &str>,
        ent: Ent,
        arg: Option<&Arg>,
        foto: &Foto,
    ) -> mlua::Result<Option<(Parada, f64)>> {
        let f: Function = match qual {
            Ok(i) => self.ganchos[i].1.clone(),
            Err(nome) => self.env.raw_get(nome)?,
        };
        self.preparar(&ent, foto);
        let ud = self.lua.create_userdata(ent.clone())?;
        let arg = self.argumento(arg)?;
        let p = Parada {
            linha: self.lua.create_thread(f)?,
            ud: ud.clone(),
            ent,
        };
        self.andar(p, (&ud, arg))
    }

    /// Continua uma função parada; `passou` são os segundos desde a parada.
    pub(super) fn continuar(
        &self,
        p: Parada,
        passou: f64,
        foto: &Foto,
    ) -> mlua::Result<Option<(Parada, f64)>> {
        self.preparar(&p.ent, foto);
        self.andar(p, passou)
    }

    fn andar(
        &self,
        p: Parada,
        args: impl mlua::IntoLuaMulti,
    ) -> mlua::Result<Option<(Parada, f64)>> {
        let r = p.linha.resume::<MultiValue>(args);
        match r {
            Ok(v) if p.linha.status() == ThreadStatus::Resumable => {
                // Pais e filhos continuam valendo depois da espera; o coletor de lixo do Lua cuida deles.
                self.soltar_vivos();
                self.lua.set_app_data(Ativo(None));
                let s = v.front().and_then(numero).filter(|s| *s >= 0.0);
                Ok(Some((p, s.unwrap_or(0.0))))
            }
            r => {
                self.encerrar(&p.ud, &p.ent);
                r.map(|_| None)
            }
        }
    }

    fn soltar_vivos(&self) -> Vec<AnyUserData> {
        self.lua
            .app_data_mut::<Vivos>()
            .map(|mut v| std::mem::take(&mut v.0))
            .unwrap_or_default()
    }

    /// `e` e os parentes guardados em variável não funcionam depois da chamada, nem seguram memória.
    fn encerrar(&self, ud: &AnyUserData, ent: &Ent) {
        self.lua.set_app_data(Ativo(None));
        let _ = ud.destroy();
        for o in self.soltar_vivos() {
            let _ = o.destroy();
        }
        ent.0.borrow_mut().morto = true;
    }
}

/// `quando`, `a_cada`, `esperar` e as tabelas `jogo` e `e.vars`.
fn preparar_eventos(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    fn registrar(lua: &Lua, gancho: Gancho, f: Function) -> mlua::Result<()> {
        let erro = mlua::Error::runtime;
        let mut r = lua
            .app_data_mut::<Registro>()
            .ok_or_else(|| erro("quando: indisponível"))?;
        let Some(l) = &mut r.0 else {
            return Err(erro(
                "quando(...) e a_cada(...) ficam fora das funções, no arquivo do script",
            ));
        };
        if l.len() >= MAX_GANCHOS {
            return Err(erro("quando(...) demais neste arquivo (máximo 256)"));
        }
        l.push((gancho, f));
        Ok(())
    }
    g.set(
        "quando",
        lua.create_function(|lua, args: MultiValue| {
            let mut textos: Vec<String> = Vec::new();
            let mut f = None;
            let n = args.len();
            for (i, v) in args.into_iter().enumerate() {
                match v {
                    L::Function(x) if i + 1 == n => f = Some(x),
                    v if textos.len() < 3 && f.is_none() => match v {
                        L::String(s) => textos.push(s.to_str()?.to_string()),
                        v => {
                            return Err(mlua::Error::runtime(format!(
                                "quando(...): esperava um texto, veio {}",
                                v.type_name()
                            )))
                        }
                    },
                    _ => return Err(mlua::Error::runtime("quando(...): argumentos demais")),
                }
            }
            let f = f.ok_or_else(|| {
                mlua::Error::runtime("quando(...): falta a função no fim: function(e) ... end")
            })?;
            let t = |i: usize| textos.get(i).map(String::as_str);
            let g =
                Gancho::ler(t(0).unwrap_or_default(), t(1), t(2)).map_err(mlua::Error::runtime)?;
            registrar(lua, g, f)
        })?,
    )?;
    g.set(
        "a_cada",
        lua.create_function(|lua, (s, f): (f64, Function)| {
            if !(s > 0.0 && s <= 86400.0) {
                return Err(mlua::Error::runtime(
                    "a_cada(segundos, função): use um número maior que 0",
                ));
            }
            registrar(lua, Gancho::ACada(s), f)
        })?,
    )?;
    let (esperar, quadro, ate): (Function, Function, Function) =
        lua.load(ESPERAS).set_name("=esperar").eval()?;
    g.set("wait", &esperar)?;
    g.set("esperar", esperar)?;
    g.set("esperar_quadro", quadro)?;
    g.set("esperar_ate", ate)?;

    fn ativo(lua: &Lua) -> mlua::Result<Ent> {
        lua.app_data_ref::<Ativo>()
            .and_then(|a| a.0.clone())
            .ok_or_else(|| mlua::Error::runtime("só funciona dentro das funções do script"))
    }
    // `falar(quem, texto)` e `perguntar(quem, texto, respostas...)`: abrem a caixa e esperam ela fechar.
    let abrir = lua.create_function(|lua, args: MultiValue| {
        let mut t = Vec::new();
        for v in args {
            t.push(match v {
                L::String(s) if s.as_bytes().len() <= 4 * pedidos::MAX_FALA => {
                    crate::linguas::traduzir(&s.to_str()?)
                }
                L::Nil => String::new(),
                v => match numero(&v) {
                    Some(n) => n.to_string(),
                    None => {
                        return Err(mlua::Error::runtime(format!(
                            "falar/perguntar: esperava um texto, veio {}",
                            v.type_name()
                        )))
                    }
                },
            });
        }
        let mut t = t.into_iter();
        let (quem, texto) = (t.next().unwrap_or_default(), t.next().unwrap_or_default());
        let p = pedidos::fala(quem, texto, t.collect()).map_err(mlua::Error::runtime)?;
        pedir(&ativo(lua)?, Cmd::Jogo(p));
        Ok(())
    })?;
    let ler_var = lua.create_function(|lua, Curto(k): Curto| {
        let e = ativo(lua)?;
        let d = e.0.borrow();
        leitura(lua, d.vars.get(&k))
    })?;
    let (falar, perguntar): (Function, Function) = lua.load(FALAS).set_name("=falar").call((
        abrir,
        ler_var,
        g.get::<Function>("esperar_quadro")?,
    ))?;
    let traduzir = lua.create_function(|_, Curto(t): Curto| Ok(crate::linguas::traduzir(&t)))?;
    g.set("translate", &traduzir)?;
    g.set("traduzir", traduzir)?;
    let lingua = lua.create_function(|_, ()| Ok(crate::linguas::atual()))?;
    g.set("language", &lingua)?;
    g.set("lingua", lingua)?;
    // A app da Veyra (ver `rede`).
    for (n, f) in [
        ("na_app", crate::rede::na_app as fn() -> bool),
        ("in_app", crate::rede::na_app),
        ("tem_internet", crate::rede::internet),
        ("is_online", crate::rede::internet),
    ] {
        g.set(n, lua.create_function(move |_, ()| Ok(f()))?)?;
    }
    let nome = lua.create_function(|_, ()| Ok(crate::rede::nome()))?;
    g.set("player_name", &nome)?;
    g.set("nome_do_jogador", nome)?;
    let enviar = lua.create_function(|_, (Curto(r), v): (Curto, L)| {
        let n = numero(&v)
            .ok_or_else(|| mlua::Error::runtime("enviar_pontos: os pontos são um número"))?;
        crate::rede::enviar_pontos(&r, n).map_err(mlua::Error::runtime)
    })?;
    g.set("send_score", &enviar)?;
    g.set("enviar_pontos", enviar)?;
    let mostrar = lua.create_function(|lua, Curto(r): Curto| {
        crate::rede::conferir_ranking(&r).map_err(mlua::Error::runtime)?;
        pedir(&ativo(lua)?, Cmd::Jogo(pedidos::Pedido::Ranking(r)));
        Ok(())
    })?;
    g.set("show_ranking", &mostrar)?;
    g.set("mostrar_ranking", mostrar)?;
    let guardar = lua.create_function(|_, (Curto(k), v): (Curto, L)| {
        let v = match v {
            L::Nil => None,
            v => Some(completo(&v).unwrap_or_else(|| json!([]))),
        };
        crate::rede::por_nuvem(&k, v).map_err(mlua::Error::runtime)
    })?;
    g.set("cloud_save", &guardar)?;
    g.set("guardar_na_nuvem", guardar)?;
    let ler = lua.create_function(|lua, Curto(k): Curto| {
        leitura(lua, crate::rede::ler_nuvem(k.trim()).as_ref())
    })?;
    g.set("cloud_load", &ler)?;
    g.set("ler_da_nuvem", ler)?;
    g.set("say", &falar)?;
    g.set("falar", falar)?;
    g.set("ask", &perguntar)?;
    g.set("perguntar", perguntar)?;
    let magica = |ler: Function, escrever: Function| -> mlua::Result<Table> {
        let (t, m) = (lua.create_table()?, lua.create_table()?);
        m.set("__index", ler)?;
        m.set("__newindex", escrever)?;
        m.set("__metatable", false)?;
        t.set_metatable(Some(m))?;
        Ok(t)
    };
    // `jogo.pontos`: variável do jogo, já com o que este script acabou de escrever.
    let jogo = magica(
        lua.create_function(|lua, (_, Curto(k)): (Table, Curto)| {
            let e = ativo(lua)?;
            let d = e.0.borrow();
            leitura(lua, d.novas.get(&k).or_else(|| d.vars.get(&k)))
        })?,
        lua.create_function(|lua, (_, Curto(k), v): (Table, Curto, L)| {
            let j = simples(&v).ok_or_else(|| {
                mlua::Error::runtime(format!(
                    "jogo.{k}: só cabe número, texto ou true/false (veio {})",
                    v.type_name()
                ))
            })?;
            definir(&ativo(lua)?, k, j);
            Ok(())
        })?,
    )?;
    g.set("jogo", jogo)?;
    // `e.vars.vida`: variável só deste objeto (a mesma memória de `e:salvar`/`e:obter`).
    let vars = magica(
        lua.create_function(|lua, (_, Curto(k)): (Table, Curto)| {
            leitura(lua, ativo(lua)?.0.borrow().mem.get(&k))
        })?,
        lua.create_function(|lua, (_, Curto(k), v): (Table, Curto, L)| {
            let e = ativo(lua)?;
            let mut d = e.0.borrow_mut();
            if v.is_nil() {
                d.mem.remove(&k);
                return Ok(());
            }
            let j = simples(&v).ok_or_else(|| {
                mlua::Error::runtime(format!(
                    "e.vars.{k}: só cabe número, texto ou true/false (veio {})",
                    v.type_name()
                ))
            })?;
            if d.mem.len() >= 64 && !d.mem.contains_key(&k) {
                return Err(mlua::Error::runtime("e.vars: no máximo 64 por objeto"));
            }
            d.mem.insert(k, j);
            Ok(())
        })?,
    )?;
    lua.set_named_registry_value("vars_do_objeto", vars)
}

/// Pede a escrita na variável do jogo e deixa `jogo.x` já com o valor novo.
fn definir(e: &Ent, nome: String, v: Value) {
    e.0.borrow_mut().novas.insert(nome.clone(), v.clone());
    pedir(e, Cmd::Definir(nome, v));
}

/// `estado.dados` como tabela somente leitura (listas começam em 1), refeita só quando muda.
fn dados(lua: &Lua) -> mlua::Result<L> {
    let (foto, pronto) = match lua.app_data_ref::<Atual>() {
        Some(a) => (Rc::clone(&a.foto), a.pronto.clone()),
        None => return Ok(L::Nil),
    };
    let f = foto.borrow();
    if let Some((marca, t)) = pronto {
        if Rc::ptr_eq(&marca, &f.2) {
            return Ok(t);
        }
    }
    let t = para_lua(lua, &f.0, 0)?;
    travar(&t);
    if let Some(mut a) = lua.app_data_mut::<Atual>() {
        a.pronto = Some((Rc::clone(&f.2), t.clone()));
    }
    Ok(t)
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
        "gcinfo",
        "newproxy",
        "buffer",
    ] {
        g.set(nome, L::Nil)?;
    }
    g.set(
        "print",
        lua.create_function(|_, a: MultiValue| {
            // Junta só até o teto: nunca monta o texto inteiro antes de cortar.
            let mut linha = String::new();
            for v in a.iter() {
                let falta = MAX_TEXTO.saturating_sub(linha.len());
                if falta == 0 {
                    break;
                }
                if !linha.is_empty() {
                    linha.push(' ');
                }
                match v {
                    L::String(s) => {
                        let b = s.as_bytes();
                        linha.push_str(&String::from_utf8_lossy(&b[..b.len().min(falta)]));
                    }
                    v => linha.extend(v.to_string().unwrap_or_default().chars().take(falta)),
                }
            }
            eprintln!("[script] {linha}");
            Ok(())
        })?,
    )?;

    // As duas funções nativas que rodam muito tempo sem passar pela contagem ganham um teto.
    let table: Table = g.get("table")?;
    table.set(
        "move",
        lua.create_function(
            |_, (de, a, b, t, para): (Table, i64, i64, i64, Option<Table>)| {
                let para = para.unwrap_or_else(|| de.clone());
                if b >= a {
                    let n = b.checked_sub(a).filter(|n| *n < MAX_MOVER);
                    let n = n.ok_or_else(|| mlua::Error::runtime("table.move: itens demais"))?;
                    let itens = (0..=n)
                        .map(|i| de.raw_get::<L>(a.saturating_add(i)))
                        .collect::<mlua::Result<Vec<_>>>()?;
                    for (i, v) in (0..).zip(itens) {
                        para.set(t.saturating_add(i), v)?;
                    }
                }
                Ok(para)
            },
        )?,
    )?;
    let string: Table = g.get("string")?;
    string.set(
        "rep",
        lua.create_function(|lua, (s, n): (mlua::String, f64)| {
            let b = s.as_bytes();
            let n = if b.is_empty() {
                0.0
            } else {
                n.max(0.0).floor()
            };
            if n * b.len() as f64 > MAX_REP as f64 {
                return Err(mlua::Error::runtime("string.rep: texto grande demais"));
            }
            lua.create_string(b.repeat(n as usize))
        })?,
    )?;

    let math: Table = g.get("math")?;
    let rnd = Aleatorio::novo();
    let ruido = Ruido::novo();
    let r = rnd.clone();
    math.set(
        "random",
        // Como no Lua: sem argumento, 0 a 1; com inteiros, sorteia um inteiro (`t[math.random(#t)]`).
        lua.create_function(move |_, (a, b): (Option<f64>, Option<f64>)| {
            let x = r.proximo();
            let inteiro = |n: f64| n.fract() == 0.0;
            Ok(match (a, b) {
                (Some(a), Some(b)) if inteiro(a) && inteiro(b) => {
                    (a + (x * (b - a + 1.0)).floor()).min(b)
                }
                (Some(a), Some(b)) => a + (b - a) * x,
                (Some(max), None) if inteiro(max) => (1.0 + (x * max).floor()).min(max),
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

/// Texto de até `MAX_TEXTO` bytes; maior que isso é erro do script.
struct Curto(String);

impl FromLua for Curto {
    fn from_lua(v: L, lua: &Lua) -> mlua::Result<Self> {
        if let L::String(s) = &v {
            if s.as_bytes().len() > MAX_TEXTO {
                return Err(mlua::Error::runtime("texto grande demais (máximo 4096)"));
            }
        }
        String::from_lua(v, lua).map(Curto)
    }
}

/// O valor como texto para mostrar; `nil` apaga.
fn escrito_como(lua: &Lua, v: L) -> mlua::Result<String> {
    match v {
        L::Nil => Ok(String::new()),
        L::Boolean(b) => Ok(b.to_string()),
        v => Curto::from_lua(v, lua).map(|c| crate::linguas::traduzir(&c.0)),
    }
}

/// Número, texto ou booleano (o que cabe numa variável do jogo).
fn simples(v: &L) -> Option<Value> {
    match v {
        L::Boolean(b) => Some(Value::Bool(*b)),
        L::Integer(_) | L::Number(_) => numero(v)
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number),
        L::String(s) => s
            .to_str()
            .ok()
            .filter(|s| s.len() <= MAX_TEXTO)
            .map(|s| Value::String(s.to_string())),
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

/// Valor com listas e mapas (para `dados` e `interpolar`); `None` se não couber ou passar do tamanho.
fn completo(v: &L) -> Option<Value> {
    converter(v, 0, &mut (MAX_NOS, MAX_BYTES))
}

/// `resta` = (nós, bytes de texto) que ainda cabem. É um orçamento só para o valor inteiro: uma tabela
/// repetida dentro dela mesma não multiplica o trabalho sem fim.
fn converter(v: &L, prof: usize, resta: &mut (usize, usize)) -> Option<Value> {
    resta.0 = resta.0.checked_sub(1)?;
    if prof > 8 {
        return None;
    }
    match v {
        L::Table(t) => {
            let n = t.raw_len();
            let mut pares: Vec<(L, L)> = Vec::new();
            for par in t.pairs::<L, L>() {
                if pares.len() >= resta.0 {
                    return None;
                }
                pares.push(par.ok()?);
            }
            if pares.len() == n {
                (1..=n)
                    .map(|i| converter(&t.raw_get::<L>(i).ok()?, prof + 1, resta))
                    .collect::<Option<Vec<_>>>()
                    .map(Value::Array)
            } else {
                let mut m = Map::new();
                for (k, x) in &pares {
                    let L::String(k) = k else { return None };
                    let k = k.to_str().ok()?.to_string();
                    resta.1 = resta.1.checked_sub(k.len())?;
                    m.insert(k, converter(x, prof + 1, resta)?);
                }
                Some(Value::Object(m))
            }
        }
        L::String(s) => {
            resta.1 = resta.1.checked_sub(s.as_bytes().len())?;
            simples(v)
        }
        L::Integer(i) => Some(Value::from(*i)),
        L::Number(n) if n.fract() == 0.0 && n.abs() < 9e15 => Some(Value::from(*n as i64)),
        _ => simples(v),
    }
}

fn argumentos(t: Option<Table>) -> Map<String, Value> {
    t.map(|t| {
        t.pairs::<Curto, L>()
            .flatten()
            .filter_map(|(k, v)| simples(&v).map(|j| (k.0, j)))
            .take(64)
            .collect()
    })
    .unwrap_or_default()
}

/// Guarda o que um `interpolar` sem duração acabou de escrever.
fn anotar(e: &Ent, id: u64, prop: &str, para: &L, dur: f64) {
    if let Some(v) = numero(para).filter(|_| dur <= 0.0) {
        let d = e.0.borrow();
        d.escritas.borrow_mut().insert((id, prop.to_string()), v);
    }
}

fn escrito(d: &Dados, id: u64, comp: &str, campo: &str) -> Option<f64> {
    let l = d.escritas.borrow();
    if l.is_empty() {
        return None;
    }
    l.get(&(id, format!("{comp}.{campo}"))).copied()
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
        completo(para)
            .ok_or_else(|| erro("interpolar: `para` precisa ser número ou {r, g, b}".into()))?,
    );
    m.insert("duracao".into(), json!(dur));
    let mut alvo = None;
    if let Some(t) = opcoes {
        for par in t.pairs::<Curto, L>().take(16) {
            let (k, v) = par?;
            let k = k.0;
            let v =
                completo(&v).ok_or_else(|| erro(format!("interpolar: opção `{k}` inválida")))?;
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
    let mut d = e.0.borrow_mut();
    // Objeto guardado de uma função que já acabou: ninguém vai ler o pedido.
    if d.morto {
        return;
    }
    if d.cmds.len() > MAX_PEDIDOS || d.peso > MAX_PESO {
        return;
    }
    // Tiles seguidos do mesmo mapa viram um pedido só: um mundo inteiro cabe numa chamada.
    if let (
        Some(Cmd::Pintar {
            mapa,
            celula,
            itens,
        }),
        Cmd::Pintar {
            mapa: m2,
            celula: c2,
            itens: i2,
        },
    ) = (d.cmds.last_mut(), &c)
    {
        if mapa == m2 && *celula == *c2 {
            itens.extend(i2);
            d.peso += 16;
            return;
        }
    }
    d.peso += peso(&c);
    if d.cmds.len() == MAX_PEDIDOS || d.peso > MAX_PESO {
        d.peso = MAX_PESO + 1;
        d.cmds
            .push(Cmd::Erro("pedidos demais numa só chamada".into()));
    } else {
        d.cmds.push(c);
    }
}

/// Bytes aproximados que o pedido ocupa no player (textos e valores).
fn peso(c: &Cmd) -> usize {
    fn valor(v: &Value) -> usize {
        16 + match v {
            Value::String(s) => s.len(),
            Value::Array(l) => l.iter().map(valor).sum(),
            Value::Object(m) => m.iter().map(|(k, v)| k.len() + valor(v)).sum(),
            _ => 0,
        }
    }
    let mapa = |m: &Map<String, Value>| m.iter().map(|(k, v)| k.len() + valor(v)).sum::<usize>();
    use crate::dados::Op;
    32 + match c {
        Cmd::Definir(n, v) | Cmd::Avisar(n, v) => n.len() + valor(v),
        Cmd::Somar(n, _) | Cmd::Emitir(n) | Cmd::Sprite(n) => n.len(),
        Cmd::Chamar {
            alvo,
            comando,
            args,
        } => alvo.len() + comando.len() + mapa(args),
        Cmd::ChamarEm(_, comando, args) => comando.len() + mapa(args),
        Cmd::Clonar { modelo, .. } => modelo.len(),
        Cmd::Interface(p) => p.nome.len(),
        Cmd::Jogo(pedidos::Pedido::Fala {
            quem,
            texto,
            opcoes,
        }) => quem.len() + texto.len() + opcoes.iter().map(String::len).sum::<usize>(),
        Cmd::Jogo(pedidos::Pedido::Som(n, ..)) => n.len(),
        Cmd::Particulas(n, _, m) => n.len() + m.as_ref().map_or(0, mapa),
        Cmd::Animar(n) => n.len(),
        Cmd::Em(_, c) => peso(c),
        Cmd::Criar(v) => valor(v),
        Cmd::Pintar { mapa, itens, .. } => mapa.len() + 24 * itens.len(),
        Cmd::Dados(n, op) => {
            n.len()
                + match op {
                    Op::Empurrar(v) | Op::DefinirIndice(_, v) => valor(v),
                    Op::DefinirChave(k, v) => k.len() + valor(v),
                    Op::Apagar(k) | Op::Somar(k, _) => k.len(),
                    _ => 0,
                }
        }
        _ => 0,
    }
}

fn pedir_interface(e: &Ent, a: Acao, nome: &str, efeito: Option<Curto>, duracao: Option<f64>) {
    let efeito = efeito.map(|c| c.0);
    let r = Pedido::de_script(a, nome, efeito.as_deref(), duracao);
    pedir(e, r.map_or_else(Cmd::Erro, Cmd::Interface));
}

/// Tabela de opções (`{cor = ..., quantidade = ...}`).
fn tabela(t: Table, onde: &str) -> mlua::Result<Map<String, Value>> {
    let mut o = Map::new();
    for par in t.pairs::<Curto, L>().take(8) {
        let (Curto(k), v) = par?;
        let v =
            completo(&v).ok_or_else(|| mlua::Error::runtime(format!("{onde}: `{k}` inválido")))?;
        o.insert(k, v);
    }
    Ok(o)
}

/// Ids dos objetos com este nome ou etiqueta (vazio = todos), em ordem.
fn achados(e: &Ent, quem: &str) -> Vec<u64> {
    let a = Rc::clone(&e.0.borrow().arvore);
    if !quem.is_empty() {
        return a.por_nome.get(quem).cloned().unwrap_or_default();
    }
    let mut v: Vec<u64> = a.keys().copied().collect();
    v.sort_unstable();
    v
}

/// O id de um objeto, de `e` ou de um número.
fn id_de(v: &L) -> Option<u64> {
    match v {
        L::UserData(u) => u
            .borrow::<Objeto>()
            .map(|o| o.id)
            .or_else(|_| u.borrow::<Ent>().map(|e| e.0.borrow().id))
            .ok(),
        v => numero(v).filter(|n| *n >= 0.0).map(|n| n as u64),
    }
}

fn pedir_som(e: &Ent, nome: String, volume: Option<f64>, repetir: bool) {
    let v = volume.filter(|v| v.is_finite()).unwrap_or(1.0);
    let p = pedidos::Pedido::Som(nome, v.clamp(0.0, 1.0) as f32, repetir);
    pedir(e, Cmd::Jogo(p));
}

fn pedir_jogo(e: &Ent, r: Result<pedidos::Pedido, String>) {
    pedir(e, r.map_or_else(Cmd::Erro, Cmd::Jogo));
}

fn pedir_tempo(e: &Ent, r: Result<crate::tempo::Pedido, String>) {
    pedir(e, r.map_or_else(Cmd::Erro, Cmd::Tempo));
}

fn atributo(comps: Option<&Value>, attr: &str) -> Option<Value> {
    comps.and_then(|c| c.get(attr)).cloned()
}

/// Pai ou filho: os pedidos entram na fila do script que o obteve. Lê sempre os valores do passo atual; se o objeto
/// já saiu da cena, ficam o nome e a última posição vista.
struct Objeto {
    dono: Ent,
    id: u64,
    nome: String,
    visto: Cell<(f64, f64)>,
}

impl Objeto {
    fn pos(&self) -> (f64, f64) {
        let d = self.dono.0.borrow();
        if let Some(n) = d.arvore.get(&self.id) {
            let novo = |c: &str, v: f64| escrito(&d, self.id, "Transform", c).unwrap_or(v);
            self.visto.set((novo("x", n.x), novo("y", n.y)));
        }
        self.visto.get()
    }
}

fn objeto(lua: &Lua, dono: &Ent, arvore: &super::Arvore, id: Option<u64>) -> mlua::Result<L> {
    match id.and_then(|i| arvore.get(&i).map(|n| (i, n))) {
        Some((id, no)) => entregar(
            lua,
            Objeto {
                dono: dono.clone(),
                id,
                nome: no.nome.clone(),
                visto: Cell::new((no.x, no.y)),
            },
        ),
        None => Ok(L::Nil),
    }
}

/// Dá o objeto ao script e anota que ele morre com a chamada.
fn entregar(lua: &Lua, o: Objeto) -> mlua::Result<L> {
    let o = lua.create_userdata(o)?;
    if let Some(mut v) = lua.app_data_mut::<Vivos>() {
        if v.0.len() >= MAX_NOS {
            return Err(mlua::Error::runtime("pais e filhos demais numa só chamada"));
        }
        v.0.push(o.clone());
    }
    Ok(L::UserData(o))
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

const LUZES: [(&str, &str); 2] = [
    ("mudar_luz", crate::luz::COMPONENTE),
    ("mudar_brilho", crate::brilho::COMPONENTE),
];

/// A tabela `{raio = 100, cor = {255, 0, 0}}` como campos de um componente.
fn campos(nome: &str, t: &L) -> mlua::Result<serde_json::Map<String, Value>> {
    match completo(t) {
        Some(Value::Object(m)) => Ok(m),
        _ => Err(mlua::Error::runtime(format!(
            "{nome} precisa de uma tabela, como {nome}{{forca = 1}}"
        ))),
    }
}

/// Opacidade (0 a 1), tamanho (1 = normal), giro (radianos), largura e altura (pixels) como estavam no começo do passo.
const VISUAIS: [&str; 5] = ["opacidade", "tamanho", "giro", "largura", "altura"];

fn visual(d: &Dados, id: u64, qual: usize) -> f64 {
    d.visto
        .visual
        .get(&id)
        .map_or([1.0, 1.0, 0.0, 0.0, 0.0][qual], |v| v[qual])
}

impl UserData for Objeto {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("id", |_, o| Ok(o.id as f64));
        for nome in ["nome", "name"] {
            f.add_field_method_get(nome, |_, o| Ok(o.nome.clone()));
        }
        f.add_field_method_get("x", |_, o| Ok(o.pos().0));
        f.add_field_method_get("y", |_, o| Ok(o.pos().1));
        for (i, nome) in VISUAIS.iter().enumerate() {
            f.add_field_method_get(*nome, move |_, o| Ok(visual(&o.dono.0.borrow(), o.id, i)));
        }
        for nome in ["existe", "exists"] {
            f.add_field_method_get(nome, |_, o| {
                Ok(o.dono.0.borrow().arvore.contains_key(&o.id))
            });
        }
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        parentes(m, |o: &Objeto| {
            (o.dono.clone(), Rc::clone(&o.dono.0.borrow().arvore), o.id)
        });
        for nome in ["atributo", "attr"] {
            m.add_method(
                nome,
                |lua, o, (Curto(comp), Curto(attr)): (Curto, Curto)| {
                    let d = o.dono.0.borrow();
                    if let Some(v) = escrito(&d, o.id, &comp, &attr) {
                        return Ok(L::Number(v));
                    }
                    let v = match d.arvore.get(&o.id) {
                        Some(n) => atributo(n.comps.get(&comp), &attr),
                        // Já não existe: valem os últimos dados, se foi guardado.
                        None => atributo(
                            d.lembrados.borrow().get(&o.id).and_then(|v| v.get(&comp)),
                            &attr,
                        ),
                    };
                    para_lua(lua, &v.unwrap_or(Value::Null), 0)
                },
            );
        }
        for nome in ["destruir", "destroy"] {
            m.add_method(nome, |_, o, ()| {
                pedir(&o.dono, Cmd::DestruirEm(o.id));
                Ok(())
            });
        }
        fn em(o: &Objeto, c: Cmd) {
            pedir(&o.dono, Cmd::Em(o.id, Box::new(c)));
        }
        for nome in ["ritmo", "time_scale"] {
            m.add_method(nome, |_, o, (v, d): (f64, Option<f64>)| {
                let p = crate::ritmo::conferir(v, d).map_err(mlua::Error::runtime)?;
                em(o, Cmd::Ritmo(p));
                Ok(())
            });
        }
        m.add_method("animar", |_, o, Curto(n): Curto| {
            em(o, Cmd::Animar(n));
            Ok(())
        });
        m.add_method("trocar_sprite", |_, o, Curto(a): Curto| {
            em(o, Cmd::Sprite(a));
            Ok(())
        });
        for nome in ["escrever", "write"] {
            m.add_method(nome, |lua, o, v: L| {
                em(o, Cmd::Escrever(escrito_como(lua, v)?));
                Ok(())
            });
        }
        for (nome, comp) in LUZES {
            m.add_method(nome, move |_, o, t: L| {
                em(o, Cmd::Campos(comp, campos(nome, &t)?));
                Ok(())
            });
        }
        m.add_method("mudar_camada", |_, o, n: Option<Curto>| {
            em(o, Cmd::MudarCamada(n.map(|n| n.0).unwrap_or_default()));
            Ok(())
        });
        m.add_method("piscar", |_, o, dur: f64| {
            if dur.is_finite() {
                em(
                    o,
                    Cmd::Tinta(crate::tintas::Pedido::Piscar {
                        duracao: dur.clamp(crate::tintas::DUR_MIN, crate::tintas::DUR_MAX),
                        intervalo: 0.08,
                    }),
                );
            }
            Ok(())
        });
        for nome in ["ligar", "desligar"] {
            m.add_method(nome, move |_, o, Curto(parte): Curto| {
                let mut c = Map::new();
                c.insert("o_que".into(), json!(parte));
                let p =
                    crate::transicoes::atalho(nome, &c, "script").map_err(mlua::Error::runtime)?;
                pedir(&o.dono, Cmd::PropEm(o.id, Box::new(p)));
                Ok(())
            });
        }
        for nome in ["chamar", "invoke"] {
            m.add_method(
                nome,
                |_, o, (Curto(comando), args): (Curto, Option<Table>)| {
                    pedir(&o.dono, Cmd::ChamarEm(o.id, comando, argumentos(args)));
                    Ok(())
                },
            );
        }
        m.add_method(
            "interpolar",
            |_, o, (Curto(prop), para, dur, opcoes): (Curto, L, f64, Option<Table>)| {
                let p = ler_interpolar(&prop, &para, dur, opcoes)?.1;
                anotar(&o.dono, o.id, &prop, &para, dur);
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
        f.add_field_method_get("toque_x", |_, e| Ok(e.0.borrow().entrada_toda.ponteiro.0));
        f.add_field_method_get("toque_y", |_, e| Ok(e.0.borrow().entrada_toda.ponteiro.1));
        for (i, nome) in VISUAIS.iter().enumerate() {
            f.add_field_method_get(*nome, move |_, e| {
                let d = e.0.borrow();
                Ok(visual(&d, d.id, i))
            });
        }
        for nome in ["acao", "action"] {
            f.add_field_method_get(nome, |_, e| Ok(e.0.borrow().acao));
        }
        f.add_field_method_get("vars", |lua, _| {
            lua.named_registry_value::<Table>("vars_do_objeto")
        });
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
        metodo!(m, ["get", "ler"], |lua, e, Curto(n): Curto| leitura(
            lua,
            e.0.borrow().vars.get(&n)
        ));
        metodo!(m, ["set", "definir"], |_, e, (Curto(n), v): (Curto, L)| {
            if let Some(j) = simples(&v) {
                definir(e, n, j);
            }
            Ok(())
        });
        metodo!(m, ["add", "somar"], |_, e, (Curto(n), v): (Curto, f64)| {
            {
                let mut d = e.0.borrow_mut();
                let antes = d.novas.get(&n).or_else(|| d.vars.get(&n));
                if let Some(x) = antes.and_then(Value::as_f64) {
                    d.novas.insert(n.clone(), json!(x + v));
                }
            }
            pedir(e, Cmd::Somar(n, v));
            Ok(())
        });
        metodo!(m, ["attr", "atributo"], |lua,
                                          e,
                                          (Curto(c), Curto(a)): (
            Curto,
            Curto
        )| {
            let d = e.0.borrow();
            if let Some(v) = escrito(&d, d.id, &c, &a) {
                return Ok(L::Number(v));
            }
            let v = atributo(d.comps.get(&c), &a);
            leitura(lua, v.as_ref())
        });
        metodo!(m, ["attr_of", "atributo_de"], |lua,
                                                e,
                                                (
            Curto(q),
            Curto(c),
            Curto(a),
        ): (
            Curto,
            Curto,
            Curto
        )| {
            let v = atributo(e.0.borrow().outros.get(&q).and_then(|o| o.get(&c)), &a);
            leitura(lua, v.as_ref())
        });
        metodo!(m, ["invoke", "chamar"], |_,
                                          e,
                                          (
            Curto(alvo),
            Curto(comando),
            args,
        ): (
            Curto,
            Curto,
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
        // Qualquer objeto da cena, pelo nome (o primeiro que tiver) ou pelo id; `nil` se não existe.
        metodo!(m, ["object", "objeto"], |lua, e, qual: L| {
            let a = Rc::clone(&e.0.borrow().arvore);
            let achado = match &qual {
                L::String(n) => {
                    let n = n.to_str()?;
                    a.iter()
                        .filter(|(_, no)| no.nome == *n)
                        .map(|(id, _)| *id)
                        .min()
                }
                v => numero(v).filter(|i| *i >= 0.0).map(|i| i as u64),
            };
            objeto(lua, e, &a, achado)
        });
        // Procurar pelo nome ou pela etiqueta. `perto` nunca devolve o próprio objeto.
        m.add_method(
            "perto",
            |lua, e, (Curto(quem), max, x, y): (Curto, Option<f64>, Option<f64>, Option<f64>)| {
                let (eu, a, x, y) = {
                    let d = e.0.borrow();
                    (
                        d.id,
                        Rc::clone(&d.arvore),
                        x.unwrap_or(d.x),
                        y.unwrap_or(d.y),
                    )
                };
                let dist = |id: &u64| a.get(id).map_or(f64::MAX, |n| (n.x - x).hypot(n.y - y));
                let achado = achados(e, &quem)
                    .into_iter()
                    .filter(|id| *id != eu)
                    .map(|id| (dist(&id), id))
                    .filter(|(d, _)| max.is_none_or(|m| *d <= m))
                    .min_by(|p, q| p.0.total_cmp(&q.0))
                    .map(|(_, id)| id);
                objeto(lua, e, &a, achado)
            },
        );
        m.add_method("sorteado", |lua, e, Curto(quem): Curto| {
            let l = achados(e, &quem);
            let n = lua
                .globals()
                .get::<Table>("math")?
                .get::<Function>("random")?
                .call::<f64>(())?;
            let i = (n * l.len() as f64) as usize;
            let a = Rc::clone(&e.0.borrow().arvore);
            objeto(lua, e, &a, l.get(i.min(l.len().saturating_sub(1))).copied())
        });
        m.add_method("todos", |lua, e, Curto(quem): Curto| {
            let a = Rc::clone(&e.0.borrow().arvore);
            let t = lua.create_table()?;
            for id in achados(e, &quem) {
                t.push(objeto(lua, e, &a, Some(id))?)?;
            }
            Ok(t)
        });
        m.add_method("contar", |_, e, Curto(quem): Curto| {
            Ok(achados(e, &quem).len() as f64)
        });
        for nome in ["escrever", "write"] {
            m.add_method(nome, |lua, e, v: L| {
                pedir(e, Cmd::Escrever(escrito_como(lua, v)?));
                Ok(())
            });
        }
        for (nome, comp) in LUZES {
            m.add_method(nome, move |_, e, t: L| {
                pedir(e, Cmd::Campos(comp, campos(nome, &t)?));
                Ok(())
            });
        }
        for nome in ["darken", "escurecer"] {
            m.add_method(nome, |_, e, (quanto, dur): (f64, Option<f64>)| {
                let dur = dur.unwrap_or(0.0);
                if quanto.is_finite() && dur.is_finite() {
                    pedir(
                        e,
                        Cmd::Escurecer(quanto.clamp(0.0, 1.0), dur.clamp(0.0, 3600.0)),
                    );
                }
                Ok(())
            });
        }
        m.add_method("mudar_camada", |_, e, n: Option<Curto>| {
            pedir(e, Cmd::MudarCamada(n.map(|n| n.0).unwrap_or_default()));
            Ok(())
        });
        // Últimos dados: `lembrar` começa a guardar; `lembrado` devolve o objeto, ou como ele era quando sumiu.
        m.add_method("lembrar", |_, e, v: L| {
            if let Some(id) = id_de(&v) {
                pedir(e, Cmd::Lembrar(id));
            }
            Ok(())
        });
        m.add_method("lembrado", |lua, e, v: L| {
            let (a, id) = {
                let d = e.0.borrow();
                let id = match &v {
                    L::String(n) => d.guardados.borrow().get(&*n.to_str()?).copied(),
                    v => id_de(v),
                };
                (Rc::clone(&d.arvore), id)
            };
            let Some(id) = id else { return Ok(L::Nil) };
            if a.contains_key(&id) {
                return objeto(lua, e, &a, Some(id));
            }
            let l = Rc::clone(&e.0.borrow().lembrados);
            let l = l.borrow();
            let Some(v) = l.get(&id) else {
                return Ok(L::Nil);
            };
            let n = |k: &str| v["Transform"][k].as_f64().unwrap_or(0.0);
            entregar(
                lua,
                Objeto {
                    dono: e.clone(),
                    id,
                    nome: v["nome"].as_str().unwrap_or_default().to_string(),
                    visto: Cell::new((n("x"), n("y"))),
                },
            )
        });
        // Objeto novo, sem original: `e:criar{forma = "circulo", x = 10, y = 20, cor = {255, 0, 0}}`.
        metodo!(m, ["create", "criar"], |_, e, t: Table| {
            let mut o = Map::new();
            for par in t.pairs::<Curto, L>().take(32) {
                let (Curto(k), v) = par?;
                let v = completo(&v)
                    .ok_or_else(|| mlua::Error::runtime(format!("criar: `{k}` inválido")))?;
                o.insert(k, v);
            }
            let r = crate::nascer::objeto(&o);
            pedir(e, r.map_or_else(Cmd::Erro, |v| Cmd::Criar(Box::new(v))));
            Ok(())
        });
        for (nome, celula) in [("pintar", false), ("pintar_celula", true)] {
            m.add_method(
                nome,
                move |_, e, (Curto(mapa), x, y, k): (Curto, f64, f64, f64)| {
                    let itens = vec![(x, y, k)];
                    pedir(
                        e,
                        Cmd::Pintar {
                            mapa,
                            celula,
                            itens,
                        },
                    );
                    Ok(())
                },
            );
        }
        m.add_method("tamanho_do_mapa", |_, e, Curto(mapa): Curto| {
            // colunas, linhas, tamanho do tile e o canto de cima do mapa
            Ok(e.0
                .borrow()
                .mapas
                .get(&mapa)
                .map_or((0.0, 0.0, 0.0, 0.0, 0.0), |m| {
                    (m.colunas, m.linhas, m.tamanho, m.x, m.y)
                }))
        });
        // O tile no ponto do mundo, como estava no começo do passo (0 = vazio ou fora do mapa).
        m.add_method("tile_em", |_, e, (Curto(mapa), x, y): (Curto, f64, f64)| {
            let d = e.0.borrow();
            Ok(d.mapas.get(&mapa).map_or(0, |m| m.tile_em(x, y)))
        });
        // Variável do jogo que guarda um objeto; `nil` esvazia.
        m.add_method("guardar", |_, e, (Curto(nome), v): (Curto, L)| {
            let g = Rc::clone(&e.0.borrow().guardados);
            let mut g = g.borrow_mut();
            match id_de(&v) {
                Some(id) if g.len() < MAX_NOS || g.contains_key(&nome) => {
                    g.insert(nome, id);
                    pedir(e, Cmd::Lembrar(id));
                }
                _ => {
                    g.remove(&nome);
                }
            }
            Ok(())
        });
        m.add_method("guardado", |lua, e, Curto(nome): Curto| {
            let (a, id) = {
                let d = e.0.borrow();
                let id = d.guardados.borrow().get(&nome).copied();
                (Rc::clone(&d.arvore), id)
            };
            objeto(lua, e, &a, id)
        });
        // Vale a partir do passo seguinte ao `clonar`.
        m.add_method("ultima_copia", |lua, e, ()| {
            let (a, id) = {
                let d = e.0.borrow();
                let id = d
                    .guardados
                    .borrow()
                    .get(&super::chave_da_copia(d.id))
                    .copied();
                (Rc::clone(&d.arvore), id)
            };
            objeto(lua, e, &a, id)
        });
        // Está apertada agora? (Para o instante em que aperta, `quando("tecla", ...)`.)
        m.add_method("tecla", |_, e, Curto(n): Curto| {
            let n = super::eventos::tecla(&n);
            Ok(e.0.borrow().entrada_toda.teclas.contains(&n))
        });
        m.add_method("tela_apertada", |_, e, ()| {
            Ok(e.0.borrow().entrada_toda.tela)
        });
        m.add_method("tocar", |_, e, (Curto(n), v): (Curto, Option<f64>)| {
            pedir_som(e, n, v, false);
            Ok(())
        });
        m.add_method("musica", |_, e, (Curto(n), v): (Curto, Option<f64>)| {
            pedir_som(e, n, v, true);
            Ok(())
        });
        m.add_method("parar_musica", |_, e, ()| {
            pedir(e, Cmd::Jogo(pedidos::Pedido::PararMusica));
            Ok(())
        });
        // Vale no próximo passo, para todo `quando("aviso", nome, ...)` do jogo.
        m.add_method("avisar", |_, e, (Curto(n), v): (Curto, L)| {
            match completo(&v) {
                Some(j) => pedir(e, Cmd::Avisar(n, j)),
                None if v.is_nil() => pedir(e, Cmd::Avisar(n, Value::Null)),
                None => {
                    return Err(mlua::Error::runtime(
                        "avisar(nome, valor): o valor precisa ser número, texto, true/false ou tabela simples",
                    ))
                }
            }
            Ok(())
        });
        metodo!(m, ["emit", "emitir"], |_, e, Curto(n): Curto| {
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
        metodo!(m, ["clone", "clonar"], |lua,
                                         e,
                                         (modelo, x, y, vx, vy): (
            L,
            f64,
            f64,
            Option<f64>,
            Option<f64>
        )| {
            let vel = vx.zip(vy);
            match &modelo {
                L::String(n) => {
                    let modelo = Curto::from_lua(L::String(n.clone()), lua)?.0;
                    pedir(e, Cmd::Clonar { modelo, x, y, vel });
                }
                v => match id_de(v) {
                    Some(id) => pedir(e, Cmd::ClonarDe { id, x, y, vel }),
                    None => {
                        return Err(mlua::Error::runtime(
                            "clonar(o quê, x, y): use o nome, um modelo ou um objeto guardado",
                        ))
                    }
                },
            }
            Ok(())
        });
        metodo!(
            m,
            ["set_sprite", "trocar_sprite"],
            |_, e, Curto(a): Curto| {
                pedir(e, Cmd::Sprite(a));
                Ok(())
            }
        );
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
            |_, e, (Curto(prop), para, dur, opcoes): (Curto, L, f64, Option<Table>)| {
                let (alvo, p) = ler_interpolar(&prop, &para, dur, opcoes)?;
                if alvo.is_none() {
                    let id = e.0.borrow().id;
                    anotar(e, id, &prop, &para, dur);
                }
                pedir(e, Cmd::Prop(alvo, Box::new(p)));
                Ok(())
            },
        );
        // Atalhos do `interpolar` (ver `transicoes::atalho`); o tempo é opcional.
        fn atalho(nome: &str, campos: Vec<(&str, L)>) -> mlua::Result<Cmd> {
            let erro = |m: String| mlua::Error::runtime(m);
            let mut m = serde_json::Map::new();
            for (k, v) in campos {
                if v.is_nil() {
                    continue;
                }
                let v = completo(&v).ok_or_else(|| erro(format!("{nome}: `{k}` inválido")))?;
                m.insert(k.into(), v);
            }
            let p = crate::transicoes::atalho(nome, &m, "script").map_err(erro)?;
            Ok(Cmd::Prop(None, Box::new(p)))
        }
        metodo!(m, ["colorize", "colorir"], |_, e, (cor, dur): (L, L)| {
            pedir(e, atalho("colorir", vec![("cor", cor), ("duracao", dur)])?);
            Ok(())
        });
        metodo!(m, ["cover", "cobrir"], |_, e, (cor, dur): (L, L)| {
            pedir(e, atalho("cobrir", vec![("cor", cor), ("duracao", dur)])?);
            Ok(())
        });
        metodo!(m, ["rainbow", "arco_iris"], |_, e, s: L| {
            pedir(e, atalho("arco_iris", vec![("segundos", s)])?);
            Ok(())
        });
        metodo!(m, ["enable", "ligar"], |_, e, (o_que, id): (L, L)| {
            pedir(e, atalho("ligar", vec![("o_que", o_que), ("id", id)])?);
            Ok(())
        });
        metodo!(m, ["disable", "desligar"], |_, e, (o_que, id): (L, L)| {
            pedir(e, atalho("desligar", vec![("o_que", o_que), ("id", id)])?);
            Ok(())
        });
        metodo!(m, ["set_ui", "mudar_ui"], |lua,
                                            e,
                                            (id, campo, v, dur): (
            L,
            L,
            L,
            L
        )| {
            let v = match (&campo, &v) {
                (L::String(c), L::String(t)) if c.to_str()? == "texto" => {
                    L::String(lua.create_string(crate::linguas::traduzir(&t.to_str()?))?)
                }
                _ => v,
            };
            let c = vec![("id", id), ("campo", campo), ("valor", v), ("duracao", dur)];
            pedir(e, atalho("mudar_ui", c)?);
            Ok(())
        });
        // `nil` = o elemento não existe. O que ele não escreveu vale o padrão do player.
        metodo!(m, ["get_ui", "ler_ui"], |lua,
                                          e,
                                          (Curto(id), Curto(campo)): (
            Curto,
            Curto
        )| {
            let d = e.0.borrow();
            let Some(el) = d.visto.ui.get(&id) else {
                return Ok(L::Nil);
            };
            let v = campo.split('.').try_fold(el, |v, k| v.get(k));
            match (v, campo.as_str()) {
                (Some(v), _) => para_lua(lua, v, 0),
                (None, "opacidade" | "alfa") => Ok(L::Number(1.0)),
                (None, "visivel") => Ok(L::Boolean(true)),
                (None, "x" | "y") => Ok(L::Number(0.0)),
                (None, _) => Ok(L::Nil),
            }
        });
        // 1000 → "1K"
        metodo!(m, ["shorten", "abreviar"], |_, _e, n: f64| Ok(
            crate::hud_jogo::abreviar_numero(n)
        ));
        metodo!(m, ["destroy", "destruir"], |_, e, ()| {
            pedir(e, Cmd::Destruir);
            Ok(())
        });
        metodo!(m, ["stop", "parar"], |_, e, ()| {
            pedir(e, Cmd::Parar);
            Ok(())
        });
        metodo!(m, ["go_to_scene", "ir_para"], |_,
                                                e,
                                                (Curto(n), t, d): (
            Curto,
            Option<Curto>,
            Option<f64>
        )| {
            pedir_jogo(e, pedidos::ir_para(&n, t.as_ref().map(|t| t.0.as_str()), d));
            Ok(())
        });
        for nome in ["ritmo", "time_scale"] {
            m.add_method(nome, |_, e, (v, d): (f64, Option<f64>)| {
                let p = crate::ritmo::conferir(v, d).map_err(mlua::Error::runtime)?;
                pedir(e, Cmd::Ritmo(p));
                Ok(())
            });
        }
        metodo!(m, ["animate", "animar"], |_, e, Curto(n): Curto| {
            pedir(e, Cmd::Animar(n));
            Ok(())
        });
        metodo!(m, ["restart_scene", "reiniciar_cena"], |_, e, ()| {
            pedir(e, Cmd::Jogo(pedidos::Pedido::Reiniciar));
            Ok(())
        });
        metodo!(m, ["dialogue", "dialogo"], |_, e, Curto(n): Curto| {
            pedir(e, Cmd::Jogo(pedidos::Pedido::Dialogo(n)));
            Ok(())
        });
        metodo!(m, ["pause", "pausar"], |_, e, ()| {
            pedir(e, Cmd::Jogo(pedidos::Pedido::Pausar));
            Ok(())
        });
        metodo!(m, ["save_game", "salvar_jogo"], |_, e, ()| {
            pedir(e, Cmd::Jogo(pedidos::Pedido::Salvar));
            Ok(())
        });
        metodo!(m, ["load_game", "carregar_jogo"], |_, e, ()| {
            pedir(e, Cmd::Jogo(pedidos::Pedido::Carregar));
            Ok(())
        });
        metodo!(m, ["new_game", "novo_jogo"], |_, e, ()| {
            pedir(e, Cmd::Jogo(pedidos::Pedido::NovoJogo));
            Ok(())
        });
        metodo!(m, ["is_mobile", "no_celular"], |_, e, ()| Ok(e
            .0
            .borrow()
            .mira
            .celular()));
        metodo!(m, ["aim", "mira"], |_,
                                     e,
                                     (joystick, x, y): (
            Option<Curto>,
            Option<f64>,
            Option<f64>
        )| {
            let d = e.0.borrow();
            let j = joystick.map_or(String::new(), |j| j.0);
            Ok(d.mira.angulo(&j, (x.unwrap_or(d.x), y.unwrap_or(d.y))))
        });
        metodo!(m, ["has_saved_game", "tem_jogo_salvo"], |_, e, ()| Ok(e
            .0
            .borrow()
            .tem_save));
        metodo!(m, ["shake", "tremer"], |_,
                                         e,
                                         (forca, dur): (
            Option<f64>,
            Option<f64>
        )| {
            let mut o = Map::new();
            o.insert("forca".into(), json!(forca.unwrap_or(8.0)));
            o.insert("duracao".into(), json!(dur.unwrap_or(0.4)));
            pedir_jogo(e, pedidos::efeito("tremer", o));
            Ok(())
        });
        metodo!(m, ["effect", "efeito"], |_,
                                          e,
                                          (Curto(tipo), t): (
            Curto,
            Option<Table>
        )| {
            let o = t
                .map(|t| tabela(t, "efeito"))
                .transpose()?
                .unwrap_or_default();
            pedir_jogo(e, pedidos::efeito(&tipo, o));
            Ok(())
        });
        metodo!(m, ["particles", "particulas"], |_,
                                                 e,
                                                 (Curto(n), x, y, op): (
            Curto,
            Option<f64>,
            Option<f64>,
            Option<Table>
        )| {
            let onde = x.zip(y).filter(|(x, y)| x.is_finite() && y.is_finite());
            let op = op.map(|t| tabela(t, "particulas")).transpose()?;
            pedir(e, Cmd::Particulas(n, onde, op));
            Ok(())
        });
        metodo!(
            m,
            ["camera_follow", "camera_seguir"],
            |_, e, n: Option<Curto>| {
                let n = n.map_or_else(String::new, |c| c.0);
                pedir(e, Cmd::Camera(pedidos::Camera::Seguir(n)));
                Ok(())
            }
        );
        metodo!(m, ["camera_zoom"], |_, e, (z, d): (f64, Option<f64>)| {
            let r = pedidos::Camera::zoom(z, d.unwrap_or(0.0));
            pedir(e, r.map_or_else(Cmd::Erro, Cmd::Camera));
            Ok(())
        });
        metodo!(m, ["open_interface", "abrir_interface"], |_,
                                                           e,
                                                           (
            Curto(n),
            ef,
            d,
        ): (
            Curto,
            Option<Curto>,
            Option<f64>
        )| {
            pedir_interface(e, Acao::Abrir, &n, ef, d);
            Ok(())
        });
        metodo!(m, ["close_interface", "fechar_interface"], |_,
                                                             e,
                                                             (
            Curto(n),
            ef,
            d,
        ): (
            Curto,
            Option<Curto>,
            Option<f64>
        )| {
            pedir_interface(e, Acao::Fechar, &n, ef, d);
            Ok(())
        });
        metodo!(
            m,
            ["switch_interface", "trocar_interface"],
            |_, e, (Curto(n), ef, d): (Curto, Option<Curto>, Option<f64>)| {
                pedir_interface(e, Acao::Trocar, &n, ef, d);
                Ok(())
            }
        );
        metodo!(
            m,
            ["is_interface_open", "interface_aberta"],
            |_, e, Curto(n): Curto| Ok(e.0.borrow().abertas.contains(&n))
        );
        metodo!(m, ["save", "salvar"], |_, e, (Curto(k), v): (Curto, L)| {
            if let Some(j) = simples(&v) {
                let mut d = e.0.borrow_mut();
                // Mesmo teto dos scripts Rhai.
                if d.mem.len() < 64 || d.mem.contains_key(&k) {
                    d.mem.insert(k, j);
                }
            }
            Ok(())
        });
        metodo!(m, ["load", "obter"], |lua, e, Curto(k): Curto| leitura(
            lua,
            e.0.borrow().mem.get(&k)
        ));

        // Escrita em `estado.dados`; posições começam em 1, como as tabelas do Lua.
        // O script já enxerga em `dados` o que acabou de escrever.
        let cmd = |lua: &Lua, e: &Ent, n: String, op: crate::dados::Op| {
            if let Some(a) = lua.app_data_ref::<Atual>() {
                let mut f = a.foto.borrow_mut();
                let novo = crate::dados::calcular(&f.0, &n, &op).ok();
                if let Some((v, _)) = novo {
                    *f = (v, None, Rc::new(()));
                }
            }
            pedir(e, Cmd::Dados(n, op));
        };
        fn erro(e: &Ent, f: &str) {
            pedir(e, Cmd::Erro(format!("{f}: valor ou posição inválida")));
        }
        fn posicao(v: &L) -> Option<usize> {
            numero(v)
                .filter(|i| *i >= 1.0 && i.fract() == 0.0)
                .map(|i| i as usize - 1)
        }
        m.add_method(
            "dados_empurrar",
            move |lua, e, (Curto(n), v): (Curto, L)| {
                match completo(&v) {
                    Some(j) => cmd(lua, e, n, crate::dados::Op::Empurrar(j)),
                    None => erro(e, "dados_empurrar"),
                }
                Ok(())
            },
        );
        m.add_method("dados_remover", move |lua, e, (Curto(n), i): (Curto, L)| {
            match posicao(&i) {
                Some(p) => cmd(lua, e, n, crate::dados::Op::Remover(p)),
                None => erro(e, "dados_remover"),
            }
            Ok(())
        });
        m.add_method("dados_limpar", move |lua, e, Curto(n): Curto| {
            cmd(lua, e, n, crate::dados::Op::Limpar);
            Ok(())
        });
        m.add_method(
            "dados_definir",
            move |lua, e, (Curto(n), k, v): (Curto, L, L)| {
                match (&k, completo(&v)) {
                    (L::String(k), Some(j)) => cmd(
                        lua,
                        e,
                        n,
                        crate::dados::Op::DefinirChave(k.to_str()?.to_string(), j),
                    ),
                    (k, Some(j)) => match posicao(k) {
                        Some(p) => cmd(lua, e, n, crate::dados::Op::DefinirIndice(p, j)),
                        None => erro(e, "dados_definir"),
                    },
                    _ => erro(e, "dados_definir"),
                }
                Ok(())
            },
        );
        m.add_method(
            "dados_apagar",
            move |lua, e, (Curto(n), Curto(k)): (Curto, Curto)| {
                cmd(lua, e, n, crate::dados::Op::Apagar(k));
                Ok(())
            },
        );
        m.add_method(
            "dados_somar",
            move |lua, e, (Curto(n), Curto(k), v): (Curto, Curto, f64)| {
                cmd(lua, e, n, crate::dados::Op::Somar(k, v));
                Ok(())
            },
        );
    }
}

#[cfg(test)]
mod testes;
#[cfg(test)]
mod testes_eventos;
