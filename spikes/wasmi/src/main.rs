//! Spike: o wasmi (interpretador WebAssembly em Rust puro) como hospedeiro de convidados com limite rígido por *fuel*.
//! Pergunta única: no alvo (computador e `aarch64-linux-android`), o fuel interrompe um laço infinito de forma
//! determinística, os comandos da execução interrompida são descartados por inteiro, e quanto custa executar?
//! NÃO decide o runtime definitivo e não integra scripts. Limites: fuel conta instruções, não tempo de parede
//! (uma função do hospedeiro lenta não gasta fuel) e a memória do convidado não é limitada neste spike.
//!
//!   spike-wasmi [--amostras N]
//!
//! Política testada (ver `contracts/CONTRATO.md`): execução interrompida => descarta os comandos dela, joga fora a
//! instância (reinício do zero na próxima), 3 falhas em 10 s desativa o script.

use runtime_core::Cena;
use serde_json::Value;
use std::time::{Duration, Instant};
use wasmi::{Caller, Config, Engine, Instance, Linker, Module, Store};

const WAT: &str = r#"
(module
  (import "env" "cmd" (func $cmd (param i32 i32 i32)))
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
    (loop $l (br $l))))
"#;

type Cmd = (i32, i32, i32);

struct Estado {
    cmds: Vec<Cmd>,
}

struct Hospedeiro {
    engine: Engine,
    modulo: Module,
    linker: Linker<Estado>,
}

#[derive(Debug, PartialEq)]
enum Resultado {
    Ok { cmds: Vec<Cmd>, fuel: u64 },
    SemFuel { descartados: usize, fuel: u64 },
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
                |mut c: Caller<'_, Estado>, op: i32, a: i32, b: i32| {
                    c.data_mut().cmds.push((op, a, b));
                },
            )
            .expect("import");
        Hospedeiro {
            engine,
            modulo,
            linker,
        }
    }

    /// Instância nova = reinício do zero (nenhum estado do convidado sobrevive).
    fn instanciar(&self) -> (Store<Estado>, Instance) {
        let mut store = Store::new(&self.engine, Estado { cmds: Vec::new() });
        let inst = self
            .linker
            .instantiate_and_start(&mut store, &self.modulo)
            .expect("instanciar");
        (store, inst)
    }
}

fn chamar(
    store: &mut Store<Estado>,
    inst: &Instance,
    nome: &str,
    arg: i32,
    orcamento: u64,
) -> Resultado {
    store.data_mut().cmds.clear();
    store.set_fuel(orcamento).expect("fuel");
    let f = inst
        .get_typed_func::<i32, ()>(&*store, nome)
        .expect("export");
    let r = f.call(&mut *store, arg);
    let restante = store.get_fuel().expect("fuel");
    let consumido = orcamento - restante;
    match r {
        Ok(()) => Resultado::Ok {
            cmds: std::mem::take(&mut store.data_mut().cmds),
            fuel: consumido,
        },
        Err(e) => {
            let n = store.data().cmds.len();
            store.data_mut().cmds.clear(); // descarte: nada desta execução chega ao núcleo
            let msg = e.to_string();
            if msg.to_lowercase().contains("fuel") {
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
        let hh = if k % 10 == 0 {
            Hospedeiro::novo()
        } else {
            Hospedeiro::novo()
        };
        let (mut s, i) = hh.instanciar();
        vistos.push(chamar(&mut s, &i, "comandos", 1_000_000, 10_000));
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
