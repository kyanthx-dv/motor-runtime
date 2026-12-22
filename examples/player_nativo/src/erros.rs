//! Registro de erros de execução (scripts, componentes, regras): o jogo nunca cai por causa deles, e o editor lê
//! este registro para mostrar o botão com o contador e onde cada erro aconteceu.
//!
//! Arquivo (`--erros ARQUIVO`): `{"total": 12, "erros": [{"cena": "principal", "origem": "script jogador.rhai",
//! "mensagem": "...", "contagem": 12}]}`. Mensagens iguais da mesma origem contam em um item só.
use serde_json::json;
use std::path::PathBuf;

/// Itens diferentes guardados (o excedente só entra no total).
const MAX_ITENS: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub cena: String,
    pub origem: String,
    pub mensagem: String,
    pub contagem: u32,
}

#[derive(Debug)]
pub struct Registro {
    itens: Vec<Item>,
    /// Erros além de `MAX_ITENS` itens diferentes.
    extras: u32,
    arquivo: Option<PathBuf>,
    sujo: bool,
}

impl Registro {
    pub fn novo(arquivo: Option<PathBuf>) -> Self {
        Self {
            itens: Vec::new(),
            extras: 0,
            arquivo,
            sujo: false,
        }
    }

    /// Anota um erro. `true` se é uma mensagem nova (quem chamou imprime no console só nessa vez).
    pub fn registrar(&mut self, cena: &str, origem: &str, mensagem: &str) -> bool {
        self.sujo = true;
        if let Some(i) = self
            .itens
            .iter_mut()
            .find(|i| i.cena == cena && i.origem == origem && i.mensagem == mensagem)
        {
            i.contagem = i.contagem.saturating_add(1);
            return false;
        }
        if self.itens.len() >= MAX_ITENS {
            self.extras = self.extras.saturating_add(1);
            return false;
        }
        self.itens.push(Item {
            cena: cena.to_string(),
            origem: origem.to_string(),
            mensagem: mensagem.to_string(),
            contagem: 1,
        });
        true
    }

    pub fn total(&self) -> u32 {
        self.itens
            .iter()
            .fold(self.extras, |t, i| t.saturating_add(i.contagem))
    }

    pub fn itens(&self) -> &[Item] {
        &self.itens
    }

    pub fn json(&self) -> serde_json::Value {
        json!({
            "total": self.total(),
            "erros": self.itens.iter().map(|i| json!({
                "cena": i.cena, "origem": i.origem, "mensagem": i.mensagem, "contagem": i.contagem,
            })).collect::<Vec<_>>(),
        })
    }

    /// Grava o arquivo se há `--erros` e algo mudou. Falha de disco nunca derruba o jogo.
    pub fn gravar(&mut self) {
        if !self.sujo {
            return;
        }
        let Some(a) = &self.arquivo else { return };
        self.sujo = false;
        let tmp = a.with_extension("tmp");
        if std::fs::write(&tmp, self.json().to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, a);
        }
    }
}

impl Drop for Registro {
    fn drop(&mut self) {
        self.gravar();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn repetido_conta_e_so_o_primeiro_e_novo() {
        let mut r = Registro::novo(None);
        assert!(r.registrar("principal", "script a", "x"));
        assert!(!r.registrar("principal", "script a", "x"));
        assert!(
            r.registrar("fase2", "script a", "x"),
            "outra cena é outro item"
        );
        assert!(r.registrar("principal", "regra 1", "x"));
        assert_eq!(r.total(), 4);
        assert_eq!(r.itens()[0].contagem, 2);
    }

    #[test]
    fn excesso_de_itens_diferentes_so_entra_no_total() {
        let mut r = Registro::novo(None);
        for i in 0..MAX_ITENS + 10 {
            r.registrar("c", "o", &format!("m{i}"));
        }
        assert_eq!(r.itens().len(), MAX_ITENS);
        assert_eq!(r.total() as usize, MAX_ITENS + 10);
    }

    #[test]
    fn arquivo_e_gravado_inteiro_e_no_fim() {
        let d = std::env::temp_dir().join(format!("erros_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = d.join("erros.json");
        {
            let mut r = Registro::novo(Some(a.clone()));
            r.registrar("principal", "script jogador.rhai", "erro de sintaxe");
            r.registrar("principal", "script jogador.rhai", "erro de sintaxe");
            r.gravar();
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&a).unwrap()).unwrap();
            assert_eq!(v["total"], 2);
            assert_eq!(v["erros"][0]["origem"], "script jogador.rhai");
            r.registrar("fase2", "regra 0", "outra");
        } // Drop grava o resto.
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&a).unwrap()).unwrap();
        assert_eq!(v["total"], 3);
        let _ = std::fs::remove_dir_all(&d);
    }
}
