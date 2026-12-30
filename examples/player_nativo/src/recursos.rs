//! Imagens e a fonte que vêm dentro do player (`motor/<nome>`), para um jogo não precisar de nenhum arquivo.
//!
//! As imagens são **brancas**: a cor escolhida multiplica o branco e aparece como é. Um arquivo do jogo com o mesmo
//! caminho em `assets/` vence a de dentro.
//!
//! - `motor/quadrado.png`: quadrado cheio (é o desenho do `Retangulo`).
//! - `motor/arredondado.png`: 64x64 com cantos redondos; em 9-slice use `fatias: 24` e `canto` para o tamanho do canto.
//! - `motor/circulo.png` e `motor/bola.png`: círculo cheio (grande e pequeno); `motor/aro.png`: só a borda.
//! - `motor/padrao.ttf`: letra lisa em negrito, com acentos; `motor/padrao-normal.ttf`, `motor/padrao-italico.ttf` e
//!   `motor/padrao-negrito-italico.ttf` são as outras três.

use crate::pacote;
use runtime_core::sprite::PngInfo;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub const PREFIXO: &str = "motor/";
pub const QUADRADO: &str = "motor/quadrado.png";

const TODOS: [(&str, &[u8]); 13] = [
    (QUADRADO, include_bytes!("recursos/quadrado.png")),
    (
        "motor/arredondado.png",
        include_bytes!("recursos/arredondado.png"),
    ),
    ("motor/circulo.png", include_bytes!("recursos/circulo.png")),
    ("motor/bola.png", include_bytes!("recursos/bola.png")),
    ("motor/aro.png", include_bytes!("recursos/aro.png")),
    // Só do painel da app (`na_app`).
    (
        "motor/app-sair.png",
        include_bytes!("recursos/app-sair.png"),
    ),
    (
        "motor/app-compartilhar.png",
        include_bytes!("recursos/app-compartilhar.png"),
    ),
    (
        "motor/app-texto.ttf",
        include_bytes!("recursos/app-texto.ttf"),
    ),
    (
        "motor/app-titulo.ttf",
        include_bytes!("recursos/app-titulo.ttf"),
    ),
    (
        crate::pacote::FONTE_PADRAO,
        include_bytes!("recursos/LiberationSans-Bold.ttf"),
    ),
    (
        "motor/padrao-normal.ttf",
        include_bytes!("recursos/LiberationSans-Regular.ttf"),
    ),
    (
        "motor/padrao-italico.ttf",
        include_bytes!("recursos/LiberationSans-Italic.ttf"),
    ),
    (
        "motor/padrao-negrito-italico.ttf",
        include_bytes!("recursos/LiberationSans-BoldItalic.ttf"),
    ),
];

pub fn embutido(caminho: &str) -> Option<&'static [u8]> {
    TODOS.iter().find(|(n, _)| *n == caminho).map(|(_, b)| *b)
}

/// A imagem já no formato do cache de assets.
pub fn imagem(caminho: &str) -> Option<&'static (PngInfo, pacote::AssetBytes)> {
    static PRONTAS: OnceLock<HashMap<&'static str, (PngInfo, pacote::AssetBytes)>> =
        OnceLock::new();
    PRONTAS
        .get_or_init(|| {
            TODOS
                .iter()
                .filter(|(n, _)| n.ends_with(".png"))
                .filter_map(|(n, b)| {
                    let info = runtime_core::sprite::inspecionar_png_bytes(b).ok()?;
                    Some((*n, (info, Arc::new(b.to_vec()))))
                })
                .collect()
        })
        .get(caminho)
}

/// Imagem de dentro do player: sempre com filtro suave, mesmo num jogo de pixel art.
pub fn e_embutido(caminho: &str) -> bool {
    caminho.starts_with(PREFIXO)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_imagens_de_dentro_sao_png_rgba_brancas() {
        for (nome, bytes) in TODOS.iter().filter(|(n, _)| n.ends_with(".png")) {
            let mut l = png::Decoder::new(std::io::Cursor::new(*bytes))
                .read_info()
                .unwrap();
            let mut b = vec![0; l.output_buffer_size()];
            let info = l.next_frame(&mut b).unwrap();
            assert_eq!(info.color_type, png::ColorType::Rgba, "{nome}");
            assert!(
                (0..b.len())
                    .step_by(4)
                    .all(|i| b[i..i + 3] == [255, 255, 255]),
                "{nome}: branca também onde é transparente, senão a borda escurece"
            );
        }
        assert!(TODOS
            .iter()
            .filter(|(n, _)| n.ends_with(".png"))
            .all(|(n, _)| imagem(n).is_some()));
        assert!(embutido("motor/nada.png").is_none());
        assert!(e_embutido(QUADRADO));
    }
}
