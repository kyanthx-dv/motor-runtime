//! Cursor do mouse (`estado.cursor`), só no computador. Sem SDL: a leitura do contrato e a decodificação do PNG são
//! testáveis sozinhas.
//!
//! ```json
//! "cursor": {
//!   "jogo": {"tipo": "escondido"},
//!   "menu": {"tipo": "sprite", "arquivo": "imagens/cursor.png", "ponto": [2, 2]}
//! }
//! ```
//! - `jogo`: cursor com o jogo rodando; `menu`: cursor com um menu aberto (início, pausa, configurações).
//!   Cada um é opcional; o que faltar fica com a seta normal do sistema.
//! - `tipo`: `sistema` (com `forma`), `escondido` ou `sprite`. Chaves de `cursor`: `jogo`, `menu` e `botao` (sobre elementos clicáveis da interface; padrão: mãozinha).
//! - Formas do sistema: `seta`, `texto`, `espera`, `cruz`, `mao`, `mover`, `proibido`, `redimensionar_h`,
//!   `redimensionar_v`, `redimensionar_d1`, `redimensionar_d2`.
//! - `sprite`: PNG em `assets/` (até 128x128; o ideal é 32x32). `ponto` é o pixel da imagem que clica (padrão
//!   `[0, 0]`, o canto de cima à esquerda). O cursor de sprite é do próprio sistema: não atrasa e vale em qualquer
//!   modo de tela. No celular não existe cursor e `estado.cursor` é ignorado.
//! - Só o `cena.json` principal pode definir `cursor`.
//! - `jogo: escondido` esconde de verdade: o mouse não age sobre a interface (nem a mãozinha aparece sobre os botões).
//!   `liberar` (nome de tecla do SDL, ex.: `"Tab"`) liga e desliga o cursor livre: aparece o cursor de `menu` e a
//!   interface volta a responder ao mouse.
//! - `estado.cursor_cena` (em qualquer cena): `"menu"` faz a cena inteira usar o cursor de `menu` em vez do de `jogo`
//!   (ex.: uma loja, com `jogo: escondido` no resto do jogo); `"jogo"` é o padrão.
use serde_json::Value;

pub const LADO_MAX: u32 = 128;
const FORMAS: &[&str] = &[
    "seta",
    "texto",
    "espera",
    "cruz",
    "mao",
    "mover",
    "proibido",
    "redimensionar_h",
    "redimensionar_v",
    "redimensionar_d1",
    "redimensionar_d2",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Forma {
    Sistema(String),
    Escondido,
    Sprite { arquivo: String, ponto: (u32, u32) },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cursores {
    pub jogo: Option<Forma>,
    pub menu: Option<Forma>,
    /// Sobre elementos clicáveis da interface (padrão: a mãozinha do sistema).
    pub botao: Option<Forma>,
    /// Tecla (nome do SDL, ex.: "Tab") que liga e desliga o cursor livre quando `jogo` é `escondido`.
    pub liberar: Option<String>,
}

impl Cursores {
    /// Arquivos de imagem que o jogo usa como cursor, sem repetição.
    pub fn arquivos(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for f in [&self.jogo, &self.menu, &self.botao].into_iter().flatten() {
            if let Forma::Sprite { arquivo, .. } = f {
                if !v.contains(arquivo) {
                    v.push(arquivo.clone());
                }
            }
        }
        v
    }
}

fn forma(v: &Value, onde: &str) -> Result<Forma, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto com `tipo`"))?;
    for k in m.keys() {
        if !["tipo", "forma", "arquivo", "ponto"].contains(&k.as_str()) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    match m.get("tipo").and_then(Value::as_str) {
        Some("escondido") => Ok(Forma::Escondido),
        Some("sistema") => {
            let f = m
                .get("forma")
                .and_then(Value::as_str)
                .filter(|f| FORMAS.contains(f))
                .ok_or_else(|| {
                    format!("{onde}: `forma` precisa ser uma de {}", FORMAS.join(", "))
                })?;
            Ok(Forma::Sistema(f.to_string()))
        }
        Some("sprite") => {
            let arquivo = m
                .get("arquivo")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{onde}: sprite precisa de `arquivo`"))?;
            runtime_core::sprite::validar_caminho(arquivo)
                .map_err(|e| format!("{onde}.arquivo: {e}"))?;
            if !arquivo.ends_with(".png") {
                return Err(format!("{onde}.arquivo: precisa terminar em .png"));
            }
            let ponto = match m.get("ponto") {
                None => (0, 0),
                Some(p) => {
                    let a = p.as_array().filter(|a| a.len() == 2);
                    let n = |i: usize| {
                        a.and_then(|a| a[i].as_u64())
                            .filter(|n| *n < u64::from(LADO_MAX))
                    };
                    match (n(0), n(1)) {
                        (Some(x), Some(y)) => (x as u32, y as u32),
                        _ => {
                            return Err(format!(
                                "{onde}.ponto: use [x, y] em pixels da imagem (0 a {})",
                                LADO_MAX - 1
                            ))
                        }
                    }
                }
            };
            Ok(Forma::Sprite {
                arquivo: arquivo.to_string(),
                ponto,
            })
        }
        _ => Err(format!(
            "{onde}: `tipo` precisa ser \"sistema\", \"escondido\" ou \"sprite\""
        )),
    }
}

/// Lê `estado.cursor`. Ausente = `None` (nada muda no cursor).
/// `estado.cursor_cena`: a cena usa o cursor de `menu` (true) ou o de `jogo` (false, o padrão).
pub fn cena_usa_menu(estado: &Value) -> Result<bool, String> {
    match estado.get("cursor_cena").map(Value::as_str) {
        None | Some(Some("jogo")) => Ok(false),
        Some(Some("menu")) => Ok(true),
        _ => Err("estado.cursor_cena: use \"jogo\" ou \"menu\"".to_string()),
    }
}

pub fn ler(estado: &Value) -> Result<Option<Cursores>, String> {
    let Some(v) = estado.get("cursor") else {
        return Ok(None);
    };
    let m = v
        .as_object()
        .ok_or_else(|| "estado.cursor: precisa ser um objeto com `jogo` e/ou `menu`".to_string())?;
    for k in m.keys() {
        if k != "jogo" && k != "menu" && k != "botao" && k != "liberar" {
            return Err(format!(
                "estado.cursor: chave desconhecida \"{k}\" (use jogo, menu, botao e liberar)"
            ));
        }
    }
    let mut c = Cursores::default();
    if let Some(x) = m.get("jogo") {
        c.jogo = Some(forma(x, "estado.cursor.jogo")?);
    }
    if let Some(x) = m.get("menu") {
        c.menu = Some(forma(x, "estado.cursor.menu")?);
    }
    if let Some(x) = m.get("botao") {
        c.botao = Some(forma(x, "estado.cursor.botao")?);
    }
    if let Some(x) = m.get("liberar") {
        let t = x
            .as_str()
            .filter(|t| !t.is_empty() && t.chars().count() <= 20)
            .ok_or("estado.cursor.liberar: nome de uma tecla (ex.: \"Tab\")")?;
        c.liberar = Some(t.to_string());
    }
    Ok(Some(c))
}

/// Imagem RGBA8 pronta para virar cursor.
#[derive(Debug, Clone, PartialEq)]
pub struct Imagem {
    pub largura: u32,
    pub altura: u32,
    pub rgba: Vec<u8>,
}

/// Decodifica o PNG (qualquer tipo comum) para RGBA8 e confere o tamanho e o ponto de clique.
pub fn decodificar(bytes: &[u8], ponto: (u32, u32)) -> Result<Imagem, String> {
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut leitor = dec.read_info().map_err(|e| format!("PNG inválido: {e}"))?;
    let info = leitor.info();
    if info.width == 0 || info.height == 0 || info.width > LADO_MAX || info.height > LADO_MAX {
        return Err(format!(
            "o cursor precisa ter de 1x1 a {LADO_MAX}x{LADO_MAX} pixels (a imagem tem {}x{})",
            info.width, info.height
        ));
    }
    let mut buf = vec![0u8; leitor.output_buffer_size()];
    let quadro = leitor
        .next_frame(&mut buf)
        .map_err(|e| format!("PNG inválido: {e}"))?;
    let (w, h) = (quadro.width, quadro.height);
    let dados = &buf[..quadro.buffer_size()];
    let n = (w * h) as usize;
    let por_pixel = match quadro.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        _ => 1,
    };
    if dados.len() < n * por_pixel {
        return Err("PNG com dados incompletos".into());
    }
    let rgba: Vec<u8> = match quadro.color_type {
        png::ColorType::Rgba => dados.to_vec(),
        png::ColorType::Rgb => (0..n)
            .flat_map(|i| [dados[3 * i], dados[3 * i + 1], dados[3 * i + 2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => (0..n)
            .flat_map(|i| [dados[2 * i], dados[2 * i], dados[2 * i], dados[2 * i + 1]])
            .collect(),
        png::ColorType::Grayscale => dados.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => return Err("PNG indexado sem paleta expandida".into()),
    };
    if rgba.len() != n * 4 {
        return Err("PNG com dados incompletos".into());
    }
    if ponto.0 >= w || ponto.1 >= h {
        return Err(format!(
            "`ponto` [{}, {}] fica fora da imagem ({w}x{h})",
            ponto.0, ponto.1
        ));
    }
    Ok(Imagem {
        largura: w,
        altura: h,
        rgba,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn cursor_cena_aceita_jogo_e_menu_e_recusa_o_resto() {
        assert_eq!(cena_usa_menu(&json!({})), Ok(false));
        assert_eq!(cena_usa_menu(&json!({"cursor_cena": "jogo"})), Ok(false));
        assert_eq!(cena_usa_menu(&json!({"cursor_cena": "menu"})), Ok(true));
        assert!(cena_usa_menu(&json!({"cursor_cena": "loja"})).is_err());
        assert!(cena_usa_menu(&json!({"cursor_cena": true})).is_err());
    }

    #[test]
    fn liberar_e_o_nome_de_uma_tecla() {
        let l = |v: Value| ler(&json!({"cursor": v}));
        let c = l(json!({"jogo": {"tipo": "escondido"}, "liberar": "Tab"}))
            .unwrap()
            .unwrap();
        assert_eq!(c.liberar.as_deref(), Some("Tab"));
        assert!(l(json!({"liberar": 3})).is_err());
        assert!(l(json!({"liberar": ""})).is_err());
    }

    fn png_rgba(w: u32, h: u32) -> Vec<u8> {
        let mut saida = Vec::new();
        {
            let mut e = png::Encoder::new(&mut saida, w, h);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let mut wr = e.write_header().unwrap();
            let dados: Vec<u8> = (0..w * h).flat_map(|i| [i as u8, 2, 3, 255]).collect();
            wr.write_image_data(&dados).unwrap();
        }
        saida
    }

    #[test]
    fn sem_cursor_nada_muda() {
        assert_eq!(ler(&json!({})).unwrap(), None);
    }

    #[test]
    fn le_as_tres_formas() {
        let e = json!({"cursor": {
            "jogo": {"tipo": "escondido"},
            "menu": {"tipo": "sprite", "arquivo": "imagens/c.png", "ponto": [3, 4]}}});
        let c = ler(&e).unwrap().unwrap();
        assert_eq!(c.jogo, Some(Forma::Escondido));
        assert_eq!(
            c.menu,
            Some(Forma::Sprite {
                arquivo: "imagens/c.png".into(),
                ponto: (3, 4)
            })
        );
        assert_eq!(c.arquivos(), vec!["imagens/c.png"]);
        let e = json!({"cursor": {"jogo": {"tipo": "sistema", "forma": "cruz"}}});
        let c = ler(&e).unwrap().unwrap();
        assert_eq!(c.jogo, Some(Forma::Sistema("cruz".into())));
        assert_eq!(c.menu, None);
        assert!(c.arquivos().is_empty());
        // Sem `ponto` o clique é o canto.
        let e = json!({"cursor": {"menu": {"tipo": "sprite", "arquivo": "a.png"}}});
        let c = ler(&e).unwrap().unwrap();
        assert!(matches!(c.menu, Some(Forma::Sprite { ponto: (0, 0), .. })));
    }

    #[test]
    fn todas_as_formas_do_sistema_valem() {
        for f in FORMAS {
            let e = json!({"cursor": {"jogo": {"tipo": "sistema", "forma": f}}});
            assert!(ler(&e).is_ok(), "{f}");
        }
    }

    #[test]
    fn rejeita_contrato_ruim() {
        let ruim = |v: Value| ler(&json!({"cursor": v})).unwrap_err();
        assert!(ruim(json!(1)).contains("objeto"));
        assert!(ruim(json!({"tela": {}})).contains("tela"));
        assert!(ruim(json!({"jogo": {"tipo": "outro"}})).contains("tipo"));
        assert!(ruim(json!({"jogo": {"tipo": "sistema"}})).contains("forma"));
        assert!(ruim(json!({"jogo": {"tipo": "sistema", "forma": "dragao"}})).contains("forma"));
        assert!(ruim(json!({"jogo": {"tipo": "sprite"}})).contains("arquivo"));
        assert!(
            ruim(json!({"jogo": {"tipo": "sprite", "arquivo": "../x.png"}})).contains("arquivo")
        );
        assert!(ruim(json!({"jogo": {"tipo": "sprite", "arquivo": "x.jpg"}})).contains(".png"));
        assert!(
            ruim(json!({"jogo": {"tipo": "sprite", "arquivo": "x.png", "ponto": [1]}}))
                .contains("ponto")
        );
        assert!(
            ruim(json!({"jogo": {"tipo": "sprite", "arquivo": "x.png", "ponto": [-1, 0]}}))
                .contains("ponto")
        );
        assert!(ruim(json!({"jogo": {"tipo": "escondido", "cor": 1}})).contains("cor"));
    }

    #[test]
    fn decodifica_png_e_confere_tamanho_e_ponto() {
        let img = decodificar(&png_rgba(4, 3), (3, 2)).unwrap();
        assert_eq!((img.largura, img.altura, img.rgba.len()), (4, 3, 48));
        assert_eq!(&img.rgba[0..4], &[0, 2, 3, 255]);
        assert!(decodificar(&png_rgba(4, 3), (4, 0))
            .unwrap_err()
            .contains("fora"));
        assert!(decodificar(&png_rgba(129, 2), (0, 0))
            .unwrap_err()
            .contains("128"));
        assert!(decodificar(b"nao e png", (0, 0)).is_err());
        assert!(decodificar(&png_rgba(128, 128), (127, 127)).is_ok());
    }

    #[test]
    fn png_rgb_e_cinza_viram_rgba() {
        let mut s = Vec::new();
        {
            let mut e = png::Encoder::new(&mut s, 2, 1);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.write_header()
                .unwrap()
                .write_image_data(&[1, 2, 3, 4, 5, 6])
                .unwrap();
        }
        let img = decodificar(&s, (0, 0)).unwrap();
        assert_eq!(img.rgba, vec![1, 2, 3, 255, 4, 5, 6, 255]);
        let mut g = Vec::new();
        {
            let mut e = png::Encoder::new(&mut g, 1, 1);
            e.set_color(png::ColorType::Grayscale);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(&[9]).unwrap();
        }
        assert_eq!(decodificar(&g, (0, 0)).unwrap().rgba, vec![9, 9, 9, 255]);
    }
}
