//! Jogo em arquivo único.
//!
//! `.motor`: um arquivo com o `cena.json` e tudo de `assets/` (imagens, sons, fontes, scripts). No Windows o mesmo
//! pacote pode ser ANEXADO ao próprio `player.exe`, o que dá um `.exe` único que abre direto o jogo.
//!
//! Formato (números em little-endian): `MOTORPK1` | `u32` quantidade | corpo | `u64` soma de verificação.
//! O corpo é a lista `[u16 tamanho do nome][nome][u32 tamanho][dados]`, passada por uma ofuscação leve.
//! Anexado a um executável, o pacote termina com `[u64 tamanho do pacote]MOTORFIM`.
//!
//! HONESTIDADE: a ofuscação só impede abrir o arquivo num editor de texto e extrair as imagens por acaso. Quem
//! quiser extrair o jogo consegue: o player precisa ler o conteúdo e a chave está no próprio programa.
//! A soma de verificação detecta arquivo corrompido ou cortado, não adulteração de propósito.

use crate::pacote::{self, Pacote};
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAGIA: &[u8; 8] = b"MOTORPK1";
const MAGIA_FIM: &[u8; 8] = b"MOTORFIM";
const SEMENTE: u64 = 0x9E37_79B9_7F4A_7C15;
const MAX_ARQUIVOS: usize = 4096;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;
/// `--jogo @exe`: o pacote está anexado ao próprio executável.
pub const ORIGEM_EXE: &str = "@exe";

/// Soma FNV-1a de 64 bits.
fn soma(dados: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in dados {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Máscara xorshift: aplicar duas vezes devolve o original.
fn ofuscar(dados: &mut [u8], semente: u64) {
    let mut x = semente | 1;
    for b in dados {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *b ^= (x >> 32) as u8;
    }
}

fn nome_valido(nome: &str) -> bool {
    !nome.is_empty()
        && nome.len() <= 512
        && !nome.starts_with('/')
        && !nome.contains('\\')
        && !nome.contains(':')
        && !nome.contains('\0')
        && nome
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

/// Lê `cena.json` e tudo de `assets/` da pasta do jogo. Chaves: `cena.json` e `assets/<caminho com />`.
pub fn coletar(pasta: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut arquivos = BTreeMap::new();
    let cena = pasta.join("cena.json");
    let bytes = std::fs::read(&cena)
        .map_err(|e| format!("não foi possível ler {}: {e}", cena.display()))?;
    arquivos.insert("cena.json".to_string(), bytes);
    let mut total: u64 = 0;
    coletar_dir(&pasta.join("assets"), "assets", &mut arquivos, &mut total)?;
    coletar_dir(&pasta.join("cenas"), "cenas", &mut arquivos, &mut total)?;
    Ok(arquivos)
}

fn coletar_dir(
    dir: &Path,
    prefixo: &str,
    saida: &mut BTreeMap<String, Vec<u8>>,
    total: &mut u64,
) -> Result<(), String> {
    let Ok(itens) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for item in itens {
        let item = item.map_err(|e| format!("{}: {e}", dir.display()))?;
        let nome = item.file_name().to_string_lossy().into_owned();
        let chave = format!("{prefixo}/{nome}");
        let tipo = item
            .file_type()
            .map_err(|e| format!("{}: {e}", item.path().display()))?;
        if tipo.is_dir() {
            coletar_dir(&item.path(), &chave, saida, total)?;
        } else if tipo.is_file() {
            let dados = std::fs::read(item.path())
                .map_err(|e| format!("{}: {e}", item.path().display()))?;
            *total += dados.len() as u64;
            if *total > MAX_TOTAL || saida.len() >= MAX_ARQUIVOS {
                return Err("o jogo passa do limite de tamanho do pacote".into());
            }
            saida.insert(chave, dados);
        }
    }
    Ok(())
}

pub fn empacotar(arquivos: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    if arquivos.len() > MAX_ARQUIVOS {
        return Err("arquivos demais no pacote".into());
    }
    let mut corpo: Vec<u8> = Vec::new();
    for (nome, dados) in arquivos {
        if !nome_valido(nome) {
            return Err(format!("nome de arquivo inválido no pacote: {nome}"));
        }
        let nlen = u16::try_from(nome.len()).map_err(|_| "nome longo demais".to_string())?;
        let dlen =
            u32::try_from(dados.len()).map_err(|_| format!("{nome}: arquivo grande demais"))?;
        corpo.extend_from_slice(&nlen.to_le_bytes());
        corpo.extend_from_slice(nome.as_bytes());
        corpo.extend_from_slice(&dlen.to_le_bytes());
        corpo.extend_from_slice(dados);
    }
    let n = arquivos.len() as u32;
    ofuscar(&mut corpo, SEMENTE ^ u64::from(n));
    let mut saida = Vec::with_capacity(corpo.len() + 20);
    saida.extend_from_slice(MAGIA);
    saida.extend_from_slice(&n.to_le_bytes());
    saida.extend_from_slice(&corpo);
    let s = soma(&saida);
    saida.extend_from_slice(&s.to_le_bytes());
    Ok(saida)
}

pub fn empacotar_pasta(pasta: &Path) -> Result<Vec<u8>, String> {
    empacotar(&coletar(pasta)?)
}

struct Leitor<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Leitor<'a> {
    fn pegar(&mut self, n: usize) -> Result<&'a [u8], String> {
        let fim = self
            .i
            .checked_add(n)
            .filter(|f| *f <= self.b.len())
            .ok_or_else(|| "pacote cortado ou corrompido".to_string())?;
        let r = &self.b[self.i..fim];
        self.i = fim;
        Ok(r)
    }
}

pub fn desempacotar(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if bytes.len() < 20 || &bytes[..8] != MAGIA {
        return Err("não é um pacote .motor (ou é de outra versão)".into());
    }
    if bytes.len() as u64 > MAX_TOTAL + 1024 * 1024 {
        return Err("pacote grande demais".into());
    }
    let (corpo, fim) = bytes.split_at(bytes.len() - 8);
    let esperado = u64::from_le_bytes(fim.try_into().map_err(|_| "pacote corrompido")?);
    if soma(corpo) != esperado {
        return Err("pacote corrompido: a soma de verificação não confere".into());
    }
    let n = u32::from_le_bytes(corpo[8..12].try_into().map_err(|_| "pacote corrompido")?);
    if n as usize > MAX_ARQUIVOS {
        return Err("pacote com arquivos demais".into());
    }
    let mut dados = corpo[12..].to_vec();
    ofuscar(&mut dados, SEMENTE ^ u64::from(n));
    let mut l = Leitor { b: &dados, i: 0 };
    let mut saida = BTreeMap::new();
    for _ in 0..n {
        let nlen = u16::from_le_bytes(l.pegar(2)?.try_into().map_err(|_| "pacote corrompido")?);
        let nome = std::str::from_utf8(l.pegar(nlen as usize)?)
            .map_err(|_| "nome de arquivo inválido no pacote".to_string())?
            .to_string();
        if !nome_valido(&nome) {
            return Err(format!("nome de arquivo inválido no pacote: {nome}"));
        }
        let dlen = u32::from_le_bytes(l.pegar(4)?.try_into().map_err(|_| "pacote corrompido")?);
        let conteudo = l.pegar(dlen as usize)?.to_vec();
        if saida.insert(nome.clone(), conteudo).is_some() {
            return Err(format!("arquivo repetido no pacote: {nome}"));
        }
    }
    if l.i != dados.len() {
        return Err("pacote com sobra de bytes".into());
    }
    Ok(saida)
}

/// Monta o `Pacote` do jogo a partir dos bytes de um `.motor`.
pub fn carregar_bytes(bytes: &[u8]) -> Result<Pacote, String> {
    carregar_bytes_cena(bytes, None)
}

/// Como `carregar_bytes`, de uma cena extra (`cenas/<nome>.json`) quando `cena` é dada.
pub fn carregar_bytes_cena(bytes: &[u8], cena: Option<&str>) -> Result<Pacote, String> {
    ler_bytes(bytes, cena, false)
}

/// Como `carregar_bytes_cena`, mas o que falta é remendado: é o que o player usa.
pub fn abrir_bytes_cena(bytes: &[u8], cena: Option<&str>) -> Result<Pacote, String> {
    ler_bytes(bytes, cena, true)
}

fn ler_bytes(bytes: &[u8], cena: Option<&str>, remendar: bool) -> Result<Pacote, String> {
    let arquivos = desempacotar(bytes)?;
    let nome = pacote::caminho_da_cena(cena)?;
    let extra = cena.is_some();
    let cena = arquivos
        .get(&nome)
        .ok_or_else(|| format!("o pacote não tem {nome}"))?;
    let texto = String::from_utf8(cena.clone()).map_err(|_| format!("{nome} não é UTF-8"))?;
    let texto = match arquivos.get("cena.json") {
        Some(p) if extra => crate::tela::herdar_orientacao(texto, &String::from_utf8_lossy(p)),
        _ => texto,
    };
    let ler = |rel: &str| {
        arquivos
            .get(&format!("assets/{rel}"))
            .cloned()
            .ok_or_else(|| format!("asset ausente no pacote: {rel}"))
    };
    if remendar {
        pacote::abrir_texto_com_assets(&texto, ler)
    } else {
        pacote::carregar_texto_com_assets(&texto, ler)
    }
}

/// Executável com o pacote anexado: `exe` + pacote + `[u64 tamanho]MOTORFIM`.
pub fn anexar(exe: &[u8], pacote: &[u8]) -> Vec<u8> {
    let mut v = exe_sem_pacote(exe).to_vec();
    v.extend_from_slice(pacote);
    v.extend_from_slice(&(pacote.len() as u64).to_le_bytes());
    v.extend_from_slice(MAGIA_FIM);
    v
}

/// O executável sem o pacote anexado (ou ele mesmo, se não tiver).
pub fn exe_sem_pacote(exe: &[u8]) -> &[u8] {
    let n = exe.len();
    if n >= 16 && &exe[n - 8..] == MAGIA_FIM {
        if let Ok(b) = <[u8; 8]>::try_from(&exe[n - 16..n - 8]) {
            let len = u64::from_le_bytes(b);
            if len <= (n - 16) as u64 {
                return &exe[..n - 16 - len as usize];
            }
        }
    }
    exe
}

/// Lê, do fim do arquivo, o pacote anexado (sem carregar o executável inteiro).
pub fn pacote_do_exe(caminho: &Path) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(caminho).ok()?;
    let total = f.metadata().ok()?.len();
    if total < 16 {
        return None;
    }
    f.seek(SeekFrom::Start(total - 16)).ok()?;
    let mut t = [0u8; 16];
    f.read_exact(&mut t).ok()?;
    if &t[8..] != MAGIA_FIM {
        return None;
    }
    let len = u64::from_le_bytes(<[u8; 8]>::try_from(&t[..8]).ok()?);
    if len == 0 || len > total - 16 || len > MAX_TOTAL + 1024 * 1024 {
        return None;
    }
    f.seek(SeekFrom::Start(total - 16 - len)).ok()?;
    let mut v = vec![0u8; len as usize];
    f.read_exact(&mut v).ok()?;
    Some(v)
}

/// Este executável carrega um jogo anexado?
pub fn tem_jogo_embutido() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| pacote_do_exe(&p))
        .is_some()
}

/// Lê o pacote de `origem`: `@exe`, um arquivo `.motor` ou uma pasta com `cena.json`.
pub fn carregar_origem(origem: &str) -> Result<Pacote, String> {
    carregar_origem_cena(origem, None)
}

/// Como `carregar_origem`, de uma cena extra quando `cena` é dada.
pub fn carregar_origem_cena(origem: &str, cena: Option<&str>) -> Result<Pacote, String> {
    if origem == ORIGEM_EXE {
        let exe = std::env::current_exe().map_err(|e| format!("executável: {e}"))?;
        let bytes = pacote_do_exe(&exe)
            .ok_or_else(|| "este executável não tem um jogo anexado".to_string())?;
        return ler_bytes(&bytes, cena, true);
    }
    let p = Path::new(origem);
    if p.is_file() {
        let bytes =
            std::fs::read(p).map_err(|e| format!("não foi possível ler {}: {e}", p.display()))?;
        if crate::na_app::ligado() && cena.is_none() {
            crate::na_app::conferir_limites(bytes.len(), &desempacotar(&bytes)?)?;
        }
        return ler_bytes(&bytes, cena, true);
    }
    pacote::abrir_pasta_cena(p, cena)
}

/// Cria `saida` = este executável + o jogo da `pasta` (jogo num arquivo só).
pub fn criar_exe_com_jogo(pasta: &Path, saida: &Path) -> Result<(), String> {
    let pacote = empacotar_pasta(pasta)?;
    let exe = std::env::current_exe().map_err(|e| format!("executável: {e}"))?;
    let bytes = std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let escrever = |b: &[u8]| {
        std::fs::write(saida, b)
            .map_err(|e| format!("não foi possível escrever {}: {e}", saida.display()))
    };
    // O ícone entra antes do jogo. Se falhar, o jogo sai na mesma, com o ícone do sistema.
    #[cfg(windows)]
    let bytes = {
        let png = std::fs::read(pasta.join(crate::icone::CAMINHO)).ok();
        let (imagens, aviso) = crate::icone::do_jogo(png.as_deref());
        escrever(exe_sem_pacote(&bytes))?;
        let r = crate::icone::por_no_exe(saida, &imagens)
            .and_then(|()| std::fs::read(saida).map_err(|e| format!("ícone: {e}")));
        for e in aviso.iter().chain(r.as_ref().err()) {
            eprintln!("player: aviso: {e}");
        }
        r.unwrap_or(bytes)
    };
    escrever(&anexar(&bytes, &pacote))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn exemplo() -> BTreeMap<String, Vec<u8>> {
        let mut m = BTreeMap::new();
        m.insert("cena.json".to_string(), b"{\"formato\":1}".to_vec());
        m.insert("assets/sons/a.wav".to_string(), vec![0, 1, 2, 255, 254]);
        m.insert("assets/vazio.bin".to_string(), Vec::new());
        m
    }

    #[test]
    fn ida_e_volta() {
        let bytes = empacotar(&exemplo()).unwrap();
        assert_eq!(&bytes[..8], MAGIA);
        assert_eq!(desempacotar(&bytes).unwrap(), exemplo());
    }

    #[test]
    fn conteudo_nao_aparece_em_texto_claro() {
        let mut m = BTreeMap::new();
        m.insert("cena.json".to_string(), b"SEGREDO_SEGREDO_SEGREDO".to_vec());
        let bytes = empacotar(&m).unwrap();
        assert!(!bytes.windows(7).any(|w| w == b"SEGREDO"));
    }

    #[test]
    fn corrompido_ou_cortado_e_recusado() {
        let bytes = empacotar(&exemplo()).unwrap();
        let mut ruim = bytes.clone();
        ruim[20] ^= 0xFF;
        assert!(desempacotar(&ruim).unwrap_err().contains("corrompido"));
        assert!(desempacotar(&bytes[..bytes.len() - 3]).is_err());
        assert!(desempacotar(b"qualquer coisa que nao e pacote").is_err());
        assert!(desempacotar(&[]).is_err());
    }

    #[test]
    fn qualquer_corte_ou_byte_trocado_e_recusado_sem_panico() {
        let bytes = empacotar(&exemplo()).unwrap();
        for corte in 0..bytes.len() {
            assert!(desempacotar(&bytes[..corte]).is_err(), "corte em {corte}");
        }
        for i in 0..bytes.len() {
            let mut ruim = bytes.clone();
            ruim[i] ^= 0x5A;
            assert!(desempacotar(&ruim).is_err(), "byte {i} trocado passou");
        }
    }

    #[test]
    fn nome_com_caminho_perigoso_e_recusado() {
        for ruim in ["../x", "/abs", "a\\b", "a//b", "c:x", ""] {
            let mut m = BTreeMap::new();
            m.insert(ruim.to_string(), vec![1]);
            assert!(empacotar(&m).is_err(), "{ruim}");
        }
    }

    #[test]
    fn exe_com_pacote_anexado_e_reconhecido() {
        let exe = vec![7u8; 1000];
        let pk = empacotar(&exemplo()).unwrap();
        let junto = anexar(&exe, &pk);
        assert_eq!(exe_sem_pacote(&junto), &exe[..]);
        // Anexar de novo troca o pacote em vez de empilhar.
        assert_eq!(anexar(&junto, &pk), junto);
        let caminho = std::env::temp_dir().join(format!("motor_teste_{}.exe", std::process::id()));
        std::fs::write(&caminho, &junto).unwrap();
        assert_eq!(pacote_do_exe(&caminho).unwrap(), pk);
        std::fs::write(&caminho, &exe).unwrap();
        assert!(pacote_do_exe(&caminho).is_none());
        let _ = std::fs::remove_file(&caminho);
    }

    #[test]
    fn carrega_a_demo_pelo_pacote_igual_a_pasta() {
        let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/recolhe-e-desvia");
        let bytes = empacotar_pasta(&pasta).unwrap();
        let do_pacote = carregar_bytes(&bytes).expect("pacote");
        let da_pasta = pacote::carregar_pasta(&pasta).expect("pasta");
        assert_eq!(do_pacote.cena.len(), da_pasta.cena.len());
        assert_eq!(do_pacote.sons.len(), da_pasta.sons.len());
        assert_eq!(do_pacote.fontes.len(), da_pasta.fontes.len());
        assert_eq!(do_pacote.scripts, da_pasta.scripts);
        assert_eq!(do_pacote.sprites, da_pasta.sprites);
    }

    #[test]
    fn pacote_leva_as_cenas_extras() {
        let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/pulo-das-moedas");
        let bytes = empacotar_pasta(&pasta).unwrap();
        let arquivos = desempacotar(&bytes).unwrap();
        assert!(arquivos.contains_key("cenas/fase2.json"));
        let do_pacote = carregar_bytes_cena(&bytes, Some("fase2")).expect("fase 2 do pacote");
        let da_pasta = pacote::carregar_pasta_cena(&pasta, Some("fase2")).expect("fase 2 da pasta");
        assert_eq!(do_pacote.cena.len(), da_pasta.cena.len());
        assert!(carregar_bytes_cena(&bytes, Some("nao-existe")).is_err());
        assert!(carregar_bytes_cena(&bytes, Some("../cena")).is_err());
    }

    #[test]
    fn asset_faltando_no_pacote_cita_o_caminho() {
        let mut m = exemplo();
        m.insert(
            "cena.json".to_string(),
            br#"{"formato":1,"estado":{},"entidades":[{"id":1,"nome":"a","Transform":{"x":0,"y":0},"Retangulo":{"w":4,"h":4,"cor":[1,2,3]},"Sprite":{"arquivo":"nao/existe.png"}}]}"#.to_vec(),
        );
        let bytes = empacotar(&m).unwrap();
        let Err(e) = carregar_bytes(&bytes) else {
            panic!("devia falhar");
        };
        assert!(e.contains("nao/existe.png"), "{e}");
    }
}
