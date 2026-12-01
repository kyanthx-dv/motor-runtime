//! CONGELADO: a implementação do hospedeiro agora vive em `crates/runtime-scripts` (P2). Este spike só preserva as
//! medições de custo já feitas no Redmi e será removido quando o `medir --script` (P3) as substituir.
//!
//! Spike: o wasmi (interpretador WebAssembly em Rust puro) como hospedeiro de convidados com limite rígido por *fuel*.
//! Pergunta única: no alvo (computador e `aarch64-linux-android`), o fuel interrompe um laço infinito de forma
//! determinística, os comandos da execução interrompida são descartados por inteiro, e quanto custa executar?
//! NÃO decide o runtime definitivo e não integra scripts. Limites implementados e testados aqui: fuel por execução,
//! memória linear (`StoreLimits`: 16 páginas = 1 MiB), chamadas ao hospedeiro (teto + custo de fuel por chamada),
//! comandos por execução e prazo de tempo de parede (verificado DEPOIS da execução: o fuel é a barreira que interrompe;
//! o prazo só descarta e conta como falha uma execução que demorou demais).
//!
//!   spike-wasmi [--amostras N]
//!
//! Política testada (ver `contracts/CONTRATO.md`): execução interrompida => descarta os comandos dela, joga fora a
//! instância (reinício do zero na próxima), 3 falhas em 10 s desativa o script.

use runtime_core::Cena;
use serde_json::Value;
use std::time::{Duration, Instant};
use wasmi::{
    Caller, Config, Engine, Error, Instance, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
};

const MAX_CMDS: usize = 1000; // igual a MAX_COMANDOS do núcleo
const MAX_CHAMADAS: usize = 2000; // chamadas ao hospedeiro por execução (comandos incluídos)
const CUSTO_CHAMADA: u64 = 50; // fuel extra cobrado por chamada ao hospedeiro
const PAGINAS_MAX: usize = 16; // 1 MiB de memória linear por convidado

const WAT: &str = r#"
(module
  (import "env" "cmd" (func $cmd (param i32 i32 i32)))
  (import "env" "ler" (func $ler (param i32) (result i32)))
  (memory (export "mem") 1)
  (global $sink (mut i32) (i32.const 0))
  (func (export "vazio") (param i32))
  (func (export "soma") (param $n i32)
    (local $i i32) (local $acc i32)
    (loop $l
      (local.set $acc (i32.add (local.get $acc) (local.get $i)))
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br_if $l (i32.lt_u (local.get $i) (local.get $n))))
    (global.set $sink (local.get $acc)))
  ;; emite n comandos: definir Velocity.vx do id (i+1) para i+10
  (func (export "comandos") (param $n i32)
    (local $i i32)
    (loop $l
      (call $cmd (i32.const 1) (i32.add (local.get $i) (i32.const 1)) (i32.add (local.get $i) (i32.const 10)))
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br_if $l (i32.lt_u (local.get $i) (local.get $n)))))
  ;; emite 1 comando (id 1 := 99) e depois nunca termina
  (func (export "laco_infinito") (param i32)
    (call $cmd (i32.const 1) (i32.const 1) (i32.const 99))
    (loop $l (br $l)))
  ;; tenta crescer a memória sem parar (ignora o resultado)
  (func (export "grow_laco") (param i32)
    (loop $l (drop (memory.grow (i32.const 1))) (br $l)))
  ;; chama o hospedeiro sem parar
  (func (export "chamadas_laco") (param i32)
    (loop $l (drop (call $ler (i32.const 1))) (br $l))))
"#;

type Cmd = (i32, i32, i32);

struct Estado {
    cmds: Vec<Cmd>,
    chamadas: usize,
    limites: StoreLimits,
}

struct Hospedeiro {
    engine: Engine,
    modulo: Module,
    linker: Linker<Estado>,
}

#[derive(Debug, PartialEq)]
enum Resultado {
    Ok {
        cmds: Vec<Cmd>,
        fuel: u64,
    },
    SemFuel {
        descartados: usize,
        fuel: u64,
    },
    Limite {
        que: &'static str,
        descartados: usize,
        fuel: u64,
    },
    Prazo {
        descartados: usize,
    },
    Falha(String),
}

impl Hospedeiro {
    fn novo() -> Hospedeiro {
        let wasm = wat::parse_str(WAT).expect("wat");
        let mut cfg = Config::default();
        cfg.consume_fuel(true);
        let engine = Engine::new(&cfg);
        let modulo = Module::new(&engine, &wasm[..]).expect("módulo");
        let mut linker = <Linker<Estado>>::new(&engine);
        linker
            .func_wrap(
                "env",
                "cmd",
                |mut c: Caller<'_, Estado>, op: i32, a: i32, b: i32| -> Result<(), Error> {
                    entrar_no_hospedeiro(&mut c)?;
                    if c.data().cmds.len() >= MAX_CMDS {
                        return Err(Error::new("limite:comandos"));
                    }
                    c.data_mut().cmds.push((op, a, b));
                    Ok(())
                },
            )
            .expect("import cmd");
        linker
            .func_wrap(
                "env",
                "ler",
                |mut c: Caller<'_, Estado>, x: i32| -> Result<i32, Error> {
                    entrar_no_hospedeiro(&mut c)?;
                    Ok(x.wrapping_mul(2))
                },
            )
            .expect("import ler");
        Hospedeiro {
            engine,
            modulo,
            linker,
        }
    }

    /// Instância nova = reinício do zero (nenhum estado do convidado sobrevive).
    fn instanciar(&self) -> (Store<Estado>, Instance) {
        self.instanciar_com(false)
    }

    /// `trap_grow`: se verdadeiro, negar um `memory.grow` vira erro (trap) em vez de devolver -1.
    fn instanciar_com(&self, trap_grow: bool) -> (Store<Estado>, Instance) {
        let limites = StoreLimitsBuilder::new()
            .memory_size(PAGINAS_MAX * 65536)
            .table_elements(1000)
            .instances(1)
            .tables(1)
            .memories(1)
            .trap_on_grow_failure(trap_grow)
            .build();
        let mut store = Store::new(
            &self.engine,
            Estado {
                cmds: Vec::new(),
                chamadas: 0,
                limites,
            },
        );
        store.limiter(|e| &mut e.limites);
        let inst = self
            .linker
            .instantiate_and_start(&mut store, &self.modulo)
            .expect("instanciar");
        (store, inst)
    }
}

/// Toda chamada do convidado ao hospedeiro passa por aqui: conta, aplica o teto e cobra fuel.
fn entrar_no_hospedeiro(c: &mut Caller<'_, Estado>) -> Result<(), Error> {
    c.data_mut().chamadas += 1;
    if c.data().chamadas > MAX_CHAMADAS {
        return Err(Error::new("limite:chamadas"));
    }
    match c.get_fuel() {
        Ok(f) if f >= CUSTO_CHAMADA => {
            if c.set_fuel(f - CUSTO_CHAMADA).is_err() {
                return Err(Error::new("limite:fuel-no-hospedeiro"));
            }
        }
        _ => return Err(Error::new("limite:fuel-no-hospedeiro")),
    }
    Ok(())
}

fn chamar(
    store: &mut Store<Estado>,
    inst: &Instance,
    nome: &str,
    arg: i32,
    orcamento: u64,
) -> Resultado {
    chamar_prazo(store, inst, nome, arg, orcamento, None)
}

fn chamar_prazo(
    store: &mut Store<Estado>,
    inst: &Instance,
    nome: &str,
    arg: i32,
    orcamento: u64,
    prazo: Option<Duration>,
) -> Resultado {
    store.data_mut().cmds.clear();
    store.data_mut().chamadas = 0;
    store.set_fuel(orcamento).expect("fuel");
    let f = inst
        .get_typed_func::<i32, ()>(&*store, nome)
        .expect("export");
    let inicio = Instant::now();
    let r = f.call(&mut *store, arg);
    let restante = store.get_fuel().expect("fuel");
    let consumido = orcamento - restante;
    match r {
        Ok(()) => {
            let cmds = std::mem::take(&mut store.data_mut().cmds);
            if prazo.is_some_and(|p| inicio.elapsed() > p) {
                return Resultado::Prazo {
                    descartados: cmds.len(),
                };
            }
            Resultado::Ok {
                cmds,
                fuel: consumido,
            }
        }
        Err(e) => {
            let n = store.data().cmds.len();
            store.data_mut().cmds.clear(); // descarte: nada desta execução chega ao núcleo
            let msg = e.to_string();
            if let Some(que) = [
                "limite:comandos",
                "limite:chamadas",
                "limite:fuel-no-hospedeiro",
            ]
            .into_iter()
            .find(|t| msg.contains(t))
            {
                Resultado::Limite {
                    que,
                    descartados: n,
                    fuel: consumido,
                }
            } else if msg.to_lowercase().contains("fuel") {
                Resultado::SemFuel {
                    descartados: n,
                    fuel: consumido,
                }
            } else {
                Resultado::Falha(msg)
            }
        }
    }
}

fn lote_json(cmds: &[Cmd]) -> String {
    let ops: Vec<String> = cmds
        .iter()
        .map(|&(_, id, v)| {
            format!(r#"{{"op":"definir","id":{id},"comp":"Velocity","campo":"vx","valor":{v}}}"#)
        })
        .collect();
    format!("[{}]", ops.join(","))
}

fn cena() -> Cena {
    let mut c = Cena::nova();
    for _ in 0..20 {
        let e: Value = serde_json::from_str(
            r#"{"nome":"e","Transform":{"x":0,"y":0},"Velocity":{"vx":0,"vy":0}}"#,
        )
        .expect("entidade");
        c.create(&e).expect("create");
    }
    c
}

fn aplicar(c: &mut Cena, cmds: &[Cmd]) {
    let lote: Value = serde_json::from_str(&lote_json(cmds)).expect("lote");
    c.aplicar_comandos(&lote).expect("aplicar");
}

fn s_paginas(store: &Store<Estado>, inst: &Instance) -> usize {
    inst.get_memory(store, "mem").expect("mem").data_size(store) / 65536
}

fn vx(c: &Cena, id: u64) -> f64 {
    c.numero(id, "Velocity", "vx").expect("vx")
}

/// Política: 3 falhas em 10 s desativam o script.
struct Politica {
    falhas: Vec<Instant>,
    desativado: bool,
}

impl Politica {
    fn falhou(&mut self, agora: Instant) {
        self.falhas.push(agora);
        self.falhas
            .retain(|t| agora.saturating_duration_since(*t) <= Duration::from_secs(10));
        if self.falhas.len() >= 3 {
            self.desativado = true;
        }
    }
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    s[((p * s.len() as f64) as usize).min(s.len() - 1)]
}

fn linha(nome: &str, v: &[f64]) -> String {
    let max = v.iter().cloned().fold(0.0, f64::max);
    format!(
        "{nome}: n {} p50 {:.1} p95 {:.1} p99 {:.1} max {:.1} µs\n",
        v.len(),
        pct(v, 0.5),
        pct(v, 0.95),
        pct(v, 0.99),
        max
    )
}

fn us(d: Duration) -> f64 {
    d.as_secs_f64() * 1e6
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: usize = args
        .iter()
        .position(|a| a == "--amostras")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(1000);
    let mut out = format!(
        "Spike wasmi (fuel) — alvo {}-{}, {} amostras\n",
        std::env::consts::ARCH,
        std::env::consts::OS,
        n
    );
    let h = Hospedeiro::novo();

    // 1) convidado normal: comandos aplicados, atomicamente, no núcleo
    let mut c = cena();
    let (mut s, i) = h.instanciar();
    let normal = chamar(&mut s, &i, "comandos", 20, 10_000_000);
    let Resultado::Ok { cmds, fuel } = normal else {
        panic!("convidado normal falhou: {normal:?}");
    };
    assert_eq!(cmds.len(), 20);
    aplicar(&mut c, &cmds);
    assert_eq!(vx(&c, 1), 10.0);
    assert_eq!(vx(&c, 20), 29.0);
    out += &format!(
        "[ok] convidado normal: 20 comandos aplicados; fuel consumido {fuel}; vx(1)=10, vx(20)=29\n"
    );

    // 2) laço infinito: interrompido pelo fuel; comandos descartados; núcleo intacto
    let (mut s, i) = h.instanciar();
    let r = chamar(&mut s, &i, "laco_infinito", 0, 100_000);
    let Resultado::SemFuel { descartados, fuel } = r else {
        panic!("laço infinito não foi interrompido por fuel: {r:?}");
    };
    assert_eq!(descartados, 1);
    assert_eq!(vx(&c, 1), 10.0, "comando da execução interrompida vazou");
    out += &format!(
        "[ok] laço infinito: interrompido por falta de fuel (orçamento 100000, consumido {fuel}), 1 comando descartado, vx(1) continua 10 (não virou 99)\n"
    );

    // 3) determinismo: mesmas entradas => mesmo ponto de interrupção, em instâncias e motores novos
    let mut vistos = Vec::new();
    for _ in 0..50 {
        let hh = Hospedeiro::novo(); // motor novo a cada execução
        let (mut s, i) = hh.instanciar();
        vistos.push(chamar(&mut s, &i, "comandos", 1_000_000, 4_000));
    }
    let Resultado::SemFuel { descartados, fuel } = &vistos[0] else {
        panic!("esperava SemFuel, veio {:?}", vistos[0]);
    };
    assert!(
        vistos.iter().all(|r| r == &vistos[0]),
        "interrupção não determinística"
    );
    out += &format!(
        "[ok] determinismo: 50 execuções (motores e instâncias novos) pararam todas após {descartados} comandos, fuel {fuel}\n"
    );

    // 4) política: 3 falhas em 10 s desativam (relógio simulado)
    let t0 = Instant::now();
    let mut p = Politica {
        falhas: Vec::new(),
        desativado: false,
    };
    p.falhou(t0);
    p.falhou(t0 + Duration::from_secs(4));
    assert!(!p.desativado);
    p.falhou(t0 + Duration::from_secs(9));
    assert!(p.desativado);
    out += "[ok] política: 3 falhas em 10 s desativam; 2 não\n";

    // 4b) limites: comandos, chamadas ao hospedeiro, memória (memory.grow em laço), prazo
    let uma = |nome: &str, arg: i32, orc: u64, trap: bool| {
        let (mut s, i) = h.instanciar_com(trap);
        let r = chamar(&mut s, &i, nome, arg, orc);
        let pags = s_paginas(&s, &i);
        (r, pags)
    };
    // comandos: o 1001º é recusado; nada da execução chega ao núcleo
    let (r, _) = uma("comandos", 5000, 10_000_000, false);
    let Resultado::Limite {
        que, descartados, ..
    } = &r
    else {
        panic!("esperava limite de comandos, veio {r:?}");
    };
    assert_eq!((*que, *descartados), ("limite:comandos", MAX_CMDS));
    out += &format!(
        "[ok] limite de comandos: {que}, {descartados} comandos descartados (teto {MAX_CMDS})\n"
    );
    // chamadas ao hospedeiro em laço: o teto interrompe muito antes do fuel acabar
    let (r, _) = uma("chamadas_laco", 0, 10_000_000, false);
    let Resultado::Limite { que, fuel, .. } = &r else {
        panic!("esperava limite de chamadas, veio {r:?}");
    };
    assert_eq!(*que, "limite:chamadas");
    assert!(
        *fuel < 1_000_000,
        "teto de chamadas deveria parar bem antes do fuel: {fuel}"
    );
    out += &format!("[ok] chamadas ao hospedeiro em laço: {que} após {MAX_CHAMADAS} chamadas, fuel consumido {fuel} de 10000000 (custo {CUSTO_CHAMADA} por chamada)\n");
    for nome in ["comandos", "chamadas_laco"] {
        let ref0 = uma(nome, 5000, 10_000_000, false).0;
        for _ in 0..20 {
            assert_eq!(
                uma(nome, 5000, 10_000_000, false).0,
                ref0,
                "{nome} não determinístico"
            );
        }
    }
    out += "[ok] determinismo dos dois tetos: 20 repetições iguais cada\n";
    // memory.grow em laço: o limite nega o crescimento (devolve -1); o fuel encerra o laço; tamanho nunca passa do teto
    let (r, pags) = uma("grow_laco", 0, 100_000, false);
    assert!(matches!(r, Resultado::SemFuel { .. }), "grow_laco: {r:?}");
    assert_eq!(
        pags, PAGINAS_MAX,
        "memória passou do teto ou não chegou nele"
    );
    for _ in 0..20 {
        let (r2, p2) = uma("grow_laco", 0, 100_000, false);
        assert_eq!(
            (r2, p2),
            (
                Resultado::SemFuel {
                    descartados: 0,
                    fuel: match &r {
                        Resultado::SemFuel { fuel, .. } => *fuel,
                        _ => 0,
                    }
                },
                PAGINAS_MAX
            )
        );
    }
    out += &format!("[ok] memory.grow em laço: crescimento negado em {PAGINAS_MAX} páginas ({} KiB), laço encerrado por fuel, 20 repetições iguais\n", PAGINAS_MAX * 64);
    // variante: negar o crescimento vira erro (trap) e a execução é descartada como falha
    let (r, pags) = uma("grow_laco", 0, 100_000, true);
    let Resultado::Falha(msg) = &r else {
        panic!("esperava falha por memória, veio {r:?}");
    };
    assert_eq!(pags, PAGINAS_MAX);
    out += &format!(
        "[ok] memory.grow negado com trap: falha descartada ({msg}), memória em {pags} páginas\n"
    );
    // prazo de tempo de parede: execução que termina mas demora demais é descartada (checagem posterior)
    let (mut s, i) = h.instanciar();
    let r = chamar_prazo(
        &mut s,
        &i,
        "soma",
        5_000_000,
        1_000_000_000,
        Some(Duration::from_millis(1)),
    );
    assert!(matches!(r, Resultado::Prazo { .. }), "prazo: {r:?}");
    out += "[ok] prazo de 1 ms: execução longa (soma de 5 milhões) descartada depois de terminar, contada como falha\n";

    // 5) custo básico
    let (mut s, i) = h.instanciar();
    let mut v = Vec::new();
    for k in 0..(n + 100) {
        let a = Instant::now();
        let _ = h.instanciar();
        if k >= 100 {
            v.push(us(a.elapsed()));
        }
    }
    out += &linha("instanciar (reinício do zero: Store + instância)", &v);

    let medir = |nome: &str, f: &mut dyn FnMut() -> ()| {
        let mut v = Vec::new();
        for k in 0..(n + 100) {
            let a = Instant::now();
            f();
            if k >= 100 {
                v.push(us(a.elapsed()));
            }
        }
        linha(nome, &v)
    };
    out += &medir("chamada vazia (set_fuel + chamar + ler fuel)", &mut || {
        chamar(&mut s, &i, "vazio", 0, 1_000_000);
    });
    let mut fuel_soma = 0;
    out += &medir(
        "soma(1000): laço de 1000 iterações no convidado",
        &mut || {
            if let Resultado::Ok { fuel, .. } = chamar(&mut s, &i, "soma", 1000, 10_000_000) {
                fuel_soma = fuel;
            }
        },
    );
    let mut cc = cena();
    out += &medir(
        "20 comandos: convidado + JSON + aplicar_comandos no núcleo",
        &mut || {
            if let Resultado::Ok { cmds, .. } = chamar(&mut s, &i, "comandos", 20, 10_000_000) {
                aplicar(&mut cc, &cmds);
            }
        },
    );
    out += &format!("fuel de soma(1000): {fuel_soma}\n");

    for orc in [100_000u64, 1_000_000] {
        let mut v = Vec::new();
        for k in 0..(n.min(300) + 50) {
            let (mut s2, i2) = h.instanciar();
            let a = Instant::now();
            let r = chamar(&mut s2, &i2, "laco_infinito", 0, orc);
            let t = us(a.elapsed());
            assert!(matches!(r, Resultado::SemFuel { .. }));
            if k >= 50 {
                v.push(t);
            }
        }
        out += &linha(
            &format!("interromper laço infinito com fuel {orc} (chamada até o erro)"),
            &v,
        );
        out += &format!(
            "    taxa aproximada: {:.1} milhões de fuel/s (p50)\n",
            orc as f64 / pct(&v, 0.5)
        );
    }
    out += "Provisório: spike descartável; ver contracts/ABI-NATIVA.md para limites.";
    println!("{out}");
}
