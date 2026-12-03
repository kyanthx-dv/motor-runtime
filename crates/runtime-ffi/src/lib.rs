//! ABI nativa (C) do runtime. Mesma semântica da ponte WebAssembly (`runtime-wasm`), **ABI própria**: aqui há
//! um handle opaco (`*mut Motor`, várias instâncias) e quem chama passa `(ponteiro, tamanho)` de bytes JSON.
//! Documentação: `contracts/ABI-NATIVA.md`.
//!
//! Regras de isolamento: a entrada é copiada/interpretada dentro da chamada e nunca guardada; a saída fica num
//! buffer interno do `Motor` e é copiada para um buffer de quem chama (`motor_copiar_saida`). Nenhum ponteiro
//! para a cena, entidades ou heap do núcleo é exposto. Pânicos não atravessam a fronteira: viram código 5 e o
//! `Motor` fica inutilizável (só `motor_liberar` é aceito).
//!
//! ABI v2 (aditiva): buffer de instâncias lido por ponteiro, com validade definida (ver `motor_instancias_obter`).
//!
//! Códigos de retorno: 0 ok, 1 JSON inválido, 2 recusado pelo núcleo (detalhes na saída), 3 sem cena,
//! 4 argumento inválido (ponteiro nulo), 5 pânico interno. `motor_avancar` devolve passos (>= 0) ou
//! -1 sem cena, -2 delta inválido, -3 argumento inválido, -5 pânico.

use runtime_core::Cena;
use serde_json::{Map, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

pub const ABI_VERSAO: u32 = 2;
/// Floats por instância no buffer de instâncias: `[scos, ssin, tx, ty]` (mesmo layout do `RSTransform` do Flutter).
pub const INSTANCIA_FLOATS: u32 = 4;
pub const OK: i32 = 0;
pub const JSON_INVALIDO: i32 = 1;
pub const RECUSADO: i32 = 2;
pub const SEM_CENA: i32 = 3;
pub const ARGUMENTO: i32 = 4;
pub const PANICO: i32 = 5;
const TELA: (f64, f64) = (800.0, 450.0);

/// Instância do runtime (opaca para quem chama).
pub struct Motor {
    cena: Option<Cena>,
    saida: Vec<u8>,
    quebrado: bool,
    /// Buffer de instâncias (`INSTANCIA_FLOATS` floats por entidade com `Transform`); pertence ao `Motor`.
    inst: Vec<f32>,
    /// Sobe a cada chamada que muda a cena ou refaz o buffer; um ponteiro vale só enquanto a geração for a mesma.
    geracao: u64,
    /// Duração interna (ns) da última `motor_avancar` (0) e da última `motor_instancias_obter` (1).
    ns: [u64; 2],
}

fn objeto(pares: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pares {
        m.insert(k.to_string(), v);
    }
    Value::Object(m)
}

impl Motor {
    fn novo() -> Motor {
        Motor {
            cena: None,
            saida: Vec::new(),
            quebrado: false,
            inst: Vec::new(),
            geracao: 0,
            ns: [0; 2],
        }
    }

    fn erro(&mut self, codigo: &str, detalhe: &str) {
        let v = objeto(vec![
            ("ok", Value::Bool(false)),
            ("codigo", Value::from(codigo)),
            ("detalhe", Value::from(detalhe)),
        ]);
        self.saida = serde_json::to_vec(&v).unwrap_or_default();
    }

    fn iniciar(&mut self, dados: &[u8]) -> i32 {
        let Ok(v) = serde_json::from_slice::<Value>(dados) else {
            return JSON_INVALIDO;
        };
        let Value::Array(lista) = v else {
            self.erro("lote_invalido", "iniciar precisa de uma lista de entidades");
            return RECUSADO;
        };
        let mut cena = Cena::nova();
        for ent in &lista {
            if let Err(err) = cena.create(ent) {
                self.erro(err.codigo.como_str(), &err.detalhe);
                return RECUSADO;
            }
        }
        self.cena = Some(cena);
        self.geracao += 1;
        self.saida.clear();
        OK
    }

    fn eventos(&mut self) -> i32 {
        let Some(c) = self.cena.as_mut() else {
            return SEM_CENA;
        };
        let lista: Vec<Value> = c
            .eventos_pendentes()
            .into_iter()
            .map(|(n, d)| Value::Array(vec![Value::from(n), d]))
            .collect();
        self.saida = serde_json::to_vec(&Value::Array(lista)).unwrap_or_default();
        OK
    }

    fn aplicar(&mut self, dados: &[u8]) -> i32 {
        let Ok(lote) = serde_json::from_slice::<Value>(dados) else {
            return JSON_INVALIDO;
        };
        let Some(cena) = self.cena.as_mut() else {
            return SEM_CENA;
        };
        self.geracao += 1;
        match cena.aplicar_comandos(&lote) {
            Ok(ids) => {
                let criados = ids.into_iter().map(Value::from).collect();
                let v = objeto(vec![
                    ("ok", Value::Bool(true)),
                    ("criados", Value::Array(criados)),
                ]);
                self.saida = serde_json::to_vec(&v).unwrap_or_default();
                OK
            }
            Err(err) => {
                self.erro(err.codigo.como_str(), &err.detalhe);
                RECUSADO
            }
        }
    }

    fn consultar(&mut self, dados: &[u8]) -> i32 {
        let Ok(q) = serde_json::from_slice::<Value>(dados) else {
            return JSON_INVALIDO;
        };
        let Some(c) = self.cena.as_ref() else {
            return SEM_CENA;
        };
        let id = q.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX);
        let comp = q.get("comp").and_then(Value::as_str).unwrap_or("");
        let campo = q.get("campo").and_then(Value::as_str).unwrap_or("");
        let valor = c.numero(id, comp, campo).map_or(Value::Null, Value::from);
        self.saida = serde_json::to_vec(&objeto(vec![("valor", valor)])).unwrap_or_default();
        OK
    }
}

/// Executa `f` sobre o motor sem deixar pânico atravessar a fronteira C.
unsafe fn com<R>(m: *mut Motor, arg: R, pan: R, f: impl FnOnce(&mut Motor) -> R) -> R {
    let Some(mo) = m.as_mut() else {
        return arg;
    };
    if mo.quebrado {
        return pan;
    }
    match catch_unwind(AssertUnwindSafe(|| f(&mut *mo))) {
        Ok(r) => r,
        Err(_) => {
            mo.quebrado = true;
            pan
        }
    }
}

unsafe fn bytes<'a>(p: *const u8, n: usize) -> Option<&'a [u8]> {
    if n == 0 {
        Some(&[])
    } else if p.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts(p, n))
    }
}

/// Versão da ABI nativa (muda quando uma função ou código de retorno muda de significado).
#[no_mangle]
pub extern "C" fn motor_abi_versao() -> u32 {
    ABI_VERSAO
}

/// Cria um motor vazio. Libere com `motor_liberar`.
#[no_mangle]
pub extern "C" fn motor_novo() -> *mut Motor {
    Box::into_raw(Box::new(Motor::novo()))
}

/// Libera o motor. Aceita nulo. Não use o ponteiro depois.
///
/// # Safety
/// `m` deve ser nulo ou um ponteiro devolvido por `motor_novo` ainda não liberado.
#[no_mangle]
pub unsafe extern "C" fn motor_liberar(m: *mut Motor) {
    if !m.is_null() {
        drop(Box::from_raw(m));
    }
}

/// Cria a cena a partir de uma lista JSON de entidades.
///
/// # Safety
/// `m` válido (ver `motor_liberar`); `p` aponta para `n` bytes legíveis (ou `n == 0`).
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn motor_iniciar(m: *mut Motor, p: *const u8, n: usize) -> i32 {
    let Some(b) = bytes(p, n) else {
        return ARGUMENTO;
    };
    com(m, ARGUMENTO, PANICO, |mo| mo.iniciar(b))
}

/// Eixos de entrada (joystick/teclado) para o `controles`.
///
/// # Safety
/// `m` válido (ver `motor_liberar`).
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn motor_eixos(m: *mut Motor, x: f64, y: f64) -> i32 {
    com(m, ARGUMENTO, PANICO, |mo| match mo.cena.as_mut() {
        Some(c) => {
            c.entrada = (x, y);
            OK
        }
        None => SEM_CENA,
    })
}

/// Roda os passos fixos que couberem em `delta` segundos. Devolve o número de passos ou um código negativo.
///
/// # Safety
/// `m` válido (ver `motor_liberar`).
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn motor_avancar(m: *mut Motor, delta: f64) -> i32 {
    com(m, -3, -5, |mo| {
        mo.geracao += 1;
        let ini = std::time::Instant::now();
        let r = match mo.cena.as_mut() {
            None => -1,
            Some(c) => match c.avancar(delta, TELA) {
                Ok(a) => a.passos as i32,
                Err(_) => -2,
            },
        };
        mo.ns[0] = ini.elapsed().as_nanos() as u64;
        r
    })
}

/// Esvazia os eventos pendentes para a saída como `[[nome, dados], ...]`.
///
/// # Safety
/// `m` válido (ver `motor_liberar`).
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn motor_eventos(m: *mut Motor) -> i32 {
    com(m, ARGUMENTO, PANICO, |mo| mo.eventos())
}

/// Aplica um lote de comandos de forma atômica. Saída: `{"ok":true,"criados":[..]}` ou `{"ok":false,...}`.
///
/// # Safety
/// `m` válido (ver `motor_liberar`); `p` aponta para `n` bytes legíveis (ou `n == 0`).
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn motor_aplicar(m: *mut Motor, p: *const u8, n: usize) -> i32 {
    let Some(b) = bytes(p, n) else {
        return ARGUMENTO;
    };
    com(m, ARGUMENTO, PANICO, |mo| mo.aplicar(b))
}

/// Lê um campo numérico. Entrada `{"id":1,"comp":"Transform","campo":"x"}`; saída `{"valor":n}`.
///
/// # Safety
/// `m` válido (ver `motor_liberar`); `p` aponta para `n` bytes legíveis (ou `n == 0`).
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn motor_consultar(m: *mut Motor, p: *const u8, n: usize) -> i32 {
    let Some(b) = bytes(p, n) else {
        return ARGUMENTO;
    };
    com(m, ARGUMENTO, PANICO, |mo| mo.consultar(b))
}

/// Tamanho em bytes da última saída (0 se nulo ou quebrado).
///
/// # Safety
/// `m` válido (ver `motor_liberar`).
#[no_mangle]
pub unsafe extern "C" fn motor_saida_len(m: *mut Motor) -> usize {
    match m.as_ref() {
        Some(mo) if !mo.quebrado => mo.saida.len(),
        _ => 0,
    }
}

/// Copia a última saída para `dst` (capacidade `cap`) e devolve o tamanho total da saída.
/// Se `cap` for menor que o tamanho, nada é copiado: quem chama vê `retorno > cap` e tenta de novo maior.
///
/// # Safety
/// `m` válido (ver `motor_liberar`); `dst` aponta para `cap` bytes graváveis (ou `cap == 0`).
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn motor_copiar_saida(m: *mut Motor, dst: *mut u8, cap: usize) -> usize {
    let Some(mo) = m.as_ref() else {
        return 0;
    };
    if mo.quebrado {
        return 0;
    }
    let n = mo.saida.len();
    if n <= cap && n > 0 && !dst.is_null() {
        std::ptr::copy_nonoverlapping(mo.saida.as_ptr(), dst, n);
    }
    n
}

/// Floats por instância no buffer de `motor_instancias_obter` (hoje 4: `[scos, ssin, tx, ty]`).
#[no_mangle]
pub extern "C" fn motor_instancias_stride() -> u32 {
    INSTANCIA_FLOATS
}

/// Empacota as posições da cena num buffer **do `Motor`** e devolve um ponteiro para ele.
///
/// Propriedade: o buffer pertence ao `Motor`; quem chama só lê, nunca grava nem libera.
/// Validade (ciclo `avançar → obter → ler`): o ponteiro e `*out_n` valem somente até a próxima chamada de
/// `motor_avancar`, `motor_aplicar`, `motor_iniciar`, outra `motor_instancias_obter` ou `motor_liberar`. Depois disso
/// o conteúdo pode mudar ou a memória pode ser reaproveitada: obtenha de novo. `*out_geracao` identifica esta
/// obtenção; `motor_instancias_geracao(m) == *out_geracao` só enquanto o ponteiro ainda vale.
/// Cada instância ocupa `motor_instancias_stride()` floats `[scos, ssin, tx, ty]` (sem rotação: scos 1, ssin 0),
/// na ordem de criação das entidades que têm `Transform`. `*out_n` é o número de instâncias (não de floats).
///
/// Retorno: `OK`, `SEM_CENA`, `ARGUMENTO` (algum ponteiro nulo) ou `PANICO`. Em erro `*out_n` é 0 e `*out_dados` nulo.
///
/// # Safety
/// `m` válido (ver `motor_liberar`); `out_dados`, `out_n` e `out_geracao` apontam para memória gravável do tipo certo.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn motor_instancias_obter(
    m: *mut Motor,
    out_dados: *mut *const f32,
    out_n: *mut usize,
    out_geracao: *mut u64,
) -> i32 {
    if out_dados.is_null() || out_n.is_null() || out_geracao.is_null() {
        return ARGUMENTO;
    }
    *out_dados = std::ptr::null();
    *out_n = 0;
    *out_geracao = 0;
    com(m, ARGUMENTO, PANICO, |mo| {
        let ini = std::time::Instant::now();
        let Some(c) = mo.cena.as_ref() else {
            return SEM_CENA;
        };
        mo.geracao += 1;
        mo.inst.clear();
        mo.inst.reserve(c.len() * INSTANCIA_FLOATS as usize);
        for (_, x, y) in c.posicoes() {
            mo.inst.extend_from_slice(&[1.0, 0.0, x as f32, y as f32]);
        }
        *out_dados = mo.inst.as_ptr();
        *out_n = mo.inst.len() / INSTANCIA_FLOATS as usize;
        *out_geracao = mo.geracao;
        mo.ns[1] = ini.elapsed().as_nanos() as u64;
        OK
    })
}

/// Geração atual do buffer de instâncias (0 se `m` nulo ou quebrado). Ver `motor_instancias_obter`.
///
/// # Safety
/// `m` válido (ver `motor_liberar`).
#[no_mangle]
pub unsafe extern "C" fn motor_instancias_geracao(m: *mut Motor) -> u64 {
    match m.as_ref() {
        Some(mo) if !mo.quebrado => mo.geracao,
        _ => 0,
    }
}

/// Duração interna, em nanossegundos, da última chamada de `qual`: 0 = `motor_avancar`, 1 =
/// `motor_instancias_obter` (empacotamento). Outro `qual`, `m` nulo ou quebrado: 0. Serve para separar o custo do
/// Rust do custo da travessia da FFI (que quem chama mede por fora).
///
/// # Safety
/// `m` válido (ver `motor_liberar`).
#[no_mangle]
pub unsafe extern "C" fn motor_ultimo_tempo_ns(m: *mut Motor, qual: u32) -> u64 {
    match m.as_ref() {
        Some(mo) if !mo.quebrado => mo.ns.get(qual as usize).copied().unwrap_or(0),
        _ => 0,
    }
}
