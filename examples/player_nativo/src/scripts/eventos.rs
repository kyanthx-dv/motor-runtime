//! Eventos dos scripts Lua: `quando("botao", "atacar", function(e) ... end)`. Aqui só o que cada gancho escuta e como
//! ele casa com o que aconteceu no passo; quem roda as funções é `scripts::Scripts`.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// O que um `quando`/`a_cada` do arquivo escuta.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Gancho {
    Comecar,
    Passo,
    /// Contato que começa agora; o texto é o nome ou uma etiqueta do outro (vazio = qualquer um).
    Tocar(String),
    /// `(id do elemento, tipo do evento da interface)`.
    Botao(String, String),
    /// `(nome da ação ou do botão de toque, apertou?)`.
    Acao(String, bool),
    /// `(tecla, em minúsculas e com o nome do SDL; apertou?)`.
    Tecla(String, bool),
    Clicado,
    /// Clique num objeto com este nome ou etiqueta.
    ClicadoEm(String),
    /// Um objeto com este nome ou etiqueta (vazio = qualquer um) apareceu (`true`) ou sumiu.
    Vida(bool, String),
    /// O próprio objeto do script acabou de ser destruído.
    Destruido,
    /// O jogo vai sair desta cena, ou a partida acabou.
    FimDaCena,
    /// Clique ou toque em qualquer lugar da tela que não seja da interface; `true` = apertou.
    Tela(bool),
    Aviso(String),
    Evento(String),
    ACada(f64),
}

const TIPOS: &str =
    "comecar, passo, tocar, botao, acao, tecla, clicado, criado, sumiu, destruido, fim_da_cena, tela, aviso, evento";

impl Gancho {
    /// Lê os textos de `quando(tipo, nome, estado, f)`.
    pub(super) fn ler(
        tipo: &str,
        nome: Option<&str>,
        estado: Option<&str>,
    ) -> Result<Self, String> {
        let precisa = |o_que: &str| {
            nome.filter(|n| !n.is_empty())
                .map(str::to_string)
                .ok_or_else(|| format!("quando(\"{tipo}\"): falta {o_que}"))
        };
        let apertou = || match estado {
            None | Some("apertou") => Ok(true),
            Some("soltou") => Ok(false),
            Some(x) => Err(format!(
                "quando(\"{tipo}\"): \"{x}\" não existe (use apertou ou soltou)"
            )),
        };
        let sem_estado = |g: Gancho| match estado {
            Some(x) => Err(format!("quando(\"{tipo}\"): \"{x}\" sobra")),
            None => Ok(g),
        };
        let sozinho = |g: Gancho| match nome {
            Some(x) => Err(format!("quando(\"{tipo}\"): \"{x}\" sobra")),
            None => Ok(g),
        };
        match tipo {
            "comecar" => sozinho(Gancho::Comecar),
            "passo" => sozinho(Gancho::Passo),
            "destruido" => sozinho(Gancho::Destruido),
            "fim_da_cena" => sozinho(Gancho::FimDaCena),
            "clicado" => sem_estado(match nome {
                None | Some("") => Gancho::Clicado,
                Some(n) => Gancho::ClicadoEm(n.to_string()),
            }),
            "criado" | "sumiu" => sem_estado(Gancho::Vida(
                tipo == "criado",
                nome.unwrap_or_default().to_string(),
            )),
            "tela" => sem_estado(Gancho::Tela(match nome {
                None | Some("apertou") => true,
                Some("soltou") => false,
                Some(x) => {
                    return Err(format!(
                        "quando(\"tela\"): \"{x}\" não existe (use apertou ou soltou)"
                    ))
                }
            })),
            "tocar" => sem_estado(Gancho::Tocar(nome.unwrap_or_default().to_string())),
            "botao" => {
                let t = match estado.unwrap_or("tocado") {
                    "tocado" => "clicou",
                    t @ ("clicou" | "segurou" | "apertou" | "soltou" | "entrou" | "saiu") => t,
                    x => {
                        return Err(format!(
                            "quando(\"botao\"): \"{x}\" não existe (use tocado, segurou, apertou, soltou, entrou ou saiu)"
                        ))
                    }
                };
                Ok(Gancho::Botao(precisa("o id do botão")?, t.to_string()))
            }
            "acao" => Ok(Gancho::Acao(precisa("o nome da ação")?, apertou()?)),
            "tecla" => Ok(Gancho::Tecla(
                tecla(&precisa("o nome da tecla")?),
                apertou()?,
            )),
            "aviso" => sem_estado(Gancho::Aviso(precisa("o nome do aviso")?)),
            "evento" => sem_estado(Gancho::Evento(precisa("o nome do evento")?)),
            _ => Err(format!("quando(\"{tipo}\"): não existe (use {TIPOS})")),
        }
    }
}

/// Nome da tecla como o SDL escreve, em minúsculas; aceita os nomes em português.
pub(super) fn tecla(n: &str) -> String {
    let n = n.trim().to_lowercase();
    match n.as_str() {
        "espaco" | "espaço" => "space",
        "esquerda" => "left",
        "direita" => "right",
        "cima" => "up",
        "baixo" => "down",
        "enter" => "return",
        "esc" => "escape",
        "shift" => "left shift",
        "ctrl" => "left ctrl",
        _ => return n,
    }
    .to_string()
}

/// Teclas, botões e toque de um passo, para os ganchos `acao`, `tecla` e `clicado`.
#[derive(Debug, Default, Clone)]
pub struct EntradaScripts {
    /// Ações e botões de toque apertados agora.
    pub acoes: HashSet<String>,
    /// Teclas apertadas agora, com o nome do SDL em minúsculas.
    pub teclas: HashSet<String>,
    /// Clique ou toque que começou agora, em posição do mundo.
    pub toque: Option<(f64, f64)>,
    /// A tela está apertada agora (fora da interface)?
    pub tela: bool,
    /// Onde está o dedo ou o mouse, em posição do mundo.
    pub ponteiro: (f64, f64),
}

/// O que aconteceu no passo, do jeito que os ganchos consultam.
#[derive(Default)]
pub(super) struct Passo {
    /// `(id do elemento, tipo)` da interface.
    ui: Vec<(String, String)>,
    /// `(nome, objeto dono)`; dono 0 = do jogo inteiro.
    componentes: Vec<(String, u64)>,
    /// Avisos mandados no passo anterior.
    pub avisos: Vec<(String, Value)>,
    /// `(nome, apertou?)` do que mudou desde o passo anterior.
    acoes: Vec<(String, bool)>,
    teclas: Vec<(String, bool)>,
    pub toque: Option<(f64, f64)>,
    /// `(apareceu?, dados do objeto)` de quem nasceu ou sumiu desde o passo anterior.
    pub vida: Vec<(bool, Value)>,
    /// A tela foi apertada / solta neste passo.
    tela: (bool, bool),
}

fn mudancas(antes: &HashSet<String>, agora: &HashSet<String>) -> Vec<(String, bool)> {
    let mut m: Vec<(String, bool)> = agora
        .difference(antes)
        .map(|n| (n.clone(), true))
        .chain(antes.difference(agora).map(|n| (n.clone(), false)))
        .collect();
    m.sort();
    m
}

impl Passo {
    pub(super) fn novo(
        eventos: &[(String, Value)],
        avisos: Vec<(String, Value)>,
        antes: &EntradaScripts,
        agora: &EntradaScripts,
    ) -> Passo {
        let texto = |d: &Value, k: &str| d.get(k).and_then(Value::as_str).map(str::to_string);
        let mut p = Passo {
            avisos,
            acoes: mudancas(&antes.acoes, &agora.acoes),
            teclas: mudancas(&antes.teclas, &agora.teclas),
            toque: agora.toque,
            tela: (
                agora.toque.is_some(),
                !agora.tela && (antes.tela || agora.toque.is_some()),
            ),
            ..Passo::default()
        };
        for (tipo, d) in eventos {
            match tipo.as_str() {
                "ui" => p.ui.extend(texto(d, "nome").zip(texto(d, "tipo"))),
                "componente" => p.componentes.extend(
                    texto(d, "nome")
                        .map(|n| (n, d.get("entidade").and_then(Value::as_u64).unwrap_or(0))),
                ),
                _ => {}
            }
        }
        p
    }

    /// Os argumentos de cada vez que o gancho dispara neste passo (`Null` = sem argumento). `dono` = 0 é o script da
    /// cena, que ouve os eventos de todos os objetos.
    pub(super) fn disparos(&self, g: &Gancho, dono: u64) -> Vec<Value> {
        let vezes = |n: usize| vec![Value::Null; n];
        match g {
            Gancho::Botao(id, tipo) => {
                vezes(self.ui.iter().filter(|(i, t)| i == id && t == tipo).count())
            }
            Gancho::Acao(n, ap) => {
                vezes(self.acoes.iter().filter(|(a, b)| a == n && b == ap).count())
            }
            Gancho::Tecla(n, ap) => vezes(
                self.teclas
                    .iter()
                    .filter(|(a, b)| a == n && b == ap)
                    .count(),
            ),
            Gancho::Tela(ap) => vezes(usize::from(if *ap { self.tela.0 } else { self.tela.1 })),
            Gancho::Aviso(n) => self
                .avisos
                .iter()
                .filter(|(a, _)| a == n)
                .map(|(_, v)| v.clone())
                .collect(),
            Gancho::Vida(nasceu, quem) => self
                .vida
                .iter()
                .filter(|(n, o)| n == nasceu && super::eh(o, quem))
                .map(|(_, o)| o.clone())
                .collect(),
            Gancho::Evento(n) => self
                .componentes
                .iter()
                .filter(|(a, de)| a == n && (dono == 0 || *de == 0 || *de == dono))
                .map(|(_, de)| json!(*de))
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// Lista de scripts da própria cena (`estado.scripts`), que rodam sem precisar de um objeto.
pub fn scripts_da_cena(estado: &Value) -> Result<Vec<String>, String> {
    let Some(v) = estado.get("scripts") else {
        return Ok(Vec::new());
    };
    let erro = || {
        format!("estado.scripts precisa ser uma lista de até {MAX_DA_CENA} arquivos .luau ou .rhai")
    };
    let l = v
        .as_array()
        .filter(|l| l.len() <= MAX_DA_CENA)
        .ok_or_else(erro)?;
    let mut nomes: Vec<String> = Vec::new();
    for x in l {
        let n = x.as_str().ok_or_else(erro)?;
        if nomes.iter().any(|a| a == n) {
            return Err(format!("estado.scripts: \"{n}\" está repetido"));
        }
        nomes.push(n.to_string());
    }
    Ok(nomes)
}

pub(super) const MAX_DA_CENA: usize = 16;

/// Segundos que um objeto fica sem encostar para o próximo contato contar como novo (sem isto, um corpo que treme
/// no chão dispararia sem parar).
const FOLGA_CONTATO: f64 = 0.1;

/// Dos que encostam agora, os que não encostavam. Atualiza `vistos`.
pub(super) fn contatos_novos(
    vistos: &mut HashMap<u64, f64>,
    agora: &[u64],
    tempo: f64,
) -> Vec<u64> {
    vistos.retain(|_, t| tempo - *t <= FOLGA_CONTATO + 1e-9);
    let mut novos = Vec::new();
    for id in agora {
        if vistos.insert(*id, tempo).is_none() {
            novos.push(*id);
        }
    }
    novos
}
