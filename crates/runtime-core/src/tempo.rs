//! `Systems.tempo`: esperar (`depois`) e animar um campo numérico (`tween`) no relógio do jogo.
//! Diferença de projeto: Rust não guarda funções. Cada `depois`/`tween` leva um `token` (u64) escolhido por quem
//! hospeda o loop; quando o tempo chega, o núcleo emite o evento `tempo` com `{ "token": n }` (na mesma ordem em que o
//! JS chamaria as funções) e o hospedeiro executa o que estiver ligado ao token. Tween só age em campos numéricos de
//! entidades (id, componente, campo); alvos que não são entidades continuam sendo coisa do JS.

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};
use serde_json::{Map, Value};

const MAX: usize = 5000;

#[derive(Debug, Clone)]
pub(crate) struct Espera {
    resta: f64,
    token: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct Tween {
    id: u64,
    comp: String,
    campo: String,
    de: f64,
    para: f64,
    dur: f64,
    t: f64,
    curva: Curva,
    fim: Option<u64>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Curva {
    Linear,
    Entrada,
    Saida,
    Suave,
}

impl Curva {
    fn de(nome: &str) -> Option<Curva> {
        Some(match nome {
            "linear" => Curva::Linear,
            "entrada" => Curva::Entrada,
            "saida" => Curva::Saida,
            "suave" => Curva::Suave,
            _ => return None,
        })
    }
    fn f(self, t: f64) -> f64 {
        match self {
            Curva::Linear => t,
            Curva::Entrada => t * t,
            Curva::Saida => t * (2.0 - t),
            Curva::Suave => t * t * (3.0 - 2.0 * t),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Tempo {
    agenda: Vec<Espera>,
    tweens: Vec<Tween>,
}

fn erro(c: Codigo, msg: String) -> Erro {
    Erro::novo(c, msg)
}

impl Cena {
    fn emitir_token(&mut self, token: u64) {
        let mut m = Map::new();
        m.insert("token".to_string(), Value::from(token));
        self.eventos.push(("tempo".to_string(), Value::Object(m)));
    }

    /// `ctx.depois(seg, fn)`: daqui a `seg` segundos de jogo emite `tempo { token }`.
    pub fn depois(&mut self, seg: f64, token: u64) -> Result<(), Erro> {
        Self::validar_depois(seg)?;
        if self.tempo_estado.agenda.len() >= MAX {
            return Err(erro(
                Codigo::TempoLimite,
                format!("depois: limite de {MAX} temporizadores ativos"),
            ));
        }
        self.tempo_estado.agenda.push(Espera { resta: seg, token });
        Ok(())
    }

    /// Valida os argumentos de um tween sem alterar nada. Devolve o valor atual e a curva.
    pub(crate) fn validar_tween(
        &self,
        id: u64,
        comp: &str,
        campo: &str,
        valor: f64,
        dur: f64,
        curva: &str,
    ) -> Result<(f64, Curva), Erro> {
        let Some(de) = self.numero(id, comp, campo) else {
            return Err(erro(
                Codigo::TweenCampoInvalido,
                format!("tween: \"{campo}\" precisa ser numérico no alvo"),
            ));
        };
        if (comp == "Transform" && campo == "escala") || (comp == "Pai" && campo == "id") {
            return Err(erro(
                Codigo::TweenCampoInvalido,
                format!("tween: \"{campo}\" não pode ser animado no núcleo Rust"),
            ));
        }
        if !valor.is_finite() {
            return Err(erro(
                Codigo::TweenValorInvalido,
                "tween: valor precisa ser um número finito".into(),
            ));
        }
        if !(dur.is_finite() && dur >= 0.0) {
            return Err(erro(
                Codigo::TweenDuracaoInvalida,
                "tween: duração precisa ser um número finito >= 0".into(),
            ));
        }
        let Some(curva) = Curva::de(if curva.is_empty() { "linear" } else { curva }) else {
            return Err(erro(
                Codigo::TweenCurvaInvalida,
                format!("tween: curva desconhecida \"{curva}\""),
            ));
        };
        Ok((de, curva))
    }

    pub(crate) fn validar_depois(seg: f64) -> Result<(), Erro> {
        if !(seg.is_finite() && seg >= 0.0) {
            return Err(erro(
                Codigo::TempoSegundosInvalido,
                "depois(segundos, fn): segundos precisa ser um número finito >= 0".into(),
            ));
        }
        Ok(())
    }

    /// Quantos temporizadores e animações ainda cabem.
    pub(crate) fn folga_tempo(&self) -> (usize, usize) {
        (
            MAX.saturating_sub(self.tempo_estado.agenda.len()),
            MAX.saturating_sub(self.tempo_estado.tweens.len()),
        )
    }

    /// `ctx.tween(alvo, campo, valor, dur, curva, fim)` com alvo = campo numérico de uma entidade.
    /// Um tween novo no mesmo campo substitui o antigo (o `fim` antigo nunca dispara).
    #[allow(clippy::too_many_arguments)]
    pub fn tween(
        &mut self,
        id: u64,
        comp: &str,
        campo: &str,
        valor: f64,
        dur: f64,
        curva: &str,
        fim: Option<u64>,
    ) -> Result<(), Erro> {
        let (de, curva) = self.validar_tween(id, comp, campo, valor, dur, curva)?;
        self.tempo_estado
            .tweens
            .retain(|t| !(t.id == id && t.comp == comp && t.campo == campo));
        if dur == 0.0 {
            self.definir_numero(id, comp, campo, valor);
            if let Some(f) = fim {
                self.tempo_estado.agenda.push(Espera {
                    resta: 0.0,
                    token: f,
                });
            }
            return Ok(());
        }
        if self.tempo_estado.tweens.len() >= MAX {
            return Err(erro(
                Codigo::TweenLimite,
                format!("tween: limite de {MAX} animações ativas"),
            ));
        }
        self.tempo_estado.tweens.push(Tween {
            id,
            comp: comp.to_string(),
            campo: campo.to_string(),
            de,
            para: valor,
            dur,
            t: 0.0,
            curva,
            fim,
        });
        Ok(())
    }

    /// Cancela tudo (reiniciar o jogo, trocar de cena, carregar partida): o `_limparTempo` do JS.
    pub fn limpar_tempo(&mut self) {
        self.tempo_estado.agenda.clear();
        self.tempo_estado.tweens.clear();
    }

    pub(crate) fn tempo(&mut self, dt: f64) {
        let mut prontos: Vec<u64> = Vec::new();
        let agenda = std::mem::take(&mut self.tempo_estado.agenda);
        for mut a in agenda {
            a.resta -= dt;
            if a.resta <= 1e-9 {
                prontos.push(a.token);
            } else {
                self.tempo_estado.agenda.push(a);
            }
        }
        let mut tweens = std::mem::take(&mut self.tempo_estado.tweens);
        tweens.retain_mut(|t| {
            t.t = t.dur.min(t.t + dt);
            let k = t.t / t.dur;
            let v = t.de + (t.para - t.de) * if k >= 1.0 { 1.0 } else { t.curva.f(k) };
            self.definir_numero(t.id, &t.comp, &t.campo, v);
            if k >= 1.0 {
                if let Some(f) = t.fim {
                    prontos.push(f);
                }
                false
            } else {
                true
            }
        });
        // tweens criados durante o laço não existem (nada roda aqui), então só devolvemos os que sobraram
        tweens.append(&mut self.tempo_estado.tweens);
        self.tempo_estado.tweens = tweens;
        for token in prontos {
            self.emitir_token(token);
        }
    }
}
