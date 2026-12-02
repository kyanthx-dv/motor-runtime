//! Script de carga típica (`scripts/tipico.wat`) e o cronômetro do hospedeiro.

use runtime_scripts::*;

const WAT: &str = include_str!("../scripts/tipico.wat");

fn convidado(cron: bool) -> Convidado {
    let wasm = wat::parse_str(WAT).expect("wat");
    let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
    let mut snap = Instantaneo::novo();
    for id in 1..=12 {
        snap.inserir(id, id as f64, 2.0 * id as f64, 3.7, 0.0);
    }
    let mut g = h.instanciar(snap).expect("instanciar");
    g.cronometrar(cron);
    g
}

#[test]
fn custo_tipico_e_conhecido() {
    let mut g = convidado(true);
    // 3 colisões entregues
    g.escrever(
        1024,
        &[
            5, 0, 0, 0, 6, 0, 0, 0, 7, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0, 10, 0, 0, 0,
        ],
    )
    .expect("eventos");
    match g.chamar("por_passo", 3, 100_000, None) {
        Resultado::Ok { cmds, .. } => {
            assert_eq!(cmds.len(), 4);
            assert_eq!(cmds[0], (1, 5, 3)); // vx 3.7 truncado
        }
        r => panic!("{r:?}"),
    }
    // 6 leituras de eventos + 8*2 (x, y) + 8 (vx) + 4 comandos
    assert_eq!(g.chamadas(), 6 + 16 + 8 + 4);
    assert!(g.ns_hospedeiro() > 0);
}

#[test]
fn sem_cronometro_nao_mede() {
    let mut g = convidado(false);
    assert!(matches!(
        g.chamar("por_passo", 0, 100_000, None),
        Resultado::Ok { .. }
    ));
    assert_eq!(g.ns_hospedeiro(), 0);
    // sem eventos: 8*2 (x, y) + 8 (vx) + 4 comandos
    assert_eq!(g.chamadas(), 16 + 8 + 4);
}

#[test]
fn lote_valor_e_igual_ao_lote_json_analisado() {
    let cmds = [(1, 5, 3), (1, 6, -7), (1, 7, 0), (9, 8, 2)];
    let texto: serde_json::Value = serde_json::from_str(&lote_json(&cmds)).expect("json");
    assert_eq!(lote_valor(&cmds), texto);
    assert_eq!(lote_valor(&[]), serde_json::json!([]));
}

#[test]
fn script_vazio_nao_emite_nada() {
    let wasm = wat::parse_str(include_str!("../scripts/vazio.wat")).expect("wat");
    let h = Hospedeiro::novo(&wasm, Limites::default()).expect("módulo");
    let mut g = h.instanciar(Instantaneo::novo()).expect("instanciar");
    match g.chamar("por_passo", 0, 100_000, None) {
        Resultado::Ok { cmds, fuel } => {
            assert!(cmds.is_empty());
            assert!(fuel < 20, "script vazio gastou {fuel} de fuel");
        }
        r => panic!("{r:?}"),
    }
}
