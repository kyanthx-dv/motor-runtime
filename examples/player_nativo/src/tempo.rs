//! Controle da velocidade do jogo: câmera lenta, aceleração e hit-stop. Sem SDL: testável sozinho.
//!
//! Numa regra (`fazer`):
//! ```json
//! {"velocidade": {"valor": 0.3, "duracao": 2}}   // 30% da velocidade por 2 s (tempo real); depois volta a 1
//! {"velocidade": {"valor": 0.5}}                 // fica em 50% até outra regra mudar
//! {"hit_stop": {"duracao": 0.08}}                // congela o jogo por 0,08 s (impacto de golpe)
//! ```
//! - `valor` de 0 a 4 (1 = normal). A física continua em passos fixos: só chegam menos (ou mais) passos por segundo
//!   e o desenho interpola, então a câmera lenta fica suave.
//! - `duracao` em segundos REAIS (0,01 a 3600 para `velocidade`; até 2 para `hit_stop`).
//! - Um `hit_stop` pedido durante outro, ou até 0,3 s depois dele, é ignorado: uma regra que repete a cada passo (sensor
//!   em que o objeto fica dentro) não trava o jogo.
//! - `hit_stop` vale por cima de `velocidade`; efeitos de tela, menus e o relógio das transições seguem em tempo real.

use serde_json::Value;

pub const VALOR_MAX: f64 = 4.0;
pub const DUR_MIN: f64 = 0.01;
pub const DUR_MAX: f64 = 3600.0;
pub const HIT_STOP_MAX: f64 = 2.0;
/// Depois de um hit-stop, pedidos novos são ignorados por este tempo (segundos reais).
pub const ESFRIAR: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pedido {
    Velocidade { valor: f64, duracao: Option<f64> },
    HitStop(f64),
}

fn numero(corpo: &Value, campo: &str, onde: &str) -> Result<Option<f64>, String> {
    match corpo.get(campo) {
        None => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite())
            .map(Some)
            .ok_or_else(|| format!("{onde}: `{campo}` precisa ser um número")),
    }
}

/// Lê `{"velocidade": {...}}`.
pub fn ler_velocidade(corpo: &Value, onde: &str) -> Result<Pedido, String> {
    let valor = numero(corpo, "valor", onde)?
        .ok_or_else(|| format!("{onde}: velocidade precisa de `valor` (0 a {VALOR_MAX})"))?;
    if !(0.0..=VALOR_MAX).contains(&valor) {
        return Err(format!(
            "{onde}: velocidade.valor deve estar entre 0 e {VALOR_MAX}"
        ));
    }
    let duracao = numero(corpo, "duracao", onde)?;
    if let Some(d) = duracao {
        if !(DUR_MIN..=DUR_MAX).contains(&d) {
            return Err(format!(
                "{onde}: velocidade.duracao deve estar entre {DUR_MIN} e {DUR_MAX} segundos"
            ));
        }
    }
    if valor == 0.0 && duracao.is_none() {
        // Parado para sempre travaria o jogo: nenhuma regra rodaria para desfazer.
        return Err(format!(
            "{onde}: velocidade.valor 0 precisa de `duracao` (senão o jogo trava de vez); use `hit_stop` ou um valor pequeno"
        ));
    }
    Ok(Pedido::Velocidade { valor, duracao })
}

/// Lê `{"hit_stop": {...}}`.
pub fn ler_hit_stop(corpo: &Value, onde: &str) -> Result<Pedido, String> {
    let d = numero(corpo, "duracao", onde)?
        .ok_or_else(|| format!("{onde}: hit_stop precisa de `duracao`"))?;
    if !(DUR_MIN..=HIT_STOP_MAX).contains(&d) {
        return Err(format!(
            "{onde}: hit_stop.duracao deve estar entre {DUR_MIN} e {HIT_STOP_MAX} segundos"
        ));
    }
    Ok(Pedido::HitStop(d))
}

#[derive(Debug, Clone, Copy)]
pub struct Tempo {
    escala: f64,
    /// Segundos reais até a escala voltar a 1 (`None` = fica).
    restante: Option<f64>,
    hit_stop: f64,
    /// Segundos reais em que um novo `hit_stop` é ignorado (evita travar o jogo quando a regra repete a cada passo).
    esfriar: f64,
}

impl Default for Tempo {
    fn default() -> Self {
        Self {
            escala: 1.0,
            restante: None,
            hit_stop: 0.0,
            esfriar: 0.0,
        }
    }
}

impl Tempo {
    pub fn aplicar(&mut self, p: Pedido) {
        match p {
            Pedido::Velocidade { valor, duracao } => {
                self.escala = valor;
                self.restante = duracao;
            }
            Pedido::HitStop(d) => {
                if self.hit_stop <= 0.0 && self.esfriar <= 0.0 {
                    self.hit_stop = d;
                }
            }
        }
    }

    pub fn zerar(&mut self) {
        *self = Self::default();
    }

    /// Gasta `real` segundos de tempo real e devolve quantos segundos de JOGO passam.
    pub fn avancar(&mut self, real: f64) -> f64 {
        if self.hit_stop > 0.0 {
            self.hit_stop -= real;
            if self.hit_stop <= 0.0 {
                self.esfriar = ESFRIAR;
            }
            return 0.0;
        }
        self.esfriar = (self.esfriar - real).max(0.0);
        let jogo = real * self.escala;
        if let Some(r) = &mut self.restante {
            *r -= real;
            if *r <= 0.0 {
                self.escala = 1.0;
                self.restante = None;
            }
        }
        jogo
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn camera_lenta_volta_ao_normal() {
        let mut t = Tempo::default();
        t.aplicar(Pedido::Velocidade {
            valor: 0.5,
            duracao: Some(1.0),
        });
        assert!((t.avancar(0.5) - 0.25).abs() < 1e-9);
        assert!((t.avancar(0.5) - 0.25).abs() < 1e-9);
        assert!((t.avancar(0.5) - 0.5).abs() < 1e-9, "voltou a 1");
    }

    #[test]
    fn sem_duracao_fica() {
        let mut t = Tempo::default();
        t.aplicar(Pedido::Velocidade {
            valor: 2.0,
            duracao: None,
        });
        assert!((t.avancar(10.0) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn hit_stop_congela_e_depois_segue() {
        let mut t = Tempo::default();
        t.aplicar(Pedido::HitStop(0.1));
        assert_eq!(t.avancar(0.05), 0.0);
        assert_eq!(t.avancar(0.06), 0.0);
        assert!((t.avancar(0.05) - 0.05).abs() < 1e-9);
    }

    #[test]
    fn hit_stop_repetido_nao_trava() {
        let mut t = Tempo::default();
        t.aplicar(Pedido::HitStop(0.1));
        t.aplicar(Pedido::HitStop(0.1)); // durante: ignorado
        assert_eq!(t.avancar(0.11), 0.0);
        t.aplicar(Pedido::HitStop(0.1)); // esfriando: ignorado
        assert!(t.avancar(0.05) > 0.0);
        assert!(t.avancar(0.3) > 0.0);
        t.aplicar(Pedido::HitStop(0.1)); // livre de novo
        assert_eq!(t.avancar(0.05), 0.0);
    }

    #[test]
    fn leitura_valida_limites() {
        assert!(ler_velocidade(&json!({"valor": 0.3, "duracao": 2}), "x").is_ok());
        assert!(ler_velocidade(&json!({"valor": 5}), "x").is_err());
        assert!(ler_velocidade(&json!({"valor": -1}), "x").is_err());
        assert!(ler_velocidade(&json!({"valor": 0}), "x").is_err());
        assert!(ler_velocidade(&json!({"valor": 0, "duracao": 1}), "x").is_ok());
        assert!(ler_velocidade(&json!({"duracao": 1}), "x").is_err());
        assert!(ler_velocidade(&json!({"valor": 1, "duracao": 0}), "x").is_err());
        assert!(ler_hit_stop(&json!({"duracao": 0.08}), "x").is_ok());
        assert!(ler_hit_stop(&json!({"duracao": 9}), "x").is_err());
        assert!(ler_hit_stop(&json!({}), "x").is_err());
    }
}
