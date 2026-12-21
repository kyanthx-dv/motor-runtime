//! Configuração de tela de um jogo (`estado.tela`): como a tela lógica de 800x450 se ajusta à janela, quais tamanhos
//! de janela o jogador pode escolher e se o jogo abre em tela cheia. Sem SDL; o `render_sdl` aplica o modo.
//!
//! ```json
//! "tela": { "modo": "caber", "resolucoes": [[800, 450], [1280, 720], [1920, 1080]], "tela_cheia": false }
//! ```
//!
//! Modos: `caber` (padrão: inteira, com faixas pretas), `inteiro` (como `caber`, mas só com escala inteira: pixel
//! nítido), `esticar` (preenche a janela, deforma), `preencher` (preenche sem deformar, corta as bordas).
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoTela {
    #[default]
    Caber,
    Inteiro,
    Esticar,
    Preencher,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConfigTela {
    pub modo: ModoTela,
    /// Tamanhos de janela (largura, altura) que o jogador pode alternar. Vazio = só o tamanho atual.
    pub resolucoes: Vec<(u32, u32)>,
    pub tela_cheia: bool,
}

const MAX_RESOLUCOES: usize = 16;
const LADO_MIN: u64 = 160;
const LADO_MAX: u64 = 7680;

/// Lê `estado.tela`. Ausente = tudo padrão. Erro de formato = mensagem legível (o jogo não abre).
pub fn ler(estado: &Value) -> Result<ConfigTela, String> {
    let Some(t) = estado.get("tela") else {
        return Ok(ConfigTela::default());
    };
    let o = t.as_object().ok_or("estado.tela precisa ser um objeto")?;
    for k in o.keys() {
        if !["modo", "resolucoes", "tela_cheia"].contains(&k.as_str()) {
            return Err(format!("estado.tela.{k}: campo desconhecido"));
        }
    }
    let modo = match o.get("modo").map(|m| m.as_str()) {
        None => ModoTela::Caber,
        Some(Some("caber")) => ModoTela::Caber,
        Some(Some("inteiro")) => ModoTela::Inteiro,
        Some(Some("esticar")) => ModoTela::Esticar,
        Some(Some("preencher")) => ModoTela::Preencher,
        Some(_) => return Err("estado.tela.modo: use caber, inteiro, esticar ou preencher".into()),
    };
    let mut resolucoes = Vec::new();
    if let Some(r) = o.get("resolucoes") {
        let lista = r
            .as_array()
            .ok_or("estado.tela.resolucoes precisa ser uma lista")?;
        if lista.len() > MAX_RESOLUCOES {
            return Err(format!(
                "estado.tela.resolucoes: no máximo {MAX_RESOLUCOES}"
            ));
        }
        for (i, par) in lista.iter().enumerate() {
            let lado = |n: usize| {
                par.get(n)
                    .and_then(Value::as_u64)
                    .filter(|v| (LADO_MIN..=LADO_MAX).contains(v))
            };
            match (par.as_array().filter(|a| a.len() == 2), lado(0), lado(1)) {
                (Some(_), Some(w), Some(h)) => resolucoes.push((w as u32, h as u32)),
                _ => {
                    return Err(format!(
                        "estado.tela.resolucoes[{i}]: precisa ser [largura, altura] de {LADO_MIN} a {LADO_MAX}"
                    ))
                }
            }
        }
    }
    let tela_cheia = match o.get("tela_cheia") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or("estado.tela.tela_cheia precisa ser true ou false")?,
    };
    Ok(ConfigTela {
        modo,
        resolucoes,
        tela_cheia,
    })
}

impl ConfigTela {
    /// Próxima resolução da lista depois de `atual` (volta ao começo no fim); `None` se a lista está vazia.
    pub fn proxima(&self, atual: usize) -> Option<(usize, (u32, u32))> {
        if self.resolucoes.is_empty() {
            return None;
        }
        let i = (atual + 1) % self.resolucoes.len();
        Some((i, self.resolucoes[i]))
    }
}

/// Escala e deslocamento (em pixels da janela) para desenhar a tela lógica `(lw, lh)` numa janela `(jw, jh)`.
/// `esticar` devolve escalas diferentes em x e y; `inteiro` arredonda para baixo (mínimo 1).
pub fn ajuste(modo: ModoTela, logica: (u32, u32), janela: (u32, u32)) -> ((f32, f32), (f32, f32)) {
    let (lw, lh) = (logica.0.max(1) as f32, logica.1.max(1) as f32);
    let (jw, jh) = (janela.0.max(1) as f32, janela.1.max(1) as f32);
    let (sx, sy) = (jw / lw, jh / lh);
    let escala = match modo {
        ModoTela::Esticar => (sx, sy),
        ModoTela::Caber => (sx.min(sy), sx.min(sy)),
        ModoTela::Preencher => (sx.max(sy), sx.max(sy)),
        ModoTela::Inteiro => {
            let s = sx.min(sy).floor().max(1.0);
            (s, s)
        }
    };
    let desloc = ((jw - lw * escala.0) / 2.0, (jh - lh * escala.1) / 2.0);
    (escala, desloc)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn sem_tela_e_tudo_padrao() {
        assert_eq!(ler(&json!({})).unwrap(), ConfigTela::default());
    }

    #[test]
    fn le_modo_resolucoes_e_tela_cheia() {
        let c = ler(&json!({"tela": {"modo": "preencher", "resolucoes": [[800, 450], [1280, 720]], "tela_cheia": true}})).unwrap();
        assert_eq!(c.modo, ModoTela::Preencher);
        assert_eq!(c.resolucoes, vec![(800, 450), (1280, 720)]);
        assert!(c.tela_cheia);
    }

    #[test]
    fn recusa_formatos_errados_com_mensagem() {
        for ruim in [
            json!({"tela": 3}),
            json!({"tela": {"modo": "zoom"}}),
            json!({"tela": {"modo": 1}}),
            json!({"tela": {"resolucoes": "x"}}),
            json!({"tela": {"resolucoes": [[800]]}}),
            json!({"tela": {"resolucoes": [[800, 450, 1]]}}),
            json!({"tela": {"resolucoes": [[10, 450]]}}),
            json!({"tela": {"resolucoes": [[800.5, 450]]}}),
            json!({"tela": {"resolucoes": [[99999, 450]]}}),
            json!({"tela": {"tela_cheia": "sim"}}),
            json!({"tela": {"outro": 1}}),
        ] {
            let e = ler(&ruim).unwrap_err();
            assert!(e.contains("estado.tela"), "{ruim}: {e}");
        }
        let muitas: Vec<_> = (0..17).map(|_| json!([800, 450])).collect();
        assert!(ler(&json!({"tela": {"resolucoes": muitas}})).is_err());
    }

    #[test]
    fn proxima_resolucao_da_a_volta() {
        let c = ConfigTela {
            resolucoes: vec![(800, 450), (1280, 720), (1920, 1080)],
            ..Default::default()
        };
        assert_eq!(c.proxima(0), Some((1, (1280, 720))));
        assert_eq!(c.proxima(2), Some((0, (800, 450))));
        assert_eq!(ConfigTela::default().proxima(0), None);
    }

    #[test]
    fn ajuste_de_cada_modo_numa_janela_larga() {
        let l = (800, 450);
        let j = (1700, 800);
        let (e, d) = ajuste(ModoTela::Caber, l, j);
        assert!((e.0 - 800.0 / 450.0 * 0.0 - 1.7777).abs() < 0.01 && e.0 == e.1);
        assert!(d.0 > 0.0 && d.1.abs() < 0.01, "faixas só dos lados");
        let (e, _) = ajuste(ModoTela::Esticar, l, j);
        assert!((e.0 - 2.125).abs() < 1e-4 && (e.1 - 800.0 / 450.0).abs() < 1e-4);
        let (e, d) = ajuste(ModoTela::Preencher, l, j);
        assert!((e.0 - 2.125).abs() < 1e-4 && e.0 == e.1);
        assert!(d.1 < 0.0, "corta em cima e embaixo");
        let (e, _) = ajuste(ModoTela::Inteiro, l, j);
        assert_eq!(e, (1.0, 1.0));
        let (e, _) = ajuste(ModoTela::Inteiro, l, (400, 300));
        assert_eq!(e, (1.0, 1.0), "nunca abaixo de 1");
        assert_eq!(ajuste(ModoTela::Inteiro, l, (2400, 1400)).0, (3.0, 3.0));
    }

    #[test]
    fn ajuste_nao_divide_por_zero() {
        let (e, _) = ajuste(ModoTela::Caber, (0, 0), (0, 0));
        assert!(e.0.is_finite() && e.1.is_finite());
    }
}
