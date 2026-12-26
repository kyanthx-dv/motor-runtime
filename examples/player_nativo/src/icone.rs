//! O ícone do jogo no `.exe` exportado: `assets/icone.png` do jogo (ou o padrão), em todos os tamanhos do Windows.
//!
//! Só o Windows sabe gravar recursos num executável, por isso `por_no_exe` só existe lá; o resto é testado em todo lado.

/// Tamanhos que o Explorador e a barra de tarefas pedem. O de 256 vai em PNG; os outros, em BMP de 32 bits.
const LADOS: [u32; 6] = [16, 24, 32, 48, 64, 256];
pub const CAMINHO: &str = "assets/icone.png";
pub(crate) const PADRAO: &[u8] = include_bytes!("../android/icone-padrao.png");
const LADO_MAX: u32 = 4096;

struct Imagem {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

fn decodificar(png: &[u8]) -> Result<Imagem, String> {
    let mut d = png::Decoder::new(png);
    d.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut r = d.read_info().map_err(|e| format!("ícone: {e}"))?;
    let (w, h) = (r.info().width, r.info().height);
    if w > LADO_MAX || h > LADO_MAX {
        return Err(format!(
            "ícone: grande demais (máximo {LADO_MAX}x{LADO_MAX})"
        ));
    }
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).map_err(|e| format!("ícone: {e}"))?;
    let dados = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => dados.to_vec(),
        png::ColorType::GrayscaleAlpha => dados
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Rgb => dados
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        outro => return Err(format!("ícone: tipo de cor {outro:?} não suportado")),
    };
    Ok(Imagem { w, h, rgba })
}

/// Reduz (ou amplia) para um quadrado, sem deformar: o que sobra fica transparente.
fn quadrado(i: &Imagem, lado: u32) -> Vec<u8> {
    let escala = f64::from(i.w.max(i.h)) / f64::from(lado);
    let (fx, fy) = (
        (f64::from(lado) - f64::from(i.w) / escala) / 2.0,
        (f64::from(lado) - f64::from(i.h) / escala) / 2.0,
    );
    // Cada ponto novo é a média da área que cobre na imagem; a cor pesa pelo alfa, para a borda não escurecer.
    let faixa = |n: u32, folga: f64, max: u32| {
        let a = (f64::from(n) - folga) * escala;
        (a.max(0.0), (a + escala).min(f64::from(max)))
    };
    let mut saida = Vec::with_capacity((lado * lado * 4) as usize);
    for y in 0..lado {
        let (y0, y1) = faixa(y, fy, i.h);
        for x in 0..lado {
            let (x0, x1) = faixa(x, fx, i.w);
            let (mut cor, mut alfa) = ([0.0f64; 3], 0.0f64);
            if x1 > x0 && y1 > y0 {
                for sy in y0 as u32..(y1.ceil() as u32).min(i.h) {
                    let py = y1.min(f64::from(sy) + 1.0) - y0.max(f64::from(sy));
                    for sx in x0 as u32..(x1.ceil() as u32).min(i.w) {
                        let px = x1.min(f64::from(sx) + 1.0) - x0.max(f64::from(sx));
                        let p = &i.rgba[((sy * i.w + sx) * 4) as usize..][..4];
                        let a = px * py * f64::from(p[3]);
                        alfa += a;
                        for (c, v) in cor.iter_mut().zip(p) {
                            *c += a * f64::from(*v);
                        }
                    }
                }
            }
            for c in cor {
                saida.push(if alfa > 0.0 {
                    (c / alfa).round() as u8
                } else {
                    0
                });
            }
            saida.push((alfa / (escala * escala)).round().min(255.0) as u8);
        }
    }
    saida
}

fn em_png(rgba: &[u8], lado: u32) -> Result<Vec<u8>, String> {
    let mut v = Vec::new();
    let mut e = png::Encoder::new(&mut v, lado, lado);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .and_then(|mut w| w.write_image_data(rgba))
        .map_err(|e| format!("ícone: {e}"))?;
    Ok(v)
}

/// A imagem num quadrado de cada lado pedido, em PNG.
pub fn em_pngs(png: &[u8], lados: &[u32]) -> Result<Vec<Vec<u8>>, String> {
    let i = decodificar(png)?;
    lados
        .iter()
        .map(|l| em_png(&quadrado(&i, *l), *l))
        .collect()
}

/// BMP de ícone: cabeçalho com a altura em dobro, pontos BGRA de baixo para cima e a máscara de 1 bit (toda a zero,
/// porque a transparência vem do alfa).
fn em_bmp(rgba: &[u8], lado: u32) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend(40u32.to_le_bytes());
    v.extend(lado.to_le_bytes());
    v.extend((lado * 2).to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(32u16.to_le_bytes());
    v.extend([0; 24]);
    for linha in rgba.chunks((lado * 4) as usize).rev() {
        for p in linha.chunks(4) {
            v.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    let mascara = lado.div_ceil(32) * 4 * lado;
    v.resize(v.len() + mascara as usize, 0);
    v
}

/// As imagens do ícone, cada uma com o lado, prontas para virar recursos do Windows.
pub fn imagens(png: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, String> {
    let i = decodificar(png)?;
    LADOS
        .iter()
        .map(|&lado| {
            let q = quadrado(&i, lado);
            let dados = if lado == 256 {
                em_png(&q, lado)?
            } else {
                em_bmp(&q, lado)
            };
            Ok((lado, dados))
        })
        .collect()
}

/// O recurso que junta as imagens (`GRPICONDIR`); os números delas começam em 1.
pub fn grupo(imagens: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend(0u16.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend((imagens.len() as u16).to_le_bytes());
    for (i, (lado, dados)) in imagens.iter().enumerate() {
        // 256 escreve-se 0.
        v.extend([*lado as u8, *lado as u8, 0, 0]);
        v.extend(1u16.to_le_bytes());
        v.extend(32u16.to_le_bytes());
        v.extend((dados.len() as u32).to_le_bytes());
        v.extend((i as u16 + 1).to_le_bytes());
    }
    v
}

/// As imagens do ícone do jogo; se o PNG dele não presta, as do padrão, com o motivo.
pub fn do_jogo(png: Option<&[u8]>) -> (Vec<(u32, Vec<u8>)>, Option<String>) {
    let padrao = || imagens(PADRAO).unwrap_or_default();
    match png.map(imagens) {
        Some(Ok(v)) => (v, None),
        Some(Err(e)) => (padrao(), Some(e)),
        None => (padrao(), None),
    }
}

/// Grava o ícone num executável que ainda não tem o jogo anexado (o Windows deita fora o que vem depois do fim).
#[cfg(windows)]
pub fn por_no_exe(exe: &std::path::Path, imagens: &[(u32, Vec<u8>)]) -> Result<(), String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn BeginUpdateResourceW(nome: *const u16, apagar: i32) -> *mut c_void;
        fn UpdateResourceW(
            h: *mut c_void,
            tipo: *const u16,
            nome: *const u16,
            lingua: u16,
            dados: *const c_void,
            n: u32,
        ) -> i32;
        fn EndUpdateResourceW(h: *mut c_void, descartar: i32) -> i32;
    }
    const RT_ICON: usize = 3;
    const RT_GROUP_ICON: usize = 14;
    let nome: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let mut recursos: Vec<(usize, usize, Vec<u8>)> = imagens
        .iter()
        .enumerate()
        .map(|(i, (_, d))| (RT_ICON, i + 1, d.clone()))
        .collect();
    recursos.push((RT_GROUP_ICON, 1, grupo(imagens)));
    let tentar = || {
        // SAFETY: `nome` termina em zero; `h` vem de `BeginUpdateResourceW` e fecha-se uma só vez; os dados vivem até ao fim
        // da chamada; tipo e nome são números (MAKEINTRESOURCE), não ponteiros.
        unsafe {
            let h = BeginUpdateResourceW(nome.as_ptr(), 0);
            if h.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            for (tipo, id, d) in &recursos {
                let ok = UpdateResourceW(
                    h,
                    *tipo as *const u16,
                    *id as *const u16,
                    0,
                    d.as_ptr().cast(),
                    d.len() as u32,
                );
                if ok == 0 {
                    let e = std::io::Error::last_os_error();
                    EndUpdateResourceW(h, 1);
                    return Err(e);
                }
            }
            if EndUpdateResourceW(h, 0) == 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    };
    // O antivírus costuma segurar um .exe acabado de escrever: espera um pouco e tenta de novo.
    let mut r = tentar();
    for _ in 0..8 {
        if r.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        r = tentar();
    }
    r.map_err(|e| format!("ícone: {e}"))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn png(w: u32, h: u32, cor: [u8; 4]) -> Vec<u8> {
        let mut v = Vec::new();
        let mut e = png::Encoder::new(&mut v, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&cor.repeat((w * h) as usize))
            .unwrap();
        v
    }

    #[test]
    fn todos_os_tamanhos_e_o_grupo_bate_com_eles() {
        let v = imagens(&png(40, 40, [10, 20, 30, 255])).unwrap();
        assert_eq!(v.iter().map(|x| x.0).collect::<Vec<_>>(), LADOS);
        let g = grupo(&v);
        assert_eq!(g.len(), 6 + 14 * LADOS.len());
        let (lado, d) = &v[0];
        assert_eq!(d.len(), 40 + 16 * 16 * 4 + 4 * 16, "BMP de {lado}");
        assert_eq!(&d[40..44], &[30, 20, 10, 255], "BGRA");
        assert_eq!(&v[5].1[1..4], b"PNG");
        assert_eq!(g[6 + 14 * 5], 0, "256 escreve-se 0");
        assert_eq!(
            u32::from_le_bytes(g[14..18].try_into().unwrap()),
            d.len() as u32
        );
    }

    #[test]
    fn imagem_deitada_nao_deforma() {
        let i = decodificar(&png(64, 32, [255, 0, 0, 255])).unwrap();
        let q = quadrado(&i, 16);
        let alfa = |x: usize, y: usize| q[(y * 16 + x) * 4 + 3];
        assert_eq!(
            (alfa(8, 0), alfa(8, 3), alfa(8, 8), alfa(8, 15)),
            (0, 0, 255, 0)
        );
        assert_eq!(&q[(8 * 16 + 8) * 4..][..3], &[255, 0, 0]);
    }

    #[test]
    fn imagem_estragada_usa_o_padrao_e_diz_porque() {
        let (v, e) = do_jogo(Some(b"nao e png"));
        assert_eq!(v.len(), LADOS.len());
        assert!(e.unwrap().contains("ícone"));
        assert!(do_jogo(None).1.is_none());
        assert_eq!(do_jogo(None).0.len(), LADOS.len());
    }
}
