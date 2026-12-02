//! Hospedeiro de scripts WebAssembly com limite rígido (candidato: wasmi). Contrato: `contracts/SCRIPTS-WASM.md`.
//!
//! O convidado só fala com o hospedeiro por duas funções importadas do módulo `env`:
//! - `cmd(op, id, valor)`: empilha um comando (v0: `op = 1` define `Velocity.vx` do `id`).
//! - `ler_numero(id, campo) -> f64`: lê de um instantâneo imutável (`campo`: 0 x, 1 y, 2 vx, 3 vy); `id` inexistente
//!   devolve NaN; `campo` fora da lista é erro.
//!
//! Limites por execução: fuel (orçamento passado a `chamar`), memória linear, chamadas ao hospedeiro (com custo de fuel
//! por chamada), comandos e prazo de tempo de parede. Uma execução que não termina bem **descarta todos os comandos**;
//! os comandos de uma execução boa só chegam ao núcleo em lote atômico (`aplicar`). Nenhum estado do convidado
//! sobrevive a uma instância nova (reinício do zero).

use runtime_core::erro::Erro;
use runtime_core::Cena;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, Instant};
use wasmi::{
    Caller, Config, Engine, Error, Instance, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
};

/// Comando empilhado pelo convidado: `(op, id, valor)`.
pub type Cmd = (i32, i32, i32);

pub const MAX_CMDS: usize = 1000; // igual a MAX_COMANDOS do núcleo
pub const MAX_CHAMADAS: usize = 2000; // chamadas ao hospedeiro por execução (comandos incluídos)
pub const CUSTO_CHAMADA: u64 = 50; // fuel extra cobrado por chamada ao hospedeiro
pub const PAGINAS_MAX: usize = 16; // 1 MiB de memória linear por convidado
/// Onde o hospedeiro grava os eventos de colisão na memória do convidado (pares `(para, outro)` de i32 LE).
pub const OFFSET_EVENTOS: usize = 1024;
/// No máximo de eventos entregues por chamada (o resto é ignorado, não é erro).
pub const MAX_EVENTOS: usize = 256;
const PAGINA: usize = 65536;
const CAMPOS: usize = 4;

const LIMITE_CMDS: &str = "limite:comandos";
const LIMITE_CHAMADAS: &str = "limite:chamadas";
const LIMITE_FUEL_HOSPEDEIRO: &str = "limite:fuel-no-hospedeiro";

/// Tetos de uma execução. `Default` são os valores documentados.
#[derive(Clone, Debug)]
pub struct Limites {
    pub max_cmds: usize,
    pub max_chamadas: usize,
    pub custo_chamada: u64,
    pub paginas_max: usize,
    /// Se verdadeiro, negar um `memory.grow` vira erro (trap) em vez de devolver -1.
    pub trap_grow: bool,
}

impl Default for Limites {
    fn default() -> Self {
        Limites {
            max_cmds: MAX_CMDS,
            max_chamadas: MAX_CHAMADAS,
            custo_chamada: CUSTO_CHAMADA,
            paginas_max: PAGINAS_MAX,
            trap_grow: false,
        }
    }
}

/// Instantâneo imutável lido por `ler_numero` (tirado no início do passo).
#[derive(Clone, Debug, Default)]
pub struct Instantaneo {
    v: HashMap<i32, [f64; CAMPOS]>,
}

impl Instantaneo {
    pub fn novo() -> Instantaneo {
        Instantaneo::default()
    }

    /// Quantidade de entidades no instantâneo.
    pub fn len(&self) -> usize {
        self.v.len()
    }

    pub fn is_empty(&self) -> bool {
        self.v.is_empty()
    }

    pub fn inserir(&mut self, id: i32, x: f64, y: f64, vx: f64, vy: f64) {
        self.v.insert(id, [x, y, vx, vy]);
    }

    /// Copia `Transform.x/y` e `Velocity.vx/vy` de cada entidade (ausente vira NaN).
    pub fn de_cena(c: &Cena) -> Instantaneo {
        let mut s = Instantaneo::novo();
        for id in c.ids() {
            let n = |comp: &str, campo: &str| c.numero(id, comp, campo).unwrap_or(f64::NAN);
            s.inserir(
                id as i32,
                n("Transform", "x"),
                n("Transform", "y"),
                n("Velocity", "vx"),
                n("Velocity", "vy"),
            );
        }
        s
    }
}

/// Resultado de uma execução do convidado.
#[derive(Debug, PartialEq)]
pub enum Resultado {
    /// Terminou bem: os comandos podem ser aplicados (atomicamente) pelo chamador.
    Ok { cmds: Vec<Cmd>, fuel: u64 },
    /// O fuel acabou (nas instruções ou ao pagar uma chamada ao hospedeiro): execução interrompida, comandos descartados.
    SemFuel { descartados: usize, fuel: u64 },
    /// Um teto do hospedeiro (`limite:comandos` ou `limite:chamadas`) foi atingido.
    Limite {
        que: &'static str,
        descartados: usize,
        fuel: u64,
    },
    /// Terminou, mas passou do prazo de tempo de parede (checagem posterior): comandos descartados.
    Prazo { descartados: usize },
    /// Qualquer outra falha (trap, argumento inválido, export ausente): comandos descartados.
    Falha(String),
}

#[derive(Debug)]
pub enum ErroScript {
    Modulo(String),
    Instanciar(String),
}

impl fmt::Display for ErroScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroScript::Modulo(m) => write!(f, "módulo inválido: {m}"),
            ErroScript::Instanciar(m) => write!(f, "falha ao instanciar: {m}"),
        }
    }
}

impl std::error::Error for ErroScript {}

struct Estado {
    cmds: Vec<Cmd>,
    chamadas: usize,
    limites: StoreLimits,
    snap: Instantaneo,
    max_cmds: usize,
    max_chamadas: usize,
    custo_chamada: u64,
    /// Medição (desligada por padrão): soma do tempo gasto DENTRO das funções do hospedeiro, em ns.
    cronometrar: bool,
    ns_hospedeiro: u64,
}

fn fim_cronometro(c: &mut Caller<'_, Estado>, t: Option<Instant>) {
    if let Some(t) = t {
        c.data_mut().ns_hospedeiro += t.elapsed().as_nanos() as u64;
    }
}

/// Toda chamada do convidado ao hospedeiro passa por aqui: conta, aplica o teto e cobra fuel.
fn entrar_no_hospedeiro(c: &mut Caller<'_, Estado>) -> Result<(), Error> {
    c.data_mut().chamadas += 1;
    if c.data().chamadas > c.data().max_chamadas {
        return Err(Error::new(LIMITE_CHAMADAS));
    }
    let custo = c.data().custo_chamada;
    match c.get_fuel() {
        Ok(f) if f >= custo => {
            if c.set_fuel(f - custo).is_err() {
                return Err(Error::new(LIMITE_FUEL_HOSPEDEIRO));
            }
        }
        _ => return Err(Error::new(LIMITE_FUEL_HOSPEDEIRO)),
    }
    Ok(())
}

/// Módulo compilado + funções do hospedeiro. Cada `instanciar` cria um convidado novo.
pub struct Hospedeiro {
    engine: Engine,
    modulo: Module,
    linker: Linker<Estado>,
    limites: Limites,
}

impl Hospedeiro {
    pub fn novo(wasm: &[u8], limites: Limites) -> Result<Hospedeiro, ErroScript> {
        let mut cfg = Config::default();
        cfg.consume_fuel(true);
        // Compilação antecipada: com a preguiçosa, o fuel da primeira chamada de cada função inclui o custo de
        // traduzi-la, e o consumo passaria a depender do histórico do motor (quebra o determinismo).
        cfg.compilation_mode(wasmi::CompilationMode::Eager);
        let engine = Engine::new(&cfg);
        let modulo = Module::new(&engine, wasm).map_err(|e| ErroScript::Modulo(e.to_string()))?;
        let mut linker = <Linker<Estado>>::new(&engine);
        linker
            .func_wrap(
                "env",
                "cmd",
                |mut c: Caller<'_, Estado>, op: i32, id: i32, valor: i32| -> Result<(), Error> {
                    let t = c.data().cronometrar.then(Instant::now);
                    entrar_no_hospedeiro(&mut c)?;
                    if c.data().cmds.len() >= c.data().max_cmds {
                        return Err(Error::new(LIMITE_CMDS));
                    }
                    c.data_mut().cmds.push((op, id, valor));
                    fim_cronometro(&mut c, t);
                    Ok(())
                },
            )
            .map_err(|e| ErroScript::Modulo(e.to_string()))?;
        linker
            .func_wrap(
                "env",
                "ler_numero",
                |mut c: Caller<'_, Estado>, id: i32, campo: i32| -> Result<f64, Error> {
                    let t = c.data().cronometrar.then(Instant::now);
                    entrar_no_hospedeiro(&mut c)?;
                    if !(0..CAMPOS as i32).contains(&campo) {
                        return Err(Error::new("argumento:campo"));
                    }
                    let v = c
                        .data()
                        .snap
                        .v
                        .get(&id)
                        .map_or(f64::NAN, |a| a[campo as usize]);
                    fim_cronometro(&mut c, t);
                    Ok(v)
                },
            )
            .map_err(|e| ErroScript::Modulo(e.to_string()))?;
        Ok(Hospedeiro {
            engine,
            modulo,
            linker,
            limites,
        })
    }

    /// Instância nova = reinício do zero (nenhum estado do convidado sobrevive).
    pub fn instanciar(&self, snap: Instantaneo) -> Result<Convidado, ErroScript> {
        let l = &self.limites;
        let limites = StoreLimitsBuilder::new()
            .memory_size(l.paginas_max * PAGINA)
            .table_elements(1000)
            .instances(1)
            .tables(1)
            .memories(1)
            .trap_on_grow_failure(l.trap_grow)
            .build();
        let mut store = Store::new(
            &self.engine,
            Estado {
                cmds: Vec::new(),
                chamadas: 0,
                limites,
                snap,
                max_cmds: l.max_cmds,
                max_chamadas: l.max_chamadas,
                custo_chamada: l.custo_chamada,
                cronometrar: false,
                ns_hospedeiro: 0,
            },
        );
        store.limiter(|e| &mut e.limites);
        let inst = self
            .linker
            .instantiate_and_start(&mut store, &self.modulo)
            .map_err(|e| ErroScript::Instanciar(e.to_string()))?;
        Ok(Convidado { store, inst })
    }
}

/// Uma instância do convidado (com a própria memória e fuel).
pub struct Convidado {
    store: Store<Estado>,
    inst: Instance,
}

impl Convidado {
    /// Liga/desliga a medição do tempo dentro das funções do hospedeiro (só para benchmarks; custa 2 leituras de relógio por chamada).
    pub fn cronometrar(&mut self, ligado: bool) {
        self.store.data_mut().cronometrar = ligado;
    }

    /// Chamadas ao hospedeiro da última execução de `chamar`.
    pub fn chamadas(&self) -> usize {
        self.store.data().chamadas
    }

    /// Tempo (ns) dentro de `cmd` e `ler_numero` na última execução de `chamar` (0 se não cronometrado).
    pub fn ns_hospedeiro(&self) -> u64 {
        self.store.data().ns_hospedeiro
    }

    /// Troca o instantâneo lido por `ler_numero` (chame no início de cada passo).
    pub fn definir_instantaneo(&mut self, snap: Instantaneo) {
        self.store.data_mut().snap = snap;
    }

    /// Grava `dados` na memória do convidado a partir de `deslocamento`. Fora dos limites é erro (nada é gravado).
    pub fn escrever(&mut self, deslocamento: usize, dados: &[u8]) -> Result<(), String> {
        let mem = self
            .inst
            .get_memory(&self.store, "mem")
            .ok_or_else(|| "o convidado não exporta a memória `mem`".to_string())?;
        mem.write(&mut self.store, deslocamento, dados)
            .map_err(|e| e.to_string())
    }

    /// Entrega até `MAX_EVENTOS` eventos `colisao` (pares `para`, `outro`) em `OFFSET_EVENTOS` e devolve quantos.
    pub fn entregar_eventos(&mut self, eventos: &[(String, Value)]) -> Result<usize, String> {
        let mut bytes = Vec::new();
        let mut n = 0usize;
        for (nome, dados) in eventos {
            if nome != "colisao" || n >= MAX_EVENTOS {
                continue;
            }
            let campo = |k: &str| dados.get(k).and_then(Value::as_u64).unwrap_or(0) as i32;
            bytes.extend_from_slice(&campo("para").to_le_bytes());
            bytes.extend_from_slice(&campo("outro").to_le_bytes());
            n += 1;
        }
        self.escrever(OFFSET_EVENTOS, &bytes)?;
        Ok(n)
    }

    /// Páginas de memória linear atuais (0 se o módulo não exporta `mem`).
    pub fn paginas(&self) -> usize {
        self.inst
            .get_memory(&self.store, "mem")
            .map_or(0, |m| m.data_size(&self.store) / PAGINA)
    }

    /// Chama um export `(i32) -> ()` com `orcamento` de fuel. `prazo`: se a execução terminar mas tiver passado dele,
    /// os comandos são descartados (checagem posterior, não interrompe; quem interrompe é o fuel).
    pub fn chamar(
        &mut self,
        nome: &str,
        arg: i32,
        orcamento: u64,
        prazo: Option<Duration>,
    ) -> Resultado {
        let store = &mut self.store;
        store.data_mut().cmds.clear();
        store.data_mut().chamadas = 0;
        store.data_mut().ns_hospedeiro = 0;
        if let Err(e) = store.set_fuel(orcamento) {
            return Resultado::Falha(e.to_string());
        }
        let f = match self.inst.get_typed_func::<i32, ()>(&*store, nome) {
            Ok(f) => f,
            Err(e) => return Resultado::Falha(format!("export {nome}: {e}")),
        };
        let inicio = Instant::now();
        let r = f.call(&mut *store, arg);
        let restante = store.get_fuel().unwrap_or(0);
        let consumido = orcamento.saturating_sub(restante);
        match r {
            Ok(()) => {
                let cmds = std::mem::take(&mut store.data_mut().cmds);
                if prazo.is_some_and(|p| inicio.elapsed() > p) {
                    return Resultado::Prazo {
                        descartados: cmds.len(),
                    };
                }
                Resultado::Ok {
                    cmds,
                    fuel: consumido,
                }
            }
            Err(e) => {
                let n = store.data().cmds.len();
                store.data_mut().cmds.clear(); // descarte: nada desta execução chega ao núcleo
                let msg = e.to_string();
                if let Some(que) = [LIMITE_CMDS, LIMITE_CHAMADAS]
                    .into_iter()
                    .find(|t| msg.contains(t))
                {
                    Resultado::Limite {
                        que,
                        descartados: n,
                        fuel: consumido,
                    }
                } else if msg.to_lowercase().contains("fuel") {
                    Resultado::SemFuel {
                        descartados: n,
                        fuel: consumido,
                    }
                } else {
                    Resultado::Falha(msg)
                }
            }
        }
    }
}

/// Lote JSON do núcleo para os comandos do convidado. `op = 1` vira `definir Velocity.vx`; qualquer outro `op` vira um
/// comando desconhecido, que o núcleo recusa (e recusa o lote inteiro).
pub fn lote_json(cmds: &[Cmd]) -> String {
    let ops: Vec<String> = cmds
        .iter()
        .map(|&(op, id, v)| {
            if op == 1 {
                format!(
                    r#"{{"op":"definir","id":{id},"comp":"Velocity","campo":"vx","valor":{v}}}"#
                )
            } else {
                format!(r#"{{"op":"desconhecido_{op}","id":{id}}}"#)
            }
        })
        .collect();
    format!("[{}]", ops.join(","))
}

/// Mesmo lote de `lote_json`, mas já como `Value` (sem passar por texto: sem `format!` e sem reanalisar o JSON).
/// O contrato é o mesmo (lote JSON validado e aplicado atomicamente pelo núcleo); só a conversão some.
pub fn lote_valor(cmds: &[Cmd]) -> Value {
    Value::Array(
        cmds.iter()
            .map(|&(op, id, v)| {
                let mut m = Map::with_capacity(5);
                if op == 1 {
                    m.insert("op".into(), "definir".into());
                    m.insert("id".into(), id.into());
                    m.insert("comp".into(), "Velocity".into());
                    m.insert("campo".into(), "vx".into());
                    m.insert("valor".into(), v.into());
                } else {
                    m.insert("op".into(), format!("desconhecido_{op}").into());
                    m.insert("id".into(), id.into());
                }
                Value::Object(m)
            })
            .collect(),
    )
}

/// Aplica os comandos no núcleo em lote atômico (`Cena::aplicar_comandos`): ou todos, ou nenhum.
pub fn aplicar(cena: &mut Cena, cmds: &[Cmd]) -> Result<Vec<u64>, Erro> {
    cena.aplicar_comandos(&lote_valor(cmds))
}
