//! Harness de medição da ABI nativa. Roda no computador e, compilado para `aarch64-linux-android`, no celular
//! (Termux ou `adb shell`). Chama as funções `extern "C"` do `runtime-ffi` exatamente como um cliente C/Dart faria.
//!
//!   medir [--ritmo] [--amostras N] [--cena arquivo.json]
//!
//! Mede: (1) custo de uma chamada FFI vazia, (2) consulta pequena (JSON de ida e volta), (3) um passo,
//! (4) um quadro completo de 5 passos (cada passo: avançar + eventos + lote de comandos), com 2 e 20 comandos
//! por passo. Com `--ritmo` os quadros saem a cada 16,67 ms (dorme entre eles), como num jogo de verdade.
//! NÃO mede: serialização do lado de quem chama (o convidado/Dart), desenho, nem a chamada Dart→C em si.
//! A cena é a mesma de `examples/ffi/cena.json`, usada também por `examples/ffi/medir.mjs` (WebAssembly).

use runtime_ffi::*;
use std::hint::black_box;
use std::time::{Duration, Instant};

const CENA: &str = include_str!("../../../examples/ffi/cena.json");
const DT: f64 = 1.0 / 60.0;
const PASSOS: usize = 5;
const QUADRO: Duration = Duration::from_nanos(16_666_667);

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let i = ((p * s.len() as f64) as usize).min(s.len().saturating_sub(1));
    s[i]
}

fn linha(nome: &str, v: &[f64], unidade: &str, aquec: f64) -> String {
    let max = v.iter().cloned().fold(0.0, f64::max);
    format!(
        "{nome}: n {} p50 {:.3} p95 {:.3} p99 {:.3} max {:.3} {unidade} (aquecimento max {:.3} {unidade})\n",
        v.len(),
        pct(v, 0.5),
        pct(v, 0.95),
        pct(v, 0.99),
        max,
        aquec
    )
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn lote(k: usize) -> String {
    let ops: Vec<String> = (0..k)
        .map(|i| {
            format!(
                r#"{{"op":"definir","id":{},"comp":"Velocity","campo":"vx","valor":{}}}"#,
                5 + (i * 7) % 200,
                (i % 7) as f64 - 3.0
            )
        })
        .collect();
    format!("[{}]", ops.join(","))
}

fn novo(cena: &str) -> *mut Motor {
    let m = motor_novo();
    let r = unsafe { motor_iniciar(m, cena.as_ptr(), cena.len()) };
    assert_eq!(r, OK, "iniciar falhou");
    m
}

/// Um passo da cadência combinada: avançar 1 passo, ler eventos (copiando a saída), aplicar o lote.
fn passo_do_quadro(m: *mut Motor, lote: &str, buf: &mut Vec<u8>, bytes_ev: &mut usize) {
    unsafe {
        let n = motor_avancar(m, DT + 1e-9);
        assert_eq!(n, 1, "esperava 1 passo");
        assert_eq!(motor_eventos(m), OK);
        let t = motor_copiar_saida(m, buf.as_mut_ptr(), buf.len());
        if t > buf.len() {
            buf.resize(t, 0);
            motor_copiar_saida(m, buf.as_mut_ptr(), buf.len());
        }
        *bytes_ev += t;
        black_box(&buf);
        assert_eq!(motor_aplicar(m, lote.as_ptr(), lote.len()), OK);
    }
}

fn medir_quadros(cena: &str, k: usize, n: usize, ritmo: bool) -> String {
    let m = novo(cena);
    let l = lote(k);
    let mut buf = vec![0u8; 4096];
    let mut bytes_ev = 0usize;
    let aquec = 60usize;
    let mut trab = Vec::with_capacity(n);
    let mut atraso = Vec::with_capacity(n);
    let mut aq_max: f64 = 0.0;
    let t0 = Instant::now();
    for i in 0..(aquec + n) {
        if ritmo {
            let alvo = t0 + QUADRO * i as u32;
            let agora = Instant::now();
            if alvo > agora {
                std::thread::sleep(alvo - agora);
            }
        }
        let ini = Instant::now();
        for _ in 0..PASSOS {
            passo_do_quadro(m, &l, &mut buf, &mut bytes_ev);
        }
        let dur = ms(ini.elapsed());
        if i < aquec {
            aq_max = aq_max.max(dur);
        } else {
            trab.push(dur);
            if ritmo {
                atraso.push(ms(ini.saturating_duration_since(t0 + QUADRO * i as u32)));
            }
        }
    }
    unsafe { motor_liberar(m) };
    let acima = |lim: f64| trab.iter().filter(|&&x| x > lim).count();
    let mut s = linha(
        &format!(
            "quadro de {PASSOS} passos{}, {k} comandos por passo",
            if ritmo { " a 60 Hz" } else { " sem ritmo" }
        ),
        &trab,
        "ms",
        aq_max,
    );
    s += &format!(
        "    quadros >16,7 ms: {}, >20 ms: {}, >33 ms: {} de {}; eventos lidos (bytes/quadro): {}\n",
        acima(16.7),
        acima(20.0),
        acima(33.4),
        trab.len(),
        bytes_ev / (aquec + n)
    );
    if ritmo {
        s += &linha(
            "    atraso para acordar (início real - agendado)",
            &atraso,
            "ms",
            0.0,
        );
    }
    s
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ritmo = args.iter().any(|a| a == "--ritmo");
    let valor = |nome: &str| {
        args.iter()
            .position(|a| a == nome)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let n: usize = valor("--amostras")
        .and_then(|s| s.parse().ok())
        .unwrap_or(600);
    let cena = match valor("--cena") {
        Some(c) => std::fs::read_to_string(c).expect("ler cena"),
        None => CENA.to_string(),
    };

    let mut out = format!(
        "Medição FFI nativa (runtime-ffi, ABI v{}), {} amostras de quadro\nAlvo: {}-{} | núcleos: {}\nCena: {} bytes de JSON\n",
        motor_abi_versao(),
        n,
        std::env::consts::ARCH,
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(0, |v| v.get()),
        cena.len()
    );

    // 1) chamada vazia: lotes de 1000 chamadas, tempo médio por chamada em nanossegundos
    let m = novo(&cena);
    let mut v = Vec::new();
    let mut aq = 0.0f64;
    for i in 0..1200 {
        let a = Instant::now();
        for _ in 0..1000 {
            black_box(unsafe { motor_eixos(m, 0.0, 0.0) });
        }
        let ns = a.elapsed().as_nanos() as f64 / 1000.0;
        if i < 200 {
            aq = aq.max(ns);
        } else {
            v.push(ns);
        }
    }
    out += &linha(
        "chamada FFI vazia (motor_eixos), média por chamada em lotes de 1000",
        &v,
        "ns",
        aq,
    );

    // 2) consulta pequena: 1 ida e volta de JSON (entrada, saída, cópia)
    let q = r#"{"id":5,"comp":"Transform","campo":"x"}"#;
    let mut buf = vec![0u8; 256];
    let mut v = Vec::new();
    let mut aq = 0.0f64;
    for i in 0..20_200 {
        let a = Instant::now();
        unsafe {
            motor_consultar(m, q.as_ptr(), q.len());
            black_box(motor_copiar_saida(m, buf.as_mut_ptr(), buf.len()));
        }
        let us = a.elapsed().as_nanos() as f64 / 1000.0;
        if i < 200 {
            aq = aq.max(us);
        } else {
            v.push(us);
        }
    }
    out += &linha(
        "consulta pequena (motor_consultar + cópia da saída)",
        &v,
        "µs",
        aq,
    );

    // 3) um passo da cena (física com 200 corpos)
    let mut v = Vec::new();
    let mut aq = 0.0f64;
    for i in 0..2200 {
        let a = Instant::now();
        let r = unsafe { motor_avancar(m, DT + 1e-9) };
        let d = ms(a.elapsed());
        assert_eq!(r, 1);
        if i < 200 {
            aq = aq.max(d);
        } else {
            v.push(d);
        }
    }
    out += &linha("um passo (motor_avancar, cena de 200 corpos)", &v, "ms", aq);
    unsafe { motor_liberar(m) };

    // 4) quadros completos de 5 passos
    out += &medir_quadros(&cena, 2, n, ritmo);
    out += &medir_quadros(&cena, 20, n, ritmo);
    out += "Referência: quadro a 60 fps = 16,7 ms. Resultado provisório: ver contracts/ABI-NATIVA.md (limites desta medição).";
    println!("{out}");
}
