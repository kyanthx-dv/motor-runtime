//! `Sprite.espelhar: "auto"`: o sprite vira para o lado em que anda. Opcional; sem isso nada muda.
//! A arte é desenhada olhando para a direita; `Sprite.olha: "esquerda"` avisa que ela olha para a esquerda.

use std::collections::HashMap;

/// Deslocamento mínimo (px lógicos) entre dois quadros para contar como andar.
const MINIMO: f64 = 0.05;
/// Acima disso é teleporte (nova fase, respawn): não decide o lado.
const TELEPORTE: f64 = 80.0;

/// Último `x` visto e se a entidade anda para a esquerda.
#[derive(Default)]
pub struct Viradas(HashMap<u64, (f64, bool)>);

impl Viradas {
    /// Atualiza com a posição atual e devolve se o sprite deve sair espelhado (por causa do auto).
    pub fn atualizar(&mut self, id: u64, x: f64, olha_esquerda: bool) -> bool {
        let e = self.0.entry(id).or_insert((x, false));
        let d = x - e.0;
        if d.abs() > TELEPORTE {
            e.0 = x;
        } else if d.abs() >= MINIMO {
            e.0 = x;
            e.1 = d < 0.0;
        }
        e.1 ^ olha_esquerda
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vira_para_a_esquerda_e_volta() {
        let mut v = Viradas::default();
        assert!(!v.atualizar(1, 100.0, false));
        assert!(v.atualizar(1, 99.0, false));
        assert!(v.atualizar(1, 99.0, false), "parado mantém o lado");
        assert!(!v.atualizar(1, 101.0, false));
    }

    #[test]
    fn arte_que_olha_para_a_esquerda_inverte() {
        let mut v = Viradas::default();
        assert!(v.atualizar(2, 10.0, true));
        assert!(!v.atualizar(2, 9.0, true));
    }

    #[test]
    fn teleporte_nao_vira() {
        let mut v = Viradas::default();
        v.atualizar(3, 500.0, false);
        assert!(!v.atualizar(3, 20.0, false));
    }
}
