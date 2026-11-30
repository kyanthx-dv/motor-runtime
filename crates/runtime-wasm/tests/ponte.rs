//! Testes da ponte (chamando as funções exportadas como a página faria, só por cópias de bytes).
#![allow(clippy::missing_safety_doc)]
use runtime_wasm::*;
use serde_json::Value;

fn enviar(json: &str) {
    let p = reservar(json.len());
    // Escreve na memória reservada, como a página faz em `new Uint8Array(memory.buffer, ptr, len).set(bytes)`.
    unsafe { std::ptr::copy_nonoverlapping(json.as_ptr(), p, json.len()) };
}

fn saida() -> Value {
    // Copia os bytes na hora (a página usa `.slice()`).
    let b = unsafe { std::slice::from_raw_parts(saida_ptr(), saida_len()) }.to_vec();
    serde_json::from_slice(&b).unwrap()
}

fn chamar(json: &str, f: extern "C" fn() -> i32) -> i32 {
    enviar(json);
    f()
}

fn valor(id: u64, campo: &str) -> Option<f64> {
    let q = format!(r#"{{"id":{id},"comp":"Transform","campo":"{campo}"}}"#);
    assert_eq!(chamar(&q, consultar), 0);
    saida().get("valor").and_then(Value::as_f64)
}

fn cena_basica() {
    let ents = r#"[{"nome":"p","Transform":{"x":1.0,"y":2.0},"Velocity":{"vx":0.0,"vy":0.0},"Controller":{"aceleracao":600.0,"velMax":100.0}}]"#;
    assert_eq!(chamar(ents, iniciar), 0);
}

#[test]
fn entrada_e_copiada_e_nao_fica_referenciada() {
    cena_basica();
    let lote = r#"[{"op":"definir","id":1,"comp":"Transform","campo":"x","valor":42.5}]"#;
    enviar(lote);
    assert_eq!(aplicar(), 0);
    // A página reutiliza/sobrescreve o buffer de entrada: o estado do núcleo não pode mudar.
    enviar(&"x".repeat(lote.len()));
    assert_eq!(valor(1, "x"), Some(42.5));
    // A saída lida antes continua válida depois de outra chamada (foi copiada).
    let antes = saida();
    assert_eq!(chamar("[]", aplicar), 0);
    assert_eq!(antes.get("valor").and_then(Value::as_f64), Some(42.5));
}

#[test]
fn lote_com_comando_invalido_nao_aplica_nada() {
    cena_basica();
    let lote = r#"[{"op":"definir","id":1,"comp":"Transform","campo":"x","valor":50.0},{"op":"definir","id":1,"comp":"Transform","campo":"nada","valor":1.0}]"#;
    assert_eq!(chamar(lote, aplicar), 2);
    let s = saida();
    assert_eq!(s.get("ok"), Some(&Value::Bool(false)));
    assert_eq!(
        s.get("codigo").and_then(Value::as_str),
        Some("comando_invalido")
    );
    assert_eq!(
        valor(1, "x"),
        Some(1.0),
        "o primeiro comando não pode ter sido aplicado"
    );
}

#[test]
fn json_invalido_e_sem_cena_tem_codigos() {
    assert_eq!(chamar("{nao e json", aplicar), 1);
    assert_eq!(chamar("[]", iniciar), 0);
}

#[test]
fn entrada_de_eixos_move_e_comandos_voltam_como_eventos() {
    cena_basica();
    assert_eq!(eixos(1.0, 0.0), 0);
    assert_eq!(avancar(3.0 / 60.0 + 1e-6), 3);
    assert!(
        valor(1, "x").unwrap() > 1.0,
        "o controle acelerou o jogador"
    );
    // Volta de ida e volta: comando `emitir` do convidado vira evento lido pela página.
    assert_eq!(
        chamar(r#"[{"op":"emitir","nome":"ola","dados":{"n":1}}]"#, aplicar),
        0
    );
    assert_eq!(eventos(), 0);
    let ev = saida();
    let lista = ev.as_array().unwrap();
    assert_eq!(lista.len(), 1);
    let primeiro = lista[0].as_array().unwrap();
    assert_eq!(primeiro[0].as_str(), Some("ola"));
}
