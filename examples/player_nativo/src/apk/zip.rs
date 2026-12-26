//! O pouco de ZIP que um APK pede: ler as entradas sem as descomprimir e escrevê-las alinhadas.
//! O Android exige `resources.arsc` sem compressão e a 4 bytes, e as `.so` por comprimir no início de uma página.
use std::io::{Read, Write};

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const FIM: u32 = 0x0605_4b50;
/// Páginas de 16 KB: os aparelhos novos usam-nas, e serve também às de 4 KB.
const PAGINA: usize = 16 * 1024;
const MAX_ENTRADA: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Entrada {
    pub nome: String,
    metodo: u16,
    crc: u32,
    tamanho: u32,
    /// Como está no arquivo (comprimido, se `metodo` for 8).
    dados: Vec<u8>,
}

fn u16_em(b: &[u8], i: usize) -> Result<usize, String> {
    let p = b.get(i..i + 2).ok_or("arquivo cortado")?;
    Ok(usize::from(u16::from_le_bytes([p[0], p[1]])))
}

fn u32_em(b: &[u8], i: usize) -> Result<u32, String> {
    let p = b.get(i..i + 4).ok_or("arquivo cortado")?;
    Ok(u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
}

impl Entrada {
    pub fn simples(nome: &str, dados: Vec<u8>) -> Self {
        let mut c = flate2::Crc::new();
        c.update(&dados);
        Self {
            nome: nome.to_string(),
            metodo: 0,
            crc: c.sum(),
            tamanho: dados.len() as u32,
            dados,
        }
    }

    pub fn comprimida(nome: &str, dados: &[u8]) -> Result<Self, String> {
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(dados).map_err(|e| e.to_string())?;
        let mut e = Self::simples(nome, dados.to_vec());
        e.dados = z.finish().map_err(|e| e.to_string())?;
        e.metodo = 8;
        Ok(e)
    }

    pub fn conteudo(&self) -> Result<Vec<u8>, String> {
        if self.metodo == 0 {
            return Ok(self.dados.clone());
        }
        let mut v = Vec::new();
        flate2::read::DeflateDecoder::new(self.dados.as_slice())
            .take(MAX_ENTRADA)
            .read_to_end(&mut v)
            .map_err(|e| format!("{}: {e}", self.nome))?;
        Ok(v)
    }
}

/// Onde começa o registro do fim (o comentário, se houver, vem depois dele).
pub fn fim(b: &[u8]) -> Result<usize, String> {
    let ultimo = b.len().checked_sub(22).ok_or("não é um arquivo ZIP")?;
    (ultimo.saturating_sub(0xffff)..=ultimo)
        .rev()
        .find(|i| u32_em(b, *i) == Ok(FIM) && u16_em(b, i + 20) == Ok(b.len() - i - 22))
        .ok_or_else(|| "não é um arquivo ZIP".into())
}

pub fn ler(b: &[u8]) -> Result<Vec<Entrada>, String> {
    let f = fim(b)?;
    let n = u16_em(b, f + 10)?;
    let mut i = u32_em(b, f + 16)? as usize;
    let mut saida = Vec::with_capacity(n);
    for _ in 0..n {
        if u32_em(b, i)? != CENTRAL {
            return Err("índice estragado".into());
        }
        let metodo = u16_em(b, i + 10)? as u16;
        let (ln, le, lc) = (u16_em(b, i + 28)?, u16_em(b, i + 30)?, u16_em(b, i + 32)?);
        let nome = b.get(i + 46..i + 46 + ln).ok_or("arquivo cortado")?;
        let nome = String::from_utf8(nome.to_vec()).map_err(|_| "nome que não é UTF-8")?;
        if metodo != 0 && metodo != 8 {
            return Err(format!("{nome}: compressão {metodo} não suportada"));
        }
        let (crc, comp, tamanho) = (u32_em(b, i + 16)?, u32_em(b, i + 20)?, u32_em(b, i + 24)?);
        // O cabeçalho local pode ter outro tamanho de extras: é ele que diz onde os dados começam.
        let l = u32_em(b, i + 42)? as usize;
        if u32_em(b, l)? != LOCAL {
            return Err(format!("{nome}: cabeçalho estragado"));
        }
        let ini = l + 30 + u16_em(b, l + 26)? + u16_em(b, l + 28)?;
        let dados = b
            .get(ini..ini + comp as usize)
            .ok_or("arquivo cortado")?
            .to_vec();
        if !nome.ends_with('/') {
            saida.push(Entrada {
                nome,
                metodo,
                crc,
                tamanho,
                dados,
            });
        }
        i += 46 + ln + le + lc;
    }
    Ok(saida)
}

pub fn escrever(entradas: &[Entrada]) -> Result<Vec<u8>, String> {
    let n = u16::try_from(entradas.len()).map_err(|_| "arquivos demais no APK")?;
    let mut v: Vec<u8> = Vec::new();
    let mut indice: Vec<u8> = Vec::new();
    for e in entradas {
        let onde = u32::try_from(v.len()).map_err(|_| "o APK passa de 4 GB")?;
        // O alinhamento é dos dados; faz-se com zeros no campo de extras, como o zipalign.
        let alvo = match (e.metodo, e.nome.ends_with(".so")) {
            (0, true) => PAGINA,
            (0, false) => 4,
            _ => 1,
        };
        let sem = v.len() + 30 + e.nome.len();
        let folga = sem.next_multiple_of(alvo) - sem;
        // Comum aos dois cabeçalhos: versão, marcas (bit 11 = nomes em UTF-8), método, data fixa, soma e tamanhos.
        let mut comum: Vec<u8> = Vec::new();
        for x in [20u16, 0x0800, e.metodo, 0, 0x5821] {
            comum.extend(x.to_le_bytes());
        }
        for x in [e.crc, e.dados.len() as u32, e.tamanho] {
            comum.extend(x.to_le_bytes());
        }
        comum.extend((e.nome.len() as u16).to_le_bytes());
        v.extend(LOCAL.to_le_bytes());
        v.extend(&comum);
        v.extend((folga as u16).to_le_bytes());
        v.extend(e.nome.as_bytes());
        v.resize(v.len() + folga, 0);
        v.extend(&e.dados);
        indice.extend(CENTRAL.to_le_bytes());
        indice.extend(20u16.to_le_bytes());
        indice.extend(&comum);
        // Sem extras, comentário, disco nem atributos.
        indice.extend([0; 12]);
        indice.extend(onde.to_le_bytes());
        indice.extend(e.nome.as_bytes());
    }
    let ini = u32::try_from(v.len()).map_err(|_| "o APK passa de 4 GB")?;
    v.extend(&indice);
    v.extend(FIM.to_le_bytes());
    v.extend([0; 4]);
    v.extend(n.to_le_bytes());
    v.extend(n.to_le_bytes());
    v.extend((indice.len() as u32).to_le_bytes());
    v.extend(ini.to_le_bytes());
    v.extend([0; 2]);
    Ok(v)
}
