//! Texto com fonte TrueType/OpenType no HUD (`fonte` em `estado.hud`). Rasteriza cada letra com `fontdue` no tamanho
//! REAL em pixels da janela (nítido em qualquer resolução), vira textura PNG pequena e é desenhada como sprite.
//! A parte de layout não depende do SDL e é testada sozinha.
use crate::render::{Cor, Renderer, RetF, SpriteHandle};
use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::sync::Arc;

pub const TAMANHO_MIN: f32 = 6.0;
pub const TAMANHO_MAX: f32 = 200.0;
pub const TAMANHO_PADRAO: f32 = 24.0;

pub struct Fonte(Font);

impl std::fmt::Debug for Fonte {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Fonte(..)")
    }
}

/// Uma letra posicionada: canto superior esquerdo relativo ao início do texto, em pixels do tamanho pedido.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glifo {
    pub ch: char,
    pub x: f32,
    pub y: f32,
    pub w: u32,
    pub h: u32,
}

impl Fonte {
    pub fn de_bytes(bytes: &[u8]) -> Result<Self, String> {
        Font::from_bytes(bytes, FontSettings::default())
            .map(Fonte)
            .map_err(|e| format!("fonte inválida (TTF/OTF): {e}"))
    }

    /// Quanto o texto avança na linha (a soma das letras), sem as posicionar.
    pub fn avanco(&self, texto: &str, px: f32) -> f32 {
        texto
            .chars()
            .map(|c| self.0.metrics(c, px).advance_width)
            .sum()
    }

    pub fn tem(&self, c: char) -> bool {
        self.0.lookup_glyph_index(c) != 0
    }

    /// Posiciona o texto numa linha só. `px` é o tamanho da fonte em pixels.
    pub fn posicionar(&self, texto: &str, px: f32) -> Vec<Glifo> {
        let ascent = self
            .0
            .horizontal_line_metrics(px)
            .map_or(px * 0.8, |l| l.ascent);
        let mut pen = 0.0f32;
        let mut saida = Vec::new();
        for ch in texto.chars() {
            let m = self.0.metrics(ch, px);
            if m.width > 0 && m.height > 0 {
                saida.push(Glifo {
                    ch,
                    x: (pen + m.xmin as f32).round(),
                    y: (ascent - (m.ymin + m.height as i32) as f32).round(),
                    w: m.width as u32,
                    h: m.height as u32,
                });
            }
            pen += m.advance_width;
        }
        saida
    }

    /// PNG RGBA (cor sólida + cobertura da letra como alfa) da letra no tamanho `px`.
    fn letra_png(&self, ch: char, px: f32, cor: [u8; 3]) -> Result<Option<Vec<u8>>, String> {
        let (m, cobertura) = self.0.rasterize(ch, px);
        if m.width == 0 || m.height == 0 {
            return Ok(None);
        }
        let mut rgba = Vec::with_capacity(cobertura.len() * 4);
        for a in cobertura {
            rgba.extend_from_slice(&[cor[0], cor[1], cor[2], a]);
        }
        let mut saida = Vec::new();
        {
            let mut e = png::Encoder::new(&mut saida, m.width as u32, m.height as u32);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let mut w = e.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(&rgba).map_err(|e| e.to_string())?;
        }
        Ok(Some(saida))
    }
}

/// Texto de HUD com fonte, já com as variáveis trocadas. Coordenadas e tamanho na tela lógica.
#[derive(Debug, Clone, PartialEq)]
pub struct TextoTtf {
    pub fonte: String,
    pub texto: String,
    pub x: f32,
    pub y: f32,
    pub tamanho: f32,
    pub cor: Cor,
    /// Em vez das letras, o contorno delas: grossura (pixels lógicos) e lado.
    pub traco: Option<(f32, crate::contorno::Lado)>,
}

/// Texturas das letras já criadas (por fonte, letra, tamanho em pixels da janela e cor).
#[derive(Default)]
pub struct CacheGlifos {
    mapa: HashMap<(String, char, u32, [u8; 3]), Option<SpriteHandle>>,
    /// Contornos das letras: textura e quanto passam da letra para cada lado.
    #[allow(clippy::type_complexity)]
    tracos: HashMap<
        (String, char, u32, u32, crate::contorno::Lado),
        Option<(SpriteHandle, (u32, u32), f32)>,
    >,
}

impl CacheGlifos {
    /// Letras prontas para `desenhar_sprite`, em coordenadas lógicas. Cria as texturas que faltarem.
    pub fn preparar(
        &mut self,
        r: &mut dyn Renderer,
        fontes: &HashMap<String, Arc<Fonte>>,
        textos: &[TextoTtf],
        tela: (f64, f64),
    ) -> Result<Vec<(SpriteHandle, RetF)>, String> {
        let (jw, jh) = r.tamanho_janela();
        let escala = if jw == 0 || jh == 0 {
            1.0
        } else {
            (jw as f64 / tela.0).min(jh as f64 / tela.1) as f32
        };
        let mut saida = Vec::new();
        for t in textos {
            let Some(fonte) = fontes.get(&t.fonte) else {
                continue;
            };
            let px = (t.tamanho * escala).round().max(1.0);
            // Origem do texto em pixels inteiros da janela: as letras caem na grade de pixels e não tremem.
            let (ox, oy) = ((t.x * escala).round(), (t.y * escala).round());
            for g in fonte.posicionar(&t.texto, px) {
                if let Some((grossura, lado)) = t.traco {
                    let gp = (grossura * escala * 2.0).round().max(1.0);
                    let chave = (t.fonte.clone(), g.ch, px as u32, gp as u32, lado);
                    if !self.tracos.contains_key(&chave) {
                        let (m, alfa) = fonte.0.rasterize(g.ch, px);
                        let feito = if m.width == 0 || m.height == 0 {
                            None
                        } else {
                            let (w, h, borda, a) =
                                crate::contorno::mascara(&alfa, m.width, m.height, gp / 2.0, lado);
                            let tex = r.carregar_mascara(w as u32, h as u32, &a)?;
                            Some((tex, (w as u32, h as u32), borda as f32))
                        };
                        self.tracos.insert(chave.clone(), feito);
                    }
                    if let Some(Some((h, tam, borda))) = self.tracos.get(&chave) {
                        saida.push((
                            *h,
                            RetF {
                                x: (ox + g.x - borda) / escala,
                                y: (oy + g.y - borda) / escala,
                                w: tam.0 as f32 / escala,
                                h: tam.1 as f32 / escala,
                            },
                        ));
                    }
                    continue;
                }
                let chave = (
                    t.fonte.clone(),
                    g.ch,
                    px as u32,
                    [t.cor.0, t.cor.1, t.cor.2],
                );
                if !self.mapa.contains_key(&chave) {
                    let h = match fonte.letra_png(g.ch, px, [t.cor.0, t.cor.1, t.cor.2])? {
                        Some(png) => Some(r.carregar_sprite(&png)?),
                        None => None,
                    };
                    self.mapa.insert(chave.clone(), h);
                }
                if let Some(Some(h)) = self.mapa.get(&chave) {
                    saida.push((
                        *h,
                        RetF {
                            x: (ox + g.x) / escala,
                            y: (oy + g.y) / escala,
                            w: g.w as f32 / escala,
                            h: g.h as f32 / escala,
                        },
                    ));
                }
            }
        }
        Ok(saida)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const FONTE: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/jogos/recolhe-e-desvia/assets/fontes/LiberationSans-Bold.ttf"
    ));

    #[test]
    fn rejeita_arquivo_que_nao_e_fonte() {
        assert!(Fonte::de_bytes(b"isto nao e uma fonte").is_err());
        assert!(Fonte::de_bytes(&[]).is_err());
    }

    #[test]
    fn posiciona_letras_em_ordem_sem_espaco() {
        let f = Fonte::de_bytes(FONTE).unwrap();
        let g = f.posicionar("Ola mundo", 24.0);
        assert_eq!(g.len(), 8); // o espaço não vira textura
        assert!(
            g.windows(2).all(|p| p[0].x < p[1].x),
            "letras em ordem na horizontal"
        );
        assert!(g
            .iter()
            .all(|l| l.w > 0 && l.h > 0 && l.y >= -2.0 && l.y < 30.0));
    }

    #[test]
    fn tamanho_maior_gera_letras_maiores_e_texto_vazio_nada() {
        let f = Fonte::de_bytes(FONTE).unwrap();
        let (p, m) = (f.posicionar("A", 12.0), f.posicionar("A", 48.0));
        assert!(m[0].h > p[0].h * 3);
        assert!(f.posicionar("", 24.0).is_empty());
    }

    #[test]
    fn letra_vira_png_valido_com_a_cor() {
        let f = Fonte::de_bytes(FONTE).unwrap();
        let png = f.letra_png('A', 32.0, [10, 20, 30]).unwrap().unwrap();
        let mut leitor = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut buf = vec![0; leitor.output_buffer_size()];
        let info = leitor.next_frame(&mut buf).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert!(buf.chunks(4).any(|p| p[3] > 200)); // miolo da letra opaco
        assert!(buf.chunks(4).all(|p| p[..3] == [10, 20, 30]));
        assert!(f.letra_png(' ', 32.0, [0, 0, 0]).unwrap().is_none());
    }
}
