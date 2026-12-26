//! Ações com nome (`estado.acoes`): ligam teclas e botões de controle (gamepad) às ações do jogo. Sem SDL.
//!
//! ```json
//! "acoes": {
//!   "acao":    {"teclas": ["Space", "Z"], "gamepad": ["a"]},     // troca as teclas padrão do botão de ação
//!   "esquerda": {"teclas": ["A", "Left"], "gamepad": ["esquerda"]},
//!   "atacar":  {"teclas": ["J"], "gamepad": ["x", "rb"]}         // ação nova: vira a variável `botao_atacar`
//! }
//! ```
//! - Nomes embutidos: `esquerda`, `direita`, `cima`, `baixo`, `acao`. Se você declarar um, ele SUBSTITUI as teclas e os
//!   botões padrão daquele controle (quem não declara segue como antes: setas/WASD/Espaço, direcional e botão A).
//! - Qualquer outro nome (letras minúsculas, números e `_`, até 16 ações) é uma ação sua: enquanto apertada, a variável
//!   `botao_<nome>` fica `true` (declare-a em `estado.vars`), igual aos botões de toque de mesmo nome.
//! - `teclas`: nomes de tecla do SDL (`A`, `Space`, `Left`, `Return`, `Left Shift`...). `gamepad`: `a`, `b`, `x`, `y`,
//!   `start`, `voltar`, `lb`, `rb`, `lt`, `rt`, `l3`, `r3`, `cima`, `baixo`, `esquerda`, `direita`.
//! - Controle: o analógico esquerdo e o direcional sempre movem o jogador; `start` abre a pausa; nos menus, direcional
//!   navega, `a` confirma e `b` volta.
use serde_json::Value;

pub const EMBUTIDAS: [&str; 5] = ["esquerda", "direita", "cima", "baixo", "acao"];
const MAX_ACOES: usize = 64;
const MAX_FONTES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Botao {
    A,
    B,
    X,
    Y,
    Start,
    Voltar,
    Lb,
    Rb,
    Lt,
    Rt,
    L3,
    R3,
    Cima,
    Baixo,
    Esq,
    Dir,
}

pub fn botao_de(nome: &str) -> Option<Botao> {
    Some(match nome {
        "a" => Botao::A,
        "b" => Botao::B,
        "x" => Botao::X,
        "y" => Botao::Y,
        "start" => Botao::Start,
        "voltar" => Botao::Voltar,
        "lb" => Botao::Lb,
        "rb" => Botao::Rb,
        "lt" => Botao::Lt,
        "rt" => Botao::Rt,
        "l3" => Botao::L3,
        "r3" => Botao::R3,
        "cima" => Botao::Cima,
        "baixo" => Botao::Baixo,
        "esquerda" => Botao::Esq,
        "direita" => Botao::Dir,
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Acao {
    pub teclas: Vec<String>,
    pub pad: Vec<Botao>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    /// Na ordem de `EMBUTIDAS`.
    pub embutidas: [Option<Acao>; 5],
    pub nomeadas: Vec<(String, Acao)>,
}

impl Config {
    pub fn vazia(&self) -> bool {
        self.embutidas.iter().all(Option::is_none) && self.nomeadas.is_empty()
    }
}

fn lista<'a>(
    o: &'a serde_json::Map<String, Value>,
    k: &str,
    onde: &str,
) -> Result<Vec<&'a str>, String> {
    let Some(v) = o.get(k) else {
        return Ok(Vec::new());
    };
    let a = v
        .as_array()
        .filter(|a| a.len() <= MAX_FONTES)
        .ok_or_else(|| format!("{onde}: {k} precisa ser uma lista de até {MAX_FONTES} nomes"))?;
    a.iter()
        .map(|x| {
            x.as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("{onde}: {k} só aceita nomes (texto)"))
        })
        .collect()
}

/// Lê `estado.acoes`. Ausente = `Config` vazia.
pub fn ler(estado: &Value) -> Result<Config, String> {
    let Some(v) = estado.get("acoes") else {
        return Ok(Config::default());
    };
    let m = v
        .as_object()
        .ok_or("estado.acoes precisa ser um objeto {nome: {teclas, gamepad}}")?;
    let mut cfg = Config::default();
    for (nome, def) in m {
        let onde = format!("estado.acoes.{nome}");
        let o = def
            .as_object()
            .ok_or_else(|| format!("{onde}: precisa ser um objeto {{teclas, gamepad}}"))?;
        if let Some(k) = o.keys().find(|k| *k != "teclas" && *k != "gamepad") {
            return Err(format!(
                "{onde}: não tem a chave \"{k}\" (use teclas e gamepad)"
            ));
        }
        let teclas: Vec<String> = lista(o, "teclas", &onde)?
            .into_iter()
            .map(str::to_string)
            .collect();
        let pad = lista(o, "gamepad", &onde)?
            .into_iter()
            .map(|n| {
                botao_de(n).ok_or_else(|| format!("{onde}: botão de gamepad desconhecido \"{n}\""))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let acao = Acao { teclas, pad };
        if let Some(i) = EMBUTIDAS.iter().position(|e| e == nome) {
            cfg.embutidas[i] = Some(acao);
        } else {
            let valido = !nome.is_empty()
                && nome.len() <= 24
                && nome
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !valido {
                return Err(format!(
                    "{onde}: nome inválido (use letras minúsculas, números e _; ou um destes: {})",
                    EMBUTIDAS.join(", ")
                ));
            }
            if cfg.nomeadas.len() >= MAX_ACOES {
                return Err(format!("estado.acoes: no máximo {MAX_ACOES} ações suas"));
            }
            cfg.nomeadas.push((nome.clone(), acao));
        }
    }
    Ok(cfg)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn ausente_e_vazio() {
        assert!(ler(&json!({})).unwrap().vazia());
    }

    #[test]
    fn le_embutidas_e_nomeadas() {
        let c = ler(&json!({"acoes": {
            "acao": {"teclas": ["Space", "Z"], "gamepad": ["a"]},
            "atacar": {"teclas": ["J"], "gamepad": ["x", "rb"]}}}))
        .unwrap();
        let acao = c.embutidas[4].as_ref().unwrap();
        assert_eq!(acao.teclas, vec!["Space", "Z"]);
        assert_eq!(acao.pad, vec![Botao::A]);
        assert!(c.embutidas[0].is_none());
        assert_eq!(c.nomeadas[0].0, "atacar");
        assert_eq!(c.nomeadas[0].1.pad, vec![Botao::X, Botao::Rb]);
        assert!(!c.vazia());
    }

    #[test]
    fn erros_claros() {
        let e = |a: Value| ler(&json!({ "acoes": a })).unwrap_err();
        assert!(e(json!({"atacar": {"gamepad": ["z"]}})).contains("desconhecido"));
        assert!(e(json!({"Atacar": {}})).contains("nome inválido"));
        assert!(e(json!({"atacar": {"tecla": ["J"]}})).contains("não tem a chave"));
        assert!(e(json!({"atacar": {"teclas": "J"}})).contains("lista"));
        assert!(e(json!({"atacar": 3})).contains("objeto"));
    }

    #[test]
    fn limite_de_acoes() {
        let mut m = serde_json::Map::new();
        for i in 0..=MAX_ACOES {
            m.insert(format!("a{i}"), json!({"teclas": ["J"]}));
        }
        assert!(ler(&json!({"acoes": m})).unwrap_err().contains("no máximo"));
    }
}
