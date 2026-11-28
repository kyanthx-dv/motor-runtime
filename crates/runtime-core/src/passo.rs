//! O passo do jogo (`Engine.passo` do JS): liga `jogando`, guarda a posição anterior (`Transform.px/py`), roda os sistemas
//! já portados na mesma ordem do motor (tiles, caminho, hierarquia, física, hierarquia, animação, câmera) e aplica o `flush`.
//! Ficam de fora (ainda sem porte): controles, ui, scripts, tempo, efeitos e matter. Os eventos emitidos ficam em
//! `eventos_pendentes()` para quem hospeda o loop.

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};
use serde_json::Value;

impl Cena {
    /// Um passo de lógica de `dt` segundos. `tela` = (largura, altura) usada pela câmera.
    pub fn passo(&mut self, dt: f64, tela: (f64, f64)) -> Result<(), Erro> {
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
        self.tiles();
        self.caminho(dt);
        self.hierarquia();
        self.fisica(dt);
        self.hierarquia();
        self.animacao(dt);
        self.camera(dt, tela);
        self.flush();
        self.tempo += dt;
        self.passos += 1;
        Ok(())
    }
}
