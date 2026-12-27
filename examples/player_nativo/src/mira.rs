//! Para onde o jogador mira: o mouse no PC; no celular, o joystick. É o que a lanterna com `aponta: "mouse"` e
//! `e:mira()` usam, para o mesmo jogo servir nos dois sem mudar nada.
//!
//! Vale primeiro o joystick de mira (o que não move o personagem, ou o do `id` pedido) enquanto está puxado. Solto, no
//! celular fica a última direção dele; sem joystick de mira, a do que move. No PC manda o mouse.
use std::collections::BTreeMap;

/// Um joystick neste passo.
#[derive(Debug, Clone, PartialEq)]
pub struct Puxado {
    pub id: String,
    pub move_jogador: bool,
    /// Em radianos (0 = direita, para baixo cresce); `None` = solto.
    pub angulo: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Mira {
    /// Mouse ou último toque, em posição do mundo.
    mouse: (f64, f64),
    celular: bool,
    /// Pelo id: move o jogador?, puxado agora?, última direção.
    joysticks: BTreeMap<String, (bool, bool, Option<f64>)>,
}

impl Mira {
    pub fn passo(&mut self, mouse: (f64, f64), celular: bool, agora: Vec<Puxado>) {
        self.mouse = mouse;
        self.celular = celular;
        self.joysticks
            .retain(|id, _| agora.iter().any(|p| p.id == *id));
        for p in agora {
            let j = self.joysticks.entry(p.id).or_default();
            *j = (p.move_jogador, p.angulo.is_some(), p.angulo.or(j.2));
        }
    }

    pub fn celular(&self) -> bool {
        self.celular
    }

    /// Direção em radianos a partir de `de`. `joystick` vazio = qualquer um. `None` = ainda ninguém mirou.
    pub fn angulo(&self, joystick: &str, de: (f64, f64)) -> Option<f64> {
        let de_mira = || {
            self.joysticks.iter().filter(|(id, j)| {
                if joystick.is_empty() {
                    !j.0
                } else {
                    *id == joystick
                }
            })
        };
        if let Some(a) = de_mira().filter(|(_, j)| j.1).find_map(|(_, j)| j.2) {
            return Some(a);
        }
        let mouse = || {
            let (x, y) = (self.mouse.0 - de.0, self.mouse.1 - de.1);
            (x.hypot(y) > 0.5).then(|| y.atan2(x))
        };
        if !self.celular || self.joysticks.is_empty() {
            return mouse();
        }
        let mut de_mira = de_mira().peekable();
        if de_mira.peek().is_some() {
            return de_mira.find_map(|(_, j)| j.2);
        }
        self.joysticks.values().find_map(|j| j.2)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::f64::consts::PI;

    fn joy(id: &str, move_jogador: bool, angulo: Option<f64>) -> Puxado {
        Puxado {
            id: id.into(),
            move_jogador,
            angulo,
        }
    }

    #[test]
    fn no_pc_e_o_mouse_e_no_celular_o_joystick() {
        let mut m = Mira::default();
        m.passo((10.0, 0.0), false, vec![]);
        assert_eq!(m.angulo("", (0.0, 0.0)), Some(0.0));
        assert_eq!(m.angulo("", (10.0, -5.0)), Some(PI / 2.0));
        assert_eq!(m.angulo("", (10.0, 0.0)), None, "em cima do objeto");
        // Celular: nada até alguém puxar; depois fica a última direção.
        m.passo(
            (10.0, 0.0),
            true,
            vec![joy("andar", true, None), joy("mira", false, None)],
        );
        assert_eq!(m.angulo("", (0.0, 0.0)), None);
        m.passo(
            (9.0, 9.0),
            true,
            vec![joy("andar", true, Some(1.0)), joy("mira", false, Some(2.0))],
        );
        assert_eq!(m.angulo("", (0.0, 0.0)), Some(2.0));
        m.passo(
            (9.0, 9.0),
            true,
            vec![joy("andar", true, Some(1.5)), joy("mira", false, None)],
        );
        assert_eq!(m.angulo("", (0.0, 0.0)), Some(2.0));
        assert_eq!(m.angulo("andar", (0.0, 0.0)), Some(1.5));
        // Só com o de andar, mira para onde se anda; sem nenhum, para o toque.
        m.passo((9.0, 9.0), true, vec![joy("andar", true, None)]);
        assert_eq!(m.angulo("", (0.0, 0.0)), Some(1.5));
        m.passo((0.0, 9.0), true, vec![]);
        assert_eq!(m.angulo("", (0.0, 0.0)), Some(PI / 2.0));
    }
}
