//! O passo do jogo (`Engine.passo` do JS): liga `jogando`, guarda a posição anterior (`Transform.px/py`), roda os sistemas
//! já portados na mesma ordem do motor (controles, tiles, caminho, hierarquia, física, hierarquia, animação, câmera) e aplica o `flush`.
//! Ficam de fora (ainda sem porte): ui, scripts, efeitos e matter. Os eventos emitidos ficam em
//! `eventos_pendentes()` para quem hospeda o loop.

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};
use serde_json::Value;

impl Cena {
    /// Um passo de lógica de `dt` segundos. `tela` = (largura, altura) usada pela câmera.
    pub fn passo(&mut self, dt: f64, tela: (f64, f64)) -> Result<(), Erro> {
        self.passo_marcado(dt, tela, &mut |_| {})
    }

    /// O mesmo passo, chamando `marca(fase)` ao fim de cada fase (e de cada etapa da física). Serve só para medir
    /// onde o tempo vai; `passo` usa uma marca vazia. A ordem e o efeito são os de `passo`.
    pub fn passo_marcado(
        &mut self,
        dt: f64,
        tela: (f64, f64),
        marca: &mut dyn FnMut(&'static str),
    ) -> Result<(), Erro> {
        if !(dt.is_finite() && dt > 0.0) {
            return Err(Erro::novo(
                Codigo::PassoDtInvalido,
                format!("passo(dt): dt precisa ser um número finito maior que 0 (recebeu {dt})"),
            ));
        }
        self.jogando = true;
        for id in self.query(&["Transform"]) {
            let Some((x, y)) = self.entidades.get(&id).and_then(|e| e.transform) else {
                continue;
            };
            if let Some(Value::Object(t)) = self.comp_mut(id, "Transform") {
                t.insert("px".to_string(), Value::from(x));
                t.insert("py".to_string(), Value::from(y));
            }
        }
        marca("px_py (Transform.px/py em Value)");
        self.controles(dt);
        marca("controles");
        self.tempo(dt);
        marca("tempo");
        self.tiles();
        marca("tiles");
        self.caminho(dt);
        marca("caminho");
        self.hierarquia();
        marca("hierarquia (1a)");
        self.fisica_marcado(dt, marca);
        self.hierarquia();
        marca("hierarquia (2a)");
        self.animacao(dt);
        marca("animacao");
        self.camera(dt, tela);
        marca("camera");
        self.flush();
        self.tempo += dt;
        self.passos += 1;
        marca("flush e contadores");
        Ok(())
    }
}

impl Cena {
    /// `Systems.controles`: `Controller` + `Velocity` aceleram pelos eixos de `entrada` e a velocidade é limitada a
    /// `velMax` sem mudar a direção. `aceleracao`/`velMax` ausentes ou 0 usam 1500 / 300 (como o `||` do JS).
    pub(crate) fn controles(&mut self, dt: f64) {
        let (ax, ay) = self.entrada;
        for id in self.query(&["Controller", "Velocity"]) {
            let ou = |s: &Self, campo: &str, padrao: f64| match s.numero(id, "Controller", campo) {
                Some(v) if v != 0.0 && !v.is_nan() => v,
                _ => padrao,
            };
            let acc = ou(self, "aceleracao", 1500.0);
            let vm = ou(self, "velMax", 300.0);
            if let Some(v) = self.velocity_mut(id) {
                v.0 += ax * acc * dt;
                v.1 += ay * acc * dt;
                let s = v.0.hypot(v.1);
                if s > vm {
                    v.0 *= vm / s;
                    v.1 *= vm / s;
                }
            }
        }
    }
}
