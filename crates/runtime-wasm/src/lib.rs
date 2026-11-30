//! Ponte WebAssembly: fatia vertical mínima entre a página (ou um convidado) e o núcleo.
//!
//! Regras de isolamento: tudo atravessa por **cópias** em buffers próprios deste módulo. A página escreve o
//! JSON de entrada no buffer devolvido por `reservar`, chama uma função, e lê a resposta no buffer de saída
//! (`saida_ptr`/`saida_len`) copiando os bytes na hora. Nenhum ponteiro para a cena, para entidades ou para o
//! heap do núcleo é exposto, e a entrada nunca é referenciada depois da chamada.
//!
//! Códigos de retorno: 0 ok, 1 JSON inválido, 2 recusado pelo núcleo (detalhes na saída), 3 sem cena.

use runtime_core::Cena;
use serde_json::{Map, Value};
use std::cell::RefCell;

#[derive(Default)]
struct Estado {
    cena: Option<Cena>,
    entrada: Vec<u8>,
    saida: Vec<u8>,
}

thread_local! {
    static ESTADO: RefCell<Estado> = RefCell::new(Estado::default());
}

const OK: i32 = 0;
const JSON_INVALIDO: i32 = 1;
const RECUSADO: i32 = 2;
const SEM_CENA: i32 = 3;
const TELA: (f64, f64) = (800.0, 450.0);

fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    ESTADO.with(|e| f(&mut e.borrow_mut()))
}

fn objeto(pares: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pares {
        m.insert(k.to_string(), v);
    }
    Value::Object(m)
}

fn entrada_json(e: &Estado) -> Result<Value, i32> {
    serde_json::from_slice::<Value>(&e.entrada).map_err(|_| JSON_INVALIDO)
}

fn responder_erro(e: &mut Estado, codigo: &str, detalhe: &str) {
    let v = objeto(vec![
        ("ok", Value::Bool(false)),
        ("codigo", Value::from(codigo)),
        ("detalhe", Value::from(detalhe)),
    ]);
    e.saida = serde_json::to_vec(&v).unwrap_or_default();
}

/// Reserva (e zera) o buffer de entrada com `n` bytes e devolve o endereço para a página escrever.
#[no_mangle]
pub extern "C" fn reservar(n: usize) -> *mut u8 {
    com(|e| {
        e.entrada = vec![0; n];
        e.entrada.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn saida_ptr() -> *const u8 {
    com(|e| e.saida.as_ptr())
}

#[no_mangle]
pub extern "C" fn saida_len() -> usize {
    com(|e| e.saida.len())
}

/// Cria uma cena nova a partir da lista JSON de entidades no buffer de entrada.
#[no_mangle]
pub extern "C" fn iniciar() -> i32 {
    com(|e| {
        let dados = match entrada_json(e) {
            Ok(v) => v,
            Err(c) => return c,
        };
        let Value::Array(lista) = dados else {
            responder_erro(
                e,
                "lote_invalido",
                "iniciar precisa de uma lista de entidades",
            );
            return RECUSADO;
        };
        let mut cena = Cena::nova();
        for ent in &lista {
            if let Err(err) = cena.create(ent) {
                responder_erro(e, err.codigo.como_str(), &err.detalhe);
                return RECUSADO;
            }
        }
        e.cena = Some(cena);
        e.saida.clear();
        OK
    })
}

/// Eixos de entrada (joystick/teclado) para o `controles`.
#[no_mangle]
pub extern "C" fn eixos(x: f64, y: f64) -> i32 {
    com(|e| match e.cena.as_mut() {
        Some(c) => {
            c.entrada = (x, y);
            OK
        }
        None => SEM_CENA,
    })
}

/// Um quadro: roda os passos fixos que couberem em `delta` segundos. Devolve o número de passos (>= 0) ou
/// um código negativo (-1 = sem cena, -2 = delta inválido).
#[no_mangle]
pub extern "C" fn avancar(delta: f64) -> i32 {
    com(|e| match e.cena.as_mut() {
        None => -1,
        Some(c) => match c.avancar(delta, TELA) {
            Ok(a) => a.passos as i32,
            Err(_) => -2,
        },
    })
}

/// Esvazia os eventos pendentes para a saída como `[[nome, dados], ...]`.
#[no_mangle]
pub extern "C" fn eventos() -> i32 {
    com(|e| {
        let Some(c) = e.cena.as_mut() else {
            return SEM_CENA;
        };
        let lista: Vec<Value> = c
            .eventos_pendentes()
            .into_iter()
            .map(|(n, d)| Value::Array(vec![Value::from(n), d]))
            .collect();
        e.saida = serde_json::to_vec(&Value::Array(lista)).unwrap_or_default();
        OK
    })
}

/// Aplica o lote de comandos do buffer de entrada de forma atômica (ver `Cena::aplicar_comandos`).
/// A saída é `{"ok":true,"criados":[...]}` ou `{"ok":false,"codigo":...,"detalhe":...}`.
#[no_mangle]
pub extern "C" fn aplicar() -> i32 {
    com(|e| {
        let lote = match entrada_json(e) {
            Ok(v) => v,
            Err(c) => return c,
        };
        let Some(cena) = e.cena.as_mut() else {
            return SEM_CENA;
        };
        match cena.aplicar_comandos(&lote) {
            Ok(ids) => {
                let criados = ids.into_iter().map(Value::from).collect();
                let v = objeto(vec![
                    ("ok", Value::Bool(true)),
                    ("criados", Value::Array(criados)),
                ]);
                e.saida = serde_json::to_vec(&v).unwrap_or_default();
                OK
            }
            Err(err) => {
                responder_erro(e, err.codigo.como_str(), &err.detalhe);
                RECUSADO
            }
        }
    })
}

/// Lê um campo numérico. Entrada: `{"id":1,"comp":"Transform","campo":"x"}`; saída: `{"valor":n}` (`null` se não existir).
#[no_mangle]
pub extern "C" fn consultar() -> i32 {
    com(|e| {
        let q = match entrada_json(e) {
            Ok(v) => v,
            Err(c) => return c,
        };
        let Some(c) = e.cena.as_ref() else {
            return SEM_CENA;
        };
        let id = q.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX);
        let comp = q.get("comp").and_then(Value::as_str).unwrap_or("");
        let campo = q.get("campo").and_then(Value::as_str).unwrap_or("");
        let valor = c.numero(id, comp, campo).map_or(Value::Null, Value::from);
        e.saida = serde_json::to_vec(&objeto(vec![("valor", valor)])).unwrap_or_default();
        OK
    })
}
