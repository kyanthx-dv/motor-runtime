//! Testes do hospedeiro: `cmd` e `ler_numero` (incluindo chamadas em laço e falhas), fuel, memória, tetos, prazo,
//! descarte e atomicidade no núcleo. Os números de fuel abaixo foram idênticos em x86_64 e no Redmi 13C (aarch64).

use runtime_core::Cena;
use runtime_scripts::*;
use serde_json::Value;
use std::time::Duration;

const WAT: &str = r#"
(module
  (import "env" "cmd" (func $cmd (param i32 i32 i32)))
  (import "env" "ler_numero" (func $ler (param i32 i32) (result f64)))
  (memory (export "mem") 1)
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
    (loop $l (br $l)))
  (func (export "grow_laco") (param i32)
    (loop $l (drop (memory.grow (i32.const 1))) (br $l)))
  ;; só chama ler_numero, sem parar
  (func (export "ler_laco") (param i32)
    (loop $l (drop (call $ler (i32.const 1) (i32.const 0))) (br $l)))
  ;; só chama cmd, sem parar
  (func (export "cmd_laco") (param i32)
    (loop $l (call $cmd (i32.const 1) (i32.const 1) (i32.const 7)) (br $l)))
  ;; vx(1) := trunc(x do id lido); vx(2) := 1 se o valor lido for NaN, senão 0
  (func (export "eco") (param $id i32)
    (local $v f64)
    (local.set $v (call $ler (local.get $id) (i32.const 0)))
    (call $cmd (i32.const 1) (i32.const 1) (i32.trunc_sat_f64_s (local.get $v)))
    (call $cmd (i32.const 1) (i32.const 2) (f64.ne (local.get $v) (local.get $v))))
  (func (export "campo_ruim") (param $id i32)
    (drop (call $ler (local.get $id) (i32.const 9))))
  ;; emite 1 comando e depois quebra
  (func (export "quebra") (param i32)
    (call $cmd (i32.const 1) (i32.const 1) (i32.const 55))
    unreachable)
  ;; emite um comando válido, um com op desconhecido e outro válido
  (func (export "op_ruim") (param i32)
    (call $cmd (i32.const 1) (i32.const 1) (i32.const 11))
    (call $cmd (i32.const 9) (i32.const 2) (i32.const 22))
    (call $cmd (i32.const 1) (i32.const 3) (i32.const 33))))
"#;

fn hospedeiro(l: Limites) -> Hospedeiro {
    let wasm = wat::parse_str(WAT).expect("wat");
    Hospedeiro::novo(&wasm, l).expect("módulo")
}

fn cena() -> Cena {
    let mut c = Cena::nova();
    for i in 0..20 {
        let e: Value = serde_json::from_str(&format!(
            r#"{{"nome":"e","Transform":{{"x":{},"y":0}},"Velocity":{{"vx":0,"vy":0}}}}"#,
            i * 10
        ))
        .expect("entidade");
        c.create(&e).expect("create");
    }
    c
}

fn vx(c: &Cena, id: u64) -> f64 {
    c.numero(id, "Velocity", "vx").expect("vx")
}

fn convidado(h: &Hospedeiro, c: &Cena) -> Convidado {
    h.instanciar(Instantaneo::de_cena(c)).expect("instanciar")
}

const ORC: u64 = 10_000_000;

#[test]
fn convidado_normal_aplica_comandos_no_nucleo() {
    let h = hospedeiro(Limites::default());
    let mut c = cena();
    let mut g = convidado(&h, &c);
    let Resultado::Ok { cmds, fuel } = g.chamar("comandos", 20, ORC, None) else {
        panic!("esperava Ok");
    };
    assert_eq!(cmds.len(), 20);
    println!("FUEL comandos(20) = {fuel}");
    aplicar(&mut c, &cmds).expect("aplicar");
    assert_eq!(vx(&c, 1), 10.0);
    assert_eq!(vx(&c, 20), 29.0);
}

#[test]
fn laco_infinito_e_interrompido_e_nada_chega_ao_nucleo() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut g = convidado(&h, &c);
    let r = g.chamar("laco_infinito", 0, 100_000, None);
    assert_eq!(
        r,
        Resultado::SemFuel {
            descartados: 1,
            fuel: 100_000
        }
    );
    assert_eq!(vx(&c, 1), 0.0, "o comando da execução interrompida vazou");
}

#[test]
fn interrupcao_por_fuel_e_deterministica() {
    let c = cena();
    let mut vistos = Vec::new();
    for _ in 0..50 {
        let h = hospedeiro(Limites::default()); // motor novo a cada execução
        let mut g = convidado(&h, &c);
        vistos.push(g.chamar("comandos", 1_000_000, 4_000, None));
    }
    println!("FUEL interrupcao = {:?}", vistos[0]);
    assert!(matches!(vistos[0], Resultado::SemFuel { .. }));
    assert!(vistos.iter().all(|r| r == &vistos[0]));
}

#[test]
fn fuel_independe_do_historico_do_motor() {
    let c = cena();
    let fuel_de = |g: &mut Convidado| match g.chamar("comandos", 20, ORC, None) {
        Resultado::Ok { fuel, .. } => fuel,
        r => panic!("esperava Ok: {r:?}"),
    };
    let h1 = hospedeiro(Limites::default());
    let f1 = fuel_de(&mut convidado(&h1, &c)); // primeira chamada do motor
    let f2 = fuel_de(&mut convidado(&h1, &c)); // motor já "aquecido"
    let f3 = fuel_de(&mut convidado(&hospedeiro(Limites::default()), &c)); // motor novo
    assert_eq!((f1, f2), (f2, f3), "o fuel depende do histórico do motor");
}

#[test]
fn teto_de_comandos_descarta_tudo() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut g = convidado(&h, &c);
    let r = g.chamar("comandos", 5000, ORC, None);
    let Resultado::Limite {
        que, descartados, ..
    } = &r
    else {
        panic!("esperava limite de comandos: {r:?}");
    };
    assert_eq!((*que, *descartados), ("limite:comandos", MAX_CMDS));
    // cmd em laço: o teto de comandos corta antes do de chamadas e antes do fuel acabar
    let r = g.chamar("cmd_laco", 0, ORC, None);
    let Resultado::Limite { que, fuel, .. } = &r else {
        panic!("esperava limite: {r:?}");
    };
    assert_eq!(*que, "limite:comandos");
    assert!(*fuel < 1_000_000);
}

#[test]
fn ler_numero_em_laco_e_cortado_pelo_teto_de_chamadas() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut fuel_visto = None;
    for _ in 0..20 {
        let mut g = convidado(&h, &c);
        let r = g.chamar("ler_laco", 0, ORC, None);
        let Resultado::Limite {
            que,
            fuel,
            descartados,
        } = r
        else {
            panic!("esperava limite de chamadas: {r:?}");
        };
        assert_eq!((que, descartados), ("limite:chamadas", 0));
        assert!(
            fuel < 1_000_000,
            "o teto devia parar bem antes do fuel: {fuel}"
        );
        assert_eq!(*fuel_visto.get_or_insert(fuel), fuel, "não determinístico");
        println!("FUEL ler_laco = {fuel}");
    }
}

#[test]
fn ler_numero_le_do_instantaneo_e_trata_id_inexistente() {
    let h = hospedeiro(Limites::default());
    let mut c = cena();
    let mut g = convidado(&h, &c);
    // entidade 5 tem x = 40
    let Resultado::Ok { cmds, .. } = g.chamar("eco", 5, ORC, None) else {
        panic!("esperava Ok");
    };
    aplicar(&mut c, &cmds).expect("aplicar");
    assert_eq!(vx(&c, 1), 40.0);
    assert_eq!(vx(&c, 2), 0.0);
    // id inexistente: NaN, não é erro
    let Resultado::Ok { cmds, .. } = g.chamar("eco", 999, ORC, None) else {
        panic!("esperava Ok");
    };
    aplicar(&mut c, &cmds).expect("aplicar");
    assert_eq!(vx(&c, 1), 0.0);
    assert_eq!(vx(&c, 2), 1.0);
    // o instantâneo é uma cópia: mudar a cena depois não muda o que o convidado lê até redefini-lo
    c.aplicar_comandos(
        &serde_json::from_str::<Value>(
            r#"[{"op":"definir","id":5,"comp":"Transform","campo":"x","valor":77.0}]"#,
        )
        .expect("lote"),
    )
    .expect("aplicar");
    let Resultado::Ok { cmds, .. } = g.chamar("eco", 5, ORC, None) else {
        panic!("esperava Ok");
    };
    assert_eq!(cmds[0], (1, 1, 40));
    g.definir_instantaneo(Instantaneo::de_cena(&c));
    let Resultado::Ok { cmds, .. } = g.chamar("eco", 5, ORC, None) else {
        panic!("esperava Ok");
    };
    assert_eq!(cmds[0], (1, 1, 77));
}

#[test]
fn campo_invalido_e_falha_e_descarta() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut g = convidado(&h, &c);
    let r = g.chamar("campo_ruim", 1, ORC, None);
    let Resultado::Falha(msg) = &r else {
        panic!("esperava falha: {r:?}");
    };
    assert!(msg.contains("argumento:campo"), "{msg}");
}

#[test]
fn trap_do_convidado_descarta_os_comandos() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut g = convidado(&h, &c);
    let r = g.chamar("quebra", 0, ORC, None);
    assert!(matches!(r, Resultado::Falha(_)), "{r:?}");
    assert_eq!(vx(&c, 1), 0.0);
    // o convidado seguinte (instância nova) funciona
    let mut g2 = convidado(&h, &c);
    assert!(matches!(
        g2.chamar("vazio", 0, ORC, None),
        Resultado::Ok { .. }
    ));
}

#[test]
fn export_ausente_e_falha_sem_panico() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut g = convidado(&h, &c);
    assert!(matches!(
        g.chamar("nao_existe", 0, ORC, None),
        Resultado::Falha(_)
    ));
}

#[test]
fn memory_grow_em_laco_para_no_teto_e_o_fuel_encerra() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut base = None;
    for _ in 0..20 {
        let mut g = convidado(&h, &c);
        let r = g.chamar("grow_laco", 0, 100_000, None);
        assert!(matches!(r, Resultado::SemFuel { .. }), "{r:?}");
        assert_eq!(g.paginas(), PAGINAS_MAX);
        match &base {
            None => base = Some(r),
            Some(b) => assert_eq!(&r, b),
        }
    }
}

#[test]
fn memory_grow_negado_com_trap_vira_falha() {
    let h = hospedeiro(Limites {
        trap_grow: true,
        ..Limites::default()
    });
    let c = cena();
    let mut g = convidado(&h, &c);
    let r = g.chamar("grow_laco", 0, 100_000, None);
    assert!(matches!(r, Resultado::Falha(_)), "{r:?}");
    assert_eq!(g.paginas(), PAGINAS_MAX);
}

#[test]
fn instancia_nova_recomeca_do_zero() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut g = convidado(&h, &c);
    let _ = g.chamar("grow_laco", 0, 100_000, None);
    assert_eq!(g.paginas(), PAGINAS_MAX);
    let g2 = convidado(&h, &c);
    assert_eq!(g2.paginas(), 1);
}

#[test]
fn prazo_posterior_descarta_execucao_longa() {
    let h = hospedeiro(Limites::default());
    let c = cena();
    let mut g = convidado(&h, &c);
    let r = g.chamar(
        "soma",
        5_000_000,
        1_000_000_000,
        Some(Duration::from_millis(1)),
    );
    assert!(matches!(r, Resultado::Prazo { .. }), "{r:?}");
    // sem prazo, a mesma execução termina bem
    assert!(matches!(
        g.chamar("soma", 1000, ORC, Some(Duration::from_secs(10))),
        Resultado::Ok { .. }
    ));
}

#[test]
fn lote_com_comando_invalido_e_recusado_inteiro_pelo_nucleo() {
    let h = hospedeiro(Limites::default());
    let mut c = cena();
    let mut g = convidado(&h, &c);
    let Resultado::Ok { cmds, .. } = g.chamar("op_ruim", 0, ORC, None) else {
        panic!("esperava Ok");
    };
    assert_eq!(cmds.len(), 3);
    let e = aplicar(&mut c, &cmds).expect_err("o núcleo devia recusar");
    assert_eq!(e.codigo.como_str(), "comando_desconhecido");
    assert_eq!(vx(&c, 1), 0.0, "o 1º comando não pode ter sido aplicado");
    assert_eq!(vx(&c, 3), 0.0, "o 3º comando não pode ter sido aplicado");
}
