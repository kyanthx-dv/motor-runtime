//! Quanto custa um passo com muitos objetos com script. Sem SDL nem desenho.
//! `cargo run --release --no-default-features --example medir_scripts`
use player_nativo::{pacote, scripts::Scripts};
use serde_json::json;
use std::time::Instant;

const DT: f64 = 1.0 / 60.0;

const CASOS: [(&str, &str); 5] = [
    (
        "andar",
        "function a_cada_passo(e, dt) e.vx = math.sin(e.x * 0.1) * 20 end",
    ),
    (
        "memoria",
        "function a_cada_passo(e, dt) e.vars.t = (e.vars.t or 0) + dt end",
    ),
    (
        "somar",
        "function a_cada_passo(e, dt) e:somar('v3', 1) end",
    ),
    (
        "a_cada",
        "a_cada(0.5, function(e) e.vy = -e.vy end)",
    ),
    (
        "perto",
        "function a_cada_passo(e, dt) local a = e:perto('heroi', 200) if a then e.vx = a.x - e.x end end",
    ),
];

fn main() {
    let variaveis: serde_json::Map<_, _> = (0..40).map(|i| (format!("v{i}"), json!(i))).collect();
    let args: Vec<String> = std::env::args().collect();
    let tamanhos: Vec<usize> = match args.get(2).and_then(|n| n.parse().ok()) {
        Some(n) => vec![n],
        None => vec![300, 1000, 3000],
    };
    println!(
        "{:<10}{:>8}{:>14}{:>14}",
        "script", "objetos", "scripts (ms)", "resto (ms)"
    );
    for (nome, src) in CASOS {
        if args.get(1).is_some_and(|a| a != nome) {
            continue;
        }
        for n in tamanhos.clone() {
            let lado = (n as f64).sqrt() as usize + 1;
            let mut ents: Vec<_> = (0..n)
                .map(|i| {
                    json!({"id": i + 1, "nome": format!("o{i}"),
                    "Transform": {"x": (i % lado) * 20, "y": (i / lado) * 20},
                    "Velocity": {"vx": 5, "vy": 5}, "Retangulo": {"w": 6, "h": 6, "cor": [1, 2, 3]},
                    "Script": {"arquivo": "scripts/a.luau"}})
                })
                .collect();
            ents.push(json!({"id": n + 1, "nome": "heroi", "Transform": {"x": 100, "y": 100}}));
            let cena = json!({"formato": 1, "estado": {"vars": variaveis}, "entidades": ents});
            let mut c = pacote::carregar_texto(&cena.to_string())
                .expect("cena")
                .cena;
            let fonte = [("scripts/a.luau".to_string(), src.to_string())];
            let mut s = Scripts::novo(&fonte, &c).expect("script");
            let (mut t_s, mut t_c) = (0.0, 0.0);
            for passo in 0..90 {
                let t = Instant::now();
                c.avancar(DT, (800.0, 450.0)).expect("passo");
                let evs = c.eventos_pendentes();
                let meio = Instant::now();
                let r = s.passo(&mut c, DT, &evs, false);
                assert!(r.erros.is_empty(), "{:?}", r.erros);
                if passo >= 30 {
                    t_c += (meio - t).as_secs_f64();
                    t_s += meio.elapsed().as_secs_f64();
                }
            }
            println!(
                "{nome:<10}{n:>8}{:>14.2}{:>14.2}",
                t_s * 1000.0 / 60.0,
                t_c * 1000.0 / 60.0
            );
        }
    }
}
