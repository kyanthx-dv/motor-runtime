//! `AndroidManifest.xml` no formato binário do Android: troca textos da tabela e dois números de atributos.
const XML: usize = 0x0003;
const TEXTOS: usize = 0x0001;
const IDS: usize = 0x0180;
const ELEMENTO: usize = 0x0102;
const UTF8: u32 = 1 << 8;
const VERSION_CODE: u32 = 0x0101_021b;
const SCREEN_ORIENTATION: u32 = 0x0101_001e;
/// `portrait`.
const EM_PE: u32 = 1;

fn u16_em(b: &[u8], i: usize) -> Result<usize, String> {
    let p = b.get(i..i + 2).ok_or("cortado")?;
    Ok(usize::from(u16::from_le_bytes([p[0], p[1]])))
}

fn u32_em(b: &[u8], i: usize) -> Result<u32, String> {
    let p = b.get(i..i + 4).ok_or("cortado")?;
    Ok(u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
}

fn por(b: &mut [u8], i: usize, v: u32) -> Result<(), String> {
    b.get_mut(i..i + 4)
        .ok_or("cortado")?
        .copy_from_slice(&v.to_le_bytes());
    Ok(())
}

/// Tamanho de um texto: 1 ou 2 unidades, conforme o bit de cima. Devolve (tamanho, unidades lidas).
fn tamanho_utf8(b: &[u8], i: usize) -> Result<(usize, usize), String> {
    let a = usize::from(*b.get(i).ok_or("cortado")?);
    if a & 0x80 == 0 {
        return Ok((a, 1));
    }
    Ok((
        (a & 0x7f) << 8 | usize::from(*b.get(i + 1).ok_or("cortado")?),
        2,
    ))
}

fn ler_textos(p: &[u8]) -> Result<Vec<String>, String> {
    let n = u32_em(p, 8)? as usize;
    if u32_em(p, 12)? != 0 {
        return Err("textos com estilo não são suportados".into());
    }
    let utf8 = u32_em(p, 16)? & UTF8 != 0;
    let ini = u32_em(p, 20)? as usize;
    let cab = u16_em(p, 2)?;
    let mut v = Vec::with_capacity(n.min(4096));
    for k in 0..n {
        let i = ini + u32_em(p, cab + 4 * k)? as usize;
        v.push(if utf8 {
            let (_, a) = tamanho_utf8(p, i)?;
            let (n, c) = tamanho_utf8(p, i + a)?;
            let t = p.get(i + a + c..i + a + c + n).ok_or("cortado")?;
            String::from_utf8(t.to_vec()).map_err(|_| "texto que não é UTF-8")?
        } else {
            let mut n = u16_em(p, i)?;
            let mut i = i + 2;
            if n & 0x8000 != 0 {
                n = (n & 0x7fff) << 16 | u16_em(p, i)?;
                i += 2;
            }
            let t = p.get(i..i + 2 * n).ok_or("cortado")?;
            let u: Vec<u16> = t
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&u).map_err(|_| "texto que não é UTF-16")?
        });
    }
    Ok(v)
}

/// A mesma tabela, na mesma ordem, em UTF-16 (os atributos apontam para a posição, não para o texto).
fn escrever_textos(t: &[String]) -> Result<Vec<u8>, String> {
    let (mut onde, mut dados) = (Vec::new(), Vec::new());
    for s in t {
        onde.extend((dados.len() as u32).to_le_bytes());
        let u: Vec<u16> = s.encode_utf16().collect();
        let n = u16::try_from(u.len())
            .ok()
            .filter(|n| *n < 0x8000)
            .ok_or("texto grande demais")?;
        dados.extend(n.to_le_bytes());
        dados.extend(u.iter().flat_map(|c| c.to_le_bytes()));
        dados.extend([0, 0]);
    }
    dados.resize(dados.len().next_multiple_of(4), 0);
    let ini = 28 + onde.len() as u32;
    let mut v = Vec::new();
    v.extend((TEXTOS as u16).to_le_bytes());
    v.extend(28u16.to_le_bytes());
    for x in [ini + dados.len() as u32, t.len() as u32, 0, 0, ini, 0] {
        v.extend(x.to_le_bytes());
    }
    v.extend(onde);
    v.extend(dados);
    Ok(v)
}

/// Cada texto de `textos` tem de existir no manifesto: um APK-base trocado dá erro em vez de um app com o nome errado.
pub fn trocar(
    xml: &[u8],
    textos: &[(&str, &str)],
    codigo: u32,
    em_pe: bool,
) -> Result<Vec<u8>, String> {
    if u16_em(xml, 0)? != XML || u32_em(xml, 4)? as usize != xml.len() {
        return Err("não é um manifesto binário".into());
    }
    let mut saida = xml[..8].to_vec();
    let mut ids: Vec<u32> = Vec::new();
    let mut codigos = 0;
    let mut orientacoes = 0;
    let mut i = 8;
    while i < xml.len() {
        let (tipo, n) = (u16_em(xml, i)?, u32_em(xml, i + 4)? as usize);
        let mut p = xml
            .get(i..i + n)
            .filter(|_| n >= 8)
            .ok_or("cortado")?
            .to_vec();
        match tipo {
            TEXTOS => {
                let mut t = ler_textos(&p)?;
                for (de, para) in textos {
                    let mut achou = false;
                    for s in t.iter_mut().filter(|s| *s == de) {
                        *s = (*para).to_string();
                        achou = true;
                    }
                    if !achou {
                        return Err(format!("falta o texto {de}"));
                    }
                }
                p = escrever_textos(&t)?;
            }
            IDS => {
                ids = (8..n)
                    .step_by(4)
                    .map(|k| u32_em(&p, k))
                    .collect::<Result<_, _>>()?;
            }
            ELEMENTO => {
                let ini = 16 + u16_em(&p, 24)?;
                let (passo, quantos) = (u16_em(&p, 26)?, u16_em(&p, 28)?);
                for k in 0..quantos {
                    let a = ini + k * passo;
                    let nome = u32_em(&p, a + 4)? as usize;
                    match ids.get(nome) {
                        Some(&VERSION_CODE) => {
                            por(&mut p, a + 16, codigo)?;
                            codigos += 1;
                        }
                        Some(&SCREEN_ORIENTATION) => {
                            if em_pe {
                                por(&mut p, a + 16, EM_PE)?;
                            }
                            orientacoes += 1;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        saida.extend(p);
        i += n;
    }
    if codigos != 1 || orientacoes != 1 {
        return Err("falta versionCode ou screenOrientation".into());
    }
    let n = saida.len() as u32;
    por(&mut saida, 4, n)?;
    Ok(saida)
}
