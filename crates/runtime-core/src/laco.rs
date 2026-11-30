//! Loop de passo fixo com acumulador (mesma política do `Engine` JS): cada quadro soma no máximo `max_delta`
//! segundos, roda no máximo `max_passos` passos de `DT` e descarta o excedente em `tempo_perdido`.
//! O hospedeiro chama `avancar` uma vez por quadro e desenha usando `fracao` para interpolar.

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};

/// Passo fixo da lógica (1/60 s), igual ao `Engine.dt`.
pub const DT: f64 = 1.0 / 60.0;

#[derive(Debug, Clone)]
pub(crate) struct Laco {
    pub(crate) acum: f64,
    pub(crate) max_delta: f64,
    pub(crate) max_passos: u32,
    pub(crate) perdido: f64,
    pub(crate) pendentes: u32,
}

impl Default for Laco {
    fn default() -> Self {
        Laco {
            acum: 0.0,
            max_delta: 0.25,
            max_passos: 5,
            perdido: 0.0,
            pendentes: 0,
        }
    }
}

/// Resultado de um quadro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Avanco {
    /// Passos de lógica rodados neste quadro.
    pub passos: u32,
    /// Sobra do acumulador como fração do passo (0 a 1), para interpolar o desenho.
    pub fracao: f64,
}

impl Cena {
    /// Ajusta a política de atraso (`maxDelta` em segundos e `maxPassos` por quadro, ambos > 0).
    pub fn definir_laco(&mut self, max_delta: f64, max_passos: u32) -> Result<(), Erro> {
        if !(max_delta.is_finite() && max_delta > 0.0 && max_passos > 0) {
            return Err(Erro::novo(
                Codigo::PassoDtInvalido,
                "definir_laco: max_delta > 0 e max_passos > 0".to_string(),
            ));
        }
        self.laco.max_delta = max_delta;
        self.laco.max_passos = max_passos;
        Ok(())
    }

    /// Segundos de jogo descartados por atraso desde o início (aba em segundo plano ou aparelho lento).
    pub fn tempo_perdido(&self) -> f64 {
        self.laco.perdido
    }

    /// Começa um quadro: acumula `delta` (cortado em `max_delta`), decide quantos passos fixos cabem (no máximo
    /// `max_passos`; o excedente vira `tempo_perdido`) e devolve esse número. Os passos são executados depois,
    /// um a um, com `passo_pendente` — o hospedeiro pode rodar os scripts entre eles (cadência por passo, como no JS).
    pub fn preparar_quadro(&mut self, delta: f64) -> Result<u32, Erro> {
        if !(delta.is_finite() && delta >= 0.0) {
            return Err(Erro::novo(
                Codigo::PassoDtInvalido,
                format!(
                    "avancar(delta): delta precisa ser um número finito >= 0 (recebeu {delta})"
                ),
            ));
        }
        let mut delta = delta;
        if delta > self.laco.max_delta {
            self.laco.perdido += delta - self.laco.max_delta;
            delta = self.laco.max_delta;
        }
        self.laco.acum += delta;
        let mut n = 0;
        while self.laco.acum >= DT && n < self.laco.max_passos {
            self.laco.acum -= DT;
            n += 1;
        }
        if n == self.laco.max_passos && self.laco.acum >= DT {
            self.laco.perdido += self.laco.acum;
            self.laco.acum = 0.0;
        }
        self.laco.pendentes = n;
        Ok(n)
    }

    /// Roda um dos passos decididos por `preparar_quadro`. Devolve `false` quando não há mais nenhum.
    pub fn passo_pendente(&mut self, tela: (f64, f64)) -> Result<bool, Erro> {
        if self.laco.pendentes == 0 {
            return Ok(false);
        }
        self.laco.pendentes -= 1;
        self.passo(DT, tela)?;
        Ok(true)
    }

    /// Fração do passo que sobrou no acumulador (0 a 1), para interpolar o desenho.
    pub fn fracao(&self) -> f64 {
        self.laco.acum / DT
    }

    /// Um quadro inteiro de uma vez (cadência por quadro, sem scripts entre os passos).
    pub fn avancar(&mut self, delta: f64, tela: (f64, f64)) -> Result<Avanco, Erro> {
        let passos = self.preparar_quadro(delta)?;
        while self.passo_pendente(tela)? {}
        Ok(Avanco {
            passos,
            fracao: self.fracao(),
        })
    }
}
