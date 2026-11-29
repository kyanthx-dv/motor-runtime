//! TEMPORÁRIO (branch tmp-wasm-bench, nunca entra no main): o núcleo Rust como WebAssembly para a página de demonstração.
use runtime_core::Cena;
use serde_json::Value;
use std::cell::RefCell;

thread_local! {
    static CENA: RefCell<Option<Cena>> = const { RefCell::new(None) };
    static SAIDA: RefCell<String> = const { RefCell::new(String::new()) };
}

#[no_mangle]
pub extern "C" fn reservar(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// `{ "estado": {...}, "entidades": [ {...}, ... ] }` em JSON. Devolve 1 se deu certo.
#[no_mangle]
pub extern "C" fn iniciar(ptr: *mut u8, len: usize) -> i32 {
    let bytes = unsafe { Vec::from_raw_parts(ptr, len, len) };
    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
        return 0;
    };
    let mut c = Cena::nova();
    if let Some(e) = v.get("estado") {
        c.estado = e.clone();
    }
    if let Some(Value::Array(a)) = v.get("entidades") {
        for d in a {
            if c.create(d).is_err() {
                return 0;
            }
        }
    }
    CENA.with(|x| *x.borrow_mut() = Some(c));
    1
}

#[no_mangle]
pub extern "C" fn passo(dt: f64) -> i32 {
    CENA.with(|x| match x.borrow_mut().as_mut() {
        Some(c) => i32::from(c.passo(dt, (800.0, 450.0)).is_ok()),
        None => 0,
    })
}

/// Posições `[[id,x,y],...]` e eventos `[[nome,para,outro],...]`; devolve o tamanho do texto (ler com `saida_ptr`).
#[no_mangle]
pub extern "C" fn quadro() -> usize {
    CENA.with(|x| {
        let mut b = x.borrow_mut();
        let Some(c) = b.as_mut() else { return 0 };
        let mut pos = Vec::new();
        for id in c.query(&["Transform"]) {
            if let (Some(px), Some(py)) = (c.numero(id, "Transform", "x"), c.numero(id, "Transform", "y")) {
                pos.push(format!("[{id},{px},{py}]"));
            }
        }
        let ev: Vec<String> = c
            .eventos_pendentes()
            .into_iter()
            .map(|(n, d)| {
                format!(
                    "[\"{}\",{},{}]",
                    n,
                    d.get("para").and_then(Value::as_u64).unwrap_or(0),
                    d.get("outro").and_then(Value::as_u64).unwrap_or(0)
                )
            })
            .collect();
        let s = format!("{{\"p\":[{}],\"ev\":[{}]}}", pos.join(","), ev.join(","));
        let n = s.len();
        SAIDA.with(|o| *o.borrow_mut() = s);
        n
    })
}

#[no_mangle]
pub extern "C" fn saida_ptr() -> *const u8 {
    SAIDA.with(|o| o.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn eixos(x: f64, y: f64) {
    CENA.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            c.entrada = (x, y);
        }
    });
}

#[no_mangle]
pub extern "C" fn remover(id: u32) {
    CENA.with(|c| {
        if let Some(c) = c.borrow_mut().as_mut() {
            c.destroy(u64::from(id));
        }
    });
}
