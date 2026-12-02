//! O primeiro script de teste (`scripts/zerar_vx.wat`) dentro do laço de passos de uma cena com física: entrega de eventos,
//! comandos aplicados no núcleo e reprodutibilidade. Não é integração com o jogo.

use runtime_core::Cena;
use runtime_scripts::*;
use serde_json::Value;

const WAT: &str = include_str!("../scripts/zerar_vx.wat");
const DT: f64 = 1.0 / 60.0;
const ORC: u64 = 100_000;

fn cena() -> Cena {
    let mut c = Cena::nova();
    for (x, vx) in [(100.0, 40.0), (140.0, -40.0)] {
        let e: Value = serde_json::from_str(&format!(
            r#"{{"nome":"b","Transform":{{"x":{x},"y":100}},"Velocity":{{"vx":{vx},"vy":0}},"Body":{{"raio":8,"massa":1,"elasticidade":1.0}}}}"#
        ))
        .expect("entidade");
        c.create(&e).expect("create");
    }
    c
}

/// Roda `passos` passos com o script; devolve fuel de cada chamada, eventos entregues e o estado final.
fn rodar(passos: usize) -> (Vec<u64>, usize, [f64; 4]) {
    let mut cena = cena();
    let wasm = wat::parse_str(WAT).expect("wat");
    let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
    let mut g = h.instanciar(Instantaneo::novo()).expect("instanciar");
    let (mut fuels, mut eventos) = (Vec::new(), 0usize);
    for _ in 0..passos {
        let a = cena.avancar(DT + 1e-9, (800.0, 450.0)).expect("avancar");
        assert_eq!(a.passos, 1);
        let ev = cena.eventos_pendentes();
        g.definir_instantaneo(Instantaneo::de_cena(&cena));
        let n = g.entregar_eventos(&ev).expect("eventos");
        eventos += n;
        match g.chamar("por_passo", n as i32, ORC, None) {
            Resultado::Ok { cmds, fuel } => {
                fuels.push(fuel);
                aplicar(&mut cena, &cmds).expect("aplicar");
            }
            r => panic!("o script falhou: {r:?}"),
        }
    }
    let n = |id: u64, comp: &str, campo: &str| cena.numero(id, comp, campo).expect("campo");
    let estado = [
        n(1, "Transform", "x"),
        n(2, "Transform", "x"),
        n(1, "Velocity", "vx"),
        n(2, "Velocity", "vx"),
    ];
    (fuels, eventos, estado)
}

#[test]
fn script_zera_a_velocidade_dos_corpos_que_colidem() {
    let (fuels, eventos, estado) = rodar(120);
    assert!(eventos > 0, "nenhuma colisão foi entregue ao script");
    assert_eq!(fuels.len(), 120);
    assert_eq!(estado[2], 0.0);
    assert_eq!(estado[3], 0.0);
}

#[test]
fn script_mais_nucleo_e_reproduzivel() {
    let a = rodar(120);
    let b = rodar(120);
    assert_eq!(a.0, b.0, "fuel por chamada diferiu entre execuções");
    assert_eq!(a.1, b.1);
    assert_eq!(a.2, b.2, "estado final diferiu entre execuções");
    println!(
        "FUEL script por chamada: min {:?} max {:?}, eventos entregues {}",
        a.0.iter().min(),
        a.0.iter().max(),
        a.1
    );
}

#[test]
fn escrever_fora_da_memoria_e_erro_sem_panico() {
    let wasm = wat::parse_str(WAT).expect("wat");
    let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
    let mut g = h.instanciar(Instantaneo::novo()).expect("instanciar");
    assert!(g.escrever(OFFSET_EVENTOS, &[1, 2, 3, 4]).is_ok());
    assert!(g.escrever(65536, &[1]).is_err());
    assert!(g.escrever(usize::MAX, &[1]).is_err());
}

#[test]
fn eventos_alem_do_maximo_sao_ignorados() {
    let wasm = wat::parse_str(WAT).expect("wat");
    let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
    let mut g = h.instanciar(Instantaneo::novo()).expect("instanciar");
    let ev: Vec<(String, Value)> = (0..1000)
        .map(|i| {
            (
                "colisao".to_string(),
                serde_json::from_str(&format!(r#"{{"para":{},"outro":2}}"#, i + 1)).expect("json"),
            )
        })
        .collect();
    assert_eq!(g.entregar_eventos(&ev).expect("eventos"), MAX_EVENTOS);
    // outros tipos de evento não são entregues
    let outros = vec![(
        "gatilho".to_string(),
        serde_json::from_str::<Value>(r#"{"para":1,"outro":2}"#).expect("json"),
    )];
    assert_eq!(g.entregar_eventos(&outros).expect("eventos"), 0);
}

#[test]
fn colisao_com_corpo_sem_velocidade_nao_derruba_o_lote() {
    // parede estática (sem Velocity) em x = 120; a bola vai até ela
    let mut cena = Cena::nova();
    for e in [
        r#"{"nome":"parede","Transform":{"x":120,"y":100},"Body":{"w":10,"h":60,"massa":0}}"#,
        r#"{"nome":"bola","Transform":{"x":80,"y":100},"Velocity":{"vx":60,"vy":0},"Body":{"raio":8,"massa":1,"elasticidade":1.0}}"#,
    ] {
        let v: Value = serde_json::from_str(e).expect("entidade");
        cena.create(&v).expect("create");
    }
    let wasm = wat::parse_str(WAT).expect("wat");
    let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
    let mut g = h.instanciar(Instantaneo::novo()).expect("instanciar");
    let mut eventos = 0;
    for _ in 0..90 {
        cena.avancar(DT + 1e-9, (800.0, 450.0)).expect("avancar");
        let ev = cena.eventos_pendentes();
        g.definir_instantaneo(Instantaneo::de_cena(&cena));
        let n = g.entregar_eventos(&ev).expect("eventos");
        eventos += n;
        let Resultado::Ok { cmds, .. } = g.chamar("por_passo", n as i32, ORC, None) else {
            panic!("o script falhou");
        };
        assert!(
            cmds.iter().all(|c| c.1 == 2),
            "só a bola (id 2) pode receber comando"
        );
        aplicar(&mut cena, &cmds).expect("aplicar não pode recusar");
    }
    assert!(eventos > 0, "a bola não bateu na parede");
    assert_eq!(cena.numero(2, "Velocity", "vx"), Some(0.0));
}
