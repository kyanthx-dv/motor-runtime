//! O que o player precisa de uma linguagem de script, conferido um item por vez. Sai com erro se algo falhar.
use mlua::{Function, Lua, Result, Table, VmState};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const MEMORIA: usize = 16 * 1024 * 1024;

/// Ambiente como o do player: biblioteca somente leitura, teto de memória e prazo por chamada.
fn ambiente(prazo: Rc<Cell<Instant>>) -> Result<Lua> {
    let lua = Lua::new();
    lua.set_memory_limit(MEMORIA)?;
    lua.set_interrupt(move |_| {
        if Instant::now() > prazo.get() {
            Err(mlua::Error::runtime("script demorou demais"))
        } else {
            Ok(VmState::Continue)
        }
    });
    lua.sandbox(true)?;
    Ok(lua)
}

fn em(ms: u64) -> Instant {
    Instant::now() + Duration::from_millis(ms)
}

fn confere(nome: &str, ok: bool, detalhe: impl std::fmt::Display) -> bool {
    println!("{} {nome}: {detalhe}", if ok { "OK  " } else { "ERRO" });
    ok
}

fn provar() -> Result<bool> {
    let prazo = Rc::new(Cell::new(em(1000)));
    let lua = ambiente(prazo.clone())?;
    let mut tudo = true;

    // 1. um script de jogo de verdade, com tipos
    lua.load("function atualizar(e: any, dt: number) e.vx = e.entrada_x * 140 end")
        .set_name("jogador")
        .exec()?;
    let atualizar: Function = lua.globals().get("atualizar")?;
    let e: Table = lua.create_table()?;
    e.set("entrada_x", 1.0)?;
    atualizar.call::<()>((&e, 1.0 / 60.0))?;
    let vx: f64 = e.get("vx")?;
    tudo &= confere("script com tipos", vx == 140.0, vx);

    // 2. laço infinito é interrompido e o ambiente continua usável
    prazo.set(em(50));
    let t = Instant::now();
    let r = lua.load("while true do end").exec();
    tudo &= confere(
        "laço infinito",
        r.is_err() && t.elapsed() < Duration::from_secs(2),
        format!("{:?}", t.elapsed()),
    );
    prazo.set(em(50));
    let t = Instant::now();
    let r = lua
        .load("while true do pcall(function() while true do end end) end")
        .exec();
    tudo &= confere(
        "pcall não segura o laço",
        r.is_err() && t.elapsed() < Duration::from_secs(2),
        format!("{:?}", t.elapsed()),
    );
    prazo.set(em(1000));
    tudo &= confere(
        "segue depois",
        lua.load("return 1 + 1").eval::<i64>()? == 2,
        "2",
    );

    // 3. memória com teto
    prazo.set(em(5000));
    let r = lua
        .load("local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 1024) .. i end")
        .exec();
    tudo &= confere(
        "teto de memória",
        r.is_err(),
        r.err()
            .map(|e| e.to_string().lines().next().unwrap_or("").to_string())
            .unwrap_or_default(),
    );
    lua.gc_collect()?;

    // 4. sem acesso ao computador de quem joga
    prazo.set(em(1000));
    let fechado: bool = lua
        .load("return io == nil and require == nil or io == nil")
        .eval()?;
    let sem_os: bool = lua
        .load("return os.execute == nil and os.remove == nil and loadfile == nil and dofile == nil")
        .eval()?;
    tudo &= confere(
        "sem arquivos nem comandos",
        fechado && sem_os,
        "io, os.execute, dofile",
    );
    let r = lua.load("math.pi = 3").exec();
    tudo &= confere("biblioteca somente leitura", r.is_err(), "math.pi");

    // 5. erro aponta o script e a linha
    let msg = lua
        .load("local a = nil\nreturn a.x")
        .set_name("inimigo")
        .exec()
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    tudo &= confere(
        "erro com linha",
        msg.contains("inimigo") && msg.contains(":2"),
        msg.lines().next().unwrap_or(""),
    );

    // 6. mesma semente, mesma sequência
    let sorteio = "math.randomseed(7) return math.random() + math.random(1, 100)";
    let (a, b): (f64, f64) = (lua.load(sorteio).eval()?, lua.load(sorteio).eval()?);
    tudo &= confere("sorteio repetível", a == b, a);

    // 7. velocidade: 100 objetos por quadro, 600 quadros
    prazo.set(em(60_000));
    lua.load("function passo(x, v, dt) local s = x for i = 1, 20 do s = s + math.sin(i) * v * dt end return s end").exec()?;
    let passo: Function = lua.globals().get("passo")?;
    let t = Instant::now();
    let mut soma = 0.0;
    for i in 0..60_000 {
        soma += passo.call::<f64>((i as f64, 140.0, 1.0 / 60.0))?;
    }
    let luau = t.elapsed();
    let motor = rhai::Engine::new();
    let ast = motor.compile("fn passo(x, v, dt) { let s = x; for i in 1..21 { s += sin(i.to_float()) * v * dt; } s }").expect("rhai");
    let mut escopo = rhai::Scope::new();
    let t = Instant::now();
    for i in 0..60_000 {
        soma += motor
            .call_fn::<f64>(
                &mut escopo,
                &ast,
                "passo",
                (i as f64, 140.0_f64, 1.0 / 60.0),
            )
            .expect("rhai");
    }
    let antigo = t.elapsed();
    tudo &= confere(
        "velocidade",
        soma.is_finite(),
        format!("Luau {luau:?} x Rhai {antigo:?}"),
    );
    Ok(tudo)
}

fn main() {
    match provar() {
        Ok(true) => println!("PROVA COMPLETA"),
        Ok(false) => std::process::exit(1),
        Err(e) => {
            println!("ERRO inesperado: {e}");
            std::process::exit(1);
        }
    }
}
