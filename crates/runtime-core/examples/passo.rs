//! Perfil do caminho quente de `Cena::passo`: tempo e alocações por fase, com entidades paradas e em movimento.
//! Roda no computador e, compilado para `aarch64-linux-android`, no celular (Termux).
//!
//!   passo [--amostras N] [--condicoes "texto"]
//!
//! Cada cenário cria N entidades (só `Transform` = paradas; `Transform` + `Velocity` = em movimento, sem `Body`, como na
//! prova Flutter), roda 100 passos de aquecimento e mede N passos. Um contador de alocações (global allocator) conta
//! chamadas e bytes por fase. A fase "empacotar" copia as posições para `f32` como faz `motor_instancias_obter`.
//! Os tempos incluem o custo de duas leituras de relógio por fase (alguns dezenas de ns).

use runtime_core::Cena;
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

struct Contador;
static ALOCACOES: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Contador {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALOCACOES.fetch_add(1, Relaxed);
        BYTES.fetch_add(l.size() as u64, Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, novo: usize) -> *mut u8 {
        ALOCACOES.fetch_add(1, Relaxed);
        BYTES.fetch_add(novo as u64, Relaxed);
        System.realloc(p, l, novo)
    }
}

#[global_allocator]
static G: Contador = Contador;

const DT: f64 = 1.0 / 60.0;
const TELA: (f64, f64) = (360.0, 800.0);

fn cena(n: usize, mover: bool) -> Cena {
    let mut c = Cena::nova();
    let mut s: u64 = 7;
    let mut prox = move || {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (s >> 33) as f64 / 2147483648.0
    };
    let (cx, cy) = (TELA.0 / 2.0, TELA.1 / 2.0);
    for _ in 0..n {
        let x = 12.0 + prox() * (TELA.0 - 24.0);
        let y = 12.0 + prox() * (TELA.1 - 24.0);
        let e: Value = if mover {
            json!({"nome":"e","Transform":{"x":x,"y":y},"Velocity":{"vx":(cx-x)*0.02,"vy":(cy-y)*0.02}})
        } else {
            json!({"nome":"e","Transform":{"x":x,"y":y}})
        };
        c.create(&e).expect("create");
    }
    c
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    s[((p * s.len() as f64) as usize).min(s.len() - 1)]
}

struct Fase {
    nome: &'static str,
    us: Vec<f64>,
    aloc: Vec<f64>,
    bytes: Vec<f64>,
}

fn cenario(n: usize, mover: bool, amostras: usize) -> String {
    let mut c = cena(n, mover);
    let mut buf: Vec<f32> = Vec::new();
    let mut fases: Vec<Fase> = Vec::new();
    let mut totais = Vec::new();
    let mut marcas: Vec<(&'static str, f64, u64, u64)> = Vec::with_capacity(32);
    for i in 0..(100 + amostras) {
        marcas.clear();
        let ini = Instant::now();
        let mut t = Instant::now();
        let mut a0 = ALOCACOES.load(Relaxed);
        let mut b0 = BYTES.load(Relaxed);
        {
            let mut marca = |nome: &'static str| {
                let us = t.elapsed().as_secs_f64() * 1e6;
                let (a1, b1) = (ALOCACOES.load(Relaxed), BYTES.load(Relaxed));
                marcas.push((nome, us, a1 - a0, b1 - b0));
                a0 = ALOCACOES.load(Relaxed);
                b0 = BYTES.load(Relaxed);
                t = Instant::now();
            };
            c.passo_marcado(DT, TELA, &mut marca).expect("passo");
            // empacotar: posições -> f32 (como motor_instancias_obter)
            buf.clear();
            buf.reserve(c.len() * 4);
            for (_, x, y) in c.posicoes() {
                buf.extend_from_slice(&[1.0, 0.0, x as f32, y as f32]);
            }
            marca("empacotar posicoes (f32)");
        }
        let total = ini.elapsed().as_secs_f64() * 1e6;
        if i < 100 {
            continue;
        }
        totais.push(total);
        for (k, (nome, us, a, b)) in marcas.iter().enumerate() {
            if k >= fases.len() {
                fases.push(Fase {
                    nome,
                    us: Vec::new(),
                    aloc: Vec::new(),
                    bytes: Vec::new(),
                });
            }
            fases[k].us.push(*us);
            fases[k].aloc.push(*a as f64);
            fases[k].bytes.push(*b as f64);
        }
    }
    let max = |v: &[f64]| v.iter().cloned().fold(0.0, f64::max);
    let mut o = format!(
        "== {n} entidades {} ==\n  passo + empacotar, µs por passo: p50 {:.0} p95 {:.0} p99 {:.0} max {:.0} | p50 por entidade: {:.0} ns\n",
        if mover { "EM MOVIMENTO" } else { "PARADAS" },
        pct(&totais, 0.5),
        pct(&totais, 0.95),
        pct(&totais, 0.99),
        max(&totais),
        pct(&totais, 0.5) * 1000.0 / n as f64
    );
    o += &format!(
        "  {:<46}{:>9}{:>9}{:>9}{:>9}{:>10}{:>11}\n",
        "fase (µs por passo)", "p50", "p95", "p99", "max", "aloc/passo", "bytes/passo"
    );
    for f in &fases {
        o += &format!(
            "  {:<46}{:>9.1}{:>9.1}{:>9.1}{:>9.1}{:>10.0}{:>11.0}\n",
            f.nome,
            pct(&f.us, 0.5),
            pct(&f.us, 0.95),
            pct(&f.us, 0.99),
            max(&f.us),
            pct(&f.aloc, 0.5),
            pct(&f.bytes, 0.5)
        );
    }
    let aloc_total: f64 = fases.iter().map(|f| pct(&f.aloc, 0.5)).sum();
    o += &format!(
        "  alocações por passo (soma dos p50): {:.0} = {:.1} por entidade\n",
        aloc_total,
        aloc_total / n as f64
    );
    o
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let valor = |nome: &str| {
        args.iter()
            .position(|a| a == nome)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let amostras: usize = valor("--amostras")
        .and_then(|s| s.parse().ok())
        .unwrap_or(300);
    let cond = valor("--condicoes").unwrap_or_else(|| "não informadas".to_string());
    println!(
        "Perfil de Cena::passo | {} passos medidos (+100 de aquecimento) | tela {}x{}\nPlataforma: {}-{} | núcleos: {}\nCondições: {}",
        amostras,
        TELA.0,
        TELA.1,
        std::env::consts::ARCH,
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(0, |v| v.get()),
        cond
    );
    for (n, mover) in [(1000, false), (1000, true), (5000, false), (5000, true)] {
        print!("{}", cenario(n, mover, amostras));
    }
    println!("Resultado provisório do núcleo (sem física de colisão: sem Body). Nenhuma garantia de 60/90 Hz.");
}
