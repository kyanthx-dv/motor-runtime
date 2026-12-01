//! Testa a ABI nativa chamando as funções `extern "C"` como um cliente C faria: só ponteiros e tamanhos.

use runtime_ffi::*;
use serde_json::Value;

const BASICA: &str = r#"[{"nome":"p","Transform":{"x":1.0,"y":2.0},"Velocity":{"vx":0.0,"vy":0.0},"Controller":{"aceleracao":600.0,"velMax":100.0}}]"#;

fn enviar(
    m: *mut Motor,
    f: unsafe extern "C" fn(*mut Motor, *const u8, usize) -> i32,
    s: &str,
) -> i32 {
    unsafe { f(m, s.as_ptr(), s.len()) }
}

fn saida(m: *mut Motor) -> Value {
    let n = unsafe { motor_saida_len(m) };
    let mut buf = vec![0u8; n];
    let t = unsafe { motor_copiar_saida(m, buf.as_mut_ptr(), buf.len()) };
    assert_eq!(t, n);
    serde_json::from_slice(&buf).expect("saida json")
}

fn valor(m: *mut Motor, id: u64, campo: &str) -> f64 {
    let q = format!(r#"{{"id":{id},"comp":"Transform","campo":"{campo}"}}"#);
    assert_eq!(enviar(m, motor_consultar, &q), OK);
    saida(m)
        .get("valor")
        .and_then(Value::as_f64)
        .expect("valor")
}

fn novo() -> *mut Motor {
    let m = motor_novo();
    assert!(!m.is_null());
    assert_eq!(enviar(m, motor_iniciar, BASICA), OK);
    m
}

#[test]
fn versao_e_nulos() {
    assert_eq!(motor_abi_versao(), 1);
    unsafe {
        motor_liberar(std::ptr::null_mut());
        assert_eq!(motor_eixos(std::ptr::null_mut(), 0.0, 0.0), ARGUMENTO);
        assert_eq!(motor_avancar(std::ptr::null_mut(), 0.1), -3);
        assert_eq!(motor_eventos(std::ptr::null_mut()), ARGUMENTO);
        assert_eq!(motor_saida_len(std::ptr::null_mut()), 0);
        let m = motor_novo();
        assert_eq!(motor_iniciar(m, std::ptr::null(), 5), ARGUMENTO);
        assert_eq!(motor_avancar(m, 0.1), -1);
        assert_eq!(motor_eixos(m, 1.0, 0.0), SEM_CENA);
        assert_eq!(motor_eventos(m), SEM_CENA);
        motor_liberar(m);
    }
}

#[test]
fn entrada_e_copiada_nao_referenciada() {
    let m = novo();
    let lote = r#"[{"op":"definir","id":1,"comp":"Transform","campo":"x","valor":42.5}]"#;
    let mut buf = lote.as_bytes().to_vec();
    assert_eq!(unsafe { motor_aplicar(m, buf.as_ptr(), buf.len()) }, OK);
    buf.fill(b'x'); // sobrescreve a entrada depois da chamada
    assert_eq!(valor(m, 1, "x"), 42.5);
    unsafe { motor_liberar(m) };
}

#[test]
fn lote_atomico_e_erro_com_codigo() {
    let m = novo();
    let lote = r#"[{"op":"definir","id":1,"comp":"Transform","campo":"x","valor":50.0},{"op":"definir","id":1,"comp":"Transform","campo":"nada","valor":1.0}]"#;
    assert_eq!(enviar(m, motor_aplicar, lote), RECUSADO);
    let r = saida(m);
    assert_eq!(r.get("ok").and_then(Value::as_bool), Some(false));
    assert_eq!(
        r.get("codigo").and_then(Value::as_str),
        Some("comando_invalido")
    );
    assert_eq!(valor(m, 1, "x"), 1.0);
    assert_eq!(enviar(m, motor_aplicar, "{nao e json"), JSON_INVALIDO);
    unsafe { motor_liberar(m) };
}

#[test]
fn passos_eixos_e_eventos() {
    let m = novo();
    unsafe {
        assert_eq!(motor_eixos(m, 1.0, 0.0), OK);
        assert_eq!(motor_avancar(m, 3.0 / 60.0 + 1e-6), 3);
    }
    assert!(valor(m, 1, "x") > 1.0);
    let lote = r#"[{"op":"emitir","nome":"ola","dados":{"n":1}}]"#;
    assert_eq!(enviar(m, motor_aplicar, lote), OK);
    assert_eq!(unsafe { motor_eventos(m) }, OK);
    let ev = saida(m);
    let primeiro = ev
        .as_array()
        .and_then(|l| l.first())
        .and_then(Value::as_array);
    let nome = primeiro.and_then(|p| p.first()).and_then(Value::as_str);
    assert_eq!(nome, Some("ola"));
    unsafe { motor_liberar(m) };
}

#[test]
fn copiar_saida_com_buffer_pequeno_nao_copia() {
    let m = novo();
    assert_eq!(
        enviar(
            m,
            motor_consultar,
            r#"{"id":1,"comp":"Transform","campo":"x"}"#
        ),
        OK
    );
    let n = unsafe { motor_saida_len(m) };
    assert!(n > 2);
    let mut pequeno = vec![7u8; 2];
    let t = unsafe { motor_copiar_saida(m, pequeno.as_mut_ptr(), pequeno.len()) };
    assert_eq!(t, n);
    assert_eq!(pequeno, vec![7u8, 7u8]);
    unsafe { motor_liberar(m) };
}

#[test]
fn instancias_independentes() {
    let a = novo();
    let b = novo();
    assert_eq!(
        enviar(
            a,
            motor_aplicar,
            r#"[{"op":"definir","id":1,"comp":"Transform","campo":"x","valor":9.0}]"#
        ),
        OK
    );
    assert_eq!(valor(a, 1, "x"), 9.0);
    assert_eq!(valor(b, 1, "x"), 1.0);
    unsafe {
        motor_liberar(a);
        motor_liberar(b);
    }
}
