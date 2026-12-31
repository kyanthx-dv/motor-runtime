//! Scripts em Rhai (linguagem parecida com JavaScript, 100% Rust, sem acesso a arquivos, rede ou sistema).
//!
//! Uma entidade ganha comportamento com o componente `Script {"arquivo": "scripts/x.rhai"}`. O arquivo só define
//! funções; todas opcionais:
//!
//! - `fn ao_iniciar(e) { }`: uma vez, antes do primeiro passo da entidade;
//! - `fn a_cada_passo(e, dt) { }`: a cada passo fixo (`dt` em segundos);
//! - `fn ao_colidir(e, outro) { }`: a cada `gatilho`/`colisao` em que a entidade participa; `outro` tem
//!   `id`, `nome`, `etiquetas`, `x`, `y`, `largura` e `altura`.
//!
//! (Referência completa, com os nomes em inglês: `docs/SCRIPT-API.md`.)
//!
//! `e` é a entidade: `e.x`, `e.y`, `e.vx`, `e.vy` (ler e escrever), `e.id`, `e.nome`, `e.tempo`, `e.entrada_x`,
//! `e.entrada_y`, `e.ler("var")`, `e.definir("var", valor)`, `e.somar("var", n)`, `e.emitir("som")`,
//! `e.velocidade(0.3, 2.0)` / `e.velocidade(1.0)` (câmera lenta, em segundos reais), `e.hit_stop(0.06)` (congela o jogo
//! um instante, como no golpe),
//! `e.trocar_sprite("arquivo.png")` (troca o desenho do objeto; a imagem precisa estar na cena ou em
//! `estado.sprites_extra`),
//! `e.tingir(255, 80, 80, 0.3)` (multiplica a cor do desenho e volta ao normal em 0,3 s), `e.piscar(1.0)` (some e
//! aparece durante 1 s),
//! `e.abrir_interface("loja")`, `e.fechar_interface("loja")`, `e.trocar_interface("loja")` (efeito e duração
//! opcionais) e `e.interface_aberta("loja")` (ver `interfaces`),
//! `e.destruir()`, `e.parar()` (fim de partida), `e.salvar("chave", v)` / `e.obter("chave")` (memória da própria
//! entidade entre passos), `e.acao` (botão de ação: Espaço ou toque na metade direita), `e.sortear(a, b)` (número
//! aleatório, o mesmo em toda partida) e `e.clonar("modelo", x, y)` / `e.clonar("modelo", x, y, vx, vy)` (cria uma
//! cópia da entidade chamada "modelo"; a cópia também roda o `Script` do modelo, se tiver).
//!
//! Segurança: cada chamada tem limite de operações, de profundidade e de tamanho de texto/lista; `eval` e `import`
//! ficam desligados. Um script que dá erro é desligado e o jogo continua (o erro vai para a lista `erros`).
//! As escritas só valem DEPOIS que a função termina, na ordem dos comandos.

use rhai::{CallFnOptions, Dynamic, Engine, ImmutableString, Scope, AST, INT};
use runtime_core::Cena;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

mod eventos;
mod luau;

use eventos::Gancho;
pub use eventos::{scripts_da_cena, EntradaScripts};

const NATIVO_PLATAFORMA: &str = "@nativo/plataforma.rhai";
const NATIVO_RPG: &str = "@nativo/rpg.rhai";
const TEXTO_PLATAFORMA: &str = include_str!("nativos/plataforma.rhai");
const TEXTO_RPG: &str = include_str!("nativos/rpg.rhai");

/// Tipo de uma cena: muda a física padrão (gravidade) e o movimento nativo do jogador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoCena {
    Plataforma,
    Rpg,
}

/// Lê `estado.tipo`. `None` = sem tipo (comportamento de sempre) ou valor inválido (quem carrega já recusou).
pub fn tipo_da_cena(estado: &Value) -> Option<TipoCena> {
    match estado.get("tipo")?.as_str()? {
        "plataforma" => Some(TipoCena::Plataforma),
        "rpg" => Some(TipoCena::Rpg),
        _ => None,
    }
}

fn eh_jogador(ent: &runtime_core::Entidade) -> bool {
    ent.nome == "jogador"
        || ent
            .componente("Etiquetas")
            .and_then(|v| v.as_array().cloned())
            .is_some_and(|a| a.iter().any(|t| t.as_str() == Some("jogador")))
}

const MAX_OPERACOES: u64 = 200_000;
const MAX_CHAMADAS: usize = 32;
/// Cópias criadas por scripts num único passo, e total de entidades da cena: trava contra criação sem fim.
const MAX_CRIADOS_PASSO: usize = 256;
const MAX_ENTIDADES: usize = 20_000;
const SEMENTE_SORTEIO: u64 = 0x2545_F491_4F6C_DD1D;
/// Tamanho máximo do arquivo de script (texto), em bytes.
pub const MAX_BYTES_SCRIPT: usize = 256 * 1024;

#[derive(Debug)]
enum Cmd {
    Definir(String, Value),
    Somar(String, f64),
    /// Erro pedido pelo script (valor que não cabe nos dados): vai para a lista de erros.
    Erro(String),
    Emitir(String),
    /// `e:avisar(nome, valor)`: chega aos `quando("aviso", nome, ...)` no passo seguinte.
    Avisar(String, Value),
    Destruir,
    Parar,
    /// `chamar(alvo, "componente.comando", args)`: alvo é "eu", "#etiqueta" ou o nome do objeto.
    Chamar {
        alvo: String,
        comando: String,
        args: serde_json::Map<String, Value>,
    },
    Clonar {
        modelo: String,
        x: f64,
        y: f64,
        vel: Option<(f64, f64)>,
    },
    /// Lista/tabela de `estado.dados` (ver `dados`).
    Dados(String, crate::dados::Op),
    /// `velocidade` (câmera lenta) ou `hit_stop`, já validados.
    Tempo(crate::tempo::Pedido),
    /// `trocar_sprite("arquivo.png")`: o desenho do próprio objeto passa a ser outra imagem.
    Sprite(String),
    Tinta(crate::tintas::Pedido),
    /// Texto escrito em cima do objeto (componente `Texto`, criado se faltar).
    Escrever(String),
    /// `mudar_luz{...}`/`mudar_brilho{...}`: (componente, campos); cria o componente se faltar.
    Campos(&'static str, serde_json::Map<String, Value>),
    /// `escurecer(quanto, segundos)`: muda `estado.luz.escuro` aos poucos.
    Escurecer(f64, f64),
    /// Passa para outra camada de `estado.camadas` (vazio = o mundo).
    MudarCamada(String),
    /// `interpolar`: (nome do alvo, ou o próprio objeto) e o pedido.
    Prop(Option<String>, Box<crate::transicoes::Pedido>),
    /// Pedidos feitos por um parente (`e.pai().destruir()` etc.).
    PropEm(u64, Box<crate::transicoes::Pedido>),
    DestruirEm(u64),
    Interface(crate::interfaces::Pedido),
    /// Trocar de cena, falar, pausar, efeitos, salvar (ver `pedidos`).
    Jogo(crate::pedidos::Pedido),
    /// Partículas; sem posição, nascem no próprio objeto.
    Particulas(
        String,
        Option<(f64, f64)>,
        Option<serde_json::Map<String, Value>>,
    ),
    Camera(crate::pedidos::Camera),
    /// Toca uma animação do próprio objeto.
    Animar(String),
    /// A velocidade do tempo do próprio objeto.
    Ritmo(crate::ritmo::Pedido),
    /// O mesmo pedido, feito em nome de outro objeto (`e:objeto("x"):animar(...)`).
    Em(u64, Box<Cmd>),
    /// Cópia de um objeto pelo id, vivo ou não (vale o último estado dele).
    ClonarDe {
        id: u64,
        x: f64,
        y: f64,
        vel: Option<(f64, f64)>,
    },
    /// Objeto novo descrito no script (já conferido por `nascer`).
    Criar(Box<Value>),
    /// Guarda os dados do objeto enquanto ele vive, para depois.
    Lembrar(u64),
    /// Muda tiles de um mapa: `(x, y, tile)` no mundo ou, com `celula`, `(coluna, linha, tile)` a partir de 1.
    Pintar {
        mapa: String,
        celula: bool,
        itens: Vec<(f64, f64, f64)>,
    },
    ChamarEm(u64, String, serde_json::Map<String, Value>),
}

/// O que um pedido faz às variáveis do jogo.
enum NasVars {
    Nada,
    /// Só esta.
    Uma(String),
    /// Não se sabe: lê-se tudo de novo.
    Tudo,
}

impl Cmd {
    fn nas_vars(&self) -> NasVars {
        match self {
            Cmd::Definir(n, _) | Cmd::Somar(n, _) => NasVars::Uma(n.clone()),
            Cmd::Em(_, c) => c.nas_vars(),
            Cmd::Emitir(_)
            | Cmd::Tempo(_)
            | Cmd::Sprite(_)
            | Cmd::Tinta(_)
            | Cmd::Escrever(_)
            | Cmd::MudarCamada(_)
            | Cmd::Prop(..)
            | Cmd::PropEm(..)
            | Cmd::Particulas(..)
            | Cmd::Animar(_)
            | Cmd::Ritmo(_)
            | Cmd::Dados(..)
            | Cmd::Erro(_) => NasVars::Nada,
            _ => NasVars::Tudo,
        }
    }
}

/// Um mapa de tiles como o script o vê; `tiles` só com `tile_em` no jogo.
#[derive(Default)]
struct MapaVisto {
    colunas: f64,
    linhas: f64,
    tamanho: f64,
    x: f64,
    y: f64,
    tiles: Vec<u16>,
}

impl MapaVisto {
    fn tile_em(&self, x: f64, y: f64) -> u16 {
        let (c, l) = (
            ((x - self.x) / self.tamanho).floor(),
            ((y - self.y) / self.tamanho).floor(),
        );
        if !(c >= 0.0 && l >= 0.0 && c < self.colunas && l < self.linhas) {
            return 0;
        }
        let i = (l * self.colunas + c) as usize;
        self.tiles.get(i).copied().unwrap_or(0)
    }
}

/// Um objeto da hierarquia como o script o vê (valores do começo do passo).
struct No {
    nome: String,
    etiquetas: Vec<String>,
    x: f64,
    y: f64,
    comps: Value,
    pai: Option<u64>,
    filhos: Vec<u64>,
}

/// Os objetos que os scripts podem procurar, e onde está cada nome e etiqueta.
#[derive(Default)]
struct Nos {
    todos: HashMap<u64, No>,
    /// Nome ou etiqueta → ids, em ordem.
    por_nome: HashMap<String, Vec<u64>>,
}

impl Nos {
    fn novo(todos: HashMap<u64, No>) -> Self {
        let mut por_nome: HashMap<String, Vec<u64>> = HashMap::new();
        for (id, n) in &todos {
            for k in std::iter::once(&n.nome).chain(&n.etiquetas) {
                match por_nome.get_mut(k) {
                    Some(l) => l.push(*id),
                    None => {
                        por_nome.insert(k.clone(), vec![*id]);
                    }
                }
            }
        }
        for l in por_nome.values_mut() {
            l.sort_unstable();
            // Quem tem a etiqueta igual ao nome conta uma vez.
            l.dedup();
        }
        Self { todos, por_nome }
    }
}

impl std::ops::Deref for Nos {
    type Target = HashMap<u64, No>;
    fn deref(&self) -> &Self::Target {
        &self.todos
    }
}

type Arvore = Rc<Nos>;

/// Variáveis de objeto do jogo inteiro (`e:guardar`): nome → id. Vivem enquanto a cena durar, porque o id é dela.
type Guardados = Rc<RefCell<HashMap<String, u64>>>;

/// Quem os scripts copiam pelo nome (`clonar("lobo", ...)`): assim ainda há de onde copiar quando o último é destruído.
fn originais(fontes: &[(String, String)], cena: &Cena) -> HashMap<String, Value> {
    let mut m = HashMap::new();
    for id in cena.ids() {
        let Some(e) = cena.get(id) else { continue };
        if e.nome.is_empty() || m.contains_key(&e.nome) {
            continue;
        }
        let citado = ["clonar", "clone"].iter().any(|f| {
            ['"', '\''].iter().any(|q| {
                fontes
                    .iter()
                    .any(|(_, t)| t.contains(&format!("{f}({q}{}{q}", e.nome)))
            })
        });
        if citado {
            m.insert(e.nome.clone(), e.para_json());
        }
    }
    m
}

/// Objetos lembrados: id → JSON do último passo em que existiam.
type Lembrados = Rc<RefCell<HashMap<u64, Value>>>;
/// Quantos objetos o jogo lembra ao mesmo tempo.
const MAX_LEMBRADOS: usize = 256;

/// Nome (que o jogo não pode usar) onde fica a última cópia criada por um objeto.
fn chave_da_copia(id: u64) -> String {
    // O script da cena não é um objeto: para ele mesmo o id é 0.
    let id = if id >= ID_CENA { 0 } else { id };
    format!("\u{0}copia {id}")
}

/// Referência a um pai ou filho; os pedidos entram na fila do script que a obteve.
#[derive(Clone)]
struct Obj {
    dono: Ent,
    arvore: Arvore,
    id: u64,
}

impl Obj {
    fn de(dono: &Ent, arvore: &Arvore, id: u64) -> Dynamic {
        if arvore.contains_key(&id) {
            Dynamic::from(Obj {
                dono: dono.clone(),
                arvore: Rc::clone(arvore),
                id,
            })
        } else {
            Dynamic::UNIT
        }
    }

    fn pai(dono: &Ent, arvore: &Arvore, id: u64) -> Dynamic {
        arvore
            .get(&id)
            .and_then(|n| n.pai)
            .map_or(Dynamic::UNIT, |p| Self::de(dono, arvore, p))
    }

    fn filhos(dono: &Ent, arvore: &Arvore, id: u64) -> rhai::Array {
        arvore.get(&id).map_or_else(Vec::new, |n| {
            n.filhos
                .iter()
                .map(|f| Self::de(dono, arvore, *f))
                .collect()
        })
    }

    fn filho_nome(dono: &Ent, arvore: &Arvore, id: u64, nome: &str) -> Dynamic {
        arvore
            .get(&id)
            .and_then(|n| {
                n.filhos
                    .iter()
                    .find(|f| arvore.get(f).is_some_and(|f| f.nome == nome))
            })
            .map_or(Dynamic::UNIT, |f| Self::de(dono, arvore, *f))
    }

    fn filho_numero(dono: &Ent, arvore: &Arvore, id: u64, i: INT) -> Dynamic {
        arvore
            .get(&id)
            .and_then(|n| n.filhos.get(usize::try_from(i).ok()?))
            .map_or(Dynamic::UNIT, |f| Self::de(dono, arvore, *f))
    }

    fn pedir(&self, c: Cmd) {
        self.dono.0.borrow_mut().cmds.push(c);
    }
}

/// Componentes que os scripts leem com `atributo("Nome", ...)`: só eles são copiados dos objetos sem parentes.
fn componentes_lidos(fontes: &[(String, String)]) -> Vec<String> {
    let mut nomes = Vec::new();
    for (_, t) in fontes {
        for marca in ["atributo(", "attr("] {
            for resto in t.split(marca).skip(1) {
                let resto = resto.trim_start();
                let Some(aspas) = resto.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
                    continue;
                };
                if let Some((n, _)) = resto[1..].split_once(aspas) {
                    if !nomes.iter().any(|x| x == n) {
                        nomes.push(n.to_string());
                    }
                }
            }
        }
    }
    nomes
}

/// Métodos que olham objetos sem parentesco com o do script.
const PROCURAM: &[&str] = &[
    ":objeto(",
    ":object(",
    ":perto(",
    ":sorteado(",
    ":todos(",
    ":contar(",
    ":guardado(",
    ":ultima_copia(",
    ":lembrado(",
];

/// `todos` = componentes a copiar dos objetos sem pai nem filhos; `None` deixa esses objetos de fora.
fn arvore_da_cena(cena: &Cena, todos: Option<&[String]>) -> HashMap<u64, No> {
    let mut filhos: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut pais: HashMap<u64, u64> = HashMap::new();
    for id in cena.ids() {
        if let Some(p) = crate::parentes::pai(cena, id) {
            filhos.entry(p).or_default().push(id);
            pais.insert(id, p);
        }
    }
    let envolvidos: HashSet<u64> = filhos.keys().chain(pais.keys()).copied().collect();
    let ids: Vec<u64> = match todos {
        Some(_) => cena.ids(),
        None => envolvidos.iter().copied().collect(),
    };
    ids.into_iter()
        .filter_map(|id| {
            let e = cena.get(id)?;
            let mut f = filhos.get(&id).cloned().unwrap_or_default();
            f.sort_unstable();
            let no = No {
                nome: e.nome.clone(),
                etiquetas: todos
                    .and_then(|_| e.componente("Etiquetas"))
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|t| t.as_str().map(str::to_string))
                    .collect(),
                x: cena.numero(id, "Transform", "x").unwrap_or(0.0),
                y: cena.numero(id, "Transform", "y").unwrap_or(0.0),
                comps: if envolvidos.contains(&id) {
                    e.para_json()
                } else {
                    todos
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|n| e.componente(n).map(|c| (n.clone(), c)))
                        .collect::<serde_json::Map<String, Value>>()
                        .into()
                },
                pai: pais.get(&id).copied(),
                filhos: f,
            };
            Some((id, no))
        })
        .collect()
}

fn registrar_parentes(e: &mut Engine) {
    e.register_type_with_name::<Obj>("objeto");
    e.register_fn("pai", |e: &mut Ent| {
        let (a, id) = (Rc::clone(&e.0.borrow().arvore), e.0.borrow().id);
        Obj::pai(e, &a, id)
    });
    e.register_fn("filhos", |e: &mut Ent| {
        let (a, id) = (Rc::clone(&e.0.borrow().arvore), e.0.borrow().id);
        Obj::filhos(e, &a, id)
    });
    e.register_fn("filho", |e: &mut Ent, nome: ImmutableString| {
        let (a, id) = (Rc::clone(&e.0.borrow().arvore), e.0.borrow().id);
        Obj::filho_nome(e, &a, id, &nome)
    });
    e.register_fn("filho", |e: &mut Ent, i: INT| {
        let (a, id) = (Rc::clone(&e.0.borrow().arvore), e.0.borrow().id);
        Obj::filho_numero(e, &a, id, i)
    });
    e.register_fn("pai", |o: &mut Obj| Obj::pai(&o.dono, &o.arvore, o.id));
    e.register_fn("filhos", |o: &mut Obj| {
        Obj::filhos(&o.dono, &o.arvore, o.id)
    });
    e.register_fn("filho", |o: &mut Obj, nome: ImmutableString| {
        Obj::filho_nome(&o.dono, &o.arvore, o.id, &nome)
    });
    e.register_fn("filho", |o: &mut Obj, i: INT| {
        Obj::filho_numero(&o.dono, &o.arvore, o.id, i)
    });
    e.register_get("id", |o: &mut Obj| o.id as INT);
    for chave in ["nome", "name"] {
        e.register_get(chave, |o: &mut Obj| o.arvore[&o.id].nome.clone());
    }
    e.register_get("x", |o: &mut Obj| o.arvore[&o.id].x);
    e.register_get("y", |o: &mut Obj| o.arvore[&o.id].y);
    e.register_fn(
        "atributo",
        |o: &mut Obj, comp: ImmutableString, attr: ImmutableString| -> Dynamic {
            json_para_dyn(
                o.arvore[&o.id]
                    .comps
                    .get(comp.as_str())
                    .and_then(|c| c.get(attr.as_str())),
            )
        },
    );
    e.register_fn("destruir", |o: &mut Obj| o.pedir(Cmd::DestruirEm(o.id)));
    e.register_fn("chamar", |o: &mut Obj, comando: ImmutableString| {
        o.pedir(Cmd::ChamarEm(
            o.id,
            comando.to_string(),
            serde_json::Map::new(),
        ));
    });
    e.register_fn(
        "chamar",
        |o: &mut Obj, comando: ImmutableString, args: rhai::Map| {
            let a = args
                .iter()
                .filter_map(|(k, v)| dyn_para_json(v).map(|j| (k.to_string(), j)))
                .collect();
            o.pedir(Cmd::ChamarEm(o.id, comando.to_string(), a));
        },
    );
    fn interpolar_em(
        o: &mut Obj,
        prop: &str,
        para: Dynamic,
        dur: f64,
        opcoes: rhai::Map,
    ) -> Result<(), Box<rhai::EvalAltResult>> {
        let p = ler_interpolar(prop, &para, dur, &opcoes)?.1;
        o.pedir(Cmd::PropEm(o.id, Box::new(p)));
        Ok(())
    }
    e.register_fn(
        "interpolar",
        |o: &mut Obj, prop: ImmutableString, para: Dynamic, dur: f64| {
            interpolar_em(o, &prop, para, dur, rhai::Map::new())
        },
    );
    e.register_fn(
        "interpolar",
        |o: &mut Obj, prop: ImmutableString, para: Dynamic, dur: f64, opcoes: rhai::Map| {
            interpolar_em(o, &prop, para, dur, opcoes)
        },
    );
}

/// Números que `interpolar(prop, valor, 0)` escreveu neste passo, por objeto: quem lê de novo no mesmo passo já vê o
/// valor novo (duas somas seguidas na mesma vida não se perdem).
type Escritas = Rc<RefCell<HashMap<(u64, String), f64>>>;

struct Dados {
    id: u64,
    nome: String,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    mudou_pos: bool,
    mudou_vel: bool,
    entrada: (f64, f64),
    acao: bool,
    rng: u64,
    tempo: f64,
    vars: Rc<serde_json::Map<String, Value>>,
    mem: HashMap<String, Value>,
    /// Atributos dos componentes (`estado.componentes`) do próprio objeto, no começo da chamada.
    comps: serde_json::Map<String, Value>,
    /// Componentes de todos os objetos com nome, no começo do passo (só leitura): `atributo_de`.
    outros: Rc<HashMap<String, serde_json::Map<String, Value>>>,
    /// Pais e filhos, no começo do passo (só leitura).
    arvore: Arvore,
    cmds: Vec<Cmd>,
    /// Interfaces nomeadas abertas no começo do passo (`interface_aberta`).
    abertas: Rc<HashSet<String>>,
    /// Há progresso salvo (`tem_jogo_salvo`).
    tem_save: bool,
    /// Para onde o jogador mira, e se é um celular (`mira`, `no_celular`).
    mira: Rc<crate::mira::Mira>,
    /// Bytes já pedidos nesta chamada (só o Luau limita por aqui).
    peso: usize,
    /// Variáveis do jogo escritas nesta chamada (`jogo.x` já as mostra; `e.ler` continua com o valor de antes).
    novas: serde_json::Map<String, Value>,
    /// A função do script já acabou: o que sobrou guardado não pede mais nada.
    morto: bool,
    escritas: Escritas,
    guardados: Guardados,
    lembrados: Lembrados,
    /// `(colunas, linhas)` de cada mapa de tiles, pelo nome.
    mapas: Rc<HashMap<String, MapaVisto>>,
    entrada_toda: Rc<EntradaScripts>,
    visto: Rc<Visto>,
}

/// A entidade vista pelo script (compartilhada entre o Rust e o Rhai só durante uma chamada).
#[derive(Clone)]
struct Ent(Rc<RefCell<Dados>>);

fn numero(v: &Dynamic) -> Option<f64> {
    if let Ok(f) = v.as_float() {
        Some(f)
    } else {
        v.as_int().ok().map(|i| i as f64)
    }
}

fn dyn_para_json(v: &Dynamic) -> Option<Value> {
    if let Ok(b) = v.as_bool() {
        return Some(Value::Bool(b));
    }
    if let Some(n) = numero(v) {
        return serde_json::Number::from_f64(n).map(Value::Number);
    }
    v.clone().into_string().ok().map(Value::String)
}

fn json_para_dyn(v: Option<&Value>) -> Dynamic {
    match v {
        Some(Value::Bool(b)) => Dynamic::from(*b),
        Some(Value::Number(n)) => Dynamic::from(n.as_f64().unwrap_or(0.0)),
        Some(Value::String(s)) => Dynamic::from(s.clone()),
        _ => Dynamic::UNIT,
    }
}

/// `dados` visto pelos scripts: o valor do começo do passo e a conversão para Rhai (feita só se o script usar).
/// (valor, convertido para Rhai, marca que muda a cada valor novo, usada pelo Luau).
type Foto = Rc<RefCell<(Value, Option<Dynamic>, Rc<()>)>>;

fn json_para_rhai(v: &Value, prof: usize) -> Dynamic {
    if prof > 8 {
        return Dynamic::UNIT;
    }
    match v {
        Value::Bool(b) => Dynamic::from(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Dynamic::from(i),
            None => Dynamic::from(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => Dynamic::from(s.clone()),
        Value::Array(l) => Dynamic::from(
            l.iter()
                .map(|x| json_para_rhai(x, prof + 1))
                .collect::<rhai::Array>(),
        ),
        Value::Object(m) => Dynamic::from(
            m.iter()
                .map(|(k, x)| (k.as_str().into(), json_para_rhai(x, prof + 1)))
                .collect::<rhai::Map>(),
        ),
        Value::Null => Dynamic::UNIT,
    }
}

/// Valor do script para JSON (lista, mapa, número, texto, booleano); `None` se tiver algo que não cabe.
fn rhai_para_json(v: &Dynamic, prof: usize) -> Option<Value> {
    if prof > 8 {
        return None;
    }
    if let Some(l) = v.read_lock::<rhai::Array>() {
        return l
            .iter()
            .map(|x| rhai_para_json(x, prof + 1))
            .collect::<Option<Vec<_>>>()
            .map(Value::Array);
    }
    if let Some(m) = v.read_lock::<rhai::Map>() {
        return m
            .iter()
            .map(|(k, x)| rhai_para_json(x, prof + 1).map(|j| (k.to_string(), j)))
            .collect::<Option<serde_json::Map<_, _>>>()
            .map(Value::Object);
    }
    if let Ok(i) = v.as_int() {
        return Some(Value::from(i));
    }
    dyn_para_json(v)
}

/// Lê os argumentos de `interpolar`: (nome do alvo, se veio em `alvo`) e o pedido.
fn ler_interpolar(
    prop: &str,
    para: &Dynamic,
    dur: f64,
    opcoes: &rhai::Map,
) -> Result<(Option<String>, crate::transicoes::Pedido), Box<rhai::EvalAltResult>> {
    let mut m = serde_json::Map::new();
    m.insert("prop".into(), Value::String(prop.to_string()));
    m.insert(
        "para".into(),
        rhai_para_json(para, 0).ok_or("interpolar: `para` precisa ser número ou [r, g, b]")?,
    );
    m.insert("duracao".into(), serde_json::json!(dur));
    let mut alvo = None;
    for (k, v) in opcoes {
        if k.as_str() == "alvo" {
            alvo = v.clone().into_string().ok();
            continue;
        }
        m.insert(
            k.to_string(),
            rhai_para_json(v, 0).ok_or_else(|| format!("interpolar: opção `{k}` inválida"))?,
        );
    }
    let p = crate::transicoes::ler(&m, "script: interpolar")?;
    Ok((alvo, p))
}

fn criar_engine() -> (Engine, Foto) {
    let mut e = Engine::new();
    e.set_max_operations(MAX_OPERACOES);
    e.set_max_call_levels(MAX_CHAMADAS);
    e.set_max_expr_depths(64, 32);
    e.set_max_string_size(4096);
    e.set_max_array_size(1024);
    e.set_max_map_size(256);
    e.disable_symbol("eval");
    e.set_module_resolver(rhai::module_resolvers::DummyModuleResolver::new());
    e.on_print(|texto| eprintln!("[script] {texto}"));

    e.register_type_with_name::<Ent>("Entidade");
    e.register_get("id", |e: &mut Ent| e.0.borrow().id as INT);
    e.register_get("nome", |e: &mut Ent| e.0.borrow().nome.clone());
    e.register_get("tempo", |e: &mut Ent| e.0.borrow().tempo);
    e.register_get("entrada_x", |e: &mut Ent| e.0.borrow().entrada.0);
    e.register_get("entrada_y", |e: &mut Ent| e.0.borrow().entrada.1);
    e.register_get("acao", |e: &mut Ent| e.0.borrow().acao);
    e.register_get("x", |e: &mut Ent| e.0.borrow().x);
    e.register_get("y", |e: &mut Ent| e.0.borrow().y);
    e.register_get("vx", |e: &mut Ent| e.0.borrow().vx);
    e.register_get("vy", |e: &mut Ent| e.0.borrow().vy);
    e.register_set("x", |e: &mut Ent, v: Dynamic| {
        if let Some(n) = numero(&v) {
            let mut d = e.0.borrow_mut();
            d.x = n;
            d.mudou_pos = true;
        }
    });
    e.register_set("y", |e: &mut Ent, v: Dynamic| {
        if let Some(n) = numero(&v) {
            let mut d = e.0.borrow_mut();
            d.y = n;
            d.mudou_pos = true;
        }
    });
    e.register_set("vx", |e: &mut Ent, v: Dynamic| {
        if let Some(n) = numero(&v) {
            let mut d = e.0.borrow_mut();
            d.vx = n;
            d.mudou_vel = true;
        }
    });
    e.register_set("vy", |e: &mut Ent, v: Dynamic| {
        if let Some(n) = numero(&v) {
            let mut d = e.0.borrow_mut();
            d.vy = n;
            d.mudou_vel = true;
        }
    });
    e.register_fn("ler", |e: &mut Ent, nome: ImmutableString| -> Dynamic {
        json_para_dyn(e.0.borrow().vars.get(nome.as_str()))
    });
    e.register_fn(
        "definir",
        |e: &mut Ent, nome: ImmutableString, v: Dynamic| {
            if let Some(j) = dyn_para_json(&v) {
                e.0.borrow_mut()
                    .cmds
                    .push(Cmd::Definir(nome.to_string(), j));
            }
        },
    );
    e.register_fn("somar", |e: &mut Ent, nome: ImmutableString, v: Dynamic| {
        if let Some(n) = numero(&v) {
            e.0.borrow_mut().cmds.push(Cmd::Somar(nome.to_string(), n));
        }
    });
    e.register_fn(
        "atributo",
        |e: &mut Ent, comp: ImmutableString, attr: ImmutableString| -> Dynamic {
            json_para_dyn(
                e.0.borrow()
                    .comps
                    .get(comp.as_str())
                    .and_then(|c| c.get(attr.as_str())),
            )
        },
    );
    // Lê o atributo de OUTRO objeto (pelo nome; o primeiro com esse nome). Valor do começo do passo; não muda nada.
    e.register_fn(
        "atributo_de",
        |e: &mut Ent,
         nome: ImmutableString,
         comp: ImmutableString,
         attr: ImmutableString|
         -> Dynamic {
            json_para_dyn(
                e.0.borrow()
                    .outros
                    .get(nome.as_str())
                    .and_then(|c| c.get(comp.as_str()))
                    .and_then(|c| c.get(attr.as_str())),
            )
        },
    );
    e.register_fn(
        "chamar",
        |e: &mut Ent, alvo: ImmutableString, comando: ImmutableString, args: rhai::Map| {
            // Só valores simples (número, booleano, texto); o resto é ignorado.
            let a: serde_json::Map<String, Value> = args
                .iter()
                .filter_map(|(k, v)| dyn_para_json(v).map(|j| (k.to_string(), j)))
                .collect();
            e.0.borrow_mut().cmds.push(Cmd::Chamar {
                alvo: alvo.to_string(),
                comando: comando.to_string(),
                args: a,
            });
        },
    );
    e.register_fn(
        "chamar",
        |e: &mut Ent, alvo: ImmutableString, comando: ImmutableString| {
            e.0.borrow_mut().cmds.push(Cmd::Chamar {
                alvo: alvo.to_string(),
                comando: comando.to_string(),
                args: serde_json::Map::new(),
            });
        },
    );
    e.register_fn("emitir", |e: &mut Ent, nome: ImmutableString| {
        e.0.borrow_mut().cmds.push(Cmd::Emitir(nome.to_string()));
    });
    // Câmera lenta e hit-stop (mesmas regras e limites das ações `velocidade` e `hit_stop`).
    fn pedir_tempo(e: &mut Ent, r: Result<crate::tempo::Pedido, String>) {
        let c = match r {
            Ok(p) => Cmd::Tempo(p),
            Err(m) => Cmd::Erro(m),
        };
        e.0.borrow_mut().cmds.push(c);
    }
    e.register_fn(
        "velocidade",
        |e: &mut Ent, valor: Dynamic, duracao: Dynamic| {
            let (Some(v), Some(d)) = (numero(&valor), numero(&duracao)) else {
                return pedir_tempo(
                    e,
                    Err("velocidade: valor e duração precisam ser números".into()),
                );
            };
            let r = crate::tempo::ler_velocidade(
                &serde_json::json!({"valor": v, "duracao": d}),
                "script",
            );
            pedir_tempo(e, r);
        },
    );
    e.register_fn("velocidade", |e: &mut Ent, valor: Dynamic| {
        let Some(v) = numero(&valor) else {
            return pedir_tempo(e, Err("velocidade: o valor precisa ser número".into()));
        };
        pedir_tempo(
            e,
            crate::tempo::ler_velocidade(&serde_json::json!({"valor": v}), "script"),
        );
    });
    e.register_fn("hit_stop", |e: &mut Ent, duracao: Dynamic| {
        let Some(d) = numero(&duracao) else {
            return pedir_tempo(e, Err("hit_stop: a duração precisa ser número".into()));
        };
        pedir_tempo(
            e,
            crate::tempo::ler_hit_stop(&serde_json::json!({"duracao": d}), "script"),
        );
    });
    e.register_fn("sortear", |e: &mut Ent, a: Dynamic, b: Dynamic| -> f64 {
        let (Some(a), Some(b)) = (numero(&a), numero(&b)) else {
            return 0.0;
        };
        let mut d = e.0.borrow_mut();
        let mut x = d.rng | 1;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        d.rng = x;
        let u = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64;
        a + (b - a) * u
    });
    e.register_fn(
        "clonar",
        |e: &mut Ent, modelo: ImmutableString, x: Dynamic, y: Dynamic| {
            if let (Some(x), Some(y)) = (numero(&x), numero(&y)) {
                e.0.borrow_mut().cmds.push(Cmd::Clonar {
                    modelo: modelo.to_string(),
                    x,
                    y,
                    vel: None,
                });
            }
        },
    );
    e.register_fn(
        "clonar",
        |e: &mut Ent, modelo: ImmutableString, x: Dynamic, y: Dynamic, vx: Dynamic, vy: Dynamic| {
            if let (Some(x), Some(y), Some(vx), Some(vy)) =
                (numero(&x), numero(&y), numero(&vx), numero(&vy))
            {
                e.0.borrow_mut().cmds.push(Cmd::Clonar {
                    modelo: modelo.to_string(),
                    x,
                    y,
                    vel: Some((vx, vy)),
                });
            }
        },
    );
    e.register_fn("trocar_sprite", |e: &mut Ent, arquivo: ImmutableString| {
        e.0.borrow_mut().cmds.push(Cmd::Sprite(arquivo.to_string()));
    });
    // `e.tingir(r, g, b, segundos)` multiplica a cor do desenho e volta ao normal; `e.piscar(segundos)`.
    e.register_fn("tingir", |e: &mut Ent, r: i64, g: i64, b: i64, dur: f64| {
        let c = |n: i64| n.clamp(0, 255) as u8;
        if dur.is_finite() {
            e.0.borrow_mut()
                .cmds
                .push(Cmd::Tinta(crate::tintas::Pedido::Tingir {
                    cor: crate::render::Cor(c(r), c(g), c(b)),
                    duracao: dur.clamp(crate::tintas::DUR_MIN, crate::tintas::DUR_MAX),
                }));
        }
    });
    e.register_fn("piscar", |e: &mut Ent, dur: f64| {
        if dur.is_finite() {
            e.0.borrow_mut()
                .cmds
                .push(Cmd::Tinta(crate::tintas::Pedido::Piscar {
                    duracao: dur.clamp(crate::tintas::DUR_MIN, crate::tintas::DUR_MAX),
                    intervalo: 0.08,
                }));
        }
    });
    // `e.interpolar("Sprite.alfa", 0.0, 0.5)`, `e.interpolar("Sprite.cor", [255, 60, 60], 0.3, #{vai_e_volta: true})`.
    // Opções: de, curva, repetir, vai_e_volta, ao_terminar e `alvo` (nome de outro objeto; padrão: o próprio).
    fn interpolar(
        e: &mut Ent,
        prop: &str,
        para: Dynamic,
        dur: f64,
        opcoes: rhai::Map,
    ) -> Result<(), Box<rhai::EvalAltResult>> {
        let (alvo, p) = ler_interpolar(prop, &para, dur, &opcoes)?;
        e.0.borrow_mut().cmds.push(Cmd::Prop(alvo, Box::new(p)));
        Ok(())
    }
    e.register_fn(
        "interpolar",
        |e: &mut Ent, prop: ImmutableString, para: Dynamic, dur: f64| {
            interpolar(e, prop.as_str(), para, dur, rhai::Map::new())
        },
    );
    e.register_fn(
        "interpolar",
        |e: &mut Ent, prop: ImmutableString, para: Dynamic, dur: f64, opcoes: rhai::Map| {
            interpolar(e, prop.as_str(), para, dur, opcoes)
        },
    );
    // Atalhos do `interpolar`: `e.colorir([160, 60, 220], 0.5)`, `e.cobrir([255, 255, 255], 0.1)`, `e.arco_iris(3)` e
    // `e.mudar_ui("botao", "estilo.cor", [255, 0, 0], 0.3)`. O tempo é opcional (sem ele muda na hora).
    fn atalho(
        e: &mut Ent,
        nome: &str,
        campos: &[(&str, Dynamic)],
    ) -> Result<(), Box<rhai::EvalAltResult>> {
        let mut m = serde_json::Map::new();
        for (k, v) in campos {
            let v = rhai_para_json(v, 0).ok_or_else(|| format!("{nome}: `{k}` inválido"))?;
            m.insert((*k).into(), v);
        }
        let p = crate::transicoes::atalho(nome, &m, "script")?;
        e.0.borrow_mut().cmds.push(Cmd::Prop(None, Box::new(p)));
        Ok(())
    }
    for nome in ["colorir", "cobrir"] {
        e.register_fn(nome, move |e: &mut Ent, cor: Dynamic| {
            atalho(e, nome, &[("cor", cor)])
        });
        e.register_fn(nome, move |e: &mut Ent, cor: Dynamic, dur: Dynamic| {
            atalho(e, nome, &[("cor", cor), ("duracao", dur)])
        });
    }
    // `e.desligar("aparencia")` no objeto; `e.desligar("sombra", "botao")` num elemento da interface.
    for nome in ["ligar", "desligar"] {
        e.register_fn(nome, move |e: &mut Ent, o_que: Dynamic| {
            atalho(e, nome, &[("o_que", o_que)])
        });
        e.register_fn(nome, move |e: &mut Ent, o_que: Dynamic, id: Dynamic| {
            atalho(e, nome, &[("o_que", o_que), ("id", id)])
        });
    }
    e.register_fn("arco_iris", |e: &mut Ent, s: Dynamic| {
        atalho(e, "arco_iris", &[("segundos", s)])
    });
    e.register_fn(
        "mudar_ui",
        |e: &mut Ent, id: ImmutableString, campo: ImmutableString, v: Dynamic| {
            let c = [("id", id.into()), ("campo", campo.into()), ("valor", v)];
            atalho(e, "mudar_ui", &c)
        },
    );
    e.register_fn(
        "mudar_ui",
        |e: &mut Ent, id: ImmutableString, campo: ImmutableString, v: Dynamic, dur: Dynamic| {
            let c = [
                ("id", id.into()),
                ("campo", campo.into()),
                ("valor", v),
                ("duracao", dur),
            ];
            atalho(e, "mudar_ui", &c)
        },
    );
    e.register_fn("destruir", |e: &mut Ent| {
        e.0.borrow_mut().cmds.push(Cmd::Destruir);
    });
    e.register_fn("parar", |e: &mut Ent| {
        e.0.borrow_mut().cmds.push(Cmd::Parar);
    });
    registrar_interfaces(&mut e);
    let foto: Foto = Rc::new(RefCell::new((Value::Null, None, Rc::new(()))));
    registrar_math(&mut e, &foto);
    registrar_dados(&mut e);
    registrar_parentes(&mut e);
    e.register_get("time", |e: &mut Ent| e.0.borrow().tempo);
    e.register_get("input_x", |e: &mut Ent| e.0.borrow().entrada.0);
    e.register_get("input_y", |e: &mut Ent| e.0.borrow().entrada.1);
    e.register_get("action", |e: &mut Ent| e.0.borrow().acao);
    e.register_get("name", |e: &mut Ent| e.0.borrow().nome.clone());
    e.register_fn(
        "salvar",
        |e: &mut Ent, chave: ImmutableString, v: Dynamic| {
            if let Some(j) = dyn_para_json(&v) {
                let mut d = e.0.borrow_mut();
                // Memória pequena de propósito: um script não pode encher a RAM.
                if d.mem.len() < 64 || d.mem.contains_key(chave.as_str()) {
                    d.mem.insert(chave.to_string(), j);
                }
            }
        },
    );
    e.register_fn("obter", |e: &mut Ent, chave: ImmutableString| -> Dynamic {
        json_para_dyn(e.0.borrow().mem.get(chave.as_str()))
    });
    (e, foto)
}

/// `abrir_interface`, `fechar_interface`, `trocar_interface` (com efeito e duração opcionais) e `interface_aberta`.
fn registrar_interfaces(e: &mut Engine) {
    use crate::interfaces::{Acao, Pedido};
    fn pedir(e: &mut Ent, a: Acao, nome: &str, efeito: Option<&str>, dur: Option<f64>) {
        let c = match Pedido::de_script(a, nome, efeito, dur) {
            Ok(p) => Cmd::Interface(p),
            Err(m) => Cmd::Erro(m),
        };
        e.0.borrow_mut().cmds.push(c);
    }
    for (funcao, a) in [
        ("abrir_interface", Acao::Abrir),
        ("fechar_interface", Acao::Fechar),
        ("trocar_interface", Acao::Trocar),
    ] {
        e.register_fn(funcao, move |e: &mut Ent, nome: ImmutableString| {
            pedir(e, a, &nome, None, None);
        });
        e.register_fn(
            funcao,
            move |e: &mut Ent, nome: ImmutableString, efeito: ImmutableString| {
                pedir(e, a, &nome, Some(&efeito), None);
            },
        );
        e.register_fn(
            funcao,
            move |e: &mut Ent, nome: ImmutableString, efeito: ImmutableString, dur: Dynamic| {
                // Duração que não é número vira erro (`NaN` é recusado).
                let d = numero(&dur).unwrap_or(f64::NAN);
                pedir(e, a, &nome, Some(&efeito), Some(d));
            },
        );
    }
    e.register_fn("interface_aberta", |e: &mut Ent, nome: ImmutableString| {
        e.0.borrow().abertas.contains(nome.as_str())
    });
}

/// Métodos de escrita em `estado.dados` (a leitura é a variável `dados`, ver `registrar_math`).
fn registrar_dados(e: &mut Engine) {
    fn cmd(e: &mut Ent, nome: ImmutableString, op: crate::dados::Op) {
        e.0.borrow_mut().cmds.push(Cmd::Dados(nome.to_string(), op));
    }
    fn erro(e: &mut Ent, msg: &str) {
        e.0.borrow_mut().cmds.push(Cmd::Erro(msg.to_string()));
    }
    fn valor(e: &mut Ent, v: &Dynamic, f: &str) -> Option<Value> {
        let j = rhai_para_json(v, 0);
        if j.is_none() {
            erro(
                e,
                &format!("{f}: o valor só pode ser número, texto, booleano, lista ou mapa"),
            );
        }
        j
    }
    fn posicao(e: &mut Ent, i: INT, f: &str) -> Option<usize> {
        let p = usize::try_from(i).ok();
        if p.is_none() {
            erro(e, &format!("{f}: a posição não pode ser negativa"));
        }
        p
    }
    e.register_fn(
        "dados_empurrar",
        |e: &mut Ent, n: ImmutableString, v: Dynamic| {
            if let Some(j) = valor(e, &v, "dados_empurrar") {
                cmd(e, n, crate::dados::Op::Empurrar(j));
            }
        },
    );
    e.register_fn(
        "dados_remover",
        |e: &mut Ent, n: ImmutableString, i: INT| {
            if let Some(p) = posicao(e, i, "dados_remover") {
                cmd(e, n, crate::dados::Op::Remover(p));
            }
        },
    );
    e.register_fn("dados_limpar", |e: &mut Ent, n: ImmutableString| {
        cmd(e, n, crate::dados::Op::Limpar);
    });
    e.register_fn(
        "dados_definir",
        |e: &mut Ent, n: ImmutableString, i: INT, v: Dynamic| {
            if let (Some(p), Some(j)) = (
                posicao(e, i, "dados_definir"),
                valor(e, &v, "dados_definir"),
            ) {
                cmd(e, n, crate::dados::Op::DefinirIndice(p, j));
            }
        },
    );
    e.register_fn(
        "dados_definir",
        |e: &mut Ent, n: ImmutableString, k: ImmutableString, v: Dynamic| {
            if let Some(j) = valor(e, &v, "dados_definir") {
                cmd(e, n, crate::dados::Op::DefinirChave(k.to_string(), j));
            }
        },
    );
    e.register_fn(
        "dados_apagar",
        |e: &mut Ent, n: ImmutableString, k: ImmutableString| {
            cmd(e, n, crate::dados::Op::Apagar(k.to_string()));
        },
    );
    e.register_fn(
        "dados_somar",
        |e: &mut Ent, n: ImmutableString, k: ImmutableString, v: Dynamic| match numero(&v) {
            Some(x) => cmd(e, n, crate::dados::Op::Somar(k.to_string(), x)),
            None => erro(e, "dados_somar: o valor precisa ser número"),
        },
    );
}

/// Nomes em inglês para os métodos de `e` (os nomes em português continuam valendo).
const APELIDOS_EM_INGLES: &str = r#"
fn destroy() { this.destruir() }
fn stop() { this.parar() }
fn open_interface(name) { this.abrir_interface(name) }
fn open_interface(name, effect) { this.abrir_interface(name, effect) }
fn open_interface(name, effect, seconds) { this.abrir_interface(name, effect, seconds) }
fn close_interface(name) { this.fechar_interface(name) }
fn close_interface(name, effect) { this.fechar_interface(name, effect) }
fn close_interface(name, effect, seconds) { this.fechar_interface(name, effect, seconds) }
fn switch_interface(name) { this.trocar_interface(name) }
fn switch_interface(name, effect) { this.trocar_interface(name, effect) }
fn switch_interface(name, effect, seconds) { this.trocar_interface(name, effect, seconds) }
fn is_interface_open(name) { this.interface_aberta(name) }
fn clone(model, x, y) { this.clonar(model, x, y) }
fn clone(model, x, y, vx, vy) { this.clonar(model, x, y, vx, vy) }
fn get(name) { this.ler(name) }
fn set(name, v) { this.definir(name, v) }
fn add(name, v) { this.somar(name, v) }
fn emit(name) { this.emitir(name) }
fn set_sprite(file) { this.trocar_sprite(file) }
fn colorize(color) { this.colorir(color) }
fn colorize(color, seconds) { this.colorir(color, seconds) }
fn cover(color) { this.cobrir(color) }
fn cover(color, seconds) { this.cobrir(color, seconds) }
fn rainbow(seconds) { this.arco_iris(seconds) }
fn enable(what) { this.ligar(what) }
fn enable(what, id) { this.ligar(what, id) }
fn disable(what) { this.desligar(what) }
fn disable(what, id) { this.desligar(what, id) }
fn set_ui(id, field, v) { this.mudar_ui(id, field, v) }
fn set_ui(id, field, v, seconds) { this.mudar_ui(id, field, v, seconds) }
fn speed(value, seconds) { this.velocidade(value, seconds) }
fn speed(value) { this.velocidade(value) }
fn save(key, v) { this.salvar(key, v) }
fn load(key) { this.obter(key) }
fn attr(comp, name) { this.atributo(comp, name) }
fn attr_of(who, comp, name) { this.atributo_de(who, comp, name) }
fn invoke(target, cmd) { this.chamar(target, cmd) }
fn invoke(target, cmd, args) { this.chamar(target, cmd, args) }
fn invoke(cmd) { this.chamar(cmd) }
fn parent() { this.pai() }
fn children() { this.filhos() }
fn child(which) { this.filho(which) }
"#;

/// `math`: aleatório com semente e ruído (ver `matematica.rs`), mais algumas contas comuns.
#[derive(Clone)]
struct Math {
    rnd: crate::matematica::Aleatorio,
    ruido: crate::matematica::Ruido,
}

fn registrar_math(e: &mut Engine, foto: &Foto) {
    use crate::matematica::{lerp, Aleatorio, Ruido};
    let m = Math {
        rnd: Aleatorio::novo(),
        ruido: Ruido::novo(),
    };
    e.register_type_with_name::<Math>("math");
    // `math` fica visível também dentro das funções do script (que não enxergam variáveis de fora).
    // API "volátil" do Rhai (marcada deprecated só como aviso); a versão fica travada no Cargo.lock e os testes cobrem.
    let foto = Rc::clone(foto);
    #[allow(deprecated)]
    e.on_var(move |nome, indice, _| {
        // `indice > 0`: o script declarou uma variável com o mesmo nome; essa vence.
        if indice != 0 {
            return Ok(None);
        }
        Ok(match nome {
            "math" => Some(Dynamic::from(m.clone())),
            // `dados`/`data`: lista/tabela de `estado.dados`, convertida só na primeira vez que o script usa.
            "dados" | "data" => {
                let mut f = foto.borrow_mut();
                if f.1.is_none() {
                    let d = json_para_rhai(&f.0, 0);
                    f.1 = Some(d);
                }
                f.1.clone()
            }
            _ => None,
        })
    });
    let n = |v: &Dynamic| numero(v).unwrap_or(0.0);
    e.register_fn("random", |m: &mut Math| m.rnd.proximo());
    e.register_fn("random", move |m: &mut Math, max: Dynamic| {
        m.rnd.proximo() * n(&max)
    });
    e.register_fn("random", move |m: &mut Math, a: Dynamic, b: Dynamic| {
        let (a, b) = (n(&a), n(&b));
        a + (b - a) * m.rnd.proximo()
    });
    e.register_fn("randomSeed", move |m: &mut Math, s: Dynamic| {
        m.rnd.semear(n(&s))
    });
    e.register_fn("noise", move |m: &mut Math, x: Dynamic| m.ruido.d1(n(&x)));
    e.register_fn("noise", move |m: &mut Math, x: Dynamic, y: Dynamic| {
        m.ruido.d2(n(&x), n(&y))
    });
    e.register_fn(
        "noise",
        move |m: &mut Math, x: Dynamic, y: Dynamic, z: Dynamic| m.ruido.valor(n(&x), n(&y), n(&z)),
    );
    e.register_fn("noiseSeed", move |m: &mut Math, s: Dynamic| {
        m.ruido.semear(n(&s))
    });
    e.register_fn(
        "clamp",
        move |_: &mut Math, v: Dynamic, a: Dynamic, b: Dynamic| {
            let (a, b) = (n(&a), n(&b));
            n(&v).clamp(a.min(b), a.max(b))
        },
    );
    e.register_fn(
        "lerp",
        move |_: &mut Math, a: Dynamic, b: Dynamic, t: Dynamic| lerp(n(&t), n(&a), n(&b)),
    );
    e.register_fn("floor", move |_: &mut Math, v: Dynamic| n(&v).floor());
    e.register_fn("ceil", move |_: &mut Math, v: Dynamic| n(&v).ceil());
    e.register_fn("round", move |_: &mut Math, v: Dynamic| n(&v).round());
    e.register_fn("abs", move |_: &mut Math, v: Dynamic| n(&v).abs());
    e.register_fn("sqrt", move |_: &mut Math, v: Dynamic| {
        n(&v).max(0.0).sqrt()
    });
    e.register_fn("min", move |_: &mut Math, a: Dynamic, b: Dynamic| {
        n(&a).min(n(&b))
    });
    e.register_fn("max", move |_: &mut Math, a: Dynamic, b: Dynamic| {
        n(&a).max(n(&b))
    });
    e.register_fn("sin", move |_: &mut Math, v: Dynamic| n(&v).sin());
    e.register_fn("cos", move |_: &mut Math, v: Dynamic| n(&v).cos());
    e.register_fn("atan2", move |_: &mut Math, y: Dynamic, x: Dynamic| {
        n(&y).atan2(n(&x))
    });
    e.register_fn(
        "dist",
        move |_: &mut Math, x1: Dynamic, y1: Dynamic, x2: Dynamic, y2: Dynamic| {
            (n(&x2) - n(&x1)).hypot(n(&y2) - n(&y1))
        },
    );
    e.register_get("pi", |_: &mut Math| std::f64::consts::PI);
}

enum Codigo {
    Rhai(AST),
    Luau(luau::Script),
    /// Script Luau que deu erro: o Lua dele é descartado.
    Desligado,
}

struct Compilado {
    caminho: String,
    codigo: Codigo,
    tem_iniciar: bool,
    tem_passo: bool,
    tem_colidir: bool,
    /// `quando`/`a_cada` do arquivo (só Lua).
    ganchos: Vec<Gancho>,
    ativo: bool,
}

struct Instancia {
    script: usize,
    iniciado: bool,
    mem: HashMap<String, Value>,
    /// Quem encosta agora e quando foi visto (`quando("tocar")` só dispara no começo do contato).
    contatos: HashMap<u64, f64>,
    /// Segundos que faltam para cada `a_cada`, na ordem dos ganchos.
    faltam: Vec<f64>,
}

impl Instancia {
    fn nova(script: usize, comp: &Compilado) -> Instancia {
        let falta = |g: &Gancho| match g {
            Gancho::ACada(s) => *s,
            _ => 0.0,
        };
        Instancia {
            script,
            iniciado: false,
            mem: HashMap::new(),
            contatos: HashMap::new(),
            faltam: comp.ganchos.iter().map(falta).collect(),
        }
    }
}

/// Os scripts da cena (`estado.scripts`) usam ids que nenhum objeto tem.
/// O que os scripts leem do desenho: `[opacidade, tamanho, giro]` dos objetos e os elementos da interface.
#[derive(Debug, Default)]
struct Visto {
    visual: HashMap<u64, [f64; 5]>,
    ui: HashMap<String, Value>,
}

const ID_CENA: u64 = u64::MAX - eventos::MAX_DA_CENA as u64;

fn existe(cena: &Cena, id: u64) -> bool {
    id >= ID_CENA || cena.get(id).is_some()
}

/// Funções paradas em `esperar`, por objeto (um botão apertado sem parar não pode criá-las sem fim).
const MAX_ESPERAS: usize = 64;

/// Uma função do script parada em `esperar`.
struct Tarefa {
    dono: u64,
    script: usize,
    parada: luau::Parada,
    falta: f64,
    passou: f64,
    /// Começou com o jogo congelado por uma interface: continua andando enquanto ele está parado.
    de_interface: bool,
}

/// O que rodar numa chamada.
enum Rodar {
    /// Função com nome (`ao_iniciar`, `a_cada_passo`, `ao_colidir`).
    Funcao(&'static str),
    Gancho(usize),
    Continuar(Box<Tarefa>),
}

/// O que os scripts pediram num passo; quem chama aplica som, fim de partida e a limpeza das entidades mortas.
#[derive(Debug, Default)]
pub struct SaidaScripts {
    pub emitidos: Vec<String>,
    pub parar: bool,
    /// Alguma entidade foi marcada para destruição (o chamador deve dar `flush`).
    pub destruiu: bool,
    /// `(nova, modelo)`: entidades criadas por `clonar`; o chamador copia o visual do modelo.
    pub criados: Vec<(u64, u64)>,
    /// Objetos novos sem original no mapa: o chamador monta o desenho a partir do próprio objeto.
    pub nascidos: Vec<u64>,
    pub erros: Vec<String>,
    /// Comandos de componentes chamados pelos scripts (valem no começo do próximo passo).
    pub chamadas: Vec<crate::componentes::Chamada>,
    /// `velocidade`/`hit_stop` pedidos pelos scripts (o chamador aplica em `Tempo`).
    pub tempo: Vec<crate::tempo::Pedido>,
    /// `(entidade, arquivo)` pedidos por `trocar_sprite`; o chamador troca a textura.
    pub sprites: Vec<(u64, String)>,
    /// `e.tingir` / `e.piscar`: (objeto, pedido).
    pub tintas: Vec<(u64, crate::tintas::Pedido)>,
    /// `e.interpolar`: (objeto, pedido).
    pub props: Vec<(Option<u64>, crate::transicoes::Pedido)>,
    /// `abrir_interface` e companhia, na ordem pedida.
    pub interfaces: Vec<crate::interfaces::Pedido>,
    /// `ir_para`, `falar`, `pausar`, `efeito`, `particulas`, `salvar_jogo`, na ordem pedida.
    pub jogo: Vec<crate::pedidos::Pedido>,
}

pub struct Scripts {
    /// Nomes dos componentes de `estado.componentes` (para o script ler os atributos do próprio objeto).
    nomes_comp: Vec<String>,
    /// Algum script usa `atributo_de`: só então vale copiar os componentes de todos os objetos a cada passo (caro).
    usa_outros: bool,
    outros: Rc<HashMap<String, serde_json::Map<String, Value>>>,
    /// Algum script procura pai ou filho: só então a árvore é montada a cada passo.
    usa_arvore: bool,
    /// Algum script usa `e:objeto(...)`: a árvore leva todos os objetos (dos sem parentes, só estes componentes).
    /// As variáveis do jogo como as chamadas as veem, até alguém as mudar.
    vars_foto: Option<Rc<serde_json::Map<String, Value>>>,
    usa_todos: Option<Vec<String>>,
    escritas: Escritas,
    guardados: Guardados,
    lembrados: Lembrados,
    /// Os objetos que os scripts copiam pelo nome, como estavam no começo da cena.
    originais: HashMap<String, Value>,
    usa_mapas: bool,
    usa_tiles: bool,
    mapas: Rc<HashMap<String, MapaVisto>>,
    usa_visual: bool,
    usa_tamanho: bool,
    usa_save: bool,
    usa_mira: bool,
    usa_ui: bool,
    visual: HashMap<u64, [f64; 5]>,
    visto: Rc<Visto>,
    /// Objetos que existiam no passo anterior, com os dados deles (só com `quando("criado")`/`quando("sumiu")`).
    vivos: Option<HashMap<u64, Value>>,
    /// Nome e posição de quem tem `quando("destruido")`, para o objeto ainda saber onde estava.
    ultimos: HashMap<u64, (String, f64, f64)>,
    /// Destruídos desde o passo anterior que ainda não rodaram o `quando("destruido")` deles.
    falecidos: Vec<(u64, Instancia)>,
    arvore: Arvore,
    engine: Engine,
    /// `dados` como o script enxerga (renovado no começo de cada passo e depois de cada escrita).
    foto: Foto,
    scripts: Vec<Compilado>,
    instancias: BTreeMap<u64, Instancia>,
    indice: HashMap<String, usize>,
    rng: u64,
    acao: bool,
    tempo: f64,
    abertas: Rc<HashSet<String>>,
    /// Há progresso salvo (`tem_jogo_salvo`).
    tem_save: bool,
    /// Para onde o jogador mira, e se é um celular (`mira`, `no_celular`).
    mira: Rc<crate::mira::Mira>,
    tarefas: Vec<Tarefa>,
    avisos: Vec<(String, Value)>,
    entrada: EntradaScripts,
    /// Também é o que `e:tecla(...)` e `e:tela_apertada()` consultam.
    entrada_antes: Rc<EntradaScripts>,
    /// Algum script pergunta por teclas ou toque.
    le_entrada: bool,
    /// Nomes escritos em `e:tecla("…")`.
    teclas_lidas: HashSet<String>,
    /// O passo atual é de uma interface que congela o jogo.
    congelado: bool,
    /// Enganos vistos na carga (botão que não existe); saem no primeiro passo.
    enganos: Vec<String>,
}

/// Cópia de `estado.dados` para os scripts (`{}` quando o jogo não tem).
fn foto_dados(cena: &Cena) -> Value {
    cena.estado
        .get("dados")
        .cloned()
        .unwrap_or_else(|| Value::Object(serde_json::Map::new()))
}

fn tem_funcao(ast: &AST, nome: &str, params: usize) -> bool {
    ast.iter_functions()
        .any(|f| f.name == nome && f.params.len() == params)
}

impl Scripts {
    /// `fontes`: `(caminho, texto)` de cada script do pacote. Erro de sintaxe falha já aqui, com o caminho.
    pub fn novo(fontes: &[(String, String)], cena: &Cena) -> Result<Scripts, String> {
        let (engine, foto) = criar_engine();
        let mut scripts = Vec::new();
        let mut indice: HashMap<String, usize> = HashMap::new();
        // Movimento nativo: `estado.tipo` ("plataforma" ou "rpg") liga um script pronto na entidade "jogador" que
        // não tem `Script` próprio. `estado.movimento_nativo: false` desliga.
        let nativo = tipo_da_cena(&cena.estado)
            .filter(|_| cena.estado.get("movimento_nativo") != Some(&Value::Bool(false)))
            .map(|t| match t {
                TipoCena::Plataforma => (NATIVO_PLATAFORMA, TEXTO_PLATAFORMA),
                TipoCena::Rpg => (NATIVO_RPG, TEXTO_RPG),
            });
        let mut fontes: Vec<(String, String)> = fontes.to_vec();
        if let Some((caminho, texto)) = nativo {
            fontes.push((caminho.to_string(), texto.to_string()));
        }
        let apelidos = engine
            .compile(APELIDOS_EM_INGLES)
            .map_err(|e| format!("apelidos em inglês: {e}"))?;
        for (caminho, texto) in &fontes {
            let mut ganchos = Vec::new();
            let (codigo, tem_iniciar, tem_passo, tem_colidir) = if caminho.ends_with(".luau") {
                let c = luau::Script::carregar(caminho, texto)
                    .map_err(|e| format!("script {caminho}: {e}"))?;
                let tem = (
                    c.tem("ao_iniciar"),
                    c.tem("a_cada_passo"),
                    c.tem("ao_colidir"),
                );
                ganchos = c.ganchos();
                (Codigo::Luau(c), tem.0, tem.1, tem.2)
            } else {
                let ast = engine
                    .compile(texto)
                    .map_err(|e| format!("script {caminho}: {e}"))?;
                // Os apelidos em inglês entram por baixo: uma função do próprio script com o mesmo nome vence.
                let ast = apelidos.merge(&ast);
                let tem = (
                    tem_funcao(&ast, "ao_iniciar", 1),
                    tem_funcao(&ast, "a_cada_passo", 2),
                    tem_funcao(&ast, "ao_colidir", 2),
                );
                (Codigo::Rhai(ast), tem.0, tem.1, tem.2)
            };
            indice.insert(caminho.clone(), scripts.len());
            scripts.push(Compilado {
                caminho: caminho.clone(),
                tem_iniciar,
                tem_passo,
                tem_colidir,
                ganchos,
                codigo,
                ativo: true,
            });
        }
        let mut instancias = BTreeMap::new();
        for id in cena.ids() {
            let Some(ent) = cena.get(id) else { continue };
            let Some(comp) = ent.componente("Script") else {
                if let Some((caminho, _)) = nativo {
                    if eh_jogador(ent) {
                        let script = indice[caminho];
                        instancias.insert(id, Instancia::nova(script, &scripts[script]));
                    }
                }
                continue;
            };
            let caminho = comp
                .get("arquivo")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("entidade {id}: Script.arquivo ausente"))?;
            let script = *indice.get(caminho).ok_or_else(|| {
                format!("entidade {id}: o script {caminho} não foi carregado do pacote")
            })?;
            instancias.insert(id, Instancia::nova(script, &scripts[script]));
        }
        for (i, caminho) in scripts_da_cena(&cena.estado)?.iter().enumerate() {
            let script = *indice.get(caminho).ok_or_else(|| {
                format!("estado.scripts: o script {caminho} não foi carregado do pacote")
            })?;
            instancias.insert(
                ID_CENA + i as u64,
                Instancia::nova(script, &scripts[script]),
            );
        }
        let mut enganos = Vec::new();
        let ids = crate::regras::ids_da_interface(&cena.estado);
        for c in &scripts {
            for g in &c.ganchos {
                if let Gancho::Botao(id, _) = g {
                    if !ids.iter().any(|i| i == id) && !id.starts_with("dialogo_") {
                        enganos.push(format!(
                            "script {}: quando(\"botao\", \"{id}\"): não existe elemento \"{id}\" na interface",
                            c.caminho
                        ));
                    }
                }
            }
        }
        let usa_outros = fontes
            .iter()
            .any(|(_, t)| t.contains("atributo_de") || t.contains("attr_of"));
        let usa_arvore = fontes.iter().any(|(_, t)| {
            ["pai(", "filho", "parent(", "child"]
                .iter()
                .any(|p| t.contains(p))
        });
        let usa_todos = fontes
            .iter()
            .any(|(_, t)| PROCURAM.iter().any(|p| t.contains(p)))
            .then(|| componentes_lidos(&fontes));
        Ok(Scripts {
            usa_arvore: usa_arvore || usa_todos.is_some(),
            usa_todos,
            escritas: Escritas::default(),
            guardados: Guardados::default(),
            lembrados: Lembrados::default(),
            originais: originais(&fontes, cena),
            usa_mapas: fontes
                .iter()
                .any(|(_, t)| t.contains(":tamanho_do_mapa(") || t.contains(":tile_em(")),
            usa_tiles: fontes.iter().any(|(_, t)| t.contains(":tile_em(")),
            usa_visual: fontes.iter().any(|(_, t)| {
                [".opacidade", ".tamanho", ".giro", ".largura", ".altura"]
                    .iter()
                    .any(|p| t.contains(p))
                    || t.contains("\"largura\"")
                    || t.contains("\"altura\"")
            }),
            usa_tamanho: fontes
                .iter()
                .any(|(_, t)| t.contains("largura") || t.contains("altura")),
            usa_ui: fontes.iter().any(|(_, t)| t.contains("ler_ui(")),
            visual: HashMap::new(),
            visto: Rc::default(),
            vivos: scripts
                .iter()
                .flat_map(|c| &c.ganchos)
                .any(|g| matches!(g, Gancho::Vida(..)))
                .then(HashMap::new),
            ultimos: HashMap::new(),
            falecidos: Vec::new(),
            mapas: Rc::default(),
            arvore: Rc::default(),
            vars_foto: None,
            usa_outros,
            outros: Rc::new(HashMap::new()),
            nomes_comp: crate::componentes::ler(&cena.estado)
                .map(|d| d.nomes())
                .unwrap_or_default(),
            engine,
            foto,
            scripts,
            instancias,
            indice,
            rng: crate::matematica::semente(SEMENTE_SORTEIO),
            acao: false,
            tempo: 0.0,
            abertas: Rc::new(HashSet::new()),
            tem_save: false,
            mira: Rc::default(),
            usa_mira: fontes.iter().any(|(_, t)| {
                [":mira(", ":aim(", "no_celular", "is_mobile"]
                    .iter()
                    .any(|p| t.contains(p))
            }),
            usa_save: fontes
                .iter()
                .any(|(_, t)| t.contains("tem_jogo_salvo") || t.contains("has_saved_game")),
            tarefas: Vec::new(),
            avisos: Vec::new(),
            entrada: EntradaScripts::default(),
            entrada_antes: Rc::default(),
            teclas_lidas: fontes
                .iter()
                .flat_map(|(_, t)| teclas_no_texto(t))
                .collect(),
            le_entrada: fontes.iter().any(|(_, t)| {
                [":tecla(", ":tela_apertada(", ".toque_x", ".toque_y"]
                    .iter()
                    .any(|p| t.contains(p))
            }),
            congelado: false,
            enganos,
        })
    }

    pub fn vazio(&self) -> bool {
        self.instancias.is_empty() && self.falecidos.is_empty()
    }

    /// Interfaces nomeadas abertas agora, para `interface_aberta` (quem chama avisa antes do passo).
    pub fn definir_interfaces_abertas(&mut self, abertas: HashSet<String>) {
        self.abertas = Rc::new(abertas);
    }

    /// Algum script pergunta se há jogo salvo?
    pub fn quer_save(&self) -> bool {
        self.usa_save
    }

    pub fn definir_tem_save(&mut self, tem: bool) {
        self.tem_save = tem;
    }

    /// Algum script pergunta pela mira ou pelo aparelho?
    pub fn quer_mira(&self) -> bool {
        self.usa_mira
    }

    pub fn definir_mira(&mut self, m: crate::mira::Mira) {
        self.mira = Rc::new(m);
    }

    /// Algum script lê opacidade, tamanho ou giro?
    pub fn quer_visual(&self) -> bool {
        self.usa_visual
    }

    /// Algum script lê a largura ou a altura do desenho?
    pub fn quer_tamanho(&self) -> bool {
        self.usa_tamanho
    }

    /// Como cada objeto está desenhado agora (`Transicoes::visuais`).
    pub fn definir_visual(&mut self, v: HashMap<u64, [f64; 5]>) {
        self.visual = v;
    }

    /// Algum script escuta teclas, ações ou cliques: só então vale montar a `EntradaScripts`.
    pub fn quer_entrada(&self) -> bool {
        self.le_entrada
            || self.scripts.iter().flat_map(|c| &c.ganchos).any(|g| {
                matches!(
                    g,
                    Gancho::Acao(..)
                        | Gancho::Tecla(..)
                        | Gancho::Clicado
                        | Gancho::ClicadoEm(_)
                        | Gancho::Tela(_)
                )
            })
    }

    /// Algum script escuta esta tecla (`quando("tecla", …)`) ou pergunta por ela (`e:tecla("…")`)?
    pub fn usa_tecla(&self, nome: &str) -> bool {
        let nome = eventos::tecla(nome);
        self.teclas_lidas.contains(&nome) || self.teclas().iter().any(|(_, t)| *t == nome)
    }

    /// Teclas que os scripts escutam, com o arquivo (quem tem o SDL confere os nomes).
    pub fn teclas(&self) -> Vec<(String, String)> {
        let mut l = Vec::new();
        for c in &self.scripts {
            for g in &c.ganchos {
                if let Gancho::Tecla(t, _) = g {
                    l.push((c.caminho.clone(), t.clone()));
                }
            }
        }
        l
    }

    /// Teclas, botões e toque do próximo passo.
    pub fn definir_entrada(&mut self, e: EntradaScripts) {
        self.entrada = e;
    }

    /// Com o jogo congelado por uma interface: há função dela esperando, ou aviso para entregar?
    pub fn de_interface(&self) -> bool {
        self.tarefas.iter().any(|t| t.de_interface) || self.congelado && !self.avisos.is_empty()
    }

    /// Passo com o jogo congelado por uma interface: só os ganchos de botão, aviso e evento, e as esperas que eles
    /// começaram (`real` = segundos de verdade).
    pub fn passo_congelado(
        &mut self,
        cena: &mut Cena,
        real: f64,
        eventos: &[(String, Value)],
    ) -> SaidaScripts {
        let mut saida = SaidaScripts::default();
        if self.scripts.iter().all(|c| c.ganchos.is_empty()) {
            return saida;
        }
        self.congelado = true;
        self.acao = false;
        self.atualizar(cena);
        let mut mortos = HashSet::new();
        self.andar_tarefas(cena, real, &mut saida, &mut mortos);
        let avisos = std::mem::take(&mut self.avisos);
        let vazia = EntradaScripts::default();
        let p = eventos::Passo::novo(eventos, avisos, &vazia, &vazia);
        let ids: Vec<u64> = self.instancias.keys().copied().collect();
        for id in ids {
            self.disparar(cena, id, &p, &mut saida, &mut mortos);
        }
        saida
    }

    /// Fotos do começo do passo: componentes dos outros, hierarquia e `dados`.
    fn atualizar(&mut self, cena: &Cena) {
        self.vars_foto = None;
        // Entidades que já saíram da cena não precisam mais de instância (a lista não cresce sem fim).
        let idos: Vec<u64> = self
            .instancias
            .keys()
            .filter(|id| !existe(cena, **id))
            .copied()
            .collect();
        for id in idos {
            let Some(i) = self.instancias.remove(&id) else {
                continue;
            };
            if self.ultimos.contains_key(&id) {
                self.falecidos.push((id, i));
            }
        }
        // Componentes de todos os objetos (só quando o jogo define componentes), para `atributo_de`.
        let mut outros: HashMap<String, serde_json::Map<String, Value>> = HashMap::new();
        if self.usa_outros && !self.nomes_comp.is_empty() {
            for i in cena.ids() {
                let Some(ent) = cena.get(i) else { continue };
                let comps: serde_json::Map<String, Value> = self
                    .nomes_comp
                    .iter()
                    .filter_map(|n| ent.componente(n).map(|c| (n.clone(), c)))
                    .collect();
                if !comps.is_empty() && !ent.nome.is_empty() {
                    outros.entry(ent.nome.clone()).or_insert(comps);
                }
            }
        }
        self.escritas.borrow_mut().clear();
        for (id, v) in self.lembrados.borrow_mut().iter_mut() {
            if let Some(e) = cena.get(*id) {
                *v = e.para_json();
            }
        }
        if self.usa_mapas {
            let lado = |id, k| cena.numero(id, "Tiles", k).unwrap_or(0.0);
            self.mapas = Rc::new(
                cena.query(&["Tiles"])
                    .into_iter()
                    .filter_map(|id| {
                        let nome = cena.get(id)?.nome.clone();
                        let tiles = match cena.get(id)?.componente("Tiles") {
                            Some(t) if self.usa_tiles => t["dados"]
                                .as_array()?
                                .iter()
                                .map(|n| n.as_f64().unwrap_or(0.0) as u16)
                                .collect(),
                            _ => Vec::new(),
                        };
                        let m = MapaVisto {
                            colunas: lado(id, "colunas"),
                            linhas: lado(id, "linhas"),
                            tamanho: lado(id, "tamanho"),
                            x: cena.numero(id, "Transform", "x").unwrap_or(0.0),
                            y: cena.numero(id, "Transform", "y").unwrap_or(0.0),
                            tiles,
                        };
                        Some((nome, m))
                    })
                    .collect(),
            );
        }
        self.outros = Rc::new(outros);
        if self.usa_visual || self.usa_ui {
            self.visto = Rc::new(Visto {
                visual: std::mem::take(&mut self.visual),
                ui: if self.usa_ui {
                    elementos_da_ui(&cena.estado)
                } else {
                    HashMap::new()
                },
            });
        }
        if self.usa_arvore {
            self.arvore = Rc::new(Nos::novo(arvore_da_cena(cena, self.usa_todos.as_deref())));
        }
        *self.foto.borrow_mut() = (foto_dados(cena), None, Rc::new(()));
    }

    /// Conta o tempo das funções paradas e continua as que chegaram ao fim da espera.
    fn andar_tarefas(
        &mut self,
        cena: &mut Cena,
        dt: f64,
        saida: &mut SaidaScripts,
        mortos: &mut HashSet<u64>,
    ) {
        for mut t in std::mem::take(&mut self.tarefas) {
            if mortos.contains(&t.dono) || !existe(cena, t.dono) || !self.scripts[t.script].ativo {
                continue;
            }
            if self.congelado && !t.de_interface {
                self.tarefas.push(t);
                continue;
            }
            let dt = dt * cena.ritmo(t.dono);
            t.falta -= dt;
            t.passou += dt;
            if t.falta > 1e-9 {
                self.tarefas.push(t);
            } else {
                self.rodar(
                    cena,
                    t.dono,
                    Rodar::Continuar(Box::new(t)),
                    None,
                    saida,
                    mortos,
                );
            }
        }
    }

    /// `ao_iniciar` e `quando("comecar")`, uma vez por objeto.
    fn comecar(
        &mut self,
        cena: &mut Cena,
        id: u64,
        saida: &mut SaidaScripts,
        mortos: &mut HashSet<u64>,
    ) {
        let Some(i) = self.instancias.get_mut(&id).filter(|i| !i.iniciado) else {
            return;
        };
        i.iniciado = true;
        let idx = i.script;
        if self.scripts[idx].tem_iniciar {
            self.rodar(cena, id, Rodar::Funcao("ao_iniciar"), None, saida, mortos);
        }
        for g in 0..self.scripts[idx].ganchos.len() {
            if self.scripts[idx].ganchos[g] == Gancho::Comecar {
                self.rodar(cena, id, Rodar::Gancho(g), None, saida, mortos);
            }
        }
    }

    /// Ganchos de botão, ação, tecla, clique, aviso e evento de um objeto.
    fn disparar(
        &mut self,
        cena: &mut Cena,
        id: u64,
        p: &eventos::Passo,
        saida: &mut SaidaScripts,
        mortos: &mut HashSet<u64>,
    ) {
        let Some(idx) = self.instancias.get(&id).map(|i| i.script) else {
            return;
        };
        let da_cena = id >= ID_CENA;
        for g in 0..self.scripts[idx].ganchos.len() {
            let gancho = &self.scripts[idx].ganchos[g];
            let vezes = match (gancho, p.toque) {
                (Gancho::Clicado, Some((x, y))) if da_cena || clicado(cena, id, x, y) => {
                    vec![serde_json::json!({"x": x, "y": y})]
                }
                (Gancho::Clicado, _) => continue,
                (Gancho::ClicadoEm(quem), Some((x, y))) => cena
                    .ids()
                    .into_iter()
                    .filter_map(|i| {
                        info_do_outro(cena, i)
                            .filter(|o| eh(o, quem))
                            .map(|o| (i, o))
                    })
                    .filter(|(i, _)| clicado(cena, *i, x, y))
                    .map(|(_, o)| o)
                    .collect(),
                (Gancho::ClicadoEm(_), None) => continue,
                _ => p.disparos(gancho, if da_cena { 0 } else { id }),
            };
            if !vezes.is_empty() {
                self.comecar(cena, id, saida, mortos);
            }
            for v in vezes {
                let arg = (!v.is_null()).then_some(luau::Arg::Outro(v));
                self.rodar(cena, id, Rodar::Gancho(g), arg, saida, mortos);
            }
        }
    }

    /// Roda os scripts de um passo (depois da física e das regras). `eventos` são os `gatilho`/`colisao` do passo.
    pub fn passo(
        &mut self,
        cena: &mut Cena,
        dt: f64,
        eventos: &[(String, Value)],
        acao: bool,
    ) -> SaidaScripts {
        let mut saida = SaidaScripts::default();
        saida.erros.append(&mut self.enganos);
        self.tempo += dt;
        self.acao = acao;
        self.congelado = false;
        self.atualizar(cena);
        let mut por_entidade: HashMap<u64, Vec<u64>> = HashMap::new();
        for (nome, dados) in eventos {
            if nome != "gatilho" && nome != "colisao" {
                continue;
            }
            if let (Some(para), Some(outro)) = (
                dados.get("para").and_then(Value::as_u64),
                dados.get("outro").and_then(Value::as_u64),
            ) {
                por_entidade.entry(para).or_default().push(outro);
            }
        }
        let ids: Vec<u64> = self.instancias.keys().copied().collect();
        let mut mortos: HashSet<u64> = HashSet::new();
        let agora = std::mem::take(&mut self.entrada);
        let mut acontecidos = eventos::Passo::novo(
            eventos,
            std::mem::take(&mut self.avisos),
            &self.entrada_antes,
            &agora,
        );
        if let Some(vivos) = &mut self.vivos {
            let agora: HashSet<u64> = cena.ids().into_iter().collect();
            vivos.retain(|id, dados| {
                let fica = agora.contains(id);
                if !fica {
                    acontecidos.vida.push((false, std::mem::take(dados)));
                }
                fica
            });
            // Na ordem em que nasceram.
            for id in cena.ids() {
                if let Entry::Vacant(vaga) = vivos.entry(id) {
                    if let Some(o) = info_do_outro(cena, id) {
                        acontecidos.vida.push((true, o.clone()));
                        vaga.insert(o);
                    }
                }
            }
        }
        self.entrada_antes = Rc::new(agora);
        self.andar_tarefas(cena, dt, &mut saida, &mut mortos);
        self.despedir(cena, &mut saida);
        for id in ids {
            if mortos.contains(&id) || !existe(cena, id) {
                continue;
            }
            let idx = self.instancias[&id].script;
            if !self.scripts[idx].ativo {
                continue;
            }
            self.comecar(cena, id, &mut saida, &mut mortos);
            // Parado (`Ritmo` 0), o objeto não vive passos; ainda ouve eventos.
            let dt = dt * cena.ritmo(id);
            if self.scripts[idx].tem_passo && dt > 0.0 {
                let arg = Some(luau::Arg::Dt(dt));
                let f = Rodar::Funcao("a_cada_passo");
                self.rodar(cena, id, f, arg, &mut saida, &mut mortos);
            }
            let encostam = por_entidade.get(&id).map(Vec::as_slice).unwrap_or_default();
            if self.scripts[idx].tem_colidir {
                for outro in encostam {
                    let Some(info) = info_do_outro(cena, *outro) else {
                        continue;
                    };
                    let arg = Some(luau::Arg::Outro(info));
                    let f = Rodar::Funcao("ao_colidir");
                    self.rodar(cena, id, f, arg, &mut saida, &mut mortos);
                }
            }
            if self.scripts[idx].ganchos.is_empty() {
                continue;
            }
            self.ganchos_do_passo(cena, id, dt, encostam, &mut saida, &mut mortos);
            self.disparar(cena, id, &acontecidos, &mut saida, &mut mortos);
        }
        self.anotar_ultimos(cena);
        saida
    }

    /// Onde está cada objeto que quer saber da própria destruição.
    fn anotar_ultimos(&mut self, cena: &Cena) {
        for (id, i) in &self.instancias {
            if *id >= ID_CENA || !self.scripts[i.script].ganchos.contains(&Gancho::Destruido) {
                continue;
            }
            if let Some(e) = cena.get(*id) {
                let onde = |k| cena.numero(*id, "Transform", k).unwrap_or(0.0);
                self.ultimos
                    .insert(*id, (e.nome.clone(), onde("x"), onde("y")));
            }
        }
    }

    /// `quando("destruido")` de quem saiu da cena. O objeto já não existe: o que pede para si mesmo não faz nada, e uma
    /// espera corta o resto.
    fn despedir(&mut self, cena: &mut Cena, saida: &mut SaidaScripts) {
        for (id, i) in std::mem::take(&mut self.falecidos) {
            let idx = i.script;
            self.instancias.insert(id, i);
            for g in 0..self.scripts[idx].ganchos.len() {
                if self.scripts[idx].ganchos[g] == Gancho::Destruido {
                    let arg = None;
                    self.rodar(cena, id, Rodar::Gancho(g), arg, saida, &mut HashSet::new());
                }
            }
            self.instancias.remove(&id);
            self.ultimos.remove(&id);
        }
    }

    /// Algum script quer saber que a cena acaba?
    pub fn quer_fim(&self) -> bool {
        self.scripts
            .iter()
            .any(|c| c.ganchos.contains(&Gancho::FimDaCena))
    }

    /// `quando("fim_da_cena")`, uma vez, antes de o jogo sair da cena. Valem as variáveis, as listas e os sons.
    pub fn acabar(&mut self, cena: &mut Cena) -> SaidaScripts {
        let mut saida = SaidaScripts::default();
        self.congelado = false;
        self.atualizar(cena);
        let mut mortos = HashSet::new();
        let ids: Vec<u64> = self.instancias.keys().copied().collect();
        for id in ids {
            let idx = self.instancias[&id].script;
            for g in 0..self.scripts[idx].ganchos.len() {
                if self.scripts[idx].ganchos[g] == Gancho::FimDaCena {
                    self.rodar(cena, id, Rodar::Gancho(g), None, &mut saida, &mut mortos);
                }
            }
        }
        saida
    }

    /// Ganchos `passo`, `tocar` e `a_cada` de um objeto.
    fn ganchos_do_passo(
        &mut self,
        cena: &mut Cena,
        id: u64,
        dt: f64,
        encostam: &[u64],
        saida: &mut SaidaScripts,
        mortos: &mut HashSet<u64>,
    ) {
        let tempo = self.tempo;
        let Some(i) = self.instancias.get_mut(&id) else {
            return;
        };
        let idx = i.script;
        let novos = eventos::contatos_novos(&mut i.contatos, encostam, tempo);
        for g in 0..self.scripts[idx].ganchos.len() {
            match &self.scripts[idx].ganchos[g] {
                Gancho::Passo if dt <= 0.0 => {}
                Gancho::Passo => {
                    let arg = Some(luau::Arg::Dt(dt));
                    self.rodar(cena, id, Rodar::Gancho(g), arg, saida, mortos);
                }
                Gancho::Tocar(quem) => {
                    let quem = quem.clone();
                    for outro in &novos {
                        let Some(info) = info_do_outro(cena, *outro).filter(|o| eh(o, &quem))
                        else {
                            continue;
                        };
                        let arg = Some(luau::Arg::Outro(info));
                        self.rodar(cena, id, Rodar::Gancho(g), arg, saida, mortos);
                    }
                }
                Gancho::ACada(s) => {
                    let s = *s;
                    let Some(f) = self
                        .instancias
                        .get_mut(&id)
                        .and_then(|i| i.faltam.get_mut(g))
                    else {
                        continue;
                    };
                    *f -= dt;
                    if *f <= 1e-9 {
                        // Guarda a sobra (o ritmo não atrasa), mas nunca acumula disparos.
                        *f = (*f + s).max(0.0);
                        self.rodar(cena, id, Rodar::Gancho(g), None, saida, mortos);
                    }
                }
                _ => {}
            }
        }
    }

    /// Entidade nova (clonada) que tem `Script`: ganha a própria instância.
    fn registrar_script(&mut self, cena: &Cena, id: u64) {
        let Some(comp) = cena.get(id).and_then(|e| e.componente("Script")) else {
            return;
        };
        let Some(idx) = comp
            .get("arquivo")
            .and_then(Value::as_str)
            .and_then(|c| self.indice.get(c))
        else {
            return;
        };
        self.instancias
            .insert(id, Instancia::nova(*idx, &self.scripts[*idx]));
    }

    /// Uma chamada de função do script, com a entidade como primeiro argumento; depois aplica os comandos.
    fn rodar(
        &mut self,
        cena: &mut Cena,
        id: u64,
        o_que: Rodar,
        extra: Option<luau::Arg>,
        saida: &mut SaidaScripts,
        mortos: &mut HashSet<u64>,
    ) {
        if mortos.contains(&id) {
            return;
        }
        let Some(inst) = self.instancias.get(&id) else {
            return;
        };
        let idx = inst.script;
        if !self.scripts[idx].ativo {
            return;
        }
        let da_cena = id >= ID_CENA;
        let ido = (!da_cena && cena.get(id).is_none())
            .then(|| self.ultimos.get(&id).cloned())
            .flatten();
        let vars = self
            .vars_foto
            .get_or_insert_with(|| match cena.var_todas() {
                Value::Object(m) => Rc::new(m),
                _ => Rc::default(),
            });
        let dados = Dados {
            id: if da_cena { 0 } else { id },
            nome: cena
                .get(id)
                .map(|e| e.nome.clone())
                .or_else(|| ido.as_ref().map(|i| i.0.clone()))
                .unwrap_or_default(),
            x: cena
                .numero(id, "Transform", "x")
                .or_else(|| ido.as_ref().map(|i| i.1))
                .unwrap_or(0.0),
            y: cena
                .numero(id, "Transform", "y")
                .or_else(|| ido.as_ref().map(|i| i.2))
                .unwrap_or(0.0),
            vx: cena.numero(id, "Velocity", "vx").unwrap_or(0.0),
            vy: cena.numero(id, "Velocity", "vy").unwrap_or(0.0),
            mudou_pos: false,
            mudou_vel: false,
            entrada: cena.entrada,
            acao: self.acao,
            rng: self.rng,
            tempo: self.tempo,
            vars: Rc::clone(vars),
            mem: inst.mem.clone(),
            comps: self
                .nomes_comp
                .iter()
                .filter_map(|n| {
                    cena.get(id)
                        .and_then(|e| e.componente(n))
                        .map(|c| (n.clone(), c))
                })
                .collect(),
            outros: Rc::clone(&self.outros),
            arvore: Rc::clone(&self.arvore),
            cmds: Vec::new(),
            abertas: Rc::clone(&self.abertas),
            tem_save: self.tem_save,
            mira: Rc::clone(&self.mira),
            peso: 0,
            novas: serde_json::Map::new(),
            morto: false,
            escritas: Rc::clone(&self.escritas),
            guardados: Rc::clone(&self.guardados),
            lembrados: Rc::clone(&self.lembrados),
            mapas: Rc::clone(&self.mapas),
            entrada_toda: Rc::clone(&self.entrada_antes),
            visto: Rc::clone(&self.visto),
        };
        let ent = match &o_que {
            Rodar::Continuar(t) => {
                let ent = t.parada.ent().clone();
                *ent.0.borrow_mut() = dados;
                ent
            }
            _ => Ent(Rc::new(RefCell::new(dados))),
        };
        let (funcao, de_interface, sobra) = match &o_que {
            Rodar::Funcao(f) => (*f, self.congelado, 0.0),
            Rodar::Gancho(_) => ("quando", self.congelado, 0.0),
            // O que passou do fim da espera desconta da próxima: `esperar(0.5)` num laço não atrasa.
            Rodar::Continuar(t) => ("quando", t.de_interface, t.falta.min(0.0)),
        };
        let comp = &self.scripts[idx];
        let r: Result<Option<(luau::Parada, f64)>, String> = match &comp.codigo {
            Codigo::Rhai(ast) => {
                let mut args: Vec<Dynamic> = vec![Dynamic::from(ent.clone())];
                match &extra {
                    Some(luau::Arg::Dt(dt)) => args.push(Dynamic::from(*dt)),
                    Some(luau::Arg::Outro(v)) => args.push(json_para_rhai(v, 0)),
                    None => {}
                }
                let opcoes = CallFnOptions::new().eval_ast(false);
                let mut escopo = Scope::new();
                self.engine
                    .call_fn_with_options::<Dynamic>(opcoes, &mut escopo, ast, funcao, args)
                    .map(|_| None)
                    .map_err(|e| e.to_string())
            }
            Codigo::Luau(c) => {
                let (ent, arg, foto) = (ent.clone(), extra.as_ref(), &self.foto);
                match o_que {
                    // Todo passo: não pode esperar (as esperas se empilhariam).
                    Rodar::Funcao("a_cada_passo") => {
                        c.chamar("a_cada_passo", ent, arg, foto).map(|()| None)
                    }
                    Rodar::Gancho(g) if comp.ganchos[g] == Gancho::Passo => {
                        c.chamar_gancho(g, ent, arg, foto).map(|()| None)
                    }
                    Rodar::Funcao(f) => c.iniciar(Err(f), ent, arg, foto),
                    Rodar::Gancho(g) => c.iniciar(Ok(g), ent, arg, foto),
                    Rodar::Continuar(t) => c.continuar(t.parada, t.passou, foto),
                }
                .map_err(|e| e.to_string())
            }
            Codigo::Desligado => return,
        };
        let parada = match r {
            Ok(p) => p,
            Err(e) => {
                let onde = if da_cena {
                    "cena".to_string()
                } else {
                    format!("entidade {id}")
                };
                let msg = format!("script {} ({funcao}, {onde}): {e}", comp.caminho);
                saida.erros.push(msg);
                // Um script quebrado é desligado: o jogo continua, sem repetir o mesmo erro a cada passo.
                self.scripts[idx].ativo = false;
                if matches!(self.scripts[idx].codigo, Codigo::Luau(_)) {
                    self.scripts[idx].codigo = Codigo::Desligado;
                }
                return;
            }
        };
        if let Some((parada, s)) = parada {
            if self.tarefas.iter().filter(|t| t.dono == id).count() >= MAX_ESPERAS {
                saida.erros.push(format!(
                    "script {}: mais de {MAX_ESPERAS} funções esperando ao mesmo tempo; a mais nova foi cancelada",
                    self.scripts[idx].caminho
                ));
            } else {
                let falta = if s > 0.0 { s + sobra } else { 0.0 };
                self.tarefas.push(Tarefa {
                    dono: id,
                    script: idx,
                    parada,
                    falta,
                    passou: 0.0,
                    de_interface,
                });
            }
        }
        let mut d = ent.0.borrow_mut();
        if d.mudou_pos && !da_cena && ido.is_none() {
            cena.mover_para(id, d.x, d.y);
        }
        if d.mudou_vel && !da_cena && ido.is_none() {
            cena.definir_numero(id, "Velocity", "vx", d.vx);
            cena.definir_numero(id, "Velocity", "vy", d.vy);
        }
        self.rng = d.rng;
        if let Some(i) = self.instancias.get_mut(&id) {
            i.mem = std::mem::take(&mut d.mem);
        }
        // As variáveis que os pedidos mudam entram na foto no fim; se não se sabe quais, lê-se tudo de novo.
        let mut foto = self.vars_foto.take();
        d.vars = Rc::default();
        let mut mudadas: Vec<String> = Vec::new();
        for c in &d.cmds {
            match c.nas_vars() {
                NasVars::Nada => {}
                NasVars::Uma(n) => mudadas.push(n),
                NasVars::Tudo => foto = None,
            }
        }
        let dono = id;
        for c in std::mem::take(&mut d.cmds) {
            let (id, c, da_cena) = match c {
                Cmd::Em(outro, _) if cena.get(outro).is_none() => continue,
                Cmd::Em(outro, c) => (outro, *c, false),
                c => (id, c, da_cena),
            };
            let sem_objeto = match &c {
                Cmd::Destruir => Some("destruir"),
                Cmd::Sprite(_) => Some("trocar_sprite"),
                Cmd::Tinta(_) => Some("tingir/piscar"),
                Cmd::Escrever(_) => Some("escrever"),
                Cmd::MudarCamada(_) => Some("mudar_camada"),
                Cmd::Campos(..) => Some("mudar_luz/mudar_brilho"),
                Cmd::Prop(None, p) if p.caminho.precisa_alvo() => Some("mudar o próprio objeto"),
                Cmd::Chamar { alvo, .. } if alvo == "eu" => Some("chamar \"eu\""),
                _ => None,
            };
            if ido.is_some() && id == dono && sem_objeto.is_some() {
                continue;
            }
            if let Some(o) = sem_objeto.filter(|_| da_cena) {
                saida.erros.push(format!(
                    "script {}: {o} não existe no script da cena (ele não é um objeto; diga qual é o alvo)",
                    self.scripts[idx].caminho
                ));
                continue;
            }
            match c {
                Cmd::Definir(nome, v) => {
                    if let Err(e) = cena.var_definir(&nome, &v) {
                        saida
                            .erros
                            .push(format!("script: definir \"{nome}\": {e:?}"));
                    }
                }
                Cmd::Somar(nome, n) => {
                    if let Err(e) = cena.var_somar(&nome, n) {
                        saida.erros.push(format!("script: somar \"{nome}\": {e:?}"));
                    }
                }
                Cmd::Emitir(nome) => saida.emitidos.push(nome),
                Cmd::Avisar(nome, v) => {
                    if self.avisos.len() < MAX_AVISOS {
                        self.avisos.push((nome, v));
                    } else {
                        saida
                            .erros
                            .push("script: avisos demais num só passo".into());
                    }
                }
                Cmd::Tempo(p) => saida.tempo.push(p),
                Cmd::Sprite(arq) => saida.sprites.push((id, arq)),
                Cmd::Tinta(p) => saida.tintas.push((id, p)),
                Cmd::Campos(comp, novos) => {
                    let mut m = match cena.get(id).and_then(|e| e.componente(comp)) {
                        Some(Value::Object(m)) => m,
                        _ => serde_json::Map::new(),
                    };
                    m.extend(novos);
                    let v = Value::Object(m);
                    let vale = if comp == crate::luz::COMPONENTE {
                        crate::luz::ler(&v, "mudar_luz").map(|_| ())
                    } else {
                        crate::brilho::ler(&v, "mudar_brilho", true).map(|_| ())
                    };
                    match vale {
                        Ok(()) => {
                            cena.anexar(id, comp, v);
                        }
                        Err(e) => saida.erros.push(format!("script: {e}")),
                    }
                }
                Cmd::Escurecer(quanto, dur) => {
                    if let Some(e) = cena.estado.as_object_mut() {
                        let l = e.entry("luz").or_insert_with(|| serde_json::json!({}));
                        if let Some(l) = l.as_object_mut() {
                            // Vindo de uma variável ou sem nada escrito, começa no valor de agora.
                            if !l.get("escuro").is_some_and(Value::is_number) {
                                l.insert("escuro".into(), serde_json::json!(0.0));
                            }
                            l.remove("ligada");
                        }
                    }
                    let p = serde_json::json!({"prop": "estado.luz.escuro", "para": quanto, "duracao": dur});
                    match crate::transicoes::ler(
                        p.as_object().unwrap_or(&serde_json::Map::new()),
                        "escurecer",
                    ) {
                        Ok(p) => saida.props.push((None, p)),
                        Err(e) => saida.erros.push(format!("script: {e}")),
                    }
                }
                Cmd::MudarCamada(n) => {
                    if !cena.definir_livre(id, "Camada", "nome", serde_json::json!(n)) {
                        cena.anexar(id, "Camada", serde_json::json!({ "nome": n }));
                    }
                }
                Cmd::Escrever(t) => {
                    // Mais que isso o player não desenha: corta em vez de sumir com o texto.
                    let t: String = t.chars().take(crate::texto_mapa::MAX_LETRAS).collect();
                    if !cena.definir_livre(id, "Texto", "texto", serde_json::json!(t)) {
                        cena.anexar(id, "Texto", serde_json::json!({ "texto": t }));
                    }
                }
                Cmd::Prop(alvo, p) => match alvo {
                    // Variável/estado não pertencem ao objeto: a transição segue mesmo se ele morrer.
                    _ if !p.caminho.precisa_alvo() => saida.props.push((None, *p)),
                    None => saida.props.push((Some(id), *p)),
                    Some(n) if n == "eu" => saida.props.push((Some(id), *p)),
                    Some(n) => {
                        for outro in cena.find_all(&n) {
                            saida.props.push((Some(outro), (*p).clone()));
                        }
                    }
                },
                Cmd::PropEm(alvo, p) => {
                    let dono = p.caminho.precisa_alvo().then_some(alvo);
                    saida.props.push((dono, *p));
                }
                Cmd::DestruirEm(alvo) => {
                    if cena.get(alvo).is_some() && mortos.insert(alvo) {
                        cena.destroy(alvo);
                        saida.destruiu = true;
                    }
                }
                Cmd::ChamarEm(alvo, comando, args) => {
                    saida.chamadas.push(crate::componentes::Chamada {
                        alvo,
                        origem: id,
                        comando,
                        args,
                    });
                }
                Cmd::Destruir => {
                    cena.destroy(id);
                    mortos.insert(id);
                    saida.destruiu = true;
                }
                Cmd::Parar => saida.parar = true,
                Cmd::Interface(p) => saida.interfaces.push(p),
                Cmd::Jogo(p) => saida.jogo.push(p),
                Cmd::Em(..) => {}
                Cmd::Lembrar(alvo) => {
                    let mut l = self.lembrados.borrow_mut();
                    if l.len() >= MAX_LEMBRADOS && !l.contains_key(&alvo) {
                        // Abre lugar tirando um que já não existe.
                        let morto = l.keys().copied().find(|i| cena.get(*i).is_none());
                        match morto {
                            Some(m) => {
                                l.remove(&m);
                            }
                            None => continue,
                        }
                    }
                    if let Some(e) = cena.get(alvo) {
                        l.insert(alvo, e.para_json());
                    }
                }
                Cmd::Pintar {
                    mapa,
                    celula,
                    itens,
                } => {
                    if let Err(e) = pintar(cena, &mapa, celula, &itens) {
                        saida.erros.push(e);
                    }
                }
                Cmd::Criar(novo) => {
                    self.nascer(cena, id, "criar", vec![*novo], None, None, saida);
                }
                Cmd::ClonarDe {
                    id: origem,
                    x,
                    y,
                    vel,
                } => {
                    if cena.get(origem).is_some() {
                        self.copiar(cena, id, origem, (x, y), vel, saida);
                    } else if let Some(v) = {
                        let l = self.lembrados.borrow();
                        l.get(&origem).cloned()
                    } {
                        self.nascer(cena, id, "clonar", vec![v], Some((x, y)), vel, saida);
                    } else {
                        saida.erros.push(
                            "script: clonar: o objeto já não existe e não foi guardado".into(),
                        );
                    }
                }
                Cmd::Particulas(nome, onde, ajuste) => {
                    let (x, y) = onde.unwrap_or_else(|| {
                        let n = |c| cena.numero(id, "Transform", c).unwrap_or(0.0);
                        (n("x"), n("y"))
                    });
                    saida
                        .jogo
                        .push(crate::pedidos::Pedido::Particulas(nome, x, y, ajuste));
                }
                Cmd::Animar(n) => {
                    if !crate::animacao_auto::forcar(cena, id, &n) && n != "auto" {
                        saida.erros.push(format!(
                            "script: animar: o objeto não tem a animação \"{n}\""
                        ));
                    }
                }
                Cmd::Ritmo(p) => crate::ritmo::aplicar(cena, id, p),
                Cmd::Camera(c) => match c.aplicar(cena) {
                    Ok(Some(p)) => saida.props.push((None, p)),
                    Ok(None) => {}
                    Err(e) => saida.erros.push(e),
                },
                Cmd::Chamar {
                    alvo,
                    comando,
                    args,
                } => {
                    let ids: Vec<u64> = if alvo == "eu" {
                        vec![id]
                    } else if let Some(tag) = alvo.strip_prefix('#') {
                        cena.ids()
                            .into_iter()
                            .filter(|i| {
                                cena.get(*i)
                                    .and_then(|e| e.componente("Etiquetas"))
                                    .and_then(|v| v.as_array().cloned())
                                    .is_some_and(|a| a.iter().any(|t| t.as_str() == Some(tag)))
                            })
                            .collect()
                    } else {
                        cena.find_all(&alvo)
                    };
                    for alvo in ids {
                        saida.chamadas.push(crate::componentes::Chamada {
                            alvo,
                            origem: id,
                            comando: comando.clone(),
                            args: args.clone(),
                        });
                    }
                }
                Cmd::Erro(msg) => saida.erros.push(format!("script: {msg}")),
                Cmd::Dados(nome, op) => match crate::dados::aplicar(cena, &nome, &op) {
                    Ok(()) => *self.foto.borrow_mut() = (foto_dados(cena), None, Rc::new(())),
                    Err(e) => saida.erros.push(format!("script: {e}")),
                },
                Cmd::Clonar { modelo, x, y, vel } => {
                    // O modelo vem antes: a segunda cópia não pode sair da primeira (já mexida e sem os filhos).
                    if let Some(l) = crate::nascer::modelo(&cena.estado, &modelo).cloned() {
                        self.nascer(cena, id, &modelo, l, Some((x, y)), vel, saida);
                    } else if let Some(origem) = cena.find(&modelo).map(|e| e.id) {
                        self.copiar(cena, id, origem, (x, y), vel, saida);
                    } else if let Some(v) = self.originais.get(&modelo).cloned() {
                        self.nascer(cena, id, &modelo, vec![v], Some((x, y)), vel, saida);
                    } else {
                        saida
                            .erros
                            .push(format!("script: clonar: não existe entidade \"{modelo}\""));
                    }
                }
            }
        }
        if let Some(mut f) = foto {
            for n in mudadas {
                if let Ok(v) = cena.var_ler(&n) {
                    Rc::make_mut(&mut f).insert(n, v);
                }
            }
            self.vars_foto = Some(f);
        }
    }

    /// Cabe mais um objeto? Senão, avisa.
    fn cabe(&self, cena: &Cena, o_que: &str, saida: &mut SaidaScripts) -> bool {
        let n = saida.criados.len() + saida.nascidos.len();
        let cabe = n < MAX_CRIADOS_PASSO && cena.len() < MAX_ENTIDADES;
        if !cabe {
            saida.erros.push(format!(
                "script: clonar \"{o_que}\" ignorado (limite de {MAX_CRIADOS_PASSO} por passo ou {MAX_ENTIDADES} entidades)"
            ));
        }
        cabe
    }

    fn copiar(
        &mut self,
        cena: &mut Cena,
        dono: u64,
        origem: u64,
        (x, y): (f64, f64),
        vel: Option<(f64, f64)>,
        saida: &mut SaidaScripts,
    ) {
        let nome = cena.get(origem).map(|e| e.nome.clone()).unwrap_or_default();
        if !self.cabe(cena, &nome, saida) {
            return;
        }
        match cena.clonar(origem, &serde_json::json!({"x": x, "y": y})) {
            Ok(novo) => {
                self.nasceu(cena, dono, novo, vel);
                saida.criados.push((novo, origem));
            }
            Err(e) => saida
                .erros
                .push(format!("script: clonar \"{nome}\": {e:?}")),
        }
    }

    /// Objetos sem original no mapa: modelo, descrição do script ou últimos dados.
    #[allow(clippy::too_many_arguments)]
    fn nascer(
        &mut self,
        cena: &mut Cena,
        dono: u64,
        nome: &str,
        lista: Vec<Value>,
        onde: Option<(f64, f64)>,
        vel: Option<(f64, f64)>,
        saida: &mut SaidaScripts,
    ) {
        if !self.cabe(cena, nome, saida) {
            return;
        }
        let (x, y) = onde.unwrap_or_else(|| {
            let t = &lista[0]["Transform"];
            (
                t["x"].as_f64().unwrap_or(0.0),
                t["y"].as_f64().unwrap_or(0.0),
            )
        });
        match crate::nascer::criar(cena, &lista, x, y) {
            Ok(ids) => {
                for id in ids.iter().skip(1) {
                    self.registrar_script(cena, *id);
                }
                self.nasceu(cena, dono, ids[0], vel);
                saida.nascidos.extend(ids);
            }
            Err(e) => saida.erros.push(format!("script: {nome}: {e}")),
        }
    }

    fn nasceu(&mut self, cena: &mut Cena, dono: u64, novo: u64, vel: Option<(f64, f64)>) {
        if let Some((vx, vy)) = vel {
            cena.definir_numero(novo, "Velocity", "vx", vx);
            cena.definir_numero(novo, "Velocity", "vy", vy);
        }
        self.registrar_script(cena, novo);
        self.guardados
            .borrow_mut()
            .insert(chave_da_copia(dono), novo);
    }
}

/// Muda tiles de um mapa. Os colisores são refeitos uma vez só, no começo do próximo passo.
fn pintar(
    cena: &mut Cena,
    mapa: &str,
    celula: bool,
    itens: &[(f64, f64, f64)],
) -> Result<(), String> {
    let id = cena
        .find(mapa)
        .map(|e| e.id)
        .filter(|id| cena.numero(*id, "Tiles", "tamanho").is_some())
        .ok_or_else(|| format!("script: pintar: não existe o mapa de tiles \"{mapa}\""))?;
    let n = |cena: &Cena, c, k| cena.numero(id, c, k).unwrap_or(0.0);
    let (ox, oy, lado) = (
        n(cena, "Transform", "x"),
        n(cena, "Transform", "y"),
        n(cena, "Tiles", "tamanho"),
    );
    cena.definir_livre(id, "Tiles", "gerado", Value::Bool(false));
    let mut erro = None;
    for (x, y, k) in itens {
        let (x, y) = if celula {
            (ox + (x.floor() - 0.5) * lado, oy + (y.floor() - 0.5) * lado)
        } else {
            (*x, *y)
        };
        if let Err(e) = cena.tile_definir(id, x, y, *k) {
            erro.get_or_insert(e.detalhe);
        }
    }
    erro.map_or(Ok(()), |e| Err(format!("script: pintar: {e}")))
}

/// Avisos que cabem num passo.
const MAX_AVISOS: usize = 1024;

/// O ponto está sobre o objeto ou sobre um filho dele (a copa também é a árvore)?
fn clicado(cena: &Cena, id: u64, x: f64, y: f64) -> bool {
    dentro(cena, id, x, y)
        || cena.ids().into_iter().any(|f| {
            let mut acima = crate::parentes::pai(cena, f);
            for _ in 0..8 {
                match acima {
                    Some(p) if p == id => return dentro(cena, f, x, y),
                    Some(p) => acima = crate::parentes::pai(cena, p),
                    None => break,
                }
            }
            false
        })
}

/// O ponto do mundo está sobre o objeto? Vale a hitbox ou, sem ela, o desenho; objetos pequenos ganham folga para o dedo.
fn dentro(cena: &Cena, id: u64, x: f64, y: f64) -> bool {
    let n = |c: &str, k: &str| cena.numero(id, c, k);
    let (Some(ox), Some(oy)) = (n("Transform", "x"), n("Transform", "y")) else {
        return false;
    };
    let (w, h) = if let Some(r) = n("Body", "raio") {
        (2.0 * r, 2.0 * r)
    } else {
        ["Body", "Sprite", "Retangulo"]
            .iter()
            .find_map(|c| n(c, "w").zip(n(c, "h")))
            .unwrap_or((0.0, 0.0))
    };
    (x - ox).abs() <= (w / 2.0).max(16.0) && (y - oy).abs() <= (h / 2.0).max(16.0)
}

/// `{id, nome, etiquetas, x, y, largura, altura}` da outra entidade de uma colisão, ou `None` se ela já não existe.
/// Os dados de `info_do_outro` são de alguém com este nome ou etiqueta? Vazio = qualquer um.
fn eh(o: &Value, quem: &str) -> bool {
    quem.is_empty()
        || o["nome"] == quem
        || o["etiquetas"]
            .as_array()
            .is_some_and(|l| l.iter().any(|e| e == quem))
}

/// Cada elemento da interface pelo id, sem os filhos.
fn elementos_da_ui(estado: &Value) -> HashMap<String, Value> {
    fn ver(l: &Value, r: &mut HashMap<String, Value>) {
        for e in l.as_array().into_iter().flatten() {
            if let (Some(id), Some(m)) = (e.get("id").and_then(Value::as_str), e.as_object()) {
                let sem_filhos = m
                    .iter()
                    .filter(|(k, _)| *k != "filhos")
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                r.entry(id.to_string()).or_insert(Value::Object(sem_filhos));
            }
            ver(&e["filhos"], r);
        }
    }
    let mut r = HashMap::new();
    ver(&estado["interface"], &mut r);
    for i in estado["interfaces"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        ver(&i["elementos"], &mut r);
    }
    r
}

fn info_do_outro(cena: &Cena, outro: u64) -> Option<Value> {
    let ent = cena.get(outro)?;
    let etiquetas: Vec<Value> = ent
        .componente("Etiquetas")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(Value::is_string)
        .collect();
    // Posição e tamanho da outra entidade (centro, largura e altura): dá para saber se ela está acima ou abaixo.
    let num = |comp: &str, campo: &str| ent.componente(comp).and_then(|c| c.get(campo)?.as_f64());
    let (w, h) = match (num("Body", "w"), num("Body", "h"), num("Body", "raio")) {
        (Some(w), Some(h), _) => (w, h),
        (_, _, Some(r)) => (2.0 * r, 2.0 * r),
        _ => (0.0, 0.0),
    };
    // Os decimais continuam decimais no script (`10.0`, não `10`).
    Some(serde_json::json!({
        "id": outro as i64,
        "nome": ent.nome.clone(),
        "etiquetas": etiquetas,
        "x": num("Transform", "x").unwrap_or(0.0),
        "y": num("Transform", "y").unwrap_or(0.0),
        "largura": w,
        "altura": h,
    }))
}

fn teclas_no_texto(t: &str) -> Vec<String> {
    t.split(":tecla(")
        .skip(1)
        .filter_map(|r| {
            let r = r.trim_start();
            let aspa = r.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (n, _) = r[1..].split_once(aspa)?;
            (n.len() <= 30).then(|| eventos::tecla(n))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::pacote;
    use serde_json::json;

    fn cena() -> Cena {
        cena_com_script("scripts/a.rhai")
    }

    fn cena_com_script(arquivo: &str) -> Cena {
        let texto = json!({
            "formato": 1,
            "estado": {"vars": {"pontos": 0, "fim": false, "ox": 0, "oy": 0, "ol": 0, "oa": 0}},
            "entidades": [
                {"id": 1, "nome": "a", "Transform": {"x": 10, "y": 20}, "Velocity": {"vx": 0, "vy": 0},
                 "Retangulo": {"w": 4, "h": 4, "cor": [1, 2, 3]}, "Script": {"arquivo": arquivo}},
                {"id": 2, "nome": "b", "Etiquetas": ["moeda"], "Transform": {"x": 0, "y": 0},
                 "Retangulo": {"w": 4, "h": 4, "cor": [1, 2, 3]}}
            ]
        })
        .to_string();
        pacote::carregar_texto(&texto).expect("cena").cena
    }

    fn scripts(src: &str, cena: &Cena) -> Scripts {
        Scripts::novo(&[("scripts/a.rhai".to_string(), src.to_string())], cena).expect("script")
    }

    #[test]
    fn a_cada_passo_move_a_entidade_e_aceita_inteiro_com_decimal() {
        let mut c = cena();
        let mut s = scripts("fn a_cada_passo(e, dt) { e.x += 10 * dt; e.vy = 5; }", &c);
        let saida = s.passo(&mut c, 0.5, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert!((c.numero(1, "Transform", "x").unwrap() - 15.0).abs() < 1e-9);
        assert_eq!(c.numero(1, "Velocity", "vy"), Some(5.0));
    }

    #[test]
    fn variaveis_som_e_destruir() {
        let mut c = cena();
        let mut s = scripts(
            r#"fn ao_iniciar(e) { e.definir("fim", false); }
               fn a_cada_passo(e, dt) {
                   e.somar("pontos", 2);
                   e.emitir("moeda");
                   if e.ler("pontos") >= 2 { e.destruir(); e.parar(); }
               }"#,
            &c,
        );
        let s1 = s.passo(&mut c, 0.1, &[], false);
        assert!(s1.erros.is_empty(), "{:?}", s1.erros);
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(2.0));
        assert_eq!(s1.emitidos, vec!["moeda".to_string()]);
        assert!(
            !s1.destruiu && !s1.parar,
            "ler vê o valor de antes do passo"
        );
        let s2 = s.passo(&mut c, 0.1, &[], false);
        assert!(s2.destruiu && s2.parar);
        c.flush();
        assert!(c.get(1).is_none());
        // Entidade morta: o script não roda mais e não dá erro.
        let s3 = s.passo(&mut c, 0.1, &[], false);
        assert!(s3.erros.is_empty() && !s3.destruiu);
    }

    #[test]
    fn math_funciona_dentro_de_funcoes_com_semente_e_ruido() {
        let mut c = cena();
        let src = r#"
            fn a_cada_passo(e, dt) {
                math.randomSeed(42);
                let a = math.random(); let b = math.random(10, 20);
                math.randomSeed(42);
                let a2 = math.random(); let b2 = math.random(10, 20);
                e.x = if a == a2 && b == b2 && b >= 10.0 && b < 20.0 { 1.0 } else { -1.0 };
                let r = math.noise(3.7, 1.2);
                e.y = if r >= 0.0 && r <= 1.0 && r == math.noise(3.7, 1.2) { 1.0 } else { -1.0 };
                e.vx = math.clamp(15, 0, 10) + math.lerp(0, 10, 0.5) + math.floor(2.7) + math.dist(0, 0, 3, 4);
                e.vy = math.random(5) * 0.0 + math.noise(2.5) * 0.0 + math.pi;
            }"#;
        let mut s = scripts(src, &c);
        let saida = s.passo(&mut c, 0.1, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(c.numero(1, "Transform", "x"), Some(1.0));
        assert_eq!(c.numero(1, "Transform", "y"), Some(1.0));
        assert_eq!(c.numero(1, "Velocity", "vx"), Some(10.0 + 5.0 + 2.0 + 5.0));
        assert!((c.numero(1, "Velocity", "vy").unwrap() - std::f64::consts::PI).abs() < 1e-9);
    }

    #[test]
    fn apelidos_em_ingles_fazem_o_mesmo_que_os_nomes_em_portugues() {
        let mut c = cena();
        let mut s = scripts(
            r#"fn a_cada_passo(e, dt) {
                   e.add("pontos", 3);
                   e.set("fim", true);
                   e.emit("som");
                   e.save("k", 7);
                   e.vx = e.load("k") + e.time * 0.0;
                   e.stop();
                   e.destroy();
               }"#,
            &c,
        );
        let saida = s.passo(&mut c, 0.1, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(3.0));
        assert_eq!(c.var_ler("fim").unwrap().as_bool(), Some(true));
        assert_eq!(saida.emitidos, vec!["som".to_string()]);
        assert!(saida.parar && saida.destruiu);
        assert_eq!(c.numero(1, "Velocity", "vx"), Some(7.0));
    }

    #[test]
    fn variavel_math_do_proprio_script_vence() {
        let mut c = cena();
        let mut s = scripts(
            "fn a_cada_passo(e, dt) { let math = 5; e.x = math + 1; }",
            &c,
        );
        let saida = s.passo(&mut c, 0.1, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(c.numero(1, "Transform", "x"), Some(6.0));
    }

    #[test]
    fn funcao_do_proprio_script_vence_o_apelido_em_ingles() {
        let mut c = cena();
        let mut s = scripts(
            "fn add(n, v) { this.somar(n, v * 10); } fn a_cada_passo(e, dt) { e.add(\"pontos\", 2); }",
            &c,
        );
        let saida = s.passo(&mut c, 0.1, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(20.0));
    }

    #[test]
    fn scripts_leem_e_escrevem_listas_e_tabelas() {
        let mut c = cena();
        c.estado["dados"] =
            json!({"placar": [10, 20], "loja": {"pocao": 5, "nome": "Zé"}, "vazio": []});
        c.estado["vars"]["placar_tamanho"] = json!(2);
        let src = r#"
            fn a_cada_passo(e, dt) {
                e.x = dados.placar[1] + dados.loja.pocao;
                e.y = dados.placar.len();
                e.vx = data.loja.pocao * 2;
                e.dados_empurrar("placar", 30);
                e.dados_somar("loja", "pocao", 1);
                e.dados_definir("loja", "ouro", 9);
                e.dados_remover("placar", 0);
            }"#;
        let mut s = scripts(src, &c);
        let saida = s.passo(&mut c, 0.1, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(c.numero(1, "Transform", "x"), Some(25.0));
        assert_eq!(c.numero(1, "Transform", "y"), Some(2.0));
        assert_eq!(c.numero(1, "Velocity", "vx"), Some(10.0));
        assert_eq!(c.estado["dados"]["placar"], json!([20, 30]));
        assert_eq!(c.estado["dados"]["loja"]["pocao"].as_f64(), Some(6.0));
        assert_eq!(c.estado["dados"]["loja"]["ouro"], json!(9));
        assert_eq!(c.var_ler("placar_tamanho").unwrap().as_f64(), Some(2.0));
        // No passo seguinte o script enxerga o que foi escrito.
        let mut s2 = scripts(
            "fn a_cada_passo(e, dt) { e.x = dados.placar[0] + dados.loja.ouro; }",
            &c,
        );
        s2.passo(&mut c, 0.1, &[], false);
        assert_eq!(c.numero(1, "Transform", "x"), Some(29.0));
    }

    #[test]
    fn escrita_invalida_nos_dados_vira_erro_sem_derrubar_o_jogo() {
        let mut c = cena();
        c.estado["dados"] = json!({"placar": []});
        let mut s = scripts(
            "fn a_cada_passo(e, dt) { e.dados_remover(\"placar\", 5); e.dados_limpar(\"nada\"); }",
            &c,
        );
        let saida = s.passo(&mut c, 0.1, &[], false);
        assert_eq!(saida.erros.len(), 2, "{:?}", saida.erros);
        assert!(saida.erros[0].contains("posição 5"));
    }

    #[test]
    fn ao_colidir_recebe_o_outro_com_etiquetas() {
        let mut c = cena();
        let mut s = scripts(
            r#"fn ao_colidir(e, outro) {
                   if outro.etiquetas.contains("moeda") { e.somar("pontos", 1); }
               }"#,
            &c,
        );
        let ev = vec![("gatilho".to_string(), json!({"para": 1, "outro": 2}))];
        let saida = s.passo(&mut c, 0.1, &ev, false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(1.0));
    }

    #[test]
    fn ao_colidir_recebe_posicao_e_tamanho_do_outro() {
        let mut c = cena();
        let mut s = scripts(
            r#"fn ao_colidir(e, outro) {
                   e.definir("ox", outro.x);
                   e.definir("oy", outro.y);
                   e.definir("ol", outro.largura);
                   e.definir("oa", outro.altura);
               }"#,
            &c,
        );
        let o = c.get(2).unwrap();
        let (x, y) = (
            o.componente("Transform").unwrap()["x"].as_f64().unwrap(),
            o.componente("Transform").unwrap()["y"].as_f64().unwrap(),
        );
        let ev = vec![("gatilho".to_string(), json!({"para": 1, "outro": 2}))];
        let saida = s.passo(&mut c, 0.1, &ev, false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(c.var_ler("ox").unwrap().as_f64(), Some(x));
        assert_eq!(c.var_ler("oy").unwrap().as_f64(), Some(y));
        assert!(c.var_ler("ol").unwrap().as_f64().is_some());
        assert!(c.var_ler("oa").unwrap().as_f64().is_some());
    }

    #[test]
    fn memoria_da_entidade_persiste_entre_passos() {
        let mut c = cena();
        let mut s = scripts(
            r#"fn a_cada_passo(e, dt) {
                   let n = e.obter("n");
                   if type_of(n) == "()" { n = 0; }
                   e.salvar("n", n + 1);
                   e.definir("pontos", n + 1);
               }"#,
            &c,
        );
        for _ in 0..3 {
            let saida = s.passo(&mut c, 0.1, &[], false);
            assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        }
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(3.0));
    }

    #[test]
    fn laco_infinito_vira_erro_e_desliga_so_esse_script() {
        let mut c = cena();
        let mut s = scripts("fn a_cada_passo(e, dt) { loop { } }", &c);
        let s1 = s.passo(&mut c, 0.1, &[], false);
        assert_eq!(s1.erros.len(), 1, "{:?}", s1.erros);
        assert!(s1.erros[0].contains("scripts/a.rhai"), "{:?}", s1.erros);
        let s2 = s.passo(&mut c, 0.1, &[], false);
        assert!(s2.erros.is_empty(), "script desligado não repete o erro");
    }

    #[test]
    fn eval_fica_desligado() {
        let c = cena();
        let src = r#"fn a_cada_passo(e, dt) { eval("1 + 1"); }"#;
        // Com `eval` desligado ele vira nome comum: falha ao compilar ou ao rodar, nunca executa texto.
        match Scripts::novo(&[("scripts/a.rhai".to_string(), src.to_string())], &c) {
            Err(_) => {}
            Ok(mut s) => {
                let mut c = cena();
                assert_eq!(s.passo(&mut c, 0.1, &[], false).erros.len(), 1);
            }
        }
    }

    #[test]
    fn erro_de_sintaxe_cita_o_arquivo() {
        let c = cena();
        let Err(e) = Scripts::novo(&[("scripts/a.rhai".to_string(), "fn ( {".to_string())], &c)
        else {
            panic!("devia falhar");
        };
        assert!(e.contains("scripts/a.rhai"), "{e}");
    }

    #[test]
    fn script_que_o_pacote_nao_trouxe_e_recusado() {
        let c = cena();
        let Err(e) = Scripts::novo(&[], &c) else {
            panic!("devia falhar");
        };
        assert!(e.contains("scripts/a.rhai"), "{e}");
    }

    fn cena_tipada(
        tipo: &str,
        extra_estado: serde_json::Value,
        jogador: serde_json::Value,
    ) -> Cena {
        let mut estado = json!({"tipo": tipo});
        if let (Some(m), Some(x)) = (estado.as_object_mut(), extra_estado.as_object()) {
            m.extend(x.clone());
        }
        let mut ent = json!({"id": 1, "nome": "jogador", "Transform": {"x": 0, "y": 0},
            "Velocity": {"vx": 0, "vy": 0}, "Retangulo": {"w": 4, "h": 4, "cor": [1, 2, 3]}});
        if let (Some(m), Some(x)) = (ent.as_object_mut(), jogador.as_object()) {
            m.extend(x.clone());
        }
        let texto = json!({"formato": 1, "estado": estado, "entidades": [ent]}).to_string();
        pacote::carregar_texto(&texto).expect("cena").cena
    }

    fn andar(cena: &mut Cena, entrada: (f64, f64), passos: usize) {
        let mut s = Scripts::novo(&[], cena).expect("scripts");
        for _ in 0..passos {
            cena.entrada = entrada;
            s.passo(cena, 1.0 / 60.0, &[], false);
        }
    }

    #[test]
    fn tipo_define_gravidade_padrao_sem_sobrescrever_a_do_dev() {
        let c = cena_tipada("plataforma", json!({}), json!({}));
        assert_eq!(c.estado["gravidade"]["y"], json!(1400.0));
        let c = cena_tipada("rpg", json!({}), json!({}));
        assert_eq!(c.estado["gravidade"]["y"], json!(0.0));
        let c = cena_tipada("rpg", json!({"gravidade": {"x": 0, "y": 50}}), json!({}));
        assert_eq!(c.estado["gravidade"]["y"], json!(50));
        assert!(pacote::carregar_texto(
            &json!({"formato": 1, "estado": {"tipo": "xadrez"}, "entidades": []}).to_string()
        )
        .is_err_and(|e| e.contains("tipo")));
    }

    #[test]
    fn rpg_anda_nas_quatro_direcoes_e_a_diagonal_nao_e_mais_rapida() {
        let mut c = cena_tipada("rpg", json!({}), json!({}));
        andar(&mut c, (1.0, 1.0), 60);
        let e = c.get(1).unwrap();
        let v = |k: &str| e.componente("Velocity").unwrap()[k].as_f64().unwrap();
        assert!((v("vx") - v("vy")).abs() < 1e-6 && v("vx") > 100.0);
        assert!(
            (v("vx").hypot(v("vy")) - 160.0).abs() < 1e-3,
            "{}",
            v("vx").hypot(v("vy"))
        );
    }

    #[test]
    fn plataforma_pula_so_com_chao_e_script_proprio_ou_desligar_vencem_o_nativo() {
        // Sem chão (nenhuma colisão registrada), apertar a ação não pula.
        let mut c = cena_tipada("plataforma", json!({}), json!({}));
        let mut s = Scripts::novo(&[], &c).unwrap();
        for _ in 0..5 {
            c.entrada = (1.0, 0.0);
            s.passo(&mut c, 1.0 / 60.0, &[], true);
        }
        let v = c.get(1).unwrap().componente("Velocity").unwrap();
        assert!(v["vx"].as_f64().unwrap() > 0.0, "anda");
        assert!(v["vy"].as_f64().unwrap() >= 0.0, "não pula no ar");
        // `movimento_nativo: false` não liga nada.
        let mut c = cena_tipada("rpg", json!({"movimento_nativo": false}), json!({}));
        andar(&mut c, (1.0, 0.0), 10);
        assert_eq!(
            c.get(1).unwrap().componente("Velocity").unwrap()["vx"],
            json!(0.0)
        );
    }

    #[test]
    fn script_le_atributo_e_chama_comando_em_si_e_por_nome_e_etiqueta() {
        let texto = json!({"formato": 1,
            "estado": {"componentes": {"vida": {"atributos": {"atual": 10},
                "comandos": {"dano": {"parametros": ["valor"],
                    "fazer": [{"somar": {"atributo": "atual", "valor": "-$valor"}}]}}}},
                "vars": {"lido": 0, "lido_b": 0, "lido_nada": false}},
            "entidades": [
                {"id": 1, "nome": "a", "Transform": {"x": 0, "y": 0}, "Script": {"arquivo": "scripts/a.rhai"}, "vida": {"atual": 7}},
                {"id": 2, "nome": "b", "Etiquetas": ["inimigo"], "Transform": {"x": 0, "y": 0}, "vida": {}},
                {"id": 3, "nome": "c", "Etiquetas": ["inimigo"], "Transform": {"x": 0, "y": 0}, "vida": {}}]})
        .to_string();
        let mut c = pacote::carregar_texto(&texto).expect("cena").cena;
        let mut s = scripts(
            r##"fn a_cada_passo(e, dt) {
                   e.definir("lido", e.atributo("vida", "atual"));
                   e.chamar("eu", "vida.dano", #{valor: 1});
                   e.chamar("#inimigo", "vida.dano", #{valor: 2});
                   e.chamar("b", "vida.dano", #{valor: 3});
                   e.definir("lido_b", e.atributo_de("b", "vida", "atual"));
                   e.definir("lido_nada", e.atributo_de("zzz", "vida", "atual") == ());
               }"##,
            &c,
        );
        let saida = s.passo(&mut c, 1.0 / 60.0, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        let alvos: Vec<(u64, f64)> = saida
            .chamadas
            .iter()
            .map(|x| (x.alvo, x.args["valor"].as_f64().unwrap()))
            .collect();
        assert_eq!(alvos, vec![(1, 1.0), (2, 2.0), (3, 2.0), (2, 3.0)]);
        assert_eq!(c.var_todas()["lido"], json!(7.0));
        assert_eq!(
            c.var_todas()["lido_b"],
            json!(10.0),
            "atributo de outro objeto"
        );
        assert_eq!(
            c.var_todas()["lido_nada"],
            json!(true),
            "objeto que não existe dá ()"
        );
        assert_eq!(saida.chamadas[0].comando, "vida.dano");
    }

    #[test]
    fn script_pede_camera_lenta_e_hit_stop_com_os_mesmos_limites_das_regras() {
        use crate::tempo::Pedido;
        let mut c = cena();
        let mut s = scripts(
            r##"fn a_cada_passo(e, dt) {
                   e.velocidade(0.5, 2);
                   e.velocidade(1);
                   e.hit_stop(0.05);
                   e.speed(0.25, 1.5);
                   e.velocidade(9, 1);
                   e.hit_stop(5);
                   e.velocidade(0);
               }"##,
            &c,
        );
        let saida = s.passo(&mut c, 1.0 / 60.0, &[], false);
        assert_eq!(
            saida.tempo,
            vec![
                Pedido::Velocidade {
                    valor: 0.5,
                    duracao: Some(2.0)
                },
                Pedido::Velocidade {
                    valor: 1.0,
                    duracao: None
                },
                Pedido::HitStop(0.05),
                Pedido::Velocidade {
                    valor: 0.25,
                    duracao: Some(1.5)
                },
            ]
        );
        assert_eq!(saida.erros.len(), 3, "{:?}", saida.erros);
        assert!(saida.erros[0].contains("entre 0 e"));
        assert!(saida.erros[1].contains("hit_stop.duracao"));
        assert!(saida.erros[2].contains("duracao"));
    }

    #[test]
    fn script_pede_troca_de_sprite_do_proprio_objeto() {
        let mut c = cena();
        let mut s = scripts(
            r##"fn a_cada_passo(e, dt) {
                   e.trocar_sprite("props/pedra.png");
                   e.set_sprite("props/arbusto.png");
               }"##,
            &c,
        );
        let saida = s.passo(&mut c, 1.0 / 60.0, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        let nomes: Vec<&str> = saida.sprites.iter().map(|(_, a)| a.as_str()).collect();
        assert_eq!(nomes, vec!["props/pedra.png", "props/arbusto.png"]);
        assert!(saida
            .sprites
            .iter()
            .all(|(id, _)| *id == saida.sprites[0].0));
    }

    #[test]
    fn script_tinge_e_pisca_o_proprio_objeto() {
        let mut c = cena();
        let mut s = scripts(
            r##"fn a_cada_passo(e, dt) { e.tingir(255, 80, 300, 0.5); e.piscar(1.0); }"##,
            &c,
        );
        let saida = s.passo(&mut c, 1.0 / 60.0, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(saida.tintas.len(), 2);
        assert_eq!(
            saida.tintas[0].1,
            crate::tintas::Pedido::Tingir {
                cor: crate::render::Cor(255, 80, 255),
                duracao: 0.5
            }
        );
        assert!(
            matches!(saida.tintas[1].1, crate::tintas::Pedido::Piscar { duracao, .. } if duracao == 1.0)
        );
    }

    #[test]
    fn script_interpola_propriedades_do_proprio_objeto_e_de_outros() {
        let mut c = cena();
        let mut s = scripts(
            r##"fn a_cada_passo(e, dt) {
                e.interpolar("Sprite.alfa", 0.0, 0.5);
                e.interpolar("Sprite.cor", [255, 0, 0], 0.3, #{vai_e_volta: true, curva: "quica"});
                e.interpolar("pontos", 10, 1.0, #{ao_terminar: "fim"});
            }"##,
            &c,
        );
        let saida = s.passo(&mut c, 1.0 / 60.0, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert_eq!(saida.props.len(), 3);
        let eu = saida.props[0].0;
        assert!(eu.is_some());
        assert_eq!(saida.props[1].0, eu);
        assert!(saida.props[1].1.vai_e_volta);
        assert_eq!(saida.props[2].1.ao_terminar.as_deref(), Some("fim"));
    }

    #[test]
    fn script_com_interpolar_invalido_da_erro_claro() {
        let mut c = cena();
        let mut s = scripts(
            r##"fn a_cada_passo(e, dt) { e.interpolar("Sprite.alfa", 0.0, 0.5, #{curva: "pulo"}); }"##,
            &c,
        );
        let saida = s.passo(&mut c, 1.0 / 60.0, &[], false);
        assert!(saida.props.is_empty());
        assert!(
            saida.erros.iter().any(|e| e.contains("curva")),
            "{:?}",
            saida.erros
        );
    }

    #[test]
    fn script_acha_pai_e_filhos() {
        let mut c = Cena::nova();
        c.estado = serde_json::json!({"vars": {"n": 0, "nome": "", "vida": 0}});
        let pai = c
            .create(
                &serde_json::json!({"nome": "arvore", "Transform": {"x": 5, "y": 0},
                "Script": {"arquivo": "a.rhai"}}),
            )
            .unwrap();
        for n in ["copa", "tronco"] {
            c.create(
                &serde_json::json!({"nome": n, "Transform": {"x": 0, "y": 0},
                "Pai": {"id": pai}, "madeira": {"vida": 7}}),
            )
            .unwrap();
        }
        let fonte = r#"fn a_cada_passo(e, dt) {
            e.definir("n", e.filhos().len);
            e.definir("nome", e.filho(1).pai().filho("copa").nome + e.filho(1).nome);
            e.definir("vida", e.child("copa").attr("madeira", "vida"));
            if e.pai() == () && e.filho("nada") == () && e.filho(9) == () {
                e.filho("tronco").destruir();
            }
        }"#;
        let mut s = Scripts::novo(&[("a.rhai".into(), fonte.into())], &c).unwrap();
        let saida = s.passo(&mut c, 1.0 / 60.0, &[], false);
        assert!(saida.erros.is_empty(), "{:?}", saida.erros);
        assert!(saida.destruiu);
        assert_eq!(c.var_ler("n").unwrap().as_f64(), Some(2.0));
        assert_eq!(c.var_ler("nome").unwrap(), serde_json::json!("copatronco"));
        assert_eq!(c.var_ler("vida").unwrap().as_f64(), Some(7.0));
        c.flush();
        assert!(c.find("tronco").is_none());
    }

    #[test]
    fn scripts_pedem_interfaces_em_rhai_e_luau() {
        use crate::interfaces::{Acao, Efeito, Pedido};
        let rhai = r#"fn a_cada_passo(e, dt) {
            if e.interface_aberta("loja") && e.is_interface_open("loja") { e.x = 7; }
            e.abrir_interface("loja");
            e.fechar_interface("mapa", "zoom");
            e.trocar_interface("loja", "fade", 1);
            e.open_interface("a"); e.close_interface("b"); e.switch_interface("c", "seco", 0.5);
            e.abrir_interface("loja", "girar");
        }"#;
        let luau = r#"function a_cada_passo(e, dt)
            if e:interface_aberta("loja") and e:is_interface_open("loja") then e.x = 7 end
            e:abrir_interface("loja")
            e:fechar_interface("mapa", "zoom")
            e:trocar_interface("loja", "fade", 1)
            e:open_interface("a") e:close_interface("b") e:switch_interface("c", "seco", 0.5)
            e:abrir_interface("loja", "girar")
        end"#;
        for (arquivo, src) in [("scripts/a.rhai", rhai), ("scripts/a.luau", luau)] {
            let mut c = cena_com_script(arquivo);
            let mut s = Scripts::novo(&[(arquivo.to_string(), src.to_string())], &c).unwrap();
            s.definir_interfaces_abertas(HashSet::from(["loja".to_string()]));
            let saida = s.passo(&mut c, 1.0 / 60.0, &[], false);
            let p = |acao, nome: &str, efeito, duracao| Pedido {
                acao,
                nome: nome.to_string(),
                efeito,
                duracao,
            };
            assert_eq!(
                saida.interfaces,
                vec![
                    p(Acao::Abrir, "loja", None, None),
                    p(Acao::Fechar, "mapa", Some(Efeito::Zoom), None),
                    p(Acao::Trocar, "loja", Some(Efeito::Fade), Some(1.0)),
                    p(Acao::Abrir, "a", None, None),
                    p(Acao::Fechar, "b", None, None),
                    p(Acao::Trocar, "c", Some(Efeito::Seco), Some(0.5)),
                ],
                "{arquivo}"
            );
            assert_eq!(saida.erros.len(), 1, "{arquivo}: {:?}", saida.erros);
            assert_eq!(c.numero(1, "Transform", "x"), Some(7.0), "{arquivo}");
        }
    }
}
