//! Configuração de tela de um jogo (`estado.tela`): como a tela lógica de 800x450 se ajusta à janela, quais tamanhos
//! de janela o jogador pode escolher e se o jogo abre em tela cheia. Sem SDL; o `render_sdl` aplica o modo.
//!
//! ```json
//! "tela": { "modo": "caber", "resolucoes": [[800, 450], [1280, 720], [1920, 1080]], "tela_cheia": false }
//! ```
//!
//! Modos: `caber` (padrão: inteira, com faixas pretas), `inteiro` (como `caber`, mas só com escala inteira: pixel
//! nítido), `esticar` (preenche a janela, deforma), `preencher` (preenche sem deformar, corta as bordas).
//!
//! `orientacao`: `horizontal` (padrão, base 800x450) ou `vertical` (base 450x800). O celular fica travado nela e a da
//! cena principal vale para o jogo todo. No celular nunca há faixas pretas: `caber` e `inteiro` viram `expandir`.
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoTela {
    #[default]
    Caber,
    Inteiro,
    Esticar,
    Preencher,
    /// Como `caber`, mas a tela lógica cresce para os lados até a proporção da janela (até 21:9): mostra mais do
    /// mundo em vez de faixas pretas. Combine com `estado.camera`; o HUD continua ancorado à esquerda.
    Expandir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientacao {
    #[default]
    Horizontal,
    Vertical,
}

impl Orientacao {
    /// Tela lógica base desta orientação.
    pub fn base(self) -> (f64, f64) {
        match self {
            Self::Horizontal => (800.0, 450.0),
            Self::Vertical => (450.0, 800.0),
        }
    }

    /// Orientações que o SDL pode usar no celular (`SDL_IOS_ORIENTATIONS`, que também vale no Android).
    pub fn hint(self) -> &'static str {
        match self {
            Self::Horizontal => "LandscapeLeft LandscapeRight",
            Self::Vertical => "Portrait",
        }
    }

    /// `tamanho` com os lados na ordem desta orientação (900x405 vira 405x900 num jogo vertical).
    pub fn virar(self, tamanho: (u32, u32)) -> (u32, u32) {
        let (menor, maior) = (tamanho.0.min(tamanho.1), tamanho.0.max(tamanho.1));
        match self {
            Self::Horizontal => (maior, menor),
            Self::Vertical => (menor, maior),
        }
    }
}

/// Orientação pedida em `estado.tela.orientacao`; valor estranho vale o padrão (quem recusa é `ler`).
pub fn orientacao(estado: &Value) -> Orientacao {
    match estado.pointer("/tela/orientacao").and_then(Value::as_str) {
        Some("vertical") => Orientacao::Vertical,
        _ => Orientacao::Horizontal,
    }
}

/// Base (800x450 ou 450x800) de uma tela lógica que pode ter crescido.
pub fn base_da_tela(tela: (f64, f64)) -> (f64, f64) {
    if tela.0 >= tela.1 {
        Orientacao::Horizontal.base()
    } else {
        Orientacao::Vertical.base()
    }
}

/// A orientação é do jogo, não da cena: o texto de uma cena extra recebe a da cena principal.
pub fn herdar_orientacao(cena: String, principal: &str) -> String {
    const CHAVE: &str = "\"orientacao\"";
    if !cena.contains(CHAVE) && !principal.contains(CHAVE) {
        return cena;
    }
    let (Ok(mut c), Ok(p)) = (
        serde_json::from_str::<Value>(&cena),
        serde_json::from_str::<Value>(principal),
    ) else {
        return cena; // JSON inválido: quem carrega dá o erro com linha e coluna
    };
    let nome = match p.get("estado").map(orientacao).unwrap_or_default() {
        Orientacao::Horizontal => "horizontal",
        Orientacao::Vertical => "vertical",
    };
    let Some(raiz) = c.as_object_mut() else {
        return cena;
    };
    let vazio = || Value::Object(Default::default());
    let tela = raiz
        .entry("estado")
        .or_insert_with(vazio)
        .as_object_mut()
        .map(|e| e.entry("tela").or_insert_with(vazio))
        .and_then(Value::as_object_mut);
    let Some(tela) = tela else {
        return cena;
    };
    tela.insert("orientacao".into(), nome.into());
    c.to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConfigTela {
    pub modo: ModoTela,
    pub orientacao: Orientacao,
    /// Tamanhos de janela (largura, altura) que o jogador pode alternar. Vazio = só o tamanho atual.
    pub resolucoes: Vec<(u32, u32)>,
    /// Quem desenha (`None` = automático). O que não existir no aparelho cai no automático.
    pub renderer: Option<String>,
    pub tela_cheia: bool,
}

const MAX_RESOLUCOES: usize = 16;
const LADO_MIN: u64 = 160;
const LADO_MAX: u64 = 7680;

/// Lê `estado.tela`. Ausente = tudo padrão. Erro de formato = mensagem legível (o jogo não abre).
/// Desenhistas que se pode pedir em `estado.tela.renderer` e em `--renderer`.
pub const RENDERERS: &[&str] = &[
    "auto",
    "opengl",
    "opengles2",
    "direct3d",
    "direct3d11",
    "direct3d12",
    "software",
];

pub fn ler(estado: &Value) -> Result<ConfigTela, String> {
    let Some(t) = estado.get("tela") else {
        return Ok(ConfigTela::default());
    };
    let o = t.as_object().ok_or("estado.tela precisa ser um objeto")?;
    for k in o.keys() {
        if !["modo", "orientacao", "resolucoes", "tela_cheia", "renderer"].contains(&k.as_str()) {
            return Err(format!("estado.tela.{k}: campo desconhecido"));
        }
    }
    let modo = match o.get("modo").map(|m| m.as_str()) {
        None => ModoTela::Caber,
        Some(Some("caber")) => ModoTela::Caber,
        Some(Some("inteiro")) => ModoTela::Inteiro,
        Some(Some("esticar")) => ModoTela::Esticar,
        Some(Some("preencher")) => ModoTela::Preencher,
        Some(Some("expandir")) => ModoTela::Expandir,
        Some(_) => {
            return Err(
                "estado.tela.modo: use caber, inteiro, esticar, preencher ou expandir".into(),
            )
        }
    };
    let orientacao = match o.get("orientacao").map(Value::as_str) {
        None | Some(Some("horizontal")) => Orientacao::Horizontal,
        Some(Some("vertical")) => Orientacao::Vertical,
        Some(_) => return Err("estado.tela.orientacao: use horizontal ou vertical".into()),
    };
    let renderer = match o.get("renderer").map(Value::as_str) {
        None | Some(Some("auto")) => None,
        Some(Some(n)) if RENDERERS.contains(&n) => Some(n.to_string()),
        Some(_) => {
            return Err(format!(
                "estado.tela.renderer: use {}",
                RENDERERS.join(", ")
            ))
        }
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
                (Some(_), Some(w), Some(h)) => {
                    let r = (w as u32, h as u32);
                    // Lista feita para horizontal num jogo que virou vertical: os lados trocam.
                    resolucoes.push(match orientacao {
                        Orientacao::Horizontal => r,
                        Orientacao::Vertical => orientacao.virar(r),
                    });
                }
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
        orientacao,
        resolucoes,
        renderer,
        tela_cheia,
    })
}

impl ConfigTela {
    /// No celular o jogo ocupa sempre a tela toda: os modos com faixas pretas viram `expandir`.
    pub fn para_celular(mut self) -> Self {
        if matches!(self.modo, ModoTela::Caber | ModoTela::Inteiro) {
            self.modo = ModoTela::Expandir;
        }
        self
    }

    /// Próxima resolução da lista depois de `atual` (volta ao começo no fim); `None` se a lista está vazia.
    pub fn proxima(&self, atual: usize) -> Option<(usize, (u32, u32))> {
        if self.resolucoes.is_empty() {
            return None;
        }
        let i = (atual + 1) % self.resolucoes.len();
        Some((i, self.resolucoes[i]))
    }
}

/// Encolhe `(largura, altura)` sem mudar a proporção até a altura caber em `max` (0 = sem limite).
pub fn caber_na_altura(t: (u32, u32), max: u32) -> (u32, u32) {
    if max == 0 || t.1 <= max {
        return t;
    }
    let w = (f64::from(t.0) * f64::from(max) / f64::from(t.1)).round();
    ((w as u32).max(1), max)
}

/// Escala e deslocamento (em pixels da janela) para desenhar a tela lógica `(lw, lh)` numa janela `(jw, jh)`.
/// `esticar` devolve escalas diferentes em x e y; `inteiro` arredonda para baixo (mínimo 1).
pub fn ajuste(modo: ModoTela, logica: (u32, u32), janela: (u32, u32)) -> ((f32, f32), (f32, f32)) {
    let (lw, lh) = (logica.0.max(1) as f32, logica.1.max(1) as f32);
    let (jw, jh) = (janela.0.max(1) as f32, janela.1.max(1) as f32);
    let (sx, sy) = (jw / lw, jh / lh);
    let escala = match modo {
        ModoTela::Esticar => (sx, sy),
        ModoTela::Caber | ModoTela::Expandir => (sx.min(sy), sx.min(sy)),
        ModoTela::Preencher => (sx.max(sy), sx.max(sy)),
        ModoTela::Inteiro => {
            let s = sx.min(sy).floor().max(1.0);
            (s, s)
        }
    };
    let desloc = ((jw - lw * escala.0) / 2.0, (jh - lh * escala.1) / 2.0);
    (escala, desloc)
}

/// Converte um toque normalizado na JANELA (0..1) para normalizado na tela lógica (0..1), descontando faixas e
/// cortes do modo de ajuste. Pode sair de 0..1 (toque nas faixas); quem usa decide o que fazer.
pub fn para_logico(
    modo: ModoTela,
    logica: (u32, u32),
    janela: (u32, u32),
    toque: (f32, f32),
) -> (f32, f32) {
    let (e, d) = ajuste(modo, logica, janela);
    let (jw, jh) = (janela.0.max(1) as f32, janela.1.max(1) as f32);
    let (lw, lh) = (logica.0.max(1) as f32, logica.1.max(1) as f32);
    (
        (toque.0 * jw - d.0) / (e.0 * lw),
        (toque.1 * jh - d.1) / (e.1 * lh),
    )
}

/// Toque/mouse como o SDL entrega -> normalizado na tela lógica (0..1).
///
/// `caber`, `inteiro` e `expandir` usam a tela lógica do SDL, e o próprio SDL já devolve o toque normalizado na área
/// do jogo (sem as faixas): converter de novo deslocaria tudo nos aparelhos com faixas. `esticar` e `preencher`
/// desenham com escala própria (sem `set_scale`/`set_viewport`), então o toque chega normalizado na JANELA e é
/// convertido aqui.
pub fn toque_sdl_para_logico(
    modo: ModoTela,
    logica: (u32, u32),
    janela: (u32, u32),
    toque: (f32, f32),
) -> (f32, f32) {
    match modo {
        ModoTela::Caber | ModoTela::Inteiro | ModoTela::Expandir => toque,
        ModoTela::Esticar | ModoTela::Preencher => para_logico(modo, logica, janela, toque),
    }
}

/// Tela lógica do modo `expandir` no celular: cresce no lado que sobrar, sem limite de proporção (nunca há faixas).
pub fn logica_sem_faixas(base: (f64, f64), janela: (u32, u32)) -> (f64, f64) {
    if janela.0 == 0 || janela.1 == 0 {
        return base;
    }
    // O limite só evita uma tela absurda numa janela quase sem largura ou altura.
    let aspecto = (f64::from(janela.0) / f64::from(janela.1)).clamp(0.25, 4.0);
    if aspecto >= base.0 / base.1 {
        ((base.1 * aspecto).round(), base.1)
    } else {
        (base.0, (base.0 / aspecto).round())
    }
}

/// Tela lógica do modo `expandir`: o lado menor fica na base e o maior acompanha a janela, entre a base e 21:9.
pub fn logica_expandida(base: (f64, f64), janela: (u32, u32)) -> (f64, f64) {
    if base.0 < base.1 {
        let (h, w) = logica_expandida((base.1, base.0), (janela.1, janela.0));
        return (w, h);
    }
    let aspecto = janela.0.max(1) as f64 / janela.1.max(1) as f64;
    let max = base.1 * 21.0 / 9.0;
    let w = (base.1 * aspecto).clamp(base.0, max.max(base.0));
    (w.round(), base.1)
}

#[cfg(test)]
mod testes {
    #[test]
    fn toque_do_sdl_so_e_convertido_em_esticar_e_preencher() {
        let (logica, janela) = ((800, 450), (2400, 1080));
        for modo in [ModoTela::Caber, ModoTela::Inteiro, ModoTela::Expandir] {
            // O SDL já tirou as faixas: o valor vale como está.
            assert_eq!(
                toque_sdl_para_logico(modo, logica, janela, (0.14, 0.74)),
                (0.14, 0.74)
            );
        }
        for modo in [ModoTela::Esticar, ModoTela::Preencher] {
            let t = (0.3, 0.6);
            assert_eq!(
                toque_sdl_para_logico(modo, logica, janela, t),
                para_logico(modo, logica, janela, t)
            );
        }
        // Esticar sem faixas: o toque da janela já é o da tela lógica. Preencher corta os lados.
        let (x, y) = toque_sdl_para_logico(ModoTela::Esticar, logica, janela, (0.25, 0.5));
        assert!((x - 0.25).abs() < 1e-6 && (y - 0.5).abs() < 1e-6);
        // Janela mais larga que o jogo: preencher corta em cima e embaixo (o topo da janela já é 10% do jogo).
        let (_, y) = toque_sdl_para_logico(ModoTela::Preencher, logica, janela, (0.5, 0.0));
        assert!((y - 0.1).abs() < 1e-3, "{y}");
    }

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
    fn expandir_acompanha_a_proporcao_com_limites() {
        let b = (800.0, 450.0);
        assert_eq!(logica_expandida(b, (1600, 900)), (800.0, 450.0));
        assert_eq!(logica_expandida(b, (1600, 720)), (1000.0, 450.0)); // 20:9
        assert_eq!(
            logica_expandida(b, (3000, 700)),
            (1050.0, 450.0),
            "limita em 21:9"
        );
        assert_eq!(
            logica_expandida(b, (400, 800)),
            (800.0, 450.0),
            "nunca menor que a base"
        );
        assert_eq!(logica_expandida(b, (0, 0)), (800.0, 450.0));
        assert_eq!(
            ler(&json!({"tela": {"modo": "expandir"}})).unwrap().modo,
            ModoTela::Expandir
        );
    }

    #[test]
    fn toque_volta_para_a_tela_logica_sem_as_faixas() {
        let l = (800, 450);
        // Janela larga (caber): faixas dos lados; o centro da janela é o centro da tela lógica.
        let (x, y) = para_logico(ModoTela::Caber, l, (1700, 800), (0.5, 0.5));
        assert!((x - 0.5).abs() < 1e-4 && (y - 0.5).abs() < 1e-4);
        // Na faixa preta da esquerda o toque sai de 0..1.
        assert!(para_logico(ModoTela::Caber, l, (1700, 800), (0.01, 0.5)).0 < 0.0);
        // Preencher corta em cima e embaixo: o topo da janela é o meio-do-corte, não 0.
        assert!(para_logico(ModoTela::Preencher, l, (1700, 800), (0.5, 0.0)).1 > 0.0);
        // Esticar é linear.
        let (x, y) = para_logico(ModoTela::Esticar, l, (1700, 800), (0.25, 0.75));
        assert!((x - 0.25).abs() < 1e-4 && (y - 0.75).abs() < 1e-4);
    }

    #[test]
    fn orientacao_vertical_vira_a_base_e_as_resolucoes() {
        let c = ler(
            &json!({"tela": {"orientacao": "vertical", "resolucoes": [[800, 450], [450, 800]]}}),
        )
        .unwrap();
        assert_eq!(c.orientacao.base(), (450.0, 800.0));
        assert_eq!(c.resolucoes, vec![(450, 800), (450, 800)]);
        assert_eq!(c.orientacao.hint(), "Portrait");
        assert_eq!(Orientacao::default().virar((405, 900)), (900, 405));
        for ruim in [json!("deitado"), json!(1)] {
            let e = ler(&json!({"tela": {"orientacao": ruim}})).unwrap_err();
            assert!(e.contains("estado.tela.orientacao"), "{e}");
        }
        assert_eq!(
            logica_expandida((450.0, 800.0), (720, 1600)),
            (450.0, 1000.0)
        );
        assert_eq!(
            logica_expandida((450.0, 800.0), (1600, 720)),
            (450.0, 800.0)
        );
    }

    #[test]
    fn no_celular_nunca_ha_faixas() {
        for (base, janela) in [
            ((800.0, 450.0), (1600u32, 720u32)),
            ((800.0, 450.0), (1024, 768)),
            ((800.0, 450.0), (2600, 1000)),
            ((450.0, 800.0), (720, 1600)),
            ((450.0, 800.0), (768, 1024)),
        ] {
            let l = logica_sem_faixas(base, janela);
            assert!(l.0 >= base.0 && l.1 >= base.1, "nunca corta a base: {l:?}");
            let ((e, _), d) = ajuste(ModoTela::Expandir, (l.0 as u32, l.1 as u32), janela);
            assert!(d.0.abs() <= e && d.1.abs() <= e, "{janela:?}: {d:?}");
        }
        assert_eq!(logica_sem_faixas((800.0, 450.0), (0, 0)), (800.0, 450.0));
        let c = |m: &str| {
            ler(&json!({"tela": {"modo": m}}))
                .unwrap()
                .para_celular()
                .modo
        };
        assert_eq!(c("caber"), ModoTela::Expandir);
        assert_eq!(c("inteiro"), ModoTela::Expandir);
        assert_eq!(c("esticar"), ModoTela::Esticar);
        assert_eq!(c("preencher"), ModoTela::Preencher);
    }

    #[test]
    fn cena_extra_segue_a_orientacao_da_principal() {
        let v = r#"{"estado":{"tela":{"orientacao":"vertical"}}}"#;
        let lida = |t: String| orientacao(&serde_json::from_str::<Value>(&t).unwrap()["estado"]);
        assert_eq!(
            lida(herdar_orientacao("{}".into(), v)),
            Orientacao::Vertical
        );
        assert_eq!(
            lida(herdar_orientacao(v.into(), "{}")),
            Orientacao::Horizontal
        );
        // Sem a chave nos dois, o texto nem é tocado.
        assert_eq!(herdar_orientacao("{ }".into(), "{}"), "{ }");
        assert_eq!(herdar_orientacao("{ruim".into(), v), "{ruim");
    }

    #[test]
    fn ajuste_nao_divide_por_zero() {
        let (e, _) = ajuste(ModoTela::Caber, (0, 0), (0, 0));
        assert!(e.0.is_finite() && e.1.is_finite());
    }
}
