//! Texturas das formas das partículas (círculo, triângulo, losango, estrela, linha, quadrado): imagens brancas
//! 64x64 com borda suave, geradas na hora. O jogo as tinge com a cor da partícula. Sem SDL: testável sozinho.
use crate::particulas::Forma;

const LADO: u32 = 64;
/// Pontos por pixel (por eixo) usados para suavizar a borda.
const AMOSTRAS: u32 = 4;

/// O ponto (x, y), de -1 a 1 a partir do centro, está dentro da forma?
fn dentro(forma: Forma, x: f64, y: f64) -> bool {
    match forma {
        Forma::Quadrado | Forma::Imagem => true,
        Forma::Circulo => x * x + y * y <= 1.0,
        // Aponta para cima (a rotação da partícula gira o desenho).
        Forma::Triangulo => (-1.0..=1.0).contains(&y) && x.abs() <= (y + 1.0) / 2.0,
        Forma::Losango => x.abs() + y.abs() <= 1.0,
        Forma::Estrela => estrela(x, y),
        // Barra fina na horizontal, com 1/8 da altura.
        Forma::Linha => y.abs() <= 0.125,
    }
}

/// Estrela de 5 pontas: o raio do contorno varia entre o externo (1) e o interno (0,45).
fn estrela(x: f64, y: f64) -> bool {
    let r = x.hypot(y);
    if r > 1.0 {
        return false;
    }
    // Ângulo medido de "cima", em 0..2π; cada ponta ocupa 72°.
    let a = (x.atan2(-y) + std::f64::consts::TAU) % std::f64::consts::TAU;
    let fase = (a % (std::f64::consts::TAU / 5.0)) / (std::f64::consts::TAU / 5.0);
    let t = fase.min(1.0 - fase) * 2.0; // 0 na ponta, 1 no vale
    let limite = 1.0 - t * (1.0 - 0.45);
    r <= limite
}

/// PNG RGBA 64x64 (branco com alfa) da forma.
pub fn png(forma: Forma) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((LADO * LADO * 4) as usize);
    for py in 0..LADO {
        for px in 0..LADO {
            let mut dentro_n = 0u32;
            for sy in 0..AMOSTRAS {
                for sx in 0..AMOSTRAS {
                    let fx = (f64::from(px) + (f64::from(sx) + 0.5) / f64::from(AMOSTRAS))
                        / f64::from(LADO);
                    let fy = (f64::from(py) + (f64::from(sy) + 0.5) / f64::from(AMOSTRAS))
                        / f64::from(LADO);
                    if dentro(forma, fx * 2.0 - 1.0, fy * 2.0 - 1.0) {
                        dentro_n += 1;
                    }
                }
            }
            let a = (dentro_n * 255 / (AMOSTRAS * AMOSTRAS)) as u8;
            pixels.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    let mut saida = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut saida, LADO, LADO);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().expect("cabeçalho PNG em memória");
        w.write_image_data(&pixels).expect("dados PNG em memória");
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    fn alfa_no_centro_e_canto(f: Forma) -> (u8, u8) {
        let bytes = png(f);
        let mut dec = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
        let mut buf = vec![0; dec.output_buffer_size()];
        let info = dec.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (LADO, LADO));
        let a = |x: u32, y: u32| buf[((y * LADO + x) * 4 + 3) as usize];
        (a(LADO / 2, LADO / 2), a(1, 1))
    }

    #[test]
    fn cada_forma_tem_centro_cheio_e_canto_vazio_menos_o_quadrado() {
        for f in [
            Forma::Circulo,
            Forma::Triangulo,
            Forma::Losango,
            Forma::Estrela,
            Forma::Linha,
        ] {
            let (c, k) = alfa_no_centro_e_canto(f);
            assert_eq!(c, 255, "{f:?} centro");
            assert_eq!(k, 0, "{f:?} canto");
        }
        assert_eq!(alfa_no_centro_e_canto(Forma::Quadrado), (255, 255));
    }

    #[test]
    fn estrela_e_triangulo_tem_a_ponta_para_cima() {
        for f in [Forma::Estrela, Forma::Triangulo] {
            let bytes = png(f);
            let mut dec = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
            let mut buf = vec![0; dec.output_buffer_size()];
            dec.next_frame(&mut buf).unwrap();
            let a = |x: u32, y: u32| buf[((y * LADO + x) * 4 + 3) as usize];
            // Perto do topo, só o meio é preenchido; perto do pé do triângulo, as laterais também.
            assert_eq!(a(LADO / 2, 4), 255, "{f:?} topo central");
            assert_eq!(a(6, 4), 0, "{f:?} topo lateral");
        }
    }
}
