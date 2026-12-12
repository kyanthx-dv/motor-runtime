//! Contrato e inspeção mínima de sprites.
//!
//! O core não decodifica imagens nem cria texturas: valida o descritor JSON e,
//! quando solicitado pelo carregador de pacote, lê somente a assinatura e o
//! IHDR do PNG. O restante do arquivo pertence ao renderer.

use std::path::{Component, Path};

pub const PNG_MAX_LADO: u32 = 4096;
/// Limite deliberadamente conservador para impedir pacotes acidentalmente enormes.
pub const PNG_MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PngInfo {
    pub largura: u32,
    pub altura: u32,
    pub rgba: bool,
}

/// Valida o caminho relativo escrito em `Sprite.arquivo`.
pub fn validar_caminho(caminho: &str) -> Result<(), String> {
    if caminho.is_empty()
        || caminho.contains('\\')
        || caminho.contains(':')
        || caminho.contains('\0')
    {
        return Err("Sprite.arquivo precisa ser um caminho relativo sem \\, : ou NUL".into());
    }
    let p = Path::new(caminho);
    if p.is_absolute() {
        return Err("Sprite.arquivo não pode ser absoluto".into());
    }
    for c in p.components() {
        match c {
            Component::Normal(_) => {}
            Component::CurDir | Component::ParentDir => {
                return Err("Sprite.arquivo não pode conter . ou ..".into())
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err("Sprite.arquivo precisa ser relativo".into())
            }
        }
    }
    Ok(())
}

/// Lê exatamente os metadados necessários do PNG; não decodifica os pixels.
pub fn inspecionar_png(path: &Path) -> Result<PngInfo, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("não foi possível ler PNG: {e}"))?;
    if !meta.is_file() {
        return Err("asset não é um arquivo regular".into());
    }
    if meta.len() > PNG_MAX_BYTES {
        return Err(format!("PNG excede o limite de {} bytes", PNG_MAX_BYTES));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("não foi possível abrir PNG: {e}"))?;
    inspecionar_png_bytes(&bytes)
}

/// Lê os mesmos metadados quando o asset veio de uma fonte sem caminho de arquivo, como um APK.
pub fn inspecionar_png_bytes(bytes: &[u8]) -> Result<PngInfo, String> {
    if bytes.len() as u64 > PNG_MAX_BYTES {
        return Err(format!("PNG excede o limite de {} bytes", PNG_MAX_BYTES));
    }
    let h = bytes
        .get(..33)
        .ok_or_else(|| "PNG não contém um IHDR completo".to_string())?;
    const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if h[..8] != SIG
        || u32::from_be_bytes(h[8..12].try_into().unwrap()) != 13
        || &h[12..16] != b"IHDR"
    {
        return Err("PNG inválido: IHDR ausente".into());
    }
    let largura = u32::from_be_bytes(h[16..20].try_into().unwrap());
    let altura = u32::from_be_bytes(h[20..24].try_into().unwrap());
    let profundidade = h[24];
    let tipo = h[25];
    if largura == 0 || altura == 0 || largura > PNG_MAX_LADO || altura > PNG_MAX_LADO {
        return Err(format!(
            "PNG precisa ter dimensões entre 1 e {PNG_MAX_LADO}"
        ));
    }
    if profundidade != 8 || !matches!(tipo, 2 | 6) {
        return Err("PNG precisa ser RGB ou RGBA de 8 bits por canal".into());
    }
    Ok(PngInfo {
        largura,
        altura,
        rgba: tipo == 6,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Write;

    #[test]
    fn caminhos_inseguros_sao_recusados() {
        for s in [
            "",
            "../a.png",
            "a/../b.png",
            "/a.png",
            "C:a.png",
            "a\\b.png",
            "a\0b.png",
        ] {
            assert!(validar_caminho(s).is_err(), "aceitou {s:?}");
        }
        assert!(validar_caminho("personagens/Heroi.PNG").is_ok());
    }

    #[test]
    fn le_apenas_o_ihdr_rgb_e_rgba() {
        let d = std::env::temp_dir().join(format!("sprite_ihdr_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (nome, tipo, rgba) in [("a.png", 2, false), ("b.png", 6, true)] {
            let mut b = Vec::new();
            b.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
            b.extend_from_slice(&13u32.to_be_bytes());
            b.extend_from_slice(b"IHDR");
            b.extend_from_slice(&32u32.to_be_bytes());
            b.extend_from_slice(&48u32.to_be_bytes());
            b.extend_from_slice(&[8, tipo, 0, 0, 0]);
            b.extend_from_slice(&[0; 4]);
            std::fs::File::create(d.join(nome))
                .unwrap()
                .write_all(&b)
                .unwrap();
            let i = inspecionar_png(&d.join(nome)).unwrap();
            assert_eq!((i.largura, i.altura, i.rgba), (32, 48, rgba));
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
