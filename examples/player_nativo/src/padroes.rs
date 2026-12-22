//! Comportamentos nativos que o criador pode desligar: a pausa simples (`P`/Espaço fora do pacote) e o `Esc`.
//!
//! - `estado.pausa_padrao: false`: o player não pausa sozinho; o criador faz a pausa dele (menu `pausa`, ação `pausar`).
//! - `estado.esc: "sair"` (padrão) ou `"nada"`: o que o `Esc` faz quando não há menu. Com menu, `Esc` segue o menu.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Padroes {
    pub pausa_simples: bool,
    pub esc_sai: bool,
    /// `estado.pausa_congela: false`: o jogo segue rodando por trás do menu de pausa.
    pub pausa_congela: bool,
}

impl Default for Padroes {
    fn default() -> Self {
        Self {
            pausa_simples: true,
            esc_sai: true,
            pausa_congela: true,
        }
    }
}

pub fn ler(estado: &Value) -> Result<Padroes, String> {
    let mut p = Padroes::default();
    match estado.get("pausa_padrao") {
        None => {}
        Some(Value::Bool(b)) => p.pausa_simples = *b,
        Some(_) => return Err("cena.json: estado.pausa_padrao deve ser true ou false".into()),
    }
    match estado.get("esc") {
        None => {}
        Some(Value::String(s)) if s == "sair" => p.esc_sai = true,
        Some(Value::String(s)) if s == "nada" => p.esc_sai = false,
        Some(_) => return Err("cena.json: estado.esc deve ser \"sair\" ou \"nada\"".into()),
    }
    match estado.get("pausa_congela") {
        None => {}
        Some(Value::Bool(b)) => p.pausa_congela = *b,
        Some(_) => return Err("cena.json: estado.pausa_congela deve ser true ou false".into()),
    }
    Ok(p)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn padrao_nao_muda_nada() {
        assert_eq!(ler(&json!({})).unwrap(), Padroes::default());
    }

    #[test]
    fn desliga_pausa_e_esc() {
        let p = ler(&json!({"pausa_padrao": false, "esc": "nada"})).unwrap();
        assert!(!p.pausa_simples && !p.esc_sai);
    }

    #[test]
    fn valores_invalidos_dao_erro() {
        assert!(ler(&json!({"pausa_padrao": "nao"})).is_err());
        assert!(ler(&json!({"esc": "fechar"})).is_err());
        assert!(ler(&json!({"pausa_congela": 1})).is_err());
        assert!(!ler(&json!({"pausa_congela": false})).unwrap().pausa_congela);
    }
}
