//! Benchmark comparável com `motor/tests/bench-cena.js`: mesmo cenário, mesmas operações, mesmo formato de saída.
//!   cargo run --release -p runtime-core --example bench_cena -- [N=20000] [repeticoes=5]
//! Construção dos dados fica FORA das medições; JSON só aparece em parse_json/stringify_json (custo de ler/gravar o save).

use runtime_core::{serializador, Cena};
use serde_json::Value;
use std::hint::black_box;
use std::time::Instant;

/// Entidade i: nome e(i%100), Transform, Velocity, Attr; as de i%10 != 0 são filhas da primeira do grupo de 10.
fn dado(i: usize) -> Value {
    let pai = if !i.is_multiple_of(10) {
        format!(r#","Pai":{{"id":{},"dx":0,"dy":0}}"#, i - i % 10 + 1)
    } else {
        String::new()
    };
    let texto = format!(
        r#"{{"nome":"e{}","Transform":{{"x":{},"y":{}}},"Velocity":{{"vx":1,"vy":2}},"Attr":{{"vida":{},"tag":"t"}}{}}}"#,
        i % 100,
        i,
        i * 2,
        i % 10,
        pai
    );
    serde_json::from_str(&texto).expect("dado de teste")
}

fn criar(dados: &[Value]) -> Cena {
    let mut c = Cena::nova();
    for d in dados {
        c.create(d).expect("create");
    }
    c
}

struct Resultado {
    op: &'static str,
    min: f64,
    mediana: f64,
}

fn medir<T, R>(
    res: &mut Vec<Resultado>,
    op: &'static str,
    repeticoes: usize,
    mut preparar: impl FnMut() -> T,
    mut f: impl FnMut(&mut T) -> R,
) {
    let mut tempos = Vec::with_capacity(repeticoes);
    for _ in 0..repeticoes {
        let mut ctx = preparar();
        let inicio = Instant::now();
        let r = f(&mut ctx);
        tempos.push(inicio.elapsed().as_secs_f64() * 1e3);
        black_box(r);
    }
    tempos.sort_by(|a, b| a.total_cmp(b));
    res.push(Resultado {
        op,
        min: tempos[0],
        mediana: tempos[tempos.len() / 2],
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20000);
    let rep: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(5);
    let dados: Vec<Value> = (0..n).map(dado).collect();
    let mut res = Vec::new();

    medir(&mut res, "create", rep, || (), |_| criar(&dados));
    let base = criar(&dados);
    medir(
        &mut res,
        "query_todos",
        rep,
        || (),
        |_| {
            (0..20)
                .map(|_| base.query(&["Transform", "Velocity"]).len())
                .sum::<usize>()
        },
    );
    medir(
        &mut res,
        "query_rara",
        rep,
        || (),
        |_| (0..20).map(|_| base.query(&["Pai"]).len()).sum::<usize>(),
    );
    medir(
        &mut res,
        "find_inexistente",
        rep,
        || (),
        |_| (0..20).filter(|_| base.find("nada").is_some()).count(),
    );
    medir(
        &mut res,
        "find_primeiro",
        rep,
        || (),
        |_| (0..2000).filter(|_| base.find("e99").is_some()).count(),
    );
    medir(
        &mut res,
        "destroy_flush_20_arvores",
        rep,
        || criar(&dados),
        |s| {
            for k in 0..20 {
                s.destroy(1 + 10 * k);
            }
            s.flush();
            s.len()
        },
    );
    medir(
        &mut res,
        "mover_60_quadros",
        rep,
        || criar(&dados),
        |s| {
            let dt = 0.016;
            for _ in 0..60 {
                for id in s.query(&["Transform", "Velocity"]) {
                    let vx = s.numero(id, "Velocity", "vx").expect("vx");
                    let vy = s.numero(id, "Velocity", "vy").expect("vy");
                    let x = s.numero(id, "Transform", "x").expect("x");
                    let y = s.numero(id, "Transform", "y").expect("y");
                    s.definir_numero(id, "Transform", "x", x + vx * dt);
                    s.definir_numero(id, "Transform", "y", y + vy * dt);
                }
            }
            s.len()
        },
    );
    medir(
        &mut res,
        "serializar_objeto",
        rep,
        || (),
        |_| serializador::para_json(&base),
    );
    let objeto = serializador::para_json(&base);
    let texto = serde_json::to_string(&objeto).expect("stringify");
    medir(
        &mut res,
        "stringify_json",
        rep,
        || (),
        |_| serde_json::to_string(&objeto).expect("stringify").len(),
    );
    medir(
        &mut res,
        "parse_json",
        rep,
        || (),
        |_| serde_json::from_str::<Value>(&texto).expect("parse"),
    );
    medir(&mut res, "carregar_objeto", rep, Cena::nova, |s| {
        serializador::de_json(s, &objeto).expect("carregar")
    });

    for r in &res {
        println!(
            r#"{{"motor":"rust","n":{n},"op":"{}","min_ms":{:.3},"mediana_ms":{:.3}}}"#,
            r.op, r.min, r.mediana
        );
    }
}
