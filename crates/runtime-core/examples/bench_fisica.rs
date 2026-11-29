//! Par de `motor/tests/bench-fisica.js`: mesma cena, mesmos passos, mesmo formato de saída (uma linha JSON por medida).
//!   cargo run --release -p runtime-core --example bench_fisica -- [repeticoes=5]
//! Só Rust (sem par em JS): `densa_<N>_<auto|bruta>` e `esparsa_<N>_<auto|bruta>` comparam a poda por grade espacial com a
//! varredura de todos os pares (resultados idênticos; o teste `grade_da_fisica_e_identica_a_varredura_completa` garante).
//! `equivalencia`/`divergencia` imprimem as posições finais para comparar com o JS; `fisica_<N>` mede 120 passos completos
//! de `Cena::passo` (a cena é montada fora da medição; a primeira rodada é aquecimento e é descartada).

use runtime_core::{Cena, ModoGrade};
use serde_json::Value;
use std::time::Instant;

const DT: f64 = 1.0 / 60.0;

fn dados_cena(n: usize) -> Vec<Value> {
    let fixos = [
        r#"{"nome":"chao","Transform":{"x":200,"y":290},"Body":{"w":400,"h":20,"massa":0}}"#,
        r#"{"nome":"parede_e","Transform":{"x":-10,"y":150},"Body":{"w":20,"h":400,"massa":0}}"#,
        r#"{"nome":"parede_d","Transform":{"x":410,"y":150},"Body":{"w":20,"h":400,"massa":0}}"#,
        r#"{"nome":"rampa","Transform":{"x":300,"y":265},"Body":{"forma":"poligono","pontos":[[-70,15],[70,15],[70,-30]],"massa":0}}"#,
        r#"{"nome":"zona","Transform":{"x":90,"y":250},"Body":{"w":70,"h":40,"massa":0,"sensor":true}}"#,
    ];
    let mut v: Vec<Value> = fixos
        .iter()
        .map(|t| serde_json::from_str(t).expect("fixo"))
        .collect();
    for i in 0..n {
        let bola = i % 2 == 0;
        let k = (i % 3) as f64;
        let el = 0.2 + ((i % 5) as f64) * 0.15;
        let corpo = if bola {
            format!(
                r#"{{"raio":{},"massa":{},"elasticidade":{}}}"#,
                4.0 + k * 2.0,
                1.0 + k,
                el
            )
        } else {
            format!(
                r#"{{"w":{},"h":{},"massa":{},"elasticidade":{}}}"#,
                8.0 + ((i % 4) as f64) * 3.0,
                8.0 + k * 3.0,
                1.0 + k,
                el
            )
        };
        let t = format!(
            r#"{{"nome":"{}{}","Transform":{{"x":{},"y":{}}},"Velocity":{{"vx":{},"vy":0}},"Body":{}}}"#,
            if bola { "bola" } else { "caixa" },
            i,
            30 + (i * 37) % 340,
            -20 - ((i * 23) % 260) as i64,
            ((i * 13) % 60) as i64 - 30,
            corpo
        );
        v.push(serde_json::from_str(&t).expect("corpo"));
    }
    v
}

fn montar(dados: &[Value], grade: ModoGrade) -> Cena {
    let mut c = Cena::nova();
    c.fisica_grade = grade;
    c.estado = serde_json::from_str(r#"{"gravidade":{"x":0,"y":600}}"#).expect("estado");
    for d in dados {
        c.create(d).expect("create");
    }
    c
}

fn posicoes(c: &Cena) -> String {
    let itens: Vec<String> = c
        .query(&["Transform"])
        .into_iter()
        .map(|id| {
            format!(
                "[{},{},{}]",
                id,
                c.numero(id, "Transform", "x").unwrap_or(f64::NAN),
                c.numero(id, "Transform", "y").unwrap_or(f64::NAN)
            )
        })
        .collect();
    format!("[{}]", itens.join(","))
}

fn main() {
    let rep: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    for (op, n, passos) in [
        ("equivalencia", 60usize, 300usize),
        ("divergencia", 300, 600),
    ] {
        let mut c = montar(&dados_cena(n), ModoGrade::Auto);
        for _ in 0..passos {
            c.passo(DT, (800.0, 450.0)).expect("passo");
        }
        println!(
            r#"{{"motor":"rust","op":"{op}","n":{n},"passos":{passos},"posicoes":{}}}"#,
            posicoes(&c)
        );
    }
    const PASSOS: usize = 120;
    for n in [60usize, 150, 300, 600] {
        let dados = dados_cena(n);
        let mut t = Vec::new();
        for r in 0..=rep {
            let mut c = montar(&dados, ModoGrade::Auto);
            let a = Instant::now();
            for _ in 0..PASSOS {
                c.passo(DT, (800.0, 450.0)).expect("passo");
            }
            let ms = a.elapsed().as_secs_f64() * 1e3;
            std::hint::black_box(&c);
            if r > 0 {
                t.push(ms);
            }
        }
        t.sort_by(|a, b| a.total_cmp(b));
        println!(
            r#"{{"motor":"rust","op":"fisica_{n}","n":{n},"passos":{PASSOS},"min_ms":{:.3},"mediana_ms":{:.3}}}"#,
            t[0],
            t[t.len() / 2]
        );
    }

    // Grade espacial x varredura completa. Densa = a cena acima (monte no chão); esparsa = corpos espalhados num mundo grande.
    let mediana = |mut t: Vec<f64>| {
        t.sort_by(|a, b| a.total_cmp(b));
        t[t.len() / 2]
    };
    for n in [300usize, 600] {
        let dados = dados_cena(n);
        for (nome, grade) in [("auto", ModoGrade::Auto), ("bruta", ModoGrade::Nunca)] {
            let mut t = Vec::new();
            for r in 0..=rep {
                let mut c = montar(&dados, grade);
                let a = Instant::now();
                for _ in 0..PASSOS {
                    c.passo(DT, (800.0, 450.0)).expect("passo");
                }
                if r > 0 {
                    t.push(a.elapsed().as_secs_f64() * 1e3);
                }
                std::hint::black_box(&c);
            }
            println!(
                r#"{{"motor":"rust","op":"densa_{n}_{nome}","n":{n},"passos":{PASSOS},"mediana_ms":{:.3}}}"#,
                mediana(t)
            );
        }
    }
    for (n, lado) in [(600usize, 2000.0f64), (2000, 4000.0)] {
        let dados = dados_esparsa(n, lado);
        for (nome, grade) in [("auto", ModoGrade::Auto), ("bruta", ModoGrade::Nunca)] {
            let mut t = Vec::new();
            for r in 0..=rep {
                let mut c = montar(&dados, grade);
                c.estado = Value::Null;
                let a = Instant::now();
                for _ in 0..60 {
                    c.passo(DT, (800.0, 450.0)).expect("passo");
                }
                if r > 0 {
                    t.push(a.elapsed().as_secs_f64() * 1e3);
                }
                std::hint::black_box(&c);
            }
            println!(
                r#"{{"motor":"rust","op":"esparsa_{n}_{nome}","n":{n},"passos":60,"mediana_ms":{:.3}}}"#,
                mediana(t)
            );
        }
    }
}

/// `n` corpos espalhados por um quadrado de `lado` x `lado`, sem gravidade, velocidades pequenas e determinísticas.
fn dados_esparsa(n: usize, lado: f64) -> Vec<Value> {
    (0..n)
        .map(|i| {
            let x = ((i * 7919) % 100003) as f64 / 100003.0 * lado;
            let y = ((i * 104729) % 100019) as f64 / 100019.0 * lado;
            let corpo = if i % 2 == 0 {
                r#"{"raio":6,"massa":1}"#
            } else {
                r#"{"w":10,"h":12,"massa":2}"#
            };
            let t = format!(
                r#"{{"nome":"c{i}","Transform":{{"x":{x},"y":{y}}},"Velocity":{{"vx":{},"vy":{}}},"Body":{corpo}}}"#,
                (i % 7) as f64 * 3.0 - 9.0,
                (i % 5) as f64 * 3.0 - 6.0
            );
            serde_json::from_str(&t).expect("corpo esparso")
        })
        .collect()
}
