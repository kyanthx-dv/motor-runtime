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
