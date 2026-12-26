//! `Ritmo`: a velocidade do tempo de um objeto só.
use runtime_core::Cena;
use serde_json::{json, Value};

const DT: f64 = 1.0 / 60.0;

fn cena(estado: Value, ritmo: Value) -> (Cena, u64) {
    let mut c = Cena::nova();
    c.estado = estado;
    let mut o = json!({"nome": "o", "Transform": {"x": 0, "y": 0}, "Velocity": {"vx": 100, "vy": 0},
        "Body": {"w": 10, "h": 10, "massa": 1},
        "Animacao": {"atual": "a", "animacoes": {"a": {"quadros": 100, "fps": 10}}}});
    if !ritmo.is_null() {
        o["Ritmo"] = ritmo;
    }
    let id = c.create(&o).unwrap();
    (c, id)
}

fn andar(c: &mut Cena, passos: usize) {
    for _ in 0..passos {
        c.avancar(DT, (800.0, 450.0)).unwrap();
    }
}

#[test]
fn metade_do_ritmo_anda_e_anima_metade_sem_mudar_a_velocidade() {
    let (mut c, id) = cena(json!({}), json!({"valor": 0.5}));
    andar(&mut c, 60);
    assert!((c.numero(id, "Transform", "x").unwrap() - 50.0).abs() < 1e-6);
    assert_eq!(c.numero(id, "Velocity", "vx"), Some(100.0));
    let q = c.numero(id, "Animacao", "quadro").unwrap();
    assert!((4.0..=5.0).contains(&q), "{q}");
}

#[test]
fn sem_ritmo_ou_com_valor_estranho_e_o_normal() {
    for r in [Value::Null, json!({}), json!({"valor": "x"})] {
        let (mut c, id) = cena(json!({}), r);
        andar(&mut c, 60);
        assert!((c.numero(id, "Transform", "x").unwrap() - 100.0).abs() < 1e-6);
    }
}

#[test]
fn zero_para_no_ar_e_o_limite_e_quatro() {
    let g = json!({"gravidade": {"x": 0, "y": 900}});
    let (mut c, id) = cena(g, json!({"valor": 0}));
    andar(&mut c, 60);
    assert_eq!(c.numero(id, "Transform", "y"), Some(0.0));
    let (mut c, id) = cena(json!({}), json!({"valor": 99}));
    andar(&mut c, 60);
    assert!((c.numero(id, "Transform", "x").unwrap() - 400.0).abs() < 1e-6);
}

/// O salto tem a mesma altura e dura o dobro: é câmera lenta, não um salto mais fraco.
#[test]
fn salto_em_camera_lenta_chega_a_mesma_altura() {
    let topo = |r: f64| {
        let (mut c, id) = cena(
            json!({"gravidade": {"x": 0, "y": 900}}),
            json!({"valor": r}),
        );
        c.definir_numero(id, "Velocity", "vy", -300.0);
        let (mut alto, mut quando) = (0.0f64, 0i32);
        for i in 0..200 {
            andar(&mut c, 1);
            let y = c.numero(id, "Transform", "y").unwrap();
            if y < alto {
                (alto, quando) = (y, i);
            }
        }
        (alto, quando)
    };
    let ((a, ta), (b, tb)) = (topo(1.0), topo(0.5));
    assert!((a - b).abs() < 3.0, "{a} {b}");
    assert!((tb - 2 * ta).abs() <= 2, "{ta} {tb}");
}

/// Quatro vezes mais rápido não atravessa uma parede fina.
#[test]
fn rapido_nao_atravessa_paredes() {
    let (mut c, id) = cena(json!({}), json!({"valor": 4}));
    c.definir_numero(id, "Velocity", "vx", 700.0);
    c.create(&json!({"nome": "p", "Transform": {"x": 200, "y": 0}, "Body": {"w": 8, "h": 200, "massa": 0}}))
        .unwrap();
    andar(&mut c, 60);
    assert!(c.numero(id, "Transform", "x").unwrap() < 200.0);
}

/// Mover um filho muda a distância ao pai, também quando ele gira com o pai.
#[test]
fn filho_movido_fica_no_lugar_e_segue_o_pai() {
    for (girar, rot) in [(false, 0.0), (true, 0.7)] {
        let mut c = Cena::nova();
        let p = c
            .create(&json!({"nome": "p", "Transform": {"x": 100, "y": 50, "rot": rot}}))
            .unwrap();
        let f = c
            .create(&json!({"nome": "f", "Transform": {"x": 100, "y": 50}, "Pai": {"id": p, "girar": girar}}))
            .unwrap();
        assert!(c.mover_para(f, 130.0, 40.0));
        andar(&mut c, 2);
        let perto = |c: &Cena, k: &str, v: f64| {
            assert!((c.numero(f, "Transform", k).unwrap() - v).abs() < 1e-9);
        };
        perto(&c, "x", 130.0);
        perto(&c, "y", 40.0);
        c.mover_para(p, 0.0, 0.0);
        andar(&mut c, 1);
        perto(&c, "x", 30.0);
        perto(&c, "y", -10.0);
    }
}

/// Ler um componente só tem de dar o mesmo que o JSON da entidade inteira.
#[test]
fn componente_e_igual_ao_do_json_inteiro() {
    let (mut c, id) = cena(json!({}), json!({"valor": 0.5}));
    andar(&mut c, 3);
    let e = c.get(id).unwrap();
    let j = e.para_json();
    for k in ["Transform", "Velocity", "Body", "Animacao", "Ritmo"] {
        assert_eq!(e.componente(k).as_ref(), j.get(k), "{k}");
    }
    assert!(e.componente("id").is_none() && e.componente("nada").is_none());
}
