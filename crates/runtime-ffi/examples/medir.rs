//! Harness de medição da ABI nativa. Roda no computador e, compilado para `aarch64-linux-android`, no celular
//! (Termux ou `adb shell`). Chama as funções `extern "C"` do `runtime-ffi` exatamente como um cliente C/Dart faria.
//!
//!   medir [--ritmo] [--amostras N] [--cena arquivo.json] [--condicoes "texto"]
//!   medir --script [--ritmo] [--amostras N] [--condicoes "texto"]
//!   medir --tudo [--amostras N] [--condicoes "texto"]
//!   medir --ab [--amostras N] [--condicoes "texto"]
//!
//! `--ab` (P4c): benchmark A/B do lote de comandos. Quatro cenários (script vazio, típico, stress a 1 e a 5 passos por
//! quadro), cada um com o lote por TEXTO (formata o JSON e reanalisa, como no P4b) e DIRETO (`lote_valor`, sem texto).
//! Cronômetro por chamada desligado. Mostra o custo do script por quadro (soma das fases do script) e quanto do
//! orçamento de 16,7 ms ele ocupa.
//!
//! `--script` (P3): mede o quadro de 5 passos COM o primeiro script de teste (`runtime-scripts/scripts/zerar_vx.wat`,
//! hospedeiro wasmi com compilação antecipada) contra o MESMO quadro SEM script, no mesmo binário. Usa o núcleo direto
//! (sem a camada FFI, cujo custo já foi medido) mais o hospedeiro. As cenas divergem porque o script zera velocidades.
//!
//! `--tudo` (P4b): matriz completa, num só comando, com tempo POR FASE de cada passo (física, leitura de eventos,
//! instantâneo, entrega de eventos, convidado puro, funções do hospedeiro, JSON do lote, aplicação atômica), carga
//! típica x stress, 1 x 5 passos por quadro, com x sem script. Com 1 passo por quadro roda a 60 Hz; com 5 (teto de
//! recuperação, não é regime normal) roda sem ritmo.
//!
//! Mede: (1) custo de uma chamada FFI vazia, (2) consulta pequena (JSON de ida e volta), (3) um passo,
//! (4) um quadro completo de 5 passos (cada passo: avançar + eventos + lote de comandos), com 2 e 20 comandos
//! por passo. Com `--ritmo` os quadros saem a cada 16,67 ms (dorme entre eles), como num jogo de verdade.
//! NÃO mede: serialização do lado de quem chama (o convidado/Dart), desenho, nem a chamada Dart→C em si.
//! A cena é a mesma de `examples/ffi/cena.json`, usada também por `examples/ffi/medir.mjs` (WebAssembly).

use runtime_core::Cena;
use runtime_ffi::*;
use runtime_scripts::{
    aplicar, lote_json, lote_valor, Hospedeiro, Instantaneo, Limites, Resultado,
};
use serde_json::Value;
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

fn cena_de(json: &str) -> Cena {
    let v: Value = serde_json::from_str(json).expect("cena");
    let mut c = Cena::nova();
    for e in v.as_array().expect("lista de entidades") {
        c.create(e).expect("create");
    }
    c
}

/// Quadro de 5 passos com ou sem o primeiro script. Devolve o texto do resumo.
fn medir_modo(cena_json: &str, n: usize, ritmo: bool, com_script: bool) -> String {
    let mut cena = cena_de(cena_json);
    let wasm =
        wat::parse_str(include_str!("../../runtime-scripts/scripts/zerar_vx.wat")).expect("wat");
    let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
    let mut g = h.instanciar(Instantaneo::novo()).expect("instanciar");
    let aquec = 60usize;
    let (mut trab, mut parte, mut atraso, mut fuels) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut aq_max, mut ev_total, mut cmd_total) = (0.0f64, 0usize, 0usize);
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
        let mut t_script = 0.0f64;
        for _ in 0..PASSOS {
            let a = cena.avancar(DT + 1e-9, (800.0, 450.0)).expect("avancar");
            assert_eq!(a.passos, 1, "esperava 1 passo");
            let ev = cena.eventos_pendentes();
            if com_script {
                let t = Instant::now();
                g.definir_instantaneo(Instantaneo::de_cena(&cena));
                let n_ev = g.entregar_eventos(&ev).expect("eventos");
                match g.chamar("por_passo", n_ev as i32, 100_000, None) {
                    Resultado::Ok { cmds, fuel } => {
                        if i >= aquec {
                            fuels.push(fuel as f64);
                            ev_total += n_ev;
                            cmd_total += cmds.len();
                        }
                        aplicar(&mut cena, &cmds).expect("aplicar");
                    }
                    r => panic!("o script falhou: {r:?}"),
                }
                t_script += ms(t.elapsed());
            } else {
                black_box(&ev);
            }
        }
        let dur = ms(ini.elapsed());
        if i < aquec {
            aq_max = aq_max.max(dur);
        } else {
            trab.push(dur);
            parte.push(t_script);
            if ritmo {
                atraso.push(ms(ini.saturating_duration_since(t0 + QUADRO * i as u32)));
            }
        }
    }
    let acima = |lim: f64| trab.iter().filter(|&&x| x > lim).count();
    let rot = if com_script {
        "COM script"
    } else {
        "SEM script"
    };
    let mut out = linha(
        &format!(
            "quadro de {PASSOS} passos {rot}{}",
            if ritmo { " a 60 Hz" } else { " sem ritmo" }
        ),
        &trab,
        "ms",
        aq_max,
    );
    out += &format!(
        "    quadros >16,7 ms: {}, >20 ms: {}, >33 ms: {} de {}\n",
        acima(16.7),
        acima(20.0),
        acima(33.4),
        trab.len()
    );
    if com_script {
        out += &linha(
            "    parte do script por quadro (instantâneo + eventos + chamar + aplicar)",
            &parte,
            "ms",
            0.0,
        );
        let f_min = fuels.iter().cloned().fold(f64::MAX, f64::min);
        let passos = (n * PASSOS) as f64;
        out += &format!(
            "    fuel por chamada: mín {:.0} p50 {:.0} p95 {:.0} máx {:.0}; eventos entregues por passo (média) {:.1}; comandos por passo (média) {:.1}\n",
            f_min,
            pct(&fuels, 0.5),
            pct(&fuels, 0.95),
            fuels.iter().cloned().fold(0.0, f64::max),
            ev_total as f64 / passos,
            cmd_total as f64 / passos
        );
    }
    if ritmo {
        out += &linha(
            "    atraso para acordar (início real - agendado)",
            &atraso,
            "ms",
            0.0,
        );
    }
    out
}

const WAT_STRESS: &str = include_str!("../../runtime-scripts/scripts/zerar_vx.wat");
const WAT_TIPICO: &str = include_str!("../../runtime-scripts/scripts/tipico.wat");

/// Cena de carga típica: as 4 paredes da cena densa + `n` corpos bem espaçados (ids 5..), poucas colisões.
fn cena_tipica(n: usize) -> String {
    let mut v = vec![
        r#"{"nome":"chao","Transform":{"x":200,"y":290},"Body":{"w":400,"h":20,"massa":0}}"#
            .to_string(),
        r#"{"nome":"parede_e","Transform":{"x":-10,"y":150},"Body":{"w":20,"h":400,"massa":0}}"#
            .to_string(),
        r#"{"nome":"parede_d","Transform":{"x":410,"y":150},"Body":{"w":20,"h":400,"massa":0}}"#
            .to_string(),
        r#"{"nome":"teto","Transform":{"x":200,"y":-10},"Body":{"w":400,"h":20,"massa":0}}"#
            .to_string(),
    ];
    for i in 0..n {
        let (x, y) = (30 + (i % 10) * 38, 20 + (i / 10) * 50);
        let (vx, vy) = ((i * 7 % 41) as i32 - 20, (i * 5 % 31) as i32 - 15);
        v.push(format!(
            r#"{{"nome":"c{i}","Transform":{{"x":{x},"y":{y}}},"Velocity":{{"vx":{vx},"vy":{vy}}},"Body":{{"raio":4,"massa":1,"elasticidade":0.3}}}}"#
        ));
    }
    format!("[{}]", v.join(","))
}

fn linha_fase(nome: &str, v: &[f64]) -> String {
    let max = v.iter().cloned().fold(0.0, f64::max);
    format!(
        "  {nome:<26}{:>9.1}{:>9.1}{:>9.1}{:>9.1}\n",
        pct(v, 0.5),
        pct(v, 0.95),
        pct(v, 0.99),
        max
    )
}

fn linha_tam(nome: &str, v: &[f64]) -> String {
    let max = v.iter().cloned().fold(0.0, f64::max);
    format!(
        "  {nome:<26}{:>9.0}{:>9.0}{:>9.0}{:>9.0}\n",
        pct(v, 0.5),
        pct(v, 0.95),
        pct(v, 0.99),
        max
    )
}

/// Uma rodada da matriz do P4b. `wat`: script (ou nenhum). Devolve o bloco de texto da rodada.
fn rodada(titulo: &str, cena_json: &str, wat: Option<&str>, passos: usize, n: usize) -> String {
    let ritmo = passos == 1;
    let mut cena = cena_de(cena_json);
    let mut g = wat.map(|w| {
        let wasm = wat::parse_str(w).expect("wat");
        let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
        let mut g = h.instanciar(Instantaneo::novo()).expect("instanciar");
        g.cronometrar(true);
        g
    });
    let aquec = 60usize;
    let us = |d: Duration| d.as_secs_f64() * 1e6;
    let (mut quadro, mut atraso) = (Vec::new(), Vec::new());
    let (mut fis, mut ev, mut snap, mut ent, mut cv, mut host, mut json, mut apl, mut tot) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let (mut n_ev, mut n_cmd, mut n_cham, mut b_json, mut n_ent, mut fuels) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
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
        for _ in 0..passos {
            let ps = Instant::now();
            let t = Instant::now();
            let a = cena.avancar(DT + 1e-9, (800.0, 450.0)).expect("avancar");
            assert_eq!(a.passos, 1, "esperava 1 passo");
            let d_fis = us(t.elapsed());
            let t = Instant::now();
            let eventos = cena.eventos_pendentes();
            let d_ev = us(t.elapsed());
            let gravar = i >= aquec;
            if gravar {
                fis.push(d_fis);
                ev.push(d_ev);
            }
            match g.as_mut() {
                None => {
                    black_box(&eventos);
                }
                Some(g) => {
                    let t = Instant::now();
                    let s = Instantaneo::de_cena(&cena);
                    let ents = s.len();
                    g.definir_instantaneo(s);
                    let d_snap = us(t.elapsed());
                    let t = Instant::now();
                    let ne = g.entregar_eventos(&eventos).expect("eventos");
                    let d_ent = us(t.elapsed());
                    let t = Instant::now();
                    let r = g.chamar("por_passo", ne as i32, 1_000_000, None);
                    let d_cham = us(t.elapsed());
                    let d_host = g.ns_hospedeiro() as f64 / 1000.0;
                    let (cmds, fuel) = match r {
                        Resultado::Ok { cmds, fuel } => (cmds, fuel),
                        r => panic!("o script falhou: {r:?}"),
                    };
                    let t = Instant::now();
                    let texto = lote_json(&cmds);
                    let lote: Value = serde_json::from_str(&texto).expect("lote");
                    let d_json = us(t.elapsed());
                    let t = Instant::now();
                    cena.aplicar_comandos(&lote).expect("aplicar");
                    let d_apl = us(t.elapsed());
                    if gravar {
                        snap.push(d_snap);
                        ent.push(d_ent);
                        cv.push((d_cham - d_host).max(0.0));
                        host.push(d_host);
                        json.push(d_json);
                        apl.push(d_apl);
                        n_ev.push(ne as f64);
                        n_cmd.push(cmds.len() as f64);
                        n_cham.push(g.chamadas() as f64);
                        b_json.push(texto.len() as f64);
                        n_ent.push(ents as f64);
                        fuels.push(fuel as f64);
                    }
                }
            }
            if gravar {
                tot.push(us(ps.elapsed()));
            }
        }
        let dur = ms(ini.elapsed());
        if i >= aquec {
            quadro.push(dur);
            if ritmo {
                atraso.push(ms(ini.saturating_duration_since(t0 + QUADRO * i as u32)));
            }
        }
    }
    let acima = |lim: f64| quadro.iter().filter(|&&x| x > lim).count();
    let mut o = format!(
        "== {titulo} | {passos} passo(s)/quadro | {} | {} ==\n",
        if g.is_some() {
            "COM script"
        } else {
            "SEM script"
        },
        if ritmo { "a 60 Hz" } else { "sem ritmo" }
    );
    o += &format!(
        "  quadro (ms): p50 {:.2} p95 {:.2} p99 {:.2} max {:.2} | >16,7 ms: {} >20 ms: {} >33 ms: {} de {}\n",
        pct(&quadro, 0.5), pct(&quadro, 0.95), pct(&quadro, 0.99),
        quadro.iter().cloned().fold(0.0, f64::max),
        acima(16.7), acima(20.0), acima(33.4), quadro.len()
    );
    if ritmo {
        o += &format!(
            "  atraso p/ acordar (ms): p50 {:.2} p99 {:.2} max {:.2}\n",
            pct(&atraso, 0.5),
            pct(&atraso, 0.99),
            atraso.iter().cloned().fold(0.0, f64::max)
        );
    }
    o += &format!(
        "  {:<26}{:>9}{:>9}{:>9}{:>9}\n",
        "fase (µs por passo)", "p50", "p95", "p99", "max"
    );
    o += &linha_fase("física (avancar)", &fis);
    o += &linha_fase("eventos_pendentes (cópia)", &ev);
    if g.is_some() {
        o += &linha_fase("instantâneo (cópia)", &snap);
        o += &linha_fase("entregar eventos (cópia)", &ent);
        o += &linha_fase("convidado Wasm (puro)", &cv);
        o += &linha_fase("hospedeiro (cmd+ler_numero)", &host);
        o += &linha_fase("JSON do lote", &json);
        o += &linha_fase("aplicar (atômico)", &apl);
    }
    o += &linha_fase("passo inteiro", &tot);
    if g.is_some() {
        o += &format!(
            "  {:<26}{:>9}{:>9}{:>9}{:>9}\n",
            "tamanho por passo", "p50", "p95", "p99", "max"
        );
        o += &linha_tam("eventos entregues", &n_ev);
        o += &linha_tam("chamadas ao hospedeiro", &n_cham);
        o += &linha_tam("comandos no lote", &n_cmd);
        o += &linha_tam("bytes do lote JSON", &b_json);
        o += &linha_tam("entidades no instantâneo", &n_ent);
        o += &linha_tam("fuel consumido", &fuels);
    }
    o
}

fn tudo(n: usize, condicoes: &str) -> String {
    let densa = CENA.to_string();
    let tipica = cena_tipica(40);
    let mut o = format!(
        "Medição P4b: carga típica x stress, por fase | {} amostras de quadro (+60 de aquecimento)\nPlataforma: {}-{} | núcleos: {}\nCondições: {}\n",
        n,
        std::env::consts::ARCH,
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(0, |v| v.get()),
        condicoes
    );
    o += "Cenas: típica = 4 paredes + 40 corpos espaçados; densa = 4 paredes + 200 corpos (examples/ffi/cena.json). Script típico = até 32 leituras + 4 comandos por passo; stress = zerar_vx (1 leitura + 1 comando por colisão, até 256).\n";
    o += "Tempos por fase têm 2 leituras de relógio por chamada ao hospedeiro (inflam um pouco a fase 'hospedeiro'). 'convidado puro' = chamar menos o tempo dentro do hospedeiro (inclui a travessia do wasmi).\n";
    for passos in [1usize, 5] {
        o += &rodada("típica 40 corpos", &tipica, None, passos, n);
        o += &rodada(
            "típica 40 corpos + script típico",
            &tipica,
            Some(WAT_TIPICO),
            passos,
            n,
        );
        o += &rodada("densa 200 corpos", &densa, None, passos, n);
        o += &rodada(
            "densa 200 corpos + script típico",
            &densa,
            Some(WAT_TIPICO),
            passos,
            n,
        );
        o += &rodada(
            "densa 200 corpos + script STRESS",
            &densa,
            Some(WAT_STRESS),
            passos,
            n,
        );
    }
    o += "As cenas COM e SEM script podem divergir (os scripts escrevem velocidades). Wasmi continua candidato; nenhuma garantia de 60 Hz. Resultado provisório; 5 passos por quadro é o teto de recuperação, não o regime normal.";
    o
}

const WAT_VAZIO: &str = include_str!("../../runtime-scripts/scripts/vazio.wat");

#[derive(Clone, Copy, PartialEq)]
enum Lote {
    Texto,
    Direto,
}

/// Uma rodada do A/B (P4c). Sem cronômetro dentro do hospedeiro; custo do script = soma das fases do script.
fn rodada_ab(
    titulo: &str,
    cena_json: &str,
    wat: &str,
    passos: usize,
    n: usize,
    modo: Lote,
) -> String {
    let ritmo = passos == 1;
    let mut cena = cena_de(cena_json);
    let wasm = wat::parse_str(wat).expect("wat");
    let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
    let mut g = h.instanciar(Instantaneo::novo()).expect("instanciar");
    let aquec = 60usize;
    let us = |d: Duration| d.as_secs_f64() * 1e6;
    let (mut quadro, mut custo, mut atraso) = (Vec::new(), Vec::new(), Vec::new());
    let (mut snap, mut ent, mut cham, mut conv, mut apl) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut n_ev, mut n_cmd) = (Vec::new(), Vec::new());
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
        let mut script_us = 0.0f64;
        for _ in 0..passos {
            let a = cena.avancar(DT + 1e-9, (800.0, 450.0)).expect("avancar");
            assert_eq!(a.passos, 1, "esperava 1 passo");
            let eventos = cena.eventos_pendentes();
            let t = Instant::now();
            g.definir_instantaneo(Instantaneo::de_cena(&cena));
            let d_snap = us(t.elapsed());
            let t = Instant::now();
            let ne = g.entregar_eventos(&eventos).expect("eventos");
            let d_ent = us(t.elapsed());
            let t = Instant::now();
            let r = g.chamar("por_passo", ne as i32, 1_000_000, None);
            let d_cham = us(t.elapsed());
            let cmds = match r {
                Resultado::Ok { cmds, .. } => cmds,
                r => panic!("o script falhou: {r:?}"),
            };
            let t = Instant::now();
            let lote: Value = match modo {
                Lote::Texto => serde_json::from_str(&lote_json(&cmds)).expect("lote"),
                Lote::Direto => lote_valor(&cmds),
            };
            let d_conv = us(t.elapsed());
            let t = Instant::now();
            cena.aplicar_comandos(&lote).expect("aplicar");
            let d_apl = us(t.elapsed());
            script_us += d_snap + d_ent + d_cham + d_conv + d_apl;
            if i >= aquec {
                snap.push(d_snap);
                ent.push(d_ent);
                cham.push(d_cham);
                conv.push(d_conv);
                apl.push(d_apl);
                n_ev.push(ne as f64);
                n_cmd.push(cmds.len() as f64);
            }
        }
        if i >= aquec {
            quadro.push(ms(ini.elapsed()));
            custo.push(script_us / 1000.0);
            if ritmo {
                atraso.push(ms(ini.saturating_duration_since(t0 + QUADRO * i as u32)));
            }
        }
    }
    let max = |v: &[f64]| v.iter().cloned().fold(0.0, f64::max);
    let cont = |v: &[f64], lim: f64| v.iter().filter(|&&x| x > lim).count();
    let mut o = format!(
        "== {titulo} | {passos} passo(s)/quadro | lote {} | {} ==\n",
        if modo == Lote::Texto {
            "TEXTO"
        } else {
            "DIRETO"
        },
        if ritmo { "a 60 Hz" } else { "sem ritmo" }
    );
    o += &format!(
        "  quadro (ms): p50 {:.2} p95 {:.2} p99 {:.2} max {:.2} | >16,7 ms: {} de {}\n",
        pct(&quadro, 0.5),
        pct(&quadro, 0.95),
        pct(&quadro, 0.99),
        max(&quadro),
        cont(&quadro, 16.7),
        quadro.len()
    );
    o += &format!(
        "  custo do script por quadro (ms): p50 {:.2} p95 {:.2} p99 {:.2} max {:.2} | p50 = {:.0}% de 16,7 ms | >2 ms: {} de {}\n",
        pct(&custo, 0.5),
        pct(&custo, 0.95),
        pct(&custo, 0.99),
        max(&custo),
        100.0 * pct(&custo, 0.5) / 16.667,
        cont(&custo, 2.0),
        custo.len()
    );
    let par = |nome: &str, v: &[f64]| format!("{nome} {:.0}/{:.0}", pct(v, 0.5), pct(v, 0.95));
    o += &format!(
        "  fases do script, µs por passo p50/p95: {} | {} | {} | {} | {}\n",
        par("instantâneo", &snap),
        par("eventos", &ent),
        par("convidado+hospedeiro", &cham),
        par("conversão do lote", &conv),
        par("aplicar", &apl)
    );
    o += &format!(
        "  por passo p50: {:.0} eventos entregues, {:.0} comandos\n",
        pct(&n_ev, 0.5),
        pct(&n_cmd, 0.5)
    );
    o
}

fn ab(n: usize, condicoes: &str) -> String {
    let (densa, tipica) = (CENA.to_string(), cena_tipica(40));
    let mut o = format!(
        "Medição P4c: A/B do lote de comandos (TEXTO = formata e reanalisa o JSON; DIRETO = lote já como Value) | {} amostras (+60 de aquecimento)\nPlataforma: {}-{} | núcleos: {}\nCondições: {}\n",
        n,
        std::env::consts::ARCH,
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(0, |v| v.get()),
        condicoes
    );
    o += "Cenários: 1) script vazio e 2) script típico (até 32 leituras + 4 comandos), cena típica de 40 corpos; 3) stress zerar_vx a 1 passo/quadro e 4) a 5 passos/quadro, cena densa de 200 corpos. 1 passo = a 60 Hz; 5 passos = sem ritmo. Custo do script = instantâneo + eventos + convidado/hospedeiro + conversão + aplicar (sem cronômetro por chamada).\n";
    let cenarios: [(&str, &str, &str, usize); 4] = [
        ("1 script vazio (40 corpos)", &tipica, WAT_VAZIO, 1),
        ("2 script típico (40 corpos)", &tipica, WAT_TIPICO, 1),
        ("3 stress zerar_vx (200 corpos)", &densa, WAT_STRESS, 1),
        ("4 stress zerar_vx (200 corpos)", &densa, WAT_STRESS, 5),
    ];
    for (nome, cena, wat, passos) in cenarios {
        for modo in [Lote::Texto, Lote::Direto] {
            o += &rodada_ab(nome, cena, wat, passos, n, modo);
        }
    }
    o += "Texto e direto aplicam os MESMOS comandos pelo mesmo núcleo, então as cenas evoluem igual. Wasmi continua candidato; nenhuma garantia de 60 Hz. Resultado provisório.";
    o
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

    let condicoes = valor("--condicoes").unwrap_or_else(|| "não informadas".to_string());
    if args.iter().any(|a| a == "--ab") {
        println!("{}", ab(n, &condicoes));
        return;
    }
    if args.iter().any(|a| a == "--tudo") {
        println!("{}", tudo(n, &condicoes));
        return;
    }
    if args.iter().any(|a| a == "--script") {
        let mut out = format!(
            "Medição com script (P3): núcleo direto + hospedeiro wasmi (compilação antecipada), SEM camada FFI, {} amostras de quadro\nPlataforma: {}-{} | núcleos: {}\nCondições: {}\nCena: {} bytes de JSON, 5 passos por quadro, script zerar_vx (orçamento 100000 de fuel por passo)\n",
            n,
            std::env::consts::ARCH,
            std::env::consts::OS,
            std::thread::available_parallelism().map_or(0, |v| v.get()),
            condicoes,
            cena.len()
        );
        out += &medir_modo(&cena, n, ritmo, false);
        out += &medir_modo(&cena, n, ritmo, true);
        out += "As cenas COM e SEM script divergem (o script zera velocidades). Wasmi continua candidato; nenhuma garantia de 60 Hz. Resultado provisório.";
        println!("{out}");
        return;
    }

    let mut out = format!(
        "Medição FFI nativa (runtime-ffi, ABI v{}), {} amostras de quadro\nAlvo: {}-{} | núcleos: {}\nCondições: {}\nCena: {} bytes de JSON\n",
        motor_abi_versao(),
        n,
        std::env::consts::ARCH,
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(0, |v| v.get()),
        condicoes,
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
