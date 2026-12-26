//! Regras declarativas do jogo (`estado.regras`) e consumo dos eventos de colisão (PRs 2 e 3 do Jogo v1). Sem SDL.
//!
//! ```json
//! { "quando": {"evento":"gatilho|colisao", "a":{"etiqueta":"jogador"}, "b":{"etiqueta":"moeda"}},
//!   "fazer": [ {"somar":{"variavel":"pontos","valor":1}}, {"definir":{"variavel":"x","valor":0}},
//!              {"destruir":{"alvo":"a|b"}}, {"emitir":{"nome":"moeda"}} ] }
//! ```
//! - `a`/`b` de gatilho e colisão aceitam `{"etiqueta":"x"}`, `{"equipe":"herois"}` (componente `basico`; `""` = sem
//!   equipe), os dois juntos, ou `{}` (qualquer objeto).
//! - Alvos só por `Etiquetas` (nunca por nome ou id). A ordem de `a`/`b` não importa: o par que bateu com as
//!   etiquetas é ligado a `a` e `b`.
//! - Cada par de entidades dispara cada regra no máximo uma vez por passo (colisão sólida avisa os dois lados).
//! - `se` (opcional, também no HUD): lista de condições `{"variavel","op","valor"}` (`==  !=  <  <=  >  >=`); todas precisam valer
//!   no instante em que a regra dispara (regras e ações anteriores já mudaram as variáveis). Sem `se`, sempre vale.
//! - Ações rodam na ordem do array. Entidade destruída por uma regra não dispara regras em eventos seguintes do mesmo lote
//!   (várias regras do MESMO evento ainda a enxergam: ela só some no `flush`).
//! - `{"abrir_interface":{"nome":"loja"}}`, `fechar_interface` e `trocar_interface` (ver `interfaces`; `efeito` e
//!   `duracao` opcionais).
//! - `{"pausar":{}}` abre o menu de pausa (ex.: regra `ui` de um botão `btn_pausa` da interface).
//! - `{"dialogo":{"nome":"velho"}}` abre um diálogo de `estado.dialogos` (ver `dialogo`).
//! - `{"parar":{}}` congela a simulação (fim de partida): o player continua desenhando e espera reiniciar (R ou toque).
//! - `{"ir_para":{"cena":"fase2"}}` troca de cena (nome em `estado.cenas`) e `{"salvar":{}}` grava o progresso
//!   (ver `progresso`). Depois de `ir_para` ou `parar` o resto do lote não vale mais.
//! - `emitir` só devolve o nome (o áudio do PR 7 vai consumir); `somar`/`definir` usam as variáveis de `estado.vars`.
//! - Variáveis e tipos são conferidos na carga: erro de regra para o carregamento com mensagem clara.
use runtime_core::Cena;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const MAX_ETIQUETA: usize = 30;
const MAX_ACOES: usize = 32;
const MAX_NOME_EVENTO: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gatilho {
    Gatilho,
    Colisao,
    /// Evento da interface (`{"evento":"ui","nome":"id","tipo":"clicou|entrou|saiu"}`).
    Ui,
    /// Gatilho de um componente (`{"evento":"componente","nome":"vida.morreu"}`); `a` = o objeto.
    Componente,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alvo {
    A,
    B,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Igual,
    Diferente,
    Menor,
    MenorIgual,
    Maior,
    MaiorIgual,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Condicao {
    pub variavel: String,
    pub op: Op,
    pub valor: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Acao {
    /// Pausa a lista de ações por N segundos do jogo (ver `Sequencias`).
    Esperar(f64),
    /// `destruir` um parente de `a`/`b` (ver `parentes`).
    DestruirParentes(String),
    Parar,
    /// Abre o menu de pausa (como o botão de pausa do menu, mas por um elemento qualquer da interface).
    Pausar,
    /// `dar_item`/`tirar_item`: soma `delta` à variável do item, presa entre 0 e `max`.
    Item {
        variavel: String,
        delta: f64,
        max: f64,
    },
    /// `quest`: muda `quest_<id>` para `para` (com `de`, só se o estado atual for esse).
    QuestEstado {
        variavel: String,
        de: Option<f64>,
        para: f64,
    },
    /// `dados`: muda uma lista ou tabela de `estado.dados` (ver `dados`).
    Dados {
        nome: String,
        op: crate::dados::Op,
    },
    /// Abre um diálogo de `estado.dialogos` (ver `dialogo`).
    Dialogo(String),
    /// Câmera lenta / aceleração (ver `tempo`).
    Tempo(crate::tempo::Pedido),
    /// Tinge ou faz piscar o desenho de um objeto (ver `tintas`).
    Tintar {
        alvo: AlvoChamada,
        pedido: crate::tintas::Pedido,
    },
    /// Muda uma propriedade aos poucos ou de uma vez (ver `transicoes`).
    Interpolar {
        alvo: Option<AlvoChamada>,
        pedido: Box<crate::transicoes::Pedido>,
    },
    /// Toca uma animação por cima do `auto` (ver `animacao_auto`).
    Animar {
        alvo: AlvoChamada,
        nome: String,
    },
    /// Velocidade do tempo de um objeto (ver `ritmo`).
    Ritmo {
        alvo: AlvoChamada,
        pedido: crate::ritmo::Pedido,
    },
    /// Muda um tile de um mapa `Tiles` (ver `tilemap`): célula no ponto `onde`, `valor` = índice da paleta (0 = vazio).
    Pintar {
        mapa: String,
        onde: Onde,
        valor: f64,
    },
    Somar {
        variavel: String,
        valor: f64,
    },
    Definir {
        variavel: String,
        valor: Value,
    },
    Destruir(Alvo),
    Emitir(String),
    /// Chama um comando de componente (`vida.dano`) em `a`, `b` ou em todos os objetos com esse nome.
    Chamar {
        alvo: AlvoChamada,
        comando: String,
        args: serde_json::Map<String, Value>,
    },
    /// `abrir_interface`, `fechar_interface`, `trocar_interface`.
    Interface(crate::interfaces::Pedido),
    /// Troca de cena, com transição se pedida.
    IrPara {
        cena: String,
        transicao: Option<crate::efeitos::Transicao>,
    },
    Salvar,
    /// Inverte uma variável booleana.
    Alternar(String),
    Efeito(crate::efeitos::Efeito),
    /// Dispara um emissor de `estado.particulas`.
    Particulas {
        emissor: String,
        onde: Onde,
    },
}

/// Onde as partículas nascem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Onde {
    A,
    B,
    Ponto(f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AlvoChamada {
    A,
    B,
    Nome(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Regra {
    pub se: Vec<Condicao>,
    pub evento: Gatilho,
    pub a: String,
    pub b: String,
    /// Filtro de equipe (componente `basico`) de `a` e `b` em gatilho/colisão; `None` = qualquer equipe.
    pub ea: Option<String>,
    pub eb: Option<String>,
    /// Só para `Gatilho::Ui`: (id do elemento, tipo do evento).
    pub ui: Option<(String, String)>,
    /// Só para `Gatilho::Componente`: nome completo do gatilho (`vida.morreu`).
    pub comp: Option<String>,
    pub fazer: Vec<Acao>,
}

/// Resultado de um lote de eventos.
#[derive(Debug, Default, PartialEq)]
pub struct Saida {
    /// Ids marcados para destruição (a cena já recebeu `destroy`; quem chamou deve dar `flush`).
    pub destruidos: Vec<u64>,
    pub emitidos: Vec<String>,
    /// Alguma regra pediu `parar` (fim de partida).
    pub parar: bool,
    /// Alguma regra pediu `pausar` (abre o menu de pausa, se o jogo tiver um).
    pub pausar: bool,
    /// Erros de execução que não devem parar o jogo (ex.: `dados` com posição que não existe).
    pub erros: Vec<String>,
    /// Alguma regra pediu `dialogo` (nome do diálogo a abrir).
    pub dialogo: Option<String>,
    /// Pedidos de velocidade do jogo e hit-stop, na ordem das regras.
    pub tempo: Vec<crate::tempo::Pedido>,
    /// Alguma regra pediu `ir_para` (nome da cena).
    pub ir_para: Option<String>,
    /// Transição pedida junto do `ir_para`.
    pub transicao: Option<crate::efeitos::Transicao>,
    /// Pedidos de interfaces nomeadas, na ordem das regras.
    pub interfaces: Vec<crate::interfaces::Pedido>,
    /// Efeitos de tela e câmera pedidos neste lote.
    pub efeitos: Vec<crate::efeitos::Efeito>,
    /// Efeitos no desenho dos objetos (`tingir`, `piscar`): (objeto, pedido).
    pub tintas: Vec<(u64, crate::tintas::Pedido)>,
    /// Propriedades pedidas por `interpolar`: (objeto, pedido).
    pub props: Vec<(Option<u64>, crate::transicoes::Pedido)>,
    /// Disparos de partículas: (emissor, x, y) no mundo.
    pub particulas: Vec<(String, f64, f64)>,
    /// Alguma regra pediu `salvar`.
    pub salvar: bool,
    /// Comandos de componentes chamados pelas regras (valem no começo do próximo passo).
    pub chamadas: Vec<crate::componentes::Chamada>,
}

/// Etiquetas por entidade, lidas uma vez na carga (ler JSON por evento seria caro e desnecessário).
#[derive(Debug, Default)]
pub struct Etiquetas(HashMap<u64, Vec<String>>);

impl Etiquetas {
    pub fn de_cena(cena: &Cena) -> Self {
        let mut m = HashMap::new();
        for id in cena.ids() {
            let Some(c) = cena.get(id).and_then(|e| e.componente("Etiquetas")) else {
                continue;
            };
            let lista: Vec<String> = c
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if !lista.is_empty() {
                m.insert(id, lista);
            }
        }
        Etiquetas(m)
    }

    pub fn tem(&self, id: u64, etiqueta: &str) -> bool {
        self.0
            .get(&id)
            .is_some_and(|l| l.iter().any(|e| e == etiqueta))
    }
}

fn etiqueta_de(v: &Value, onde: &str) -> Result<String, String> {
    let s = v
        .get("etiqueta")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.chars().count() <= MAX_ETIQUETA)
        .ok_or_else(|| {
            format!("{onde}: precisa de {{\"etiqueta\": texto de 1 a {MAX_ETIQUETA} letras}}")
        })?;
    Ok(s.to_string())
}

/// Seletor de `a`/`b` em gatilho e colisão: `{}` = qualquer objeto; `etiqueta` e/ou `equipe` (do componente `basico`;
/// `""` = sem equipe) restringem. Chave desconhecida é erro (evita typo silencioso).
fn seletor_de(v: &Value, onde: &str) -> Result<(String, Option<String>), String> {
    let formato = format!(
        "{onde}: precisa ser objeto com `etiqueta` e/ou `equipe` (de 1 a {MAX_ETIQUETA} letras); {{}} = qualquer objeto"
    );
    let o = v.as_object().ok_or_else(|| formato.clone())?;
    if o.keys().any(|k| k != "etiqueta" && k != "equipe") {
        return Err(formato);
    }
    let etq = match o.get("etiqueta") {
        None => String::new(),
        Some(_) => etiqueta_de(v, onde)?,
    };
    let eq = match o.get("equipe") {
        None => None,
        Some(Value::String(t)) if t.chars().count() <= MAX_ETIQUETA => Some(t.clone()),
        Some(_) => return Err(formato),
    };
    Ok((etq, eq))
}

/// Equipe do objeto (componente `basico`); sem componente ou sem objeto vale "" (sem equipe).
fn equipe_de(cena: &Cena, id: u64) -> String {
    cena.get(id)
        .and_then(|e| e.componente("basico"))
        .and_then(|b| b.get("equipe").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default()
}

/// O objeto casa com o seletor? (etiqueta vazia = qualquer; equipe `None` = qualquer)
fn casa(cena: &Cena, et: &Etiquetas, id: u64, etq: &str, eq: &Option<String>) -> bool {
    (etq.is_empty() || et.tem(id, etq)) && eq.as_ref().is_none_or(|e| equipe_de(cena, id) == *e)
}

fn nome_var<'a>(a: &'a Value, onde: &str, vars: &Value) -> Result<&'a str, String> {
    let n = a
        .get("variavel")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{onde}: `variavel` é obrigatória"))?;
    if vars.get(n).is_none() {
        return Err(format!(
            "{onde}: variável \"{n}\" não existe em estado.vars"
        ));
    }
    Ok(n)
}

fn tipo(v: &Value) -> &'static str {
    match v {
        Value::Number(_) => "número",
        Value::String(_) => "texto",
        Value::Bool(_) => "booleano",
        _ => "outro",
    }
}

const MAX_CONDICOES: usize = 8;

/// Lê `se` (opcional). `vars` é `estado.vars`: variável e tipo são conferidos na carga.
pub fn ler_condicoes(
    se: Option<&Value>,
    onde: &str,
    vars: &Value,
) -> Result<Vec<Condicao>, String> {
    let Some(se) = se else {
        return Ok(Vec::new());
    };
    let lista = se
        .as_array()
        .filter(|l| !l.is_empty() && l.len() <= MAX_CONDICOES)
        .ok_or_else(|| format!("{onde}.se: precisa ser lista de 1 a {MAX_CONDICOES} condições"))?;
    let mut saida = Vec::with_capacity(lista.len());
    for (k, c) in lista.iter().enumerate() {
        let onde = format!("{onde}.se[{k}]");
        let variavel = nome_var(c, &onde, vars)?.to_string();
        let op = match c.get("op").and_then(Value::as_str) {
            Some("==") => Op::Igual,
            Some("!=") => Op::Diferente,
            Some("<") => Op::Menor,
            Some("<=") => Op::MenorIgual,
            Some(">") => Op::Maior,
            Some(">=") => Op::MaiorIgual,
            _ => return Err(format!("{onde}: `op` precisa ser ==, !=, <, <=, > ou >=")),
        };
        let valor = c
            .get("valor")
            .cloned()
            .ok_or_else(|| format!("{onde}: falta `valor`"))?;
        let t = tipo(&vars[variavel.as_str()]);
        if tipo(&valor) != t || valor.as_f64().is_some_and(|n| !n.is_finite()) {
            return Err(format!(
                "{onde}: `valor` precisa ser {t} (o tipo da variável)"
            ));
        }
        if t != "número" && !matches!(op, Op::Igual | Op::Diferente) {
            return Err(format!("{onde}: só ==/!= valem para {t}"));
        }
        saida.push(Condicao {
            variavel,
            op,
            valor,
        });
    }
    Ok(saida)
}

/// Todas as condições valem? Lista vazia vale. Variável sumida ou de outro tipo: não vale.
pub fn avaliar(condicoes: &[Condicao], estado: &Value) -> bool {
    condicoes.iter().all(|c| {
        let Some(atual) = estado.get("vars").and_then(|v| v.get(&c.variavel)) else {
            return false;
        };
        match (atual.as_f64(), c.valor.as_f64()) {
            (Some(a), Some(b)) => match c.op {
                Op::Igual => a == b,
                Op::Diferente => a != b,
                Op::Menor => a < b,
                Op::MenorIgual => a <= b,
                Op::Maior => a > b,
                Op::MaiorIgual => a >= b,
            },
            _ => match c.op {
                Op::Igual => atual == &c.valor,
                Op::Diferente => atual != &c.valor && tipo(atual) == tipo(&c.valor),
                _ => false,
            },
        }
    })
}

fn chamar_de(
    corpo: &Value,
    onde: &str,
    componentes: &crate::componentes::Defs,
) -> Result<Acao, String> {
    let m = corpo
        .as_object()
        .ok_or_else(|| format!("{onde}: chamar precisa ser um objeto (alvo, comando, args)"))?;
    if let Some(k) = m
        .keys()
        .find(|k| !["alvo", "comando", "args"].contains(&k.as_str()))
    {
        return Err(format!("{onde}: chamar não tem a chave \"{k}\""));
    }
    let alvo = match m.get("alvo") {
        Some(Value::String(s)) if s == "a" => AlvoChamada::A,
        Some(Value::String(s)) if s == "b" => AlvoChamada::B,
        Some(Value::Object(o)) if o.len() == 1 => match o.get("nome").and_then(Value::as_str) {
            Some(n) if !n.is_empty() => AlvoChamada::Nome(n.to_string()),
            _ => {
                return Err(format!(
                    "{onde}: `alvo` é \"a\", \"b\" ou {{\"nome\": \"objeto\"}}"
                ))
            }
        },
        _ => {
            return Err(format!(
                "{onde}: `alvo` é \"a\", \"b\" ou {{\"nome\": \"objeto\"}}"
            ))
        }
    };
    let comando = m
        .get("comando")
        .and_then(Value::as_str)
        .filter(|c| componentes.tem_comando(c) || crate::armas::comando_valido(c))
        .ok_or_else(|| format!("{onde}: `comando` precisa ser um comando de estado.componentes (ex.: \"vida.dano\") ou de armas (ex.: \"armas.atacar\")"))?;
    let args = match m.get("args") {
        None => serde_json::Map::new(),
        Some(Value::Object(a)) => a.clone(),
        Some(_) => return Err(format!("{onde}: `args` precisa ser um objeto")),
    };
    let faltando = match componentes.parametros(comando) {
        Some(ps) => ps.iter().find(|p| !args.contains_key(*p)).cloned(),
        None => crate::armas::parametros(comando)
            .iter()
            .find(|p| !args.contains_key(**p))
            .map(|p| (*p).to_string()),
    };
    if let Some(p) = faltando {
        return Err(format!("{onde}: falta o argumento \"{p}\" de {comando}"));
    }
    Ok(Acao::Chamar {
        alvo,
        comando: comando.to_string(),
        args,
    })
}

fn acao(
    a: &Value,
    onde: &str,
    vars: &Value,
    estado: &Value,
    componentes: &crate::componentes::Defs,
) -> Result<Acao, String> {
    let m = a.as_object().filter(|m| m.len() == 1).ok_or_else(|| {
        format!("{onde}: cada ação tem exatamente uma chave (somar/definir/destruir/emitir/ir_para/salvar/efeito/particulas/velocidade/hit_stop/ritmo/pintar/animar/dialogo/dar_item/tirar_item/quest/dados/abrir_interface/fechar_interface/trocar_interface)")
    })?;
    let (chave, corpo) = m.iter().next().expect("len == 1");
    if let Some(alvo) = corpo.get("alvo").and_then(Value::as_str) {
        crate::parentes::validar(alvo, onde)?;
    }
    match chave.as_str() {
        "esperar" => corpo
            .as_f64()
            .filter(|s| s.is_finite() && *s > 0.0 && *s <= ESPERA_MAX)
            .map(Acao::Esperar)
            .ok_or_else(|| format!("{onde}: `esperar` é um número de segundos (até {ESPERA_MAX})")),
        "somar" => {
            let v = nome_var(corpo, onde, vars)?;
            if tipo(&vars[v]) != "número" {
                return Err(format!(
                    "{onde}: somar precisa de variável numérica (\"{v}\")"
                ));
            }
            let valor = corpo
                .get("valor")
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("{onde}: somar precisa de `valor` numérico finito"))?;
            Ok(Acao::Somar {
                variavel: v.to_string(),
                valor,
            })
        }
        "definir" => {
            let v = nome_var(corpo, onde, vars)?;
            let valor = corpo
                .get("valor")
                .cloned()
                .ok_or_else(|| format!("{onde}: definir precisa de `valor`"))?;
            if tipo(&valor) != tipo(&vars[v]) || valor.as_f64().is_some_and(|n| !n.is_finite()) {
                return Err(format!(
                    "{onde}: valor de \"{v}\" precisa ser {} (o tipo da variável)",
                    tipo(&vars[v])
                ));
            }
            Ok(Acao::Definir {
                variavel: v.to_string(),
                valor,
            })
        }
        "destruir" => match corpo.get("alvo").and_then(Value::as_str) {
            Some("a") => Ok(Acao::Destruir(Alvo::A)),
            Some("b") => Ok(Acao::Destruir(Alvo::B)),
            Some(r) if crate::parentes::relativo(r).is_some() => {
                Ok(Acao::DestruirParentes(r.to_string()))
            }
            _ => Err(format!(
                "{onde}: destruir precisa de `alvo` \"a\", \"b\" ou um parente (\"a.filhos\")"
            )),
        },
        "parar" => Ok(Acao::Parar),
        "pausar" => Ok(Acao::Pausar),
        "dar_item" | "tirar_item" => {
            let id = corpo
                .get("item")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{onde}: {chave} precisa de `item`"))?;
            let defs = crate::inventario::ler(estado).map_err(|e| format!("{onde}: {e}"))?;
            let d = defs
                .get(id)
                .ok_or_else(|| format!("{onde}: não existe o item \"{id}\" em estado.itens"))?;
            let q = match corpo.get("quantidade") {
                None => 1,
                Some(v) => v
                    .as_u64()
                    .filter(|n| (1..=9999).contains(n))
                    .ok_or_else(|| format!("{onde}: `quantidade` é um inteiro de 1 a 9999"))?,
            } as f64;
            Ok(Acao::Item {
                variavel: crate::inventario::variavel(id),
                delta: if chave == "dar_item" { q } else { -q },
                max: d.max as f64,
            })
        }
        "quest" => {
            let o = corpo.as_object().filter(|o| o.len() == 1).ok_or_else(|| {
                format!("{onde}: quest tem uma chave: iniciar, completar ou reiniciar")
            })?;
            let (modo, id) = o.iter().next().expect("len == 1");
            let id = id
                .as_str()
                .ok_or_else(|| format!("{onde}: quest.{modo} é o id de uma quest"))?;
            if !crate::quests::ids(estado).iter().any(|q| q == id) {
                return Err(format!(
                    "{onde}: não existe a quest \"{id}\" em estado.quests"
                ));
            }
            let (de, para) = match modo.as_str() {
                "iniciar" => (Some(0.0), 1.0),
                "completar" => (None, 2.0),
                "reiniciar" => (None, 0.0),
                m => {
                    return Err(format!(
                        "{onde}: quest.{m} desconhecido (iniciar, completar, reiniciar)"
                    ))
                }
            };
            Ok(Acao::QuestEstado {
                variavel: crate::quests::var_estado(id),
                de,
                para,
            })
        }
        "dados" => {
            let (nome, op) = crate::dados::ler_acao(corpo, onde, &crate::dados::nomes(estado))?;
            Ok(Acao::Dados { nome, op })
        }
        "abrir_interface" | "fechar_interface" | "trocar_interface" => {
            let a = match chave.as_str() {
                "abrir_interface" => crate::interfaces::Acao::Abrir,
                "fechar_interface" => crate::interfaces::Acao::Fechar,
                _ => crate::interfaces::Acao::Trocar,
            };
            crate::interfaces::ler_acao(a, corpo, onde, estado).map(Acao::Interface)
        }
        "dialogo" => {
            let nome = corpo
                .get("nome")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{onde}: dialogo precisa de `nome`"))?;
            if corpo.as_object().is_some_and(|o| o.len() != 1) {
                return Err(format!("{onde}: dialogo só tem a chave `nome`"));
            }
            if !crate::dialogo::nomes(estado).iter().any(|n| n == nome) {
                return Err(format!(
                    "{onde}: não existe o diálogo \"{nome}\" em estado.dialogos.falas"
                ));
            }
            Ok(Acao::Dialogo(nome.to_string()))
        }
        "velocidade" => crate::tempo::ler_velocidade(corpo, onde).map(Acao::Tempo),
        "hit_stop" => crate::tempo::ler_hit_stop(corpo, onde).map(Acao::Tempo),
        "chamar" => chamar_de(corpo, onde, componentes),
        "emitir" => {
            let n = corpo
                .get("nome")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && s.chars().count() <= MAX_NOME_EVENTO)
                .ok_or_else(|| {
                    format!("{onde}: emitir precisa de `nome` (1 a {MAX_NOME_EVENTO} letras)")
                })?;
            Ok(Acao::Emitir(n.to_string()))
        }
        "ir_para" => {
            if let Some(m) = corpo.as_object() {
                if let Some(k) = m.keys().find(|k| *k != "cena" && *k != "transicao") {
                    return Err(format!(
                        "{onde}: ir_para não tem a chave \"{k}\" (use cena e transicao)"
                    ));
                }
            }
            let n = corpo
                .get("cena")
                .and_then(Value::as_str)
                .filter(|s| crate::progresso::nome_valido(s, false))
                .ok_or_else(|| format!("{onde}: ir_para precisa de `cena` (a-z, 0-9, _ e -)"))?;
            let transicao = corpo
                .get("transicao")
                .map(|t| crate::efeitos::ler_transicao(t, &format!("{onde}.transicao")))
                .transpose()?;
            Ok(Acao::IrPara {
                cena: n.to_string(),
                transicao,
            })
        }
        "particulas" => {
            let m = corpo
                .as_object()
                .ok_or_else(|| format!("{onde}: particulas precisa ser um objeto"))?;
            if let Some(k) = m
                .keys()
                .find(|k| !["emissor", "em", "x", "y"].contains(&k.as_str()))
            {
                return Err(format!("{onde}: particulas não tem a chave \"{k}\""));
            }
            let nome = m
                .get("emissor")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{onde}: particulas precisa de `emissor`"))?;
            if estado.get("particulas").and_then(|p| p.get(nome)).is_none() {
                return Err(format!(
                    "{onde}: emissor \"{nome}\" não existe em estado.particulas"
                ));
            }
            let ponto = |k: &str| m.get(k).and_then(Value::as_f64).filter(|n| n.is_finite());
            let onde_nasce = match (m.get("em").and_then(Value::as_str), ponto("x"), ponto("y")) {
                (Some("a"), None, None) => Onde::A,
                (Some("b"), None, None) => Onde::B,
                (None, Some(x), Some(y)) => Onde::Ponto(x, y),
                _ => {
                    return Err(format!(
                        "{onde}: particulas precisa de `em` (\"a\" ou \"b\") ou de `x` e `y`"
                    ))
                }
            };
            Ok(Acao::Particulas {
                emissor: nome.to_string(),
                onde: onde_nasce,
            })
        }
        "animar" => {
            let m = corpo
                .as_object()
                .ok_or_else(|| format!("{onde}: animar precisa ser um objeto"))?;
            if let Some(k) = m.keys().find(|k| !["alvo", "nome"].contains(&k.as_str())) {
                return Err(format!("{onde}: animar não tem a chave \"{k}\""));
            }
            let nome = m
                .get("nome")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    format!("{onde}: animar precisa de `nome` (a animação, ou \"auto\")")
                })?;
            let alvo = match m.get("alvo").and_then(Value::as_str) {
                Some("a") => AlvoChamada::A,
                Some("b") => AlvoChamada::B,
                Some(n) if !n.is_empty() => AlvoChamada::Nome(n.to_string()),
                _ => {
                    return Err(format!(
                        "{onde}: animar precisa de `alvo` (\"a\", \"b\" ou o nome de uma entidade)"
                    ))
                }
            };
            Ok(Acao::Animar {
                alvo,
                nome: nome.to_string(),
            })
        }
        "ritmo" => {
            let m = corpo
                .as_object()
                .ok_or_else(|| format!("{onde}: ritmo precisa ser um objeto"))?;
            if let Some(k) = m
                .keys()
                .find(|k| !["alvo", "valor", "duracao"].contains(&k.as_str()))
            {
                return Err(format!("{onde}: ritmo não tem a chave \"{k}\""));
            }
            let valor = m.get("valor").and_then(Value::as_f64);
            let duracao = m.get("duracao").map(|d| d.as_f64().unwrap_or(f64::NAN));
            let pedido = crate::ritmo::conferir(valor.unwrap_or(f64::NAN), duracao)
                .map_err(|e| format!("{onde}: {e}"))?;
            let alvo = match m.get("alvo").and_then(Value::as_str) {
                Some("a") => AlvoChamada::A,
                Some("b") => AlvoChamada::B,
                Some(n) if !n.is_empty() => AlvoChamada::Nome(n.to_string()),
                _ => {
                    return Err(format!(
                        "{onde}: ritmo precisa de `alvo` (\"a\", \"b\" ou o nome de uma entidade)"
                    ))
                }
            };
            Ok(Acao::Ritmo { alvo, pedido })
        }
        "interpolar" => {
            let m = corpo
                .as_object()
                .ok_or_else(|| format!("{onde}: interpolar precisa ser um objeto"))?;
            let pedido = crate::transicoes::ler(m, onde)?;
            let alvo = match m.get("alvo").and_then(Value::as_str) {
                Some("a") => Some(AlvoChamada::A),
                Some("b") => Some(AlvoChamada::B),
                Some(n) if !n.is_empty() => Some(AlvoChamada::Nome(n.to_string())),
                _ if !pedido.caminho.precisa_alvo() => None,
                _ => {
                    return Err(format!(
                        "{onde}: interpolar de \"{}\" precisa de `alvo` (\"a\", \"b\" ou o nome de um objeto)",
                        m.get("prop").and_then(Value::as_str).unwrap_or("")
                    ))
                }
            };
            Ok(Acao::Interpolar {
                alvo,
                pedido: Box::new(pedido),
            })
        }
        "colorir" | "cobrir" | "arco_iris" | "mudar_ui" | "ligar" | "desligar" => {
            let m = corpo
                .as_object()
                .ok_or_else(|| format!("{onde}: {chave} precisa ser um objeto"))?;
            let pedido = Box::new(crate::transicoes::atalho(chave, m, onde)?);
            let alvo = match m.get("alvo").and_then(Value::as_str) {
                Some("a") => Some(AlvoChamada::A),
                Some("b") => Some(AlvoChamada::B),
                Some(n) if !n.is_empty() => Some(AlvoChamada::Nome(n.to_string())),
                _ if chave == "mudar_ui" || m.contains_key("id") => None,
                _ => {
                    return Err(format!(
                        "{onde}: {chave} precisa de `alvo` (\"a\", \"b\" ou o nome de um objeto)"
                    ))
                }
            };
            Ok(Acao::Interpolar { alvo, pedido })
        }
        "tingir" | "piscar" => {
            let m = corpo
                .as_object()
                .ok_or_else(|| format!("{onde}: {chave} precisa ser um objeto"))?;
            if let Some(k) = m.keys().find(|k| {
                !["alvo", "cor", "duracao", "intervalo"].contains(&k.as_str())
                    || (chave == "piscar" && k.as_str() == "cor")
                    || (chave == "tingir" && k.as_str() == "intervalo")
            }) {
                return Err(format!("{onde}: {chave} não tem a chave \"{k}\""));
            }
            let alvo = match m.get("alvo").and_then(Value::as_str) {
                Some("a") => AlvoChamada::A,
                Some("b") => AlvoChamada::B,
                Some(n) if !n.is_empty() => AlvoChamada::Nome(n.to_string()),
                _ => {
                    return Err(format!(
                        "{onde}: {chave} precisa de `alvo` (\"a\", \"b\" ou o nome de um objeto)"
                    ))
                }
            };
            let pedido = if chave == "tingir" {
                crate::tintas::ler_tingir(m, onde)?
            } else {
                crate::tintas::ler_piscar(m, onde)?
            };
            Ok(Acao::Tintar { alvo, pedido })
        }
        "pintar" => {
            let m = corpo
                .as_object()
                .ok_or_else(|| format!("{onde}: pintar precisa ser um objeto"))?;
            if let Some(k) = m
                .keys()
                .find(|k| !["mapa", "em", "x", "y", "valor"].contains(&k.as_str()))
            {
                return Err(format!("{onde}: pintar não tem a chave \"{k}\""));
            }
            let mapa = m
                .get("mapa")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    format!("{onde}: pintar precisa de `mapa` (o nome da entidade com Tiles)")
                })?;
            let valor = m
                .get("valor")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && v.fract() == 0.0 && (0.0..=4096.0).contains(v))
                .ok_or_else(|| format!("{onde}: pintar precisa de `valor` inteiro (0 = vazio)"))?;
            let ponto = |k: &str| m.get(k).and_then(Value::as_f64).filter(|n| n.is_finite());
            let onde_pinta = match (m.get("em").and_then(Value::as_str), ponto("x"), ponto("y")) {
                (Some("a"), None, None) => Onde::A,
                (Some("b"), None, None) => Onde::B,
                (None, Some(x), Some(y)) => Onde::Ponto(x, y),
                _ => {
                    return Err(format!(
                        "{onde}: pintar precisa de `em` (\"a\" ou \"b\") ou de `x` e `y`"
                    ))
                }
            };
            Ok(Acao::Pintar {
                mapa: mapa.to_string(),
                onde: onde_pinta,
                valor,
            })
        }
        "efeito" => Ok(Acao::Efeito(crate::efeitos::ler_efeito(corpo, onde)?)),
        "salvar" => Ok(Acao::Salvar),
        "alternar" => {
            let v = nome_var(corpo, onde, vars)?;
            if !vars[v].is_boolean() {
                return Err(format!(
                    "{onde}: alternar precisa de variável booleana (\"{v}\")"
                ));
            }
            Ok(Acao::Alternar(v.to_string()))
        }
        outra => Err(format!("{onde}: ação desconhecida \"{outra}\"")),
    }
}

/// Ids de todos os elementos de `estado.interface` e das nomeadas (qualquer nível, inclusive os gerados por listas). Interface
/// inválida não derruba a leitura das regras: o erro dela aparece quando a interface é lida.
pub(crate) fn ids_da_interface(estado: &Value) -> Vec<String> {
    crate::interfaces::ler(estado)
        .map(|c| c.listas().flat_map(crate::ui::ids).collect())
        .unwrap_or_default()
}

/// Lê e valida `estado.regras`. Ausente = sem regras.
pub fn ler(estado: &Value) -> Result<Vec<Regra>, String> {
    let Some(lista) = estado.get("regras") else {
        return Ok(Vec::new());
    };
    let lista = lista
        .as_array()
        .ok_or("estado.regras precisa ser uma lista")?;
    let vars = estado.get("vars").cloned().unwrap_or(Value::Null);
    let componentes = crate::componentes::ler(estado)?;
    let mut saida = Vec::with_capacity(lista.len());
    for (i, r) in lista.iter().enumerate() {
        let onde = format!("regras[{i}]");
        let q = r
            .get("quando")
            .ok_or_else(|| format!("{onde}: falta `quando`"))?;
        let evento = match q.get("evento").and_then(Value::as_str) {
            Some("gatilho") => Gatilho::Gatilho,
            Some("colisao") => Gatilho::Colisao,
            Some("ui") => Gatilho::Ui,
            Some("componente") => Gatilho::Componente,
            _ => {
                return Err(format!(
                "{onde}: `evento` precisa ser \"gatilho\", \"colisao\", \"ui\" ou \"componente\""
            ))
            }
        };
        let mut comp = None;
        let (mut ea, mut eb) = (None, None);
        let (a, b, ui) = if evento == Gatilho::Componente {
            let n = q.get("nome").and_then(Value::as_str).ok_or_else(|| {
                format!("{onde}.quando: evento componente precisa de `nome` (ex.: \"vida.morreu\")")
            })?;
            if !componentes.tem_gatilho(n)
                && !n.starts_with("animacao.")
                && !n.starts_with("dialogo.")
                && !n.starts_with("quest.")
                && !n.starts_with("transicao.")
                && !n.starts_with("interface.")
                && n != "coletavel.coletou"
            {
                return Err(format!(
                    "{onde}.quando: não existe o gatilho \"{n}\" em estado.componentes"
                ));
            }
            if let Some(resto) = n.strip_prefix("interface.") {
                let nome = resto
                    .strip_prefix("abriu.")
                    .or_else(|| resto.strip_prefix("fechou."));
                if !nome.is_some_and(|x| crate::interfaces::nomes(estado).iter().any(|i| i == x)) {
                    return Err(format!(
                        "{onde}.quando: \"{n}\" é interface.abriu.<nome> ou interface.fechou.<nome>, com um nome de estado.interfaces"
                    ));
                }
            }
            comp = Some(n.to_string());
            let a = match q.get("a") {
                Some(v) => etiqueta_de(v, &format!("{onde}.quando.a"))?,
                None => String::new(),
            };
            (a, String::new(), None)
        } else if evento == Gatilho::Ui {
            let id = q.get("nome").and_then(Value::as_str).ok_or_else(|| {
                format!("{onde}.quando: evento ui precisa de `nome` (id do elemento)")
            })?;
            if !ids_da_interface(estado).iter().any(|i| i == id) {
                return Err(format!(
                    "{onde}.quando: não existe elemento \"{id}\" em estado.interface nem em estado.interfaces"
                ));
            }
            let tipo = match q.get("tipo").map(Value::as_str) {
                None | Some(Some("clicou")) => "clicou",
                Some(Some("entrou")) => "entrou",
                Some(Some("saiu")) => "saiu",
                Some(Some("apertou")) => "apertou",
                Some(Some("soltou")) => "soltou",
                Some(Some("segurou")) => "segurou",
                _ => {
                    return Err(format!(
                        "{onde}.quando: `tipo` é clicou, segurou, apertou, soltou, entrou ou saiu"
                    ))
                }
            };
            (
                String::new(),
                String::new(),
                Some((id.to_string(), tipo.to_string())),
            )
        } else {
            let (a, sa) = seletor_de(
                q.get("a").unwrap_or(&Value::Null),
                &format!("{onde}.quando.a"),
            )?;
            let (b, sb) = seletor_de(
                q.get("b").unwrap_or(&Value::Null),
                &format!("{onde}.quando.b"),
            )?;
            (ea, eb) = (sa, sb);
            (a, b, None)
        };
        let fazer = r
            .get("fazer")
            .and_then(Value::as_array)
            .filter(|f| !f.is_empty() && f.len() <= MAX_ACOES)
            .ok_or_else(|| format!("{onde}: `fazer` precisa ser lista de 1 a {MAX_ACOES} ações"))?;
        let fazer = fazer
            .iter()
            .enumerate()
            .map(|(j, a)| {
                acao(
                    a,
                    &format!("{onde}.fazer[{j}]"),
                    &vars,
                    estado,
                    &componentes,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        if evento == Gatilho::Ui
            && fazer.iter().any(|a| {
                matches!(
                    a,
                    Acao::Chamar {
                        alvo: AlvoChamada::A | AlvoChamada::B,
                        ..
                    }
                ) || matches!(
                    a,
                    Acao::Animar {
                        alvo: AlvoChamada::A | AlvoChamada::B,
                        ..
                    } | Acao::Tintar {
                        alvo: AlvoChamada::A | AlvoChamada::B,
                        ..
                    } | Acao::Ritmo {
                        alvo: AlvoChamada::A | AlvoChamada::B,
                        ..
                    } | Acao::Interpolar {
                        alvo: Some(AlvoChamada::A | AlvoChamada::B),
                        ..
                    }
                ) || matches!(a, Acao::Destruir(_) | Acao::DestruirParentes(_))
                    || matches!(
                        a,
                        Acao::Chamar { alvo: AlvoChamada::Nome(n), .. }
                            | Acao::Animar { alvo: AlvoChamada::Nome(n), .. }
                            | Acao::Tintar { alvo: AlvoChamada::Nome(n), .. }
                            | Acao::Ritmo { alvo: AlvoChamada::Nome(n), .. }
                            | Acao::Interpolar { alvo: Some(AlvoChamada::Nome(n)), .. }
                            if crate::parentes::relativo(n).is_some()
                    )
                    || matches!(
                        a,
                        Acao::Particulas {
                            onde: Onde::A | Onde::B,
                            ..
                        } | Acao::Pintar {
                            onde: Onde::A | Onde::B,
                            ..
                        }
                    )
            })
        {
            return Err(format!(
                "{onde}: evento ui não tem entidades: `destruir` e partículas `em` a/b não servem (use `x` e `y`)"
            ));
        }
        let se = ler_condicoes(r.get("se"), &onde, &vars)?;
        saida.push(Regra {
            se,
            evento,
            a,
            b,
            ea,
            eb,
            ui,
            comp,
            fazer,
        });
    }
    Ok(saida)
}

/// Maior espera de um passo `esperar` (segundos).
const ESPERA_MAX: f64 = 600.0;
const MAX_SEQUENCIAS: usize = 128;

#[derive(Debug, Clone, Copy)]
struct Pendente {
    regra: usize,
    prox: usize,
    par: (u64, u64),
    resta: f64,
}

/// Regras paradas num `esperar`. Quem chama guarda entre os passos e limpa na troca de cena.
#[derive(Debug, Default)]
pub struct Sequencias(Vec<Pendente>);

impl Sequencias {
    pub fn limpar(&mut self) {
        self.0.clear();
    }

    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }

    /// Há espera começada por um evento de interface? (essas não são de nenhum objeto do jogo)
    pub fn de_interface(&self) -> bool {
        self.0.iter().any(|p| p.par == (0, 0))
    }

    /// Tira as esperas do jogo, deixando só as de interface: com uma interface `congela` aberta só estas andam.
    pub fn tirar_do_jogo(&mut self) -> Sequencias {
        let (ui, jogo) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|p| p.par == (0, 0));
        self.0 = ui;
        Sequencias(jogo)
    }

    /// Devolve o que `tirar_do_jogo` tirou.
    pub fn juntar(&mut self, outras: Sequencias) {
        self.0.extend(outras.0);
    }

    fn rodando(&self, regra: usize, par: (u64, u64)) -> bool {
        self.0.iter().any(|p| p.regra == regra && p.par == par)
    }

    fn guardar(&mut self, p: Pendente, saida: &mut Saida) {
        if self.0.len() >= MAX_SEQUENCIAS {
            saida.erros.push(format!(
                "regras[{}]: esperas demais ao mesmo tempo (máx. {MAX_SEQUENCIAS})",
                p.regra
            ));
            return;
        }
        self.0.push(p);
    }
}

/// Dispara a regra `i`. Se ela já está parada num `esperar` para o mesmo par, não começa de novo.
fn disparar(
    r: &Regra,
    i: usize,
    par: (u64, u64),
    cena: &mut Cena,
    saida: &mut Saida,
    mortos: &mut HashSet<u64>,
    seq: &mut Sequencias,
) -> Result<(), String> {
    if seq.rodando(i, par) {
        return Ok(());
    }
    if let Some((prox, resta)) = executar(&r.fazer, 0, i, par, cena, saida, mortos)? {
        let p = Pendente {
            regra: i,
            prox,
            par,
            resta,
        };
        seq.guardar(p, saida);
    }
    Ok(())
}

/// Roda as ações de uma regra a partir da ação `de`. `par` são as entidades ligadas a `a` e `b` (0 e 0 em eventos de
/// interface). `Some((próxima, segundos))` = parou num `esperar`.
fn executar(
    fazer: &[Acao],
    de: usize,
    i: usize,
    par: (u64, u64),
    cena: &mut Cena,
    saida: &mut Saida,
    mortos: &mut HashSet<u64>,
) -> Result<Option<(usize, f64)>, String> {
    for (j, ac) in fazer.iter().enumerate().skip(de) {
        match ac {
            Acao::Esperar(s) => return Ok((j + 1 < fazer.len()).then_some((j + 1, *s))),
            Acao::Somar { variavel, valor } => {
                cena.var_somar(variavel, *valor)
                    .map_err(|e| format!("regras[{i}]: {}", e.detalhe))?;
            }
            Acao::Definir { variavel, valor } => {
                cena.var_definir(variavel, valor)
                    .map_err(|e| format!("regras[{i}]: {}", e.detalhe))?;
            }
            Acao::Destruir(alvo) => {
                let id = if *alvo == Alvo::A { par.0 } else { par.1 };
                if mortos.insert(id) {
                    cena.destroy(id);
                    saida.destruidos.push(id);
                }
            }
            Acao::DestruirParentes(alvo) => {
                for id in crate::parentes::resolver(cena, par, alvo) {
                    if mortos.insert(id) {
                        cena.destroy(id);
                        saida.destruidos.push(id);
                    }
                }
            }
            Acao::Emitir(n) => saida.emitidos.push(n.clone()),
            Acao::Chamar {
                alvo,
                comando,
                args,
            } => {
                let (ids, origem) = match alvo {
                    AlvoChamada::A => (vec![par.0], par.1),
                    AlvoChamada::B => (vec![par.1], par.0),
                    AlvoChamada::Nome(n) => (crate::parentes::resolver(cena, par, n), par.0),
                };
                // Depois de um `esperar` o objeto pode já ter sumido.
                for id in ids
                    .into_iter()
                    .filter(|id| de == 0 || cena.get(*id).is_some())
                {
                    saida.chamadas.push(crate::componentes::Chamada {
                        alvo: id,
                        origem,
                        comando: comando.clone(),
                        args: args.clone(),
                    });
                }
            }
            Acao::Parar => saida.parar = true,
            Acao::Item {
                variavel,
                delta,
                max,
            } => {
                let atual = cena
                    .var_ler(variavel)
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let novo = (atual + delta).clamp(0.0, *max);
                cena.var_definir(variavel, &serde_json::json!(novo))
                    .map_err(|e| format!("regras[{i}]: {}", e.detalhe))?;
            }
            Acao::QuestEstado { variavel, de, para } => {
                let atual = cena
                    .var_ler(variavel)
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                if de.is_none_or(|d| d == atual) {
                    cena.var_definir(variavel, &serde_json::json!(para))
                        .map_err(|e| format!("regras[{i}]: {}", e.detalhe))?;
                }
            }
            Acao::Dados { nome, op } => {
                // Lista cheia ou posição que não existe: o erro vai para o registro, o jogo continua.
                if let Err(e) = crate::dados::aplicar(cena, nome, op) {
                    saida.erros.push(format!("regras[{i}]: {e}"));
                }
            }
            Acao::Pausar => saida.pausar = true,
            Acao::Dialogo(n) => saida.dialogo = Some(n.clone()),
            Acao::Interface(p) => saida.interfaces.push(p.clone()),
            Acao::Tempo(p) => saida.tempo.push(*p),
            Acao::Salvar => saida.salvar = true,
            Acao::Alternar(v) => {
                let atual = cena
                    .estado
                    .get("vars")
                    .and_then(|vs| vs.get(v))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                cena.var_definir(v, &Value::Bool(!atual))
                    .map_err(|e| format!("regras[{i}]: {}", e.detalhe))?;
            }
            Acao::Efeito(e) => saida.efeitos.push(*e),
            Acao::Particulas { emissor, onde } => {
                let ponto = match onde {
                    Onde::Ponto(x, y) => Some((*x, *y)),
                    alvo => {
                        let id = if *alvo == Onde::A { par.0 } else { par.1 };
                        cena.numero(id, "Transform", "x")
                            .zip(cena.numero(id, "Transform", "y"))
                    }
                };
                if let Some((x, y)) = ponto {
                    saida.particulas.push((emissor.clone(), x, y));
                }
            }
            Acao::Tintar { alvo, pedido } => {
                let ids = match alvo {
                    AlvoChamada::A => vec![par.0],
                    AlvoChamada::B => vec![par.1],
                    AlvoChamada::Nome(n) => crate::parentes::resolver(cena, par, n),
                };
                for id in ids {
                    saida.tintas.push((id, *pedido));
                }
            }
            Acao::Interpolar { alvo, pedido } => {
                let ids: Vec<Option<u64>> = match alvo {
                    None => vec![None],
                    Some(AlvoChamada::A) => vec![Some(par.0)],
                    Some(AlvoChamada::B) => vec![Some(par.1)],
                    Some(AlvoChamada::Nome(n)) => crate::parentes::resolver(cena, par, n)
                        .into_iter()
                        .map(Some)
                        .collect(),
                };
                for id in ids {
                    saida.props.push((id, (**pedido).clone()));
                }
            }
            Acao::Ritmo { alvo, pedido } => {
                let ids = match alvo {
                    AlvoChamada::A => vec![par.0],
                    AlvoChamada::B => vec![par.1],
                    AlvoChamada::Nome(n) => crate::parentes::resolver(cena, par, n),
                };
                for id in ids {
                    crate::ritmo::aplicar(cena, id, *pedido);
                }
            }
            Acao::Animar { alvo, nome } => {
                let ids = match alvo {
                    AlvoChamada::A => vec![par.0],
                    AlvoChamada::B => vec![par.1],
                    AlvoChamada::Nome(n) => crate::parentes::resolver(cena, par, n),
                };
                for id in ids {
                    crate::animacao_auto::forcar(cena, id, nome);
                }
            }
            Acao::Pintar { mapa, onde, valor } => {
                let ponto = match onde {
                    Onde::Ponto(x, y) => Some((*x, *y)),
                    alvo => {
                        let id = if *alvo == Onde::A { par.0 } else { par.1 };
                        cena.numero(id, "Transform", "x")
                            .zip(cena.numero(id, "Transform", "y"))
                    }
                };
                let dono = cena.find(mapa).map(|e| e.id);
                // Fora do mapa ou valor fora da paleta: nada acontece (a regra não derruba o jogo).
                if let (Some((x, y)), Some(id)) = (ponto, dono) {
                    let _ = cena.tile_definir(id, x, y, *valor);
                }
            }
            Acao::IrPara { cena, transicao } => {
                saida.ir_para = Some(cena.clone());
                saida.transicao = *transicao;
                break;
            }
        }
    }
    Ok(None)
}

/// Consome os eventos de um passo (ou de vários) e executa as regras que casam. Só `gatilho`/`colisao` interessam;
/// os demais eventos são ignorados.
pub fn aplicar(
    regras: &[Regra],
    cena: &mut Cena,
    etiquetas: &Etiquetas,
    eventos: &[(String, Value)],
) -> Result<Saida, String> {
    let mut seq = Sequencias::default();
    passo(regras, cena, etiquetas, eventos, &mut seq, 0.0)
}

/// Como `aplicar`, mas com `esperar`: primeiro anda `dt` segundos nas esperas de `seq`, depois trata os eventos.
pub fn passo(
    regras: &[Regra],
    cena: &mut Cena,
    etiquetas: &Etiquetas,
    eventos: &[(String, Value)],
    seq: &mut Sequencias,
    dt: f64,
) -> Result<Saida, String> {
    let mut saida = Saida::default();
    if regras.is_empty() {
        return Ok(saida);
    }
    let mut disparou: HashSet<(usize, u64, u64)> = HashSet::new();
    let mut mortos: HashSet<u64> = HashSet::new();
    for mut p in std::mem::take(&mut seq.0) {
        if saida.parar || saida.ir_para.is_some() {
            break;
        }
        p.resta -= dt;
        if p.resta > 1e-9 {
            seq.guardar(p, &mut saida);
            continue;
        }
        let Some(r) = regras.get(p.regra) else {
            continue;
        };
        let parou = executar(
            &r.fazer,
            p.prox,
            p.regra,
            p.par,
            cena,
            &mut saida,
            &mut mortos,
        )?;
        if let Some((prox, resta)) = parou {
            seq.guardar(Pendente { prox, resta, ..p }, &mut saida);
        }
    }
    for (nome, dados) in eventos {
        // Depois de `parar` o resto do lote não vale mais (evita vitória e derrota no mesmo passo).
        if saida.parar || saida.ir_para.is_some() {
            break;
        }
        if nome == "ui" {
            let (Some(id), Some(tipo)) = (
                dados.get("nome").and_then(Value::as_str),
                dados.get("tipo").and_then(Value::as_str),
            ) else {
                continue;
            };
            for (i, r) in regras.iter().enumerate() {
                if saida.ir_para.is_some() || saida.parar {
                    break;
                }
                let Some((rid, rtipo)) = &r.ui else { continue };
                if rid != id || rtipo != tipo || !avaliar(&r.se, &cena.estado) {
                    continue;
                }
                disparar(r, i, (0, 0), cena, &mut saida, &mut mortos, seq)?;
            }
            continue;
        }
        if nome == "componente" {
            let (Some(n), Some(id)) = (
                dados.get("nome").and_then(Value::as_str),
                dados.get("entidade").and_then(Value::as_u64),
            ) else {
                continue;
            };
            for (i, r) in regras.iter().enumerate() {
                if saida.ir_para.is_some() || saida.parar {
                    break;
                }
                if r.comp.as_deref() != Some(n)
                    || (!r.a.is_empty() && !etiquetas.tem(id, &r.a))
                    || !avaliar(&r.se, &cena.estado)
                {
                    continue;
                }
                // `b` = o outro objeto do evento, quando há (quem coletou, por exemplo).
                let outro = dados.get("outro").and_then(Value::as_u64).unwrap_or(0);
                disparar(r, i, (id, outro), cena, &mut saida, &mut mortos, seq)?;
            }
            continue;
        }
        let tipo = match nome.as_str() {
            "gatilho" => Gatilho::Gatilho,
            "colisao" => Gatilho::Colisao,
            _ => continue,
        };
        let (Some(para), Some(outro)) = (
            dados.get("para").and_then(Value::as_u64),
            dados.get("outro").and_then(Value::as_u64),
        ) else {
            continue;
        };
        // Quem já morreu em eventos ANTERIORES do lote não dispara mais; regras do mesmo evento ainda o enxergam.
        let mortos_antes = mortos.clone();
        for (i, r) in regras.iter().enumerate().filter(|(_, r)| r.evento == tipo) {
            // `ir_para` já decidido: nenhuma outra regra (nem deste evento) roda depois dele.
            if saida.ir_para.is_some() {
                break;
            }
            // A ordem não importa: tenta (para, outro) e depois o inverso.
            let par = if casa(cena, etiquetas, para, &r.a, &r.ea)
                && casa(cena, etiquetas, outro, &r.b, &r.eb)
            {
                (para, outro)
            } else if casa(cena, etiquetas, outro, &r.a, &r.ea)
                && casa(cena, etiquetas, para, &r.b, &r.eb)
            {
                (outro, para)
            } else {
                continue;
            };
            if mortos_antes.contains(&par.0) || mortos_antes.contains(&par.1) {
                continue;
            }
            if !avaliar(&r.se, &cena.estado) {
                continue;
            }
            if !disparou.insert((i, par.0.min(par.1), par.0.max(par.1))) {
                continue;
            }
            disparar(r, i, par, cena, &mut saida, &mut mortos, seq)?;
        }
    }
    Ok(saida)
}

/// Nomes de cena que as regras pedem com `ir_para`.
pub fn destinos(regras: &[Regra]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for a in regras.iter().flat_map(|r| r.fazer.iter()) {
        if let Acao::IrPara { cena: n, .. } = a {
            if !v.contains(n) {
                v.push(n.clone());
            }
        }
    }
    v
}

/// Máscara de quem ainda existe, na ordem de `ids`.
pub fn mascara_vivos(ids: &[u64], vivo: impl Fn(u64) -> bool) -> Vec<bool> {
    ids.iter().map(|&id| vivo(id)).collect()
}

/// Mantém só os itens de `v` marcados em `mascara` (mesma ordem e tamanho).
pub fn filtrar<T>(v: &mut Vec<T>, mascara: &[bool]) {
    let mut i = 0;
    v.retain(|_| {
        let k = mascara.get(i).copied().unwrap_or(true);
        i += 1;
        k
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn cena_com(estado: Value) -> Cena {
        let mut c = Cena::nova();
        runtime_core::serializador::de_json(
            &mut c,
            &json!({
                "formato": 1,
                "entidades": [
                    {"id":1,"nome":"heroi","Transform":{"x":0,"y":0},"Etiquetas":["jogador"]},
                    {"id":2,"nome":"m1","Transform":{"x":5,"y":0},"Etiquetas":["moeda"]},
                    {"id":3,"nome":"m2","Transform":{"x":9,"y":0},"Etiquetas":["moeda"]},
                    {"id":4,"nome":"x","Transform":{"x":9,"y":9}}
                ],
                "estado": estado
            }),
        )
        .unwrap();
        c
    }

    fn estado() -> Value {
        json!({
            "vars": {"pontos": 0, "fim": false, "msg": "oi"},
            "regras": [{
                "quando": {"evento":"gatilho","a":{"etiqueta":"jogador"},"b":{"etiqueta":"moeda"}},
                "fazer": [
                    {"somar":{"variavel":"pontos","valor":1}},
                    {"destruir":{"alvo":"b"}},
                    {"emitir":{"nome":"moeda"}}
                ]
            }]
        })
    }

    #[test]
    fn interpolar_vira_pedido_com_alvo_a_b_nome_ou_sem_alvo() {
        let e = json!({"vars": {"n": 0}, "regras": [{"quando": {"evento":"gatilho","a":{"etiqueta":"jogador"},"b":{"etiqueta":"moeda"}},
        "fazer": [
            {"interpolar": {"alvo": "b", "prop": "Sprite.alfa", "para": 0, "duracao": 0.5}},
            {"interpolar": {"alvo": "x", "prop": "Sprite.cor", "para": [255, 0, 0], "duracao": 0.2, "vai_e_volta": true}},
            {"interpolar": {"prop": "n", "para": 5, "duracao": 1, "curva": "linear", "ao_terminar": "contou"}}
        ]}]});
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        let s = aplicar(&r, &mut c, &et, &[ev("gatilho", 1, 2)]).unwrap();
        assert_eq!(s.props.len(), 3);
        assert_eq!(s.props[0].0, Some(2));
        assert_eq!(s.props[1].0, Some(4), "alvo por nome");
        assert_eq!(s.props[2].0, None, "variável: sem objeto");
        assert_eq!(s.props[2].1.ao_terminar.as_deref(), Some("contou"));
        // erros claros
        let ruim = |a: Value| {
            let e = json!({"vars": {}, "regras": [{"quando": {"evento":"gatilho","a":{},"b":{}}, "fazer": [a]}]});
            ler(&e).unwrap_err()
        };
        assert!(ruim(json!({"interpolar": {"prop": "Sprite.alfa", "para": 0}})).contains("alvo"));
        assert!(ruim(json!({"interpolar": {"alvo": "a", "para": 0}})).contains("prop"));
        assert!(ruim(
            json!({"interpolar": {"alvo": "a", "prop": "Sprite.alfa", "para": 0, "curva": "x"}})
        )
        .contains("curva"));
    }

    #[test]
    fn gatilho_transicao_ao_terminar_e_aceito() {
        let e = json!({"vars": {"n": 0}, "regras": [{"quando": {"evento":"componente","nome":"transicao.pronto"},
            "fazer": [{"somar": {"variavel":"n","valor":1}}]}]});
        assert!(ler(&e).is_ok());
    }

    #[test]
    fn seletor_por_equipe_e_qualquer() {
        let mk = |a: Value, b: Value| {
            json!({"vars": {"n": 0}, "regras": [{"quando": {"evento":"colisao","a":a,"b":b},
                "fazer": [{"somar": {"variavel":"n","valor":1}}]}]})
        };
        let rodar = |a: Value, b: Value, ent: Value, para: u64, outro: u64| {
            let e = mk(a, b);
            let mut c = Cena::nova();
            runtime_core::serializador::de_json(
                &mut c,
                &json!({"formato":1,"entidades":ent,"estado":e}),
            )
            .unwrap();
            let r = ler(&e).unwrap();
            let et = Etiquetas::de_cena(&c);
            aplicar(&r, &mut c, &et, &[ev("colisao", para, outro)]).unwrap();
            c.var_ler("n").unwrap().as_f64().unwrap()
        };
        let ent = json!([
            {"id":1,"nome":"h","Transform":{"x":0,"y":0},"Etiquetas":["ator"],"basico":{"equipe":"herois"}},
            {"id":2,"nome":"m","Transform":{"x":0,"y":0},"Etiquetas":["ator"],"basico":{"equipe":"monstros"}},
            {"id":3,"nome":"s","Transform":{"x":0,"y":0},"Etiquetas":["ator"]}
        ]);
        // equipe específica (a ordem do evento não importa)
        assert_eq!(
            rodar(
                json!({"equipe":"herois"}),
                json!({"equipe":"monstros"}),
                ent.clone(),
                2,
                1
            ),
            1.0
        );
        assert_eq!(
            rodar(
                json!({"equipe":"herois"}),
                json!({"equipe":"herois"}),
                ent.clone(),
                1,
                2
            ),
            0.0
        );
        // qualquer objeto + etiqueta, e "sem equipe"
        assert_eq!(
            rodar(json!({}), json!({"etiqueta":"ator"}), ent.clone(), 1, 3),
            1.0
        );
        assert_eq!(
            rodar(
                json!({"equipe":""}),
                json!({"equipe":"herois"}),
                ent.clone(),
                3,
                1
            ),
            1.0
        );
        assert_eq!(
            rodar(json!({"equipe":""}), json!({"equipe":"herois"}), ent, 2, 1),
            0.0
        );
        // chave desconhecida ou tipo errado é erro de carga
        let ruim = |a: Value| ler(&mk(a, json!({}))).is_err();
        assert!(ruim(json!({"equip":"x"})));
        assert!(ruim(json!({"equipe":3})));
        assert!(ruim(json!("jogador")));
    }

    fn ev(nome: &str, para: u64, outro: u64) -> (String, Value) {
        (nome.into(), json!({"para": para, "outro": outro}))
    }

    #[test]
    fn sem_regras_e_lista_vazia() {
        assert!(ler(&json!({})).unwrap().is_empty());
        assert!(ler(&json!({"regras": []})).unwrap().is_empty());
    }

    #[test]
    fn le_regra_valida() {
        let r = ler(&estado()).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].evento, Gatilho::Gatilho);
        assert_eq!((r[0].a.as_str(), r[0].b.as_str()), ("jogador", "moeda"));
        assert_eq!(r[0].fazer.len(), 3);
    }

    #[test]
    fn rejeita_regras_invalidas() {
        let com = |regra: Value| json!({"vars":{"pontos":0,"msg":"oi"}, "regras":[regra]});
        let q = json!({"evento":"colisao","a":{"etiqueta":"x"},"b":{"etiqueta":"y"}});
        let ok = |f: Value| json!({"quando": q.clone(), "fazer": f});
        assert!(ler(&json!({"regras": 1})).is_err());
        assert!(ler(&com(json!({"fazer":[{"destruir":{"alvo":"a"}}]}))).is_err());
        assert!(ler(&com(json!({"quando":{"evento":"tempo","a":{"etiqueta":"x"},"b":{"etiqueta":"y"}},"fazer":[{"destruir":{"alvo":"a"}}]}))).is_err());
        assert!(ler(&com(json!({"quando":{"evento":"colisao","a":{"nome":"x"},"b":{"etiqueta":"y"}},"fazer":[{"destruir":{"alvo":"a"}}]}))).is_err());
        assert!(ler(&com(ok(json!([])))).is_err());
        assert!(ler(&com(ok(json!([{"destruir":{"alvo":"c"}}])))).is_err());
        assert!(ler(&com(ok(json!([{"somar":{"variavel":"nada","valor":1}}])))).is_err());
        assert!(ler(&com(ok(json!([{"somar":{"variavel":"msg","valor":1}}])))).is_err());
        assert!(ler(&com(ok(
            json!([{"somar":{"variavel":"pontos","valor":"1"}}])
        )))
        .is_err());
        assert!(ler(&com(ok(
            json!([{"definir":{"variavel":"pontos","valor":"a"}}])
        )))
        .is_err());
        assert!(ler(&com(ok(json!([{"emitir":{"nome":""}}])))).is_err());
        assert!(ler(&com(ok(json!([{"pular":{}}])))).is_err());
        assert!(ler(&com(ok(
            json!([{"somar":{"variavel":"pontos","valor":1},"destruir":{"alvo":"a"}}])
        )))
        .is_err());
        assert!(ler(&com(ok(
            json!([{"definir":{"variavel":"pontos","valor":5}}])
        )))
        .is_ok());
    }

    #[test]
    fn ir_para_e_salvar_valem_e_cortam_o_lote() {
        let mut e = estado();
        e["regras"][0]["fazer"] = json!([
            {"somar":{"variavel":"pontos","valor":1}},
            {"salvar":{}},
            {"ir_para":{"cena":"fase2"}},
            {"somar":{"variavel":"pontos","valor":100}}
        ]);
        let r = ler(&e).unwrap();
        assert_eq!(destinos(&r), vec!["fase2"]);
        let mut c = cena_com(e);
        let et = Etiquetas::de_cena(&c);
        // Dois eventos no lote: depois de `ir_para` nada mais vale (nem a ação seguinte, nem o outro evento).
        let s = aplicar(&r, &mut c, &et, &[ev("gatilho", 3, 1), ev("gatilho", 2, 1)]).unwrap();
        assert_eq!(s.ir_para.as_deref(), Some("fase2"));
        assert!(s.salvar && !s.parar);
        assert_eq!(c.var_ler("pontos").unwrap(), json!(1.0));
    }

    #[test]
    fn ir_para_corta_tambem_as_outras_regras_do_evento() {
        let mut e = estado();
        let regra2 = json!({
            "quando": {"evento":"gatilho","a":{"etiqueta":"jogador"},"b":{"etiqueta":"moeda"}},
            "fazer": [{"somar":{"variavel":"pontos","valor":100}},{"ir_para":{"cena":"outra"}},{"parar":{}}]
        });
        e["regras"][0]["fazer"] = json!([{"ir_para":{"cena":"fase2"}}]);
        e["regras"].as_array_mut().unwrap().push(regra2);
        let r = ler(&e).unwrap();
        let mut c = cena_com(e);
        let et = Etiquetas::de_cena(&c);
        let s = aplicar(&r, &mut c, &et, &[ev("gatilho", 3, 1)]).unwrap();
        assert_eq!(s.ir_para.as_deref(), Some("fase2"));
        assert!(!s.parar);
        assert_eq!(c.var_ler("pontos").unwrap(), json!(0));
    }

    #[test]
    fn particulas_na_posicao_da_entidade_ou_num_ponto() {
        let mut e = estado();
        e["particulas"] = json!({"faisca": {"quantidade": 5}});
        e["regras"][0]["fazer"] = json!([
            {"particulas": {"emissor": "faisca", "em": "b"}},
            {"particulas": {"emissor": "faisca", "x": 7, "y": 8}},
            {"destruir": {"alvo": "b"}}
        ]);
        let r = ler(&e).unwrap();
        let mut c = cena_com(e);
        let et = Etiquetas::de_cena(&c);
        // moeda 2 em (9, 0)? o gatilho (para=2, outro=1): `b` é a moeda
        let s = aplicar(&r, &mut c, &et, &[ev("gatilho", 2, 1)]).unwrap();
        assert_eq!(s.particulas.len(), 2);
        assert_eq!(s.particulas[0].0, "faisca");
        assert_eq!(s.particulas[1], ("faisca".to_string(), 7.0, 8.0));
        // O ponto da moeda foi lido ANTES de ela ser destruída.
        assert!(s.particulas[0].1.is_finite() && s.particulas[0].2.is_finite());
    }

    #[test]
    fn particulas_com_contrato_ruim_sao_recusadas() {
        let com = |a: Value| {
            let mut e = estado();
            e["particulas"] = json!({"faisca": {}});
            e["regras"][0]["fazer"] = json!([a]);
            ler(&e)
        };
        assert!(com(json!({"particulas": {"emissor": "faisca", "em": "a"}})).is_ok());
        assert!(com(json!({"particulas": {"emissor": "faisca", "x": 1, "y": 2}})).is_ok());
        assert!(com(json!({"particulas": {"emissor": "nada", "em": "a"}})).is_err());
        assert!(com(json!({"particulas": {"em": "a"}})).is_err());
        assert!(com(json!({"particulas": {"emissor": "faisca"}})).is_err());
        assert!(com(json!({"particulas": {"emissor": "faisca", "em": "c"}})).is_err());
        assert!(
            com(json!({"particulas": {"emissor": "faisca", "em": "a", "x": 1, "y": 1}})).is_err()
        );
        assert!(com(json!({"particulas": {"emissor": "faisca", "x": 1}})).is_err());
        assert!(com(json!({"particulas": {"emissor": "faisca", "em": "a", "cor": 1}})).is_err());
    }

    #[test]
    fn ir_para_com_nome_ruim_e_recusado() {
        let com = |a: Value| {
            let mut e = estado();
            e["regras"][0]["fazer"] = json!([a]);
            ler(&e)
        };
        assert!(com(json!({"ir_para":{"cena":"fase2"}})).is_ok());
        assert!(com(json!({"ir_para":{"cena":"../x"}})).is_err());
        assert!(com(json!({"ir_para":{"cena":"Fase"}})).is_err());
        assert!(com(json!({"ir_para":{}})).is_err());
        assert!(com(json!({"salvar":{}})).is_ok());
    }

    #[test]
    fn coleta_moeda_soma_destroi_e_emite() {
        let e = estado();
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        // a moeda é o sensor: gatilho(para=moeda, outro=jogador) — ordem invertida em relação à regra
        let s = aplicar(&r, &mut c, &et, &[ev("gatilho", 2, 1)]).unwrap();
        assert_eq!(s.destruidos, vec![2]);
        assert_eq!(s.emitidos, vec!["moeda".to_string()]);
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(1.0));
        c.flush();
        assert!(c.get(2).is_none());
        assert!(c.get(3).is_some());
    }

    #[test]
    fn par_dispara_uma_vez_mesmo_com_os_dois_lados() {
        let mut e = estado();
        e["regras"][0]["quando"]["evento"] = json!("colisao");
        e["regras"][0]["fazer"] = json!([{"somar":{"variavel":"pontos","valor":1}}]);
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        aplicar(&r, &mut c, &et, &[ev("colisao", 1, 2), ev("colisao", 2, 1)]).unwrap();
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(1.0));
    }

    #[test]
    fn duas_moedas_no_mesmo_passo_somam_duas() {
        let e = estado();
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        aplicar(&r, &mut c, &et, &[ev("gatilho", 2, 1), ev("gatilho", 3, 1)]).unwrap();
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(2.0));
    }

    #[test]
    fn destruida_nao_dispara_de_novo_e_eventos_alheios_sao_ignorados() {
        let e = estado();
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        let evs = [
            ev("gatilho", 2, 1),
            ev("gatilho", 2, 1),
            ("variavel-mudou".into(), json!({})),
            ev("gatilho", 4, 1),                      // sem etiqueta: não casa
            ("gatilho".into(), json!({"para": "x"})), // malformado: ignora
        ];
        let s = aplicar(&r, &mut c, &et, &evs).unwrap();
        assert_eq!(s.destruidos, vec![2]);
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(1.0));
    }

    #[test]
    fn tipo_de_evento_precisa_bater() {
        let e = estado(); // regra é de gatilho
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        let s = aplicar(&r, &mut c, &et, &[ev("colisao", 2, 1)]).unwrap();
        assert_eq!(s, Saida::default());
    }

    #[test]
    fn definir_muda_a_variavel() {
        let mut e = estado();
        e["regras"][0]["fazer"] = json!([{"definir":{"variavel":"fim","valor":true}}]);
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        aplicar(&r, &mut c, &et, &[ev("gatilho", 2, 1)]).unwrap();
        assert_eq!(c.var_ler("fim").unwrap(), json!(true));
    }

    fn estado_fim() -> Value {
        json!({
            "vars": {"pontos": 0, "vidas": 1, "fim": false, "msg": "oi"},
            "regras": [
                {"quando":{"evento":"colisao","a":{"etiqueta":"jogador"},"b":{"etiqueta":"moeda"}},
                 "fazer":[{"somar":{"variavel":"vidas","valor":-1}},{"destruir":{"alvo":"b"}}]},
                {"quando":{"evento":"colisao","a":{"etiqueta":"jogador"},"b":{"etiqueta":"moeda"}},
                 "se":[{"variavel":"vidas","op":"<=","valor":0}],
                 "fazer":[{"definir":{"variavel":"fim","valor":true}},{"parar":{}}]}
            ]
        })
    }

    #[test]
    fn condicao_ve_o_efeito_da_regra_anterior_do_mesmo_evento_e_para() {
        let e = estado_fim();
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        let s = aplicar(&r, &mut c, &et, &[ev("colisao", 1, 2)]).unwrap();
        assert!(s.parar);
        assert_eq!(c.var_ler("fim").unwrap(), json!(true));
    }

    #[test]
    fn condicao_falsa_nao_dispara_nem_consome_o_par() {
        let mut e = estado_fim();
        e["vars"]["vidas"] = json!(3);
        let mut c = cena_com(e.clone());
        let r = ler(&e).unwrap();
        let et = Etiquetas::de_cena(&c);
        let s = aplicar(&r, &mut c, &et, &[ev("colisao", 1, 2)]).unwrap();
        assert!(!s.parar);
        assert_eq!(c.var_ler("fim").unwrap(), json!(false));
    }

    #[test]
    fn esperar_continua_depois_e_nao_empilha() {
        let e = json!({"vars": {"n": 0}, "regras": [{"quando": {"evento":"ui","nome":"b"}, "fazer": [
                {"somar":{"variavel":"n","valor":1}}, {"esperar": 0.5},
                {"somar":{"variavel":"n","valor":10}}, {"esperar": 0.5},
                {"somar":{"variavel":"n","valor":100}}]}],
            "interface": [{"id":"b","tipo":"botao","w":40,"h":40}]});
        let regras = ler(&e).unwrap();
        let mut cena = Cena::nova();
        cena.estado = e.clone();
        let et = Etiquetas::de_cena(&cena);
        let mut seq = Sequencias::default();
        let clique = vec![("ui".to_string(), json!({"nome":"b","tipo":"clicou"}))];
        let n = |c: &mut Cena| c.var_ler("n").unwrap().as_f64().unwrap();
        passo(&regras, &mut cena, &et, &clique, &mut seq, 0.1).unwrap();
        assert_eq!(n(&mut cena), 1.0);
        passo(&regras, &mut cena, &et, &clique, &mut seq, 0.25).unwrap();
        assert_eq!(n(&mut cena), 1.0, "não recomeça enquanto espera");
        passo(&regras, &mut cena, &et, &[], &mut seq, 0.25).unwrap();
        assert_eq!(n(&mut cena), 11.0);
        passo(&regras, &mut cena, &et, &[], &mut seq, 0.5).unwrap();
        assert_eq!(n(&mut cena), 111.0);
        assert!(seq.vazio());
        for ruim in [json!(0), json!(-1), json!("1"), json!(601)] {
            let mut x = e.clone();
            x["regras"][0]["fazer"][1] = json!({ "esperar": ruim });
            assert!(ler(&x).is_err());
        }
    }

    #[test]
    fn alvo_relativo_destroi_os_filhos_e_alvo_ruim_e_recusado() {
        let e = json!({"vars": {}, "regras": [{"quando": {"evento":"componente","nome":"transicao.x"},
            "fazer": [{"destruir":{"alvo":"a.filhos"}}]}]});
        let regras = ler(&e).unwrap();
        let mut c = Cena::nova();
        c.estado = e.clone();
        let p = c
            .create(&json!({"nome":"p","Transform":{"x":0,"y":0}}))
            .unwrap();
        let f = c
            .create(&json!({"nome":"f","Transform":{"x":0,"y":0},"Pai":{"id":p}}))
            .unwrap();
        let et = Etiquetas::de_cena(&c);
        let ev = vec![(
            "componente".to_string(),
            json!({"nome":"transicao.x","entidade":p}),
        )];
        let s = aplicar(&regras, &mut c, &et, &ev).unwrap();
        assert_eq!(s.destruidos, vec![f]);
        let mut ruim = e.clone();
        ruim["regras"][0]["fazer"][0]["destruir"]["alvo"] = json!("a.irmao");
        assert!(ler(&ruim).is_err());
    }

    #[test]
    fn avaliar_operadores_e_tipos() {
        let vars = json!({"vars": {"n": 5, "ok": true, "t": "a"}});
        let cond = |v: &str, op: &str, valor: Value| {
            ler_condicoes(
                Some(&json!([{"variavel": v, "op": op, "valor": valor}])),
                "t",
                &vars["vars"],
            )
        };
        let vale = |v: &str, op: &str, valor: Value| avaliar(&cond(v, op, valor).unwrap(), &vars);
        assert!(vale("n", "==", json!(5)) && vale("n", ">=", json!(5)) && vale("n", "<", json!(6)));
        assert!(!vale("n", ">", json!(5)) && vale("n", "!=", json!(4)));
        assert!(vale("ok", "==", json!(true)) && !vale("ok", "==", json!(false)));
        assert!(vale("t", "==", json!("a")) && vale("t", "!=", json!("b")));
        assert!(cond("n", "<", json!("5")).is_err());
        assert!(cond("ok", "<", json!(true)).is_err());
        assert!(cond("nada", "==", json!(1)).is_err());
        assert!(cond("n", "=~", json!(1)).is_err());
        assert!(ler_condicoes(Some(&json!([])), "t", &vars["vars"]).is_err());
        assert!(avaliar(&[], &vars));
    }

    #[test]
    fn filtrar_vetores_paralelos_pela_mesma_mascara() {
        let ids = vec![1, 2, 3, 4];
        let m = mascara_vivos(&ids, |id| id != 2 && id != 4);
        let (mut a, mut b) = (vec!['a', 'b', 'c', 'd'], vec![10, 20, 30, 40]);
        filtrar(&mut a, &m);
        filtrar(&mut b, &m);
        assert_eq!(a, vec!['a', 'c']);
        assert_eq!(b, vec![10, 30]);
    }

    #[test]
    fn evento_ui_roda_regras_sem_entidades() {
        let estado = json!({
            "vars": {"moedas": 5, "preco": 3, "itens": 0},
            "interface": [{"id":"comprar","tipo":"painel","w":10,"h":10,"clicavel":true}],
            "regras": [
                {"quando":{"evento":"ui","nome":"comprar"},
                 "se":[{"variavel":"moedas","op":">=","valor":3}],
                 "fazer":[{"somar":{"variavel":"moedas","valor":-3}},{"somar":{"variavel":"itens","valor":1}}]},
                {"quando":{"evento":"ui","nome":"comprar","tipo":"entrou"},
                 "fazer":[{"emitir":{"nome":"hover"}}]}
            ]
        });
        let r = ler(&estado).unwrap();
        let mut c = Cena::nova();
        c.estado = estado;
        let et = Etiquetas::default();
        let ev = |t: &str| ("ui".to_string(), json!({"nome":"comprar","tipo":t}));
        let s = aplicar(&r, &mut c, &et, &[ev("clicou"), ev("entrou"), ev("saiu")]).unwrap();
        assert_eq!(c.estado["vars"]["moedas"].as_f64(), Some(2.0));
        assert_eq!(c.estado["vars"]["itens"].as_f64(), Some(1.0));
        assert_eq!(s.emitidos, vec!["hover".to_string()]);
        // Sem moedas suficientes: a condição barra a compra.
        let s = aplicar(&r, &mut c, &et, &[ev("clicou")]).unwrap();
        assert_eq!(c.estado["vars"]["itens"].as_f64(), Some(1.0));
        assert!(s.emitidos.is_empty());
    }

    #[test]
    fn acao_pintar_muda_o_tile_no_ponto_e_ignora_o_resto() {
        let estado = json!({
            "vars": {"n": 0},
            "interface": [{"id":"b","tipo":"botao","w":40,"h":40}],
            "regras": [{"quando":{"evento":"ui","nome":"b"},"fazer":[
                {"pintar":{"mapa":"chao","x":15,"y":5,"valor":0}},
                {"pintar":{"mapa":"nao_existe","x":1,"y":1,"valor":0}},
                {"pintar":{"mapa":"chao","x":1,"y":1,"valor":9}}]}]
        });
        let r = ler(&estado).unwrap();
        let mut c = Cena::nova();
        c.estado = estado;
        let id = c
            .create(&json!({"nome":"chao","Transform":{"x":0,"y":0},
                "Tiles":{"tamanho":10,"colunas":2,"linhas":1,"dados":[1,1],"paleta":[{"solido":true}]}}))
            .unwrap();
        let ev = ("ui".to_string(), json!({"nome":"b","tipo":"clicou"}));
        aplicar(&r, &mut c, &Etiquetas::default(), &[ev]).unwrap();
        assert_eq!(c.tile_em(id, 15.0, 5.0), 0.0, "pintou a segunda célula");
        assert_eq!(
            c.tile_em(id, 5.0, 5.0),
            1.0,
            "valor fora da paleta não mexe"
        );
    }

    #[test]
    fn pintar_com_chave_ou_alvo_invalido_da_erro() {
        let base = |p: serde_json::Value| {
            ler(
                &json!({"vars":{"n":0},"interface":[{"id":"b","tipo":"botao","w":4,"h":4}],
                "regras":[{"quando":{"evento":"ui","nome":"b"},"fazer":[{"pintar":p}]}]}),
            )
        };
        assert!(base(json!({"mapa":"c","x":1,"y":1,"valor":0})).is_ok());
        assert!(base(json!({"x":1,"y":1,"valor":0})).is_err(), "sem mapa");
        assert!(base(json!({"mapa":"c","x":1,"y":1,"valor":-1})).is_err());
        assert!(base(json!({"mapa":"c","x":1,"y":1,"valor":0,"z":2})).is_err());
        assert!(
            base(json!({"mapa":"c","em":"a","valor":0})).is_err(),
            "evento ui não tem entidades"
        );
    }

    #[test]
    fn acao_animar_forca_a_animacao_pelo_nome_da_entidade() {
        let estado = json!({
            "vars": {"n": 0},
            "interface": [{"id":"b","tipo":"botao","w":40,"h":40}],
            "regras": [{"quando":{"evento":"ui","nome":"b"},"fazer":[
                {"animar":{"alvo":"heroi","nome":"ataque"}}]},
              {"quando":{"evento":"componente","nome":"animacao.golpe"},"fazer":[{"somar":{"variavel":"n","valor":1}}]}]
        });
        let r = ler(&estado).unwrap();
        let mut c = Cena::nova();
        c.estado = estado;
        let id = c
            .create(
                &json!({"nome":"heroi","Transform":{"x":0,"y":0},"Animacao":{"atual":"parado",
                "animacoes":{"parado":{"quadros":1},"ataque":{"quadros":2,"repetir":false}}}}),
            )
            .unwrap();
        let ev = ("ui".to_string(), json!({"nome":"b","tipo":"clicou"}));
        aplicar(&r, &mut c, &Etiquetas::default(), &[ev]).unwrap();
        let a = c.get(id).unwrap().componente("Animacao").unwrap();
        assert_eq!(a["atual"], "ataque");
        assert_eq!(a["_forca"], true);
    }

    #[test]
    fn acao_ritmo_abranda_o_alvo_e_confere_os_valores() {
        let estado = |p: serde_json::Value| {
            json!({"vars": {"n": 0}, "interface": [{"id":"b","tipo":"botao","w":40,"h":40}],
                "regras": [{"quando":{"evento":"ui","nome":"b"},"fazer":[{"ritmo": p}]}]})
        };
        let bom = estado(json!({"alvo": "lobo", "valor": 0.25, "duracao": 2}));
        let r = ler(&bom).unwrap();
        let mut c = Cena::nova();
        c.estado = bom;
        let id = c
            .create(&json!({"nome":"lobo","Transform":{"x":0,"y":0}}))
            .unwrap();
        let ev = ("ui".to_string(), json!({"nome":"b","tipo":"clicou"}));
        aplicar(&r, &mut c, &Etiquetas::default(), &[ev]).unwrap();
        assert_eq!(c.ritmo(id), 0.25);
        for ruim in [
            json!({"alvo": "lobo"}),
            json!({"valor": 1}),
            json!({"alvo": "lobo", "valor": 5}),
            json!({"alvo": "lobo", "valor": 1, "duracao": "x"}),
            json!({"alvo": "a", "valor": 1}),
            json!({"alvo": "lobo", "valor": 1, "z": 1}),
        ] {
            assert!(ler(&estado(ruim.clone())).is_err(), "{ruim}");
        }
    }

    #[test]
    fn animar_com_chave_ou_alvo_invalido_da_erro() {
        let base = |p: serde_json::Value| {
            ler(
                &json!({"vars":{"n":0},"interface":[{"id":"b","tipo":"botao","w":4,"h":4}],
                "regras":[{"quando":{"evento":"ui","nome":"b"},"fazer":[{"animar":p}]}]}),
            )
        };
        assert!(base(json!({"alvo":"heroi","nome":"x"})).is_ok());
        assert!(base(json!({"nome":"x"})).is_err(), "sem alvo");
        assert!(base(json!({"alvo":"heroi"})).is_err(), "sem nome");
        assert!(
            base(json!({"alvo":"a","nome":"x"})).is_err(),
            "evento ui não tem entidades"
        );
        assert!(base(json!({"alvo":"heroi","nome":"x","z":1})).is_err());
    }

    #[test]
    fn acao_pausar_marca_a_saida_so_no_clique_do_botao() {
        let estado = json!({
            "vars": {"n": 0},
            "interface": [{"id":"btn_pausa","tipo":"botao","w":40,"h":40}],
            "regras": [{"quando":{"evento":"ui","nome":"btn_pausa"},"fazer":[{"pausar":{}}]}]
        });
        let r = ler(&estado).unwrap();
        let mut c = Cena::nova();
        c.estado = estado;
        let et = Etiquetas::default();
        let ev = |t: &str| ("ui".to_string(), json!({"nome":"btn_pausa","tipo":t}));
        assert!(!aplicar(&r, &mut c, &et, &[ev("entrou")]).unwrap().pausar);
        let s = aplicar(&r, &mut c, &et, &[ev("clicou")]).unwrap();
        assert!(s.pausar && !s.parar);
    }

    #[test]
    fn evento_ui_e_conferido_na_carga() {
        let base = |q: Value, f: Value| {
            json!({
                "vars": {"n": 0},
                "interface": [{"id":"ok","tipo":"painel","w":1,"h":1,"clicavel":true}],
                "regras": [{"quando": q, "fazer": f}]
            })
        };
        let soma = json!([{"somar":{"variavel":"n","valor":1}}]);
        assert!(ler(&base(json!({"evento":"ui","nome":"ok"}), soma.clone())).is_ok());
        assert!(
            ler(&base(json!({"evento":"ui","nome":"nada"}), soma.clone()))
                .unwrap_err()
                .contains("nada")
        );
        assert!(ler(&base(json!({"evento":"ui"}), soma.clone()))
            .unwrap_err()
            .contains("nome"));
        assert!(ler(&base(
            json!({"evento":"ui","nome":"ok","tipo":"x"}),
            soma.clone()
        ))
        .unwrap_err()
        .contains("tipo"));
        assert!(ler(&base(
            json!({"evento":"ui","nome":"ok"}),
            json!([{"destruir":{"alvo":"a"}}])
        ))
        .unwrap_err()
        .contains("ui"));
    }

    #[test]
    fn alternar_inverte_booleana_e_recusa_outros_tipos() {
        let estado = json!({"vars": {"som": true, "n": 1},
            "interface": [{"id":"b","tipo":"painel","w":1,"h":1,"clicavel":true}],
            "regras": [{"quando":{"evento":"ui","nome":"b"},"fazer":[{"alternar":{"variavel":"som"}}]}]});
        let r = ler(&estado).unwrap();
        let mut c = Cena::nova();
        c.estado = estado;
        let ev = ("ui".to_string(), json!({"nome":"b","tipo":"clicou"}));
        aplicar(&r, &mut c, &Etiquetas::default(), std::slice::from_ref(&ev)).unwrap();
        assert_eq!(c.estado["vars"]["som"], json!(false));
        aplicar(&r, &mut c, &Etiquetas::default(), &[ev]).unwrap();
        assert_eq!(c.estado["vars"]["som"], json!(true));
        let ruim = json!({"vars": {"som": true, "n": 1},
            "interface": [{"id":"b","tipo":"painel","w":1,"h":1,"clicavel":true}],
            "regras": [{"quando":{"evento":"ui","nome":"b"},"fazer":[{"alternar":{"variavel":"n"}}]}]});
        assert!(ler(&ruim).unwrap_err().contains("booleana"));
    }

    #[test]
    fn acoes_e_eventos_de_interface() {
        use crate::interfaces::{Acao as AcaoUi, Pedido};
        let estado = json!({"vars": {"n": 0},
            "interfaces": {"loja": {"elementos": [{"id": "sair", "tipo": "botao", "w": 4, "h": 4}]}},
            "regras": [
                {"quando": {"evento": "ui", "nome": "sair"},
                 "fazer": [{"fechar_interface": {"nome": "loja", "efeito": "zoom", "duracao": 1}},
                           {"abrir_interface": {"nome": "loja"}},
                           {"trocar_interface": {"nome": "loja"}}]},
                {"quando": {"evento": "componente", "nome": "interface.abriu.loja"},
                 "fazer": [{"somar": {"variavel": "n", "valor": 1}}]}]});
        let r = ler(&estado).unwrap();
        let Acao::Interface(p) = &r[0].fazer[0] else {
            panic!("ação de interface");
        };
        assert_eq!(
            p,
            &Pedido {
                acao: AcaoUi::Fechar,
                nome: "loja".into(),
                efeito: Some(crate::interfaces::Efeito::Zoom),
                duracao: Some(1.0),
            }
        );
        let erro = |acao: Value| {
            let mut e = estado.clone();
            e["regras"] = json!([{"quando": {"evento": "ui", "nome": "sair"}, "fazer": [acao]}]);
            ler(&e).unwrap_err()
        };
        assert!(erro(json!({"abrir_interface": {"nome": "mapa"}})).contains("\"mapa\""));
        assert!(erro(json!({"abrir_interface": {}})).contains("`nome`"));
        assert!(erro(json!({"fechar_interface": {"nome": "loja", "x": 1}})).contains("\"x\""));
        assert!(
            erro(json!({"trocar_interface": {"nome": "loja", "efeito": "x"}})).contains("fade")
        );
        assert!(
            erro(json!({"abrir_interface": {"nome": "loja", "duracao": 9}})).contains("duracao")
        );
        let mut e = estado.clone();
        e["regras"][1]["quando"]["nome"] = json!("interface.abriu.mapa");
        assert!(ler(&e).unwrap_err().contains("interface.abriu.mapa"));
    }

    #[test]
    fn com_o_jogo_congelado_so_andam_as_esperas_da_interface() {
        let mut seq = Sequencias(vec![
            Pendente {
                regra: 0,
                prox: 0,
                par: (0, 0),
                resta: 1.0,
            },
            Pendente {
                regra: 0,
                prox: 0,
                par: (3, 4),
                resta: 1.0,
            },
        ]);
        assert!(seq.de_interface());
        let jogo = seq.tirar_do_jogo();
        assert_eq!((seq.0.len(), jogo.0.len()), (1, 1));
        assert!(!jogo.de_interface());
        seq.juntar(jogo);
        assert_eq!(seq.0.len(), 2);
    }
}
