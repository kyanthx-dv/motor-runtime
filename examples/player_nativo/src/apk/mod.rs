//! O jogo num APK, sem Android Studio: abre um APK-base (o player, feito no CI), põe lá o jogo, troca nome, ícone,
//! identificação, versão e orientação, e assina.
//!
//! Atualizar sem perder o progresso: o Android só instala por cima, guardando os dados do app, se a identificação
//! (`pacote`) e a assinatura forem as mesmas e o `codigo` não for menor. Por isso a chave fica num arquivo do
//! computador de quem faz o jogo e é sempre a mesma.
mod assinar;
mod manifesto;
mod zip;

pub use assinar::Chave;
use std::path::Path;

/// Textos que o APK-base traz no lugar dos do jogo.
pub const BASE_PACOTE: &str = "dev.veyra.base";
pub const BASE_NOME: &str = "VEYRA_NOME_DO_JOGO";
pub const BASE_VERSAO: &str = "VEYRA_VERSAO";
const PASTA: &str = "assets/jogo/";
/// Lado do ícone em cada densidade do Android.
const DENSIDADES: [(&str, u32); 5] = [
    ("mipmap-mdpi", 48),
    ("mipmap-hdpi", 72),
    ("mipmap-xhdpi", 96),
    ("mipmap-xxhdpi", 144),
    ("mipmap-xxxhdpi", 192),
];

#[derive(Debug, Clone)]
pub struct Dados {
    pub nome: String,
    pub pacote: String,
    pub versao: String,
    /// Número que o Android compara: cada atualização tem de ter um maior.
    pub codigo: u32,
}

/// `com.veyra.meu_jogo`: duas partes ou mais, cada uma começada por letra.
pub fn pacote_valido(p: &str) -> bool {
    p.len() <= 120
        && p.split('.').count() >= 2
        && p.split('.').all(|x| {
            x.starts_with(|c: char| c.is_ascii_lowercase())
                && x.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
}

fn conferir(d: &Dados) -> Result<(), String> {
    if d.nome.trim().is_empty() || d.nome.chars().count() > 50 {
        return Err("o nome do app tem de 1 a 50 letras".into());
    }
    if d.nome.chars().chain(d.versao.chars()).any(char::is_control) {
        return Err("o nome e a versão não podem ter quebras de linha".into());
    }
    if d.versao.trim().is_empty() || d.versao.chars().count() > 30 {
        return Err("a versão tem de 1 a 30 letras (ex. 1.0)".into());
    }
    if !pacote_valido(&d.pacote) {
        return Err(format!(
            "identificação \"{}\" inválida (ex. com.veyra.meu_jogo: letras minúsculas, números e _)",
            d.pacote
        ));
    }
    if !(1..=2_000_000_000).contains(&d.codigo) {
        return Err("o número da versão vai de 1 a 2000000000".into());
    }
    Ok(())
}

/// O APK assinado, pronto para instalar, e um aviso se o ícone do jogo não prestou.
pub fn montar(
    base: &[u8],
    pasta: &Path,
    d: &Dados,
    chave: &Chave,
) -> Result<(Vec<u8>, Option<String>), String> {
    conferir(d)?;
    let jogo = crate::empacotar::coletar(pasta)?;
    let cena: serde_json::Value = jogo
        .get("cena.json")
        .and_then(|b| serde_json::from_slice(b).ok())
        .ok_or("o cena.json do jogo não se lê")?;
    let em_pe = cena["estado"]["tela"]["orientacao"] == "vertical";
    let mut entradas = zip::ler(base).map_err(|e| format!("APK-base: {e}"))?;
    entradas.retain(|e| !e.nome.starts_with("META-INF/") && !e.nome.starts_with(PASTA));

    let manifesto = entradas
        .iter_mut()
        .find(|e| e.nome == "AndroidManifest.xml")
        .ok_or("APK-base: falta o AndroidManifest.xml")?;
    let novo = manifesto::trocar(
        &manifesto.conteudo()?,
        &[
            (BASE_PACOTE, d.pacote.as_str()),
            (BASE_NOME, d.nome.trim()),
            (BASE_VERSAO, d.versao.trim()),
        ],
        d.codigo,
        em_pe,
    )
    .map_err(|e| format!("APK-base: manifesto: {e}"))?;
    *manifesto = zip::Entrada::comprimida("AndroidManifest.xml", &novo)?;

    let (icones, aviso) = icones(jogo.get(crate::icone::CAMINHO).map(Vec::as_slice))?;
    let mut trocados = 0;
    for e in &mut entradas {
        let Some((i, _)) = DENSIDADES
            .iter()
            .enumerate()
            .find(|(_, (d, _))| e.nome.starts_with(&format!("res/{d}-")))
            .filter(|_| e.nome.ends_with("/ic_launcher.png"))
        else {
            continue;
        };
        *e = zip::Entrada::simples(&e.nome, icones[i].clone());
        trocados += 1;
    }
    if trocados != DENSIDADES.len() {
        return Err(format!(
            "APK-base: achei {trocados} de {} ícones para trocar",
            DENSIDADES.len()
        ));
    }
    for (nome, dados) in jogo {
        let nome = format!("{PASTA}{nome}");
        // Imagens e .ogg já vêm comprimidos.
        entradas.push(if nome.ends_with(".png") || nome.ends_with(".ogg") {
            zip::Entrada::simples(&nome, dados)
        } else {
            zip::Entrada::comprimida(&nome, &dados)?
        });
    }
    Ok((assinar::assinar(zip::escrever(&entradas)?, chave)?, aviso))
}

fn icones(png: Option<&[u8]>) -> Result<(Vec<Vec<u8>>, Option<String>), String> {
    let lados: Vec<u32> = DENSIDADES.iter().map(|d| d.1).collect();
    if let Some(p) = png {
        match crate::icone::em_pngs(p, &lados) {
            Ok(v) => return Ok((v, None)),
            Err(e) => {
                let padrao = crate::icone::em_pngs(crate::icone::PADRAO, &lados)?;
                return Ok((padrao, Some(e)));
            }
        }
    }
    Ok((crate::icone::em_pngs(crate::icone::PADRAO, &lados)?, None))
}

/// A chave do arquivo; se ele não existe, cria uma e guarda-a lá. Um arquivo estragado é erro: criar outra por cima
/// deixaria os jogos já instalados sem atualização.
pub fn chave(arquivo: &Path) -> Result<Chave, String> {
    let onde = |e: std::io::Error| format!("{}: {e}", arquivo.display());
    match std::fs::read_to_string(arquivo) {
        Ok(t) => Chave::de_texto(&t).map_err(|e| format!("{}: {e}", arquivo.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let c = Chave::nova()?;
            if let Some(p) = arquivo.parent() {
                std::fs::create_dir_all(p).map_err(onde)?;
            }
            let tmp = arquivo.with_extension("tmp");
            std::fs::write(&tmp, c.para_texto()?).map_err(onde)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))
                    .map_err(onde)?;
            }
            std::fs::rename(&tmp, arquivo).map_err(onde)?;
            Ok(c)
        }
        Err(e) => Err(onde(e)),
    }
}

#[cfg(test)]
mod testes;
