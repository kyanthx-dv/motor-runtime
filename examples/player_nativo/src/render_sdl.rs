//! Única implementação de `Renderer` hoje: SDL2 (canvas acelerado com vsync; software sem tela ou se pedido).
use crate::render::{ConfigJanela, Cor, Recorte, Renderer, Ret, RetF, SpriteHandle};
use png::ColorType;
use sdl2::pixels::Color;
use sdl2::rect::{FRect, Rect};
use sdl2::render::{Texture, TextureCreator, WindowCanvas};
use sdl2::video::WindowContext;
use sdl2::VideoSubsystem;
use std::collections::HashMap;
use std::io::Cursor;

pub struct RendererSdl {
    canvas: WindowCanvas,
    logico: (u32, u32),
    vsync: bool,
    descricao: String,
    rects: Vec<Rect>,
    frects: Vec<FRect>,
    texture_creator: &'static TextureCreator<WindowContext>,
    textures: HashMap<u32, Texture<'static>>,
    pngs: HashMap<u32, Vec<u8>>,
    /// Textura -> a mesma toda branca.
    silhuetas: HashMap<u32, SpriteHandle>,
    /// Imagens (largura, altura, opacidade) de quem tem contorno.
    opacidades: HashMap<u32, std::rc::Rc<(u32, u32, Vec<u8>)>>,
    contornos: HashMap<ChaveContorno, Option<(SpriteHandle, f32)>>,
    lisas: std::collections::HashSet<u32>,
    proximo_sprite: u32,
    /// Textura do mapa de luz e o tamanho dela.
    luz: Option<(SpriteHandle, (u32, u32))>,
    modo: crate::tela::ModoTela,
    /// `esticar` e `preencher`: escala e deslocamento aplicados por nós ao desenhar. Sem `set_scale`/`set_viewport`
    /// do SDL, que reescrevem as coordenadas do toque de um jeito que não dá para desfazer com segurança.
    transf: Option<((f32, f32), (f32, f32))>,
}

/// Retângulo lógico -> retângulo de desenho, com a escala e o deslocamento do modo (se houver).
fn rect_f(t: Option<((f32, f32), (f32, f32))>, x: f32, y: f32, w: f32, h: f32) -> FRect {
    match t {
        None => FRect::new(x, y, w, h),
        Some((e, d)) => FRect::new(x * e.0 + d.0, y * e.1 + d.1, w * e.0, h * e.1),
    }
}

/// Encosta as bordas do retângulo na grade de pixels da tela (escala `e`). Vizinhos continuam dividindo a mesma
/// borda; sem isso, com a tela reduzida ou ampliada, sobram frestas (listras) entre as faixas de um círculo.
fn na_grade(r: FRect, e: (f32, f32)) -> FRect {
    if e.0 == 1.0 && e.1 == 1.0 {
        return r;
    }
    let lado = |ini: f32, tam: f32, k: f32| {
        let a = (ini * k).round();
        let b = ((ini + tam) * k).round();
        // a folga evita que 8,9999 vire 8 quando o SDL volta a multiplicar pela escala (na posição e no tamanho)
        ((a + 0.01) / k, (b - a + 0.01) / k)
    };
    let (x, w) = lado(r.x(), r.width(), e.0);
    let (y, h) = lado(r.y(), r.height(), e.1);
    FRect::new(x, y, w, h)
}

/// Com a tela reduzida, uma faixa fina pode não cobrir nenhum pixel inteiro. O SDL a desenharia com 1 px, por cima da
/// vizinha: opaca não se nota, transparente vira listra.
fn some_na_grade(r: &FRect, e: (f32, f32)) -> bool {
    e != (1.0, 1.0) && (r.width() * e.0 < 0.5 || r.height() * e.1 < 0.5)
}

/// Imagem, pedaço, fatias, tamanho, grossura e lado, em décimos de pixel.
type ChaveContorno = (
    Option<u32>,
    Option<crate::render::Recorte>,
    [i32; 5],
    [i32; 3],
    crate::contorno::Lado,
);

/// Contornos guardados: acima disto (algo a mudar de tamanho sem parar) recomeça do zero.
const MAX_CONTORNOS: usize = 256;

/// PNG RGB ou RGBA -> (largura, altura, pixels RGBA).
fn decodificar(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("não foi possível decodificar Sprite: {e}"))?;
    let mut bruto = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut bruto)
        .map_err(|e| format!("não foi possível ler pixels do Sprite: {e}"))?;
    let rgba = match info.color_type {
        ColorType::Rgba => bruto[..info.buffer_size()].to_vec(),
        ColorType::Rgb => bruto[..info.buffer_size()]
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return Err("Sprite precisa ser PNG RGB ou RGBA".into()),
    };
    Ok((info.width, info.height, rgba))
}

/// Copia um pedaço da opacidade de uma imagem para dentro de `d`, esticado (`lisa` = suave; senão, pixel a pixel).
fn esticar(
    im: &(u32, u32, Vec<u8>),
    (x, y, w, h): (i32, i32, u32, u32),
    d: RetF,
    lisa: bool,
    saida: &mut [u8],
    (pw, ph): (usize, usize),
) {
    let ler = |cx: i32, cy: i32| -> f32 {
        let cx = cx.clamp(x, x + w as i32 - 1).clamp(0, im.0 as i32 - 1);
        let cy = cy.clamp(y, y + h as i32 - 1).clamp(0, im.1 as i32 - 1);
        f32::from(im.2[cy as usize * im.0 as usize + cx as usize])
    };
    let (x0, y0) = (d.x.round().max(0.0) as usize, d.y.round().max(0.0) as usize);
    let (x1, y1) = (
        ((d.x + d.w).round() as usize).min(pw),
        ((d.y + d.h).round() as usize).min(ph),
    );
    for py in y0..y1 {
        for px in x0..x1 {
            let u = x as f32 + (px as f32 + 0.5 - d.x) / d.w * w as f32;
            let v = y as f32 + (py as f32 + 0.5 - d.y) / d.h * h as f32;
            saida[py * pw + px] = if lisa {
                let (u, v) = (u - 0.5, v - 0.5);
                let (i, j) = (u.floor(), v.floor());
                let (a, b) = (u - i, v - j);
                let (i, j) = (i as i32, j as i32);
                let cima = ler(i, j) * (1.0 - a) + ler(i + 1, j) * a;
                let baixo = ler(i, j + 1) * (1.0 - a) + ler(i + 1, j + 1) * a;
                (cima * (1.0 - b) + baixo * b).round() as u8
            } else {
                ler(u.floor() as i32, v.floor() as i32) as u8
            };
        }
    }
}

impl RendererSdl {
    fn criar_textura(&mut self, w: u32, h: u32, rgba: &[u8]) -> Result<SpriteHandle, String> {
        let mut textura = self
            .texture_creator
            .create_texture_streaming(
                sdl2::pixels::PixelFormatEnum::RGBA32, // bytes R,G,B,A na memória (independe da ordem do processador)
                w,
                h,
            )
            .map_err(|e| format!("não foi possível criar textura do Sprite: {e}"))?;
        // Sem isto o canal alfa é ignorado e a parte transparente do PNG sai como bloco sólido.
        textura.set_blend_mode(sdl2::render::BlendMode::Blend);
        textura
            .update(None, rgba, w as usize * 4)
            .map_err(|e| format!("não foi possível enviar pixels do Sprite: {e}"))?;
        let handle = SpriteHandle(self.proximo_sprite);
        self.proximo_sprite = self.proximo_sprite.wrapping_add(1);
        self.textures.insert(handle.0, textura);
        Ok(handle)
    }

    /// Zera escala, viewport e tela lógica: o canvas passa a desenhar em pixels da janela.
    fn coordenadas_da_janela(&mut self) -> Result<(), String> {
        self.canvas
            .set_logical_size(0, 0)
            .map_err(|e| e.to_string())?;
        self.canvas.set_integer_scale(false)?;
        self.canvas.set_viewport(None::<Rect>);
        self.canvas.set_scale(1.0, 1.0)?;
        Ok(())
    }

    /// Aplica o modo de `estado.tela` à janela atual: `caber` e `inteiro` usam a tela lógica do SDL; `esticar` e
    /// `preencher` usam escala e viewport próprios (ver `tela::ajuste`).
    fn aplicar_modo(&mut self) -> Result<(), String> {
        use crate::tela::{ajuste, ModoTela};
        self.coordenadas_da_janela()?;
        self.transf = None;
        match self.modo {
            ModoTela::Caber | ModoTela::Inteiro | ModoTela::Expandir => {
                self.canvas
                    .set_logical_size(self.logico.0, self.logico.1)
                    .map_err(|e| e.to_string())?;
                self.canvas
                    .set_integer_scale(self.modo == ModoTela::Inteiro)?;
            }
            ModoTela::Esticar | ModoTela::Preencher => {
                let (jw, jh) = self.canvas.output_size()?;
                self.transf = Some(ajuste(self.modo, self.logico, (jw, jh)));
            }
        }
        Ok(())
    }

    /// Cria a janela e o canvas. A tela lógica (`largura` x `altura`) mantém a proporção; o SDL deixa faixas nos lados ou em cima.
    pub fn janela(&self) -> &sdl2::video::Window {
        self.canvas.window()
    }

    pub fn novo(video: &VideoSubsystem, cfg: &ConfigJanela) -> Result<Self, String> {
        let mut janela = video.window(&cfg.titulo, cfg.largura, cfg.altura);
        janela.position_centered().resizable();
        if cfg.escondida {
            janela.hidden();
        }
        let janela = janela.build().map_err(|e| e.to_string())?;
        let sem_tela = std::env::var("SDL_VIDEODRIVER")
            .map(|v| v == "dummy")
            .unwrap_or(false);
        let pedido = cfg.renderer.as_deref().filter(|n| *n != "auto");
        if let Some(n) = pedido.filter(|n| *n != "software") {
            // Só uma dica: o SDL usa outro quando este não existe ou não abre no aparelho.
            sdl2::hint::set("SDL_RENDER_DRIVER", n);
        }
        let b = janela.into_canvas();
        let b = if cfg.software || sem_tela || pedido == Some("software") {
            b.software()
        } else {
            b.accelerated().present_vsync()
        };
        let mut canvas = b.build().map_err(|e| e.to_string())?;
        canvas
            .set_logical_size(cfg.largura, cfg.altura)
            .map_err(|e| e.to_string())?;
        let info = canvas.info();
        let vsync = info.flags & 4 != 0;
        if let Some(n) = pedido.filter(|n| !sem_tela && *n != info.name) {
            println!(
                "player: \"{n}\" não está disponível aqui; usando {}",
                info.name
            );
        }
        let descricao = format!(
            "SDL {} | video {} | renderer {} (vsync {})",
            sdl2::version::version(),
            video.current_video_driver(),
            info.name,
            vsync
        );
        // O TextureCreator só contém o contexto SDL. Ele vive até ao fim do processo, como as texturas cacheadas.
        let texture_creator: &'static TextureCreator<WindowContext> =
            Box::leak(Box::new(canvas.texture_creator()));
        Ok(Self {
            canvas,
            logico: (cfg.largura, cfg.altura),
            vsync,
            descricao,
            rects: Vec::new(),
            frects: Vec::new(),
            texture_creator,
            textures: HashMap::new(),
            pngs: HashMap::new(),
            silhuetas: HashMap::new(),
            opacidades: HashMap::new(),
            contornos: HashMap::new(),
            lisas: std::collections::HashSet::new(),
            proximo_sprite: 0,
            luz: None,
            modo: crate::tela::ModoTela::default(),
            transf: None,
        })
    }
}

impl Renderer for RendererSdl {
    fn descricao(&self) -> String {
        self.descricao.clone()
    }

    fn tem_vsync(&self) -> bool {
        self.vsync
    }

    fn redimensionou(&mut self) -> Result<(), String> {
        self.aplicar_modo()
    }

    fn definir_modo_tela(&mut self, modo: crate::tela::ModoTela) -> Result<(), String> {
        self.modo = modo;
        self.aplicar_modo()
    }

    fn definir_tela_logica(&mut self, largura: u32, altura: u32) -> Result<(), String> {
        if self.logico != (largura, altura) {
            self.logico = (largura, altura);
            self.aplicar_modo()?;
        }
        Ok(())
    }

    fn tela_cheia(&mut self, ligada: bool) -> Result<(), String> {
        use sdl2::video::FullscreenType;
        let t = if ligada {
            FullscreenType::Desktop
        } else {
            FullscreenType::Off
        };
        self.canvas.window_mut().set_fullscreen(t)?;
        self.aplicar_modo()
    }

    fn definir_tamanho_janela(&mut self, largura: u32, altura: u32) -> Result<(), String> {
        self.canvas
            .window_mut()
            .set_size(largura, altura)
            .map_err(|e| e.to_string())?;
        self.aplicar_modo()
    }

    fn limpar(&mut self, c: Cor) -> Result<(), String> {
        self.canvas.set_draw_color(Color::RGB(c.0, c.1, c.2));
        self.canvas.clear();
        Ok(())
    }

    fn desenhar(&mut self, c: Cor, rects: &[Ret]) -> Result<(), String> {
        if self.transf.is_some() {
            let fr: Vec<RetF> = rects
                .iter()
                .map(|r| RetF {
                    x: r.x as f32,
                    y: r.y as f32,
                    w: r.w as f32,
                    h: r.h as f32,
                })
                .collect();
            return self.desenhar_f(c, &fr);
        }
        self.canvas.set_draw_color(Color::RGB(c.0, c.1, c.2));
        self.rects.clear();
        self.rects
            .extend(rects.iter().map(|r| Rect::new(r.x, r.y, r.w, r.h)));
        self.canvas.fill_rects(&self.rects)
    }

    fn desenhar_f(&mut self, c: Cor, rects: &[RetF]) -> Result<(), String> {
        self.canvas.set_draw_color(Color::RGB(c.0, c.1, c.2));
        let t = self.transf;
        let e = self.canvas.scale();
        self.frects.clear();
        self.frects.extend(
            rects
                .iter()
                .map(|r| na_grade(rect_f(t, r.x, r.y, r.w, r.h), e)),
        );
        self.canvas.fill_frects(&self.frects)
    }

    fn desenhar_f_alfa(&mut self, c: Cor, alfa: u8, rects: &[RetF]) -> Result<(), String> {
        if alfa == 255 {
            return self.desenhar_f(c, rects);
        }
        self.canvas.set_blend_mode(sdl2::render::BlendMode::Blend);
        self.canvas.set_draw_color(Color::RGBA(c.0, c.1, c.2, alfa));
        let t = self.transf;
        let e = self.canvas.scale();
        self.frects.clear();
        self.frects.extend(
            rects
                .iter()
                .map(|r| na_grade(rect_f(t, r.x, r.y, r.w, r.h), e))
                .filter(|r| !some_na_grade(r, e)),
        );
        let r = self.canvas.fill_frects(&self.frects);
        self.canvas.set_blend_mode(sdl2::render::BlendMode::None);
        r
    }

    fn carregar_sprite(&mut self, bytes: &[u8]) -> Result<SpriteHandle, String> {
        let (w, h, rgba) = decodificar(bytes)?;
        let handle = self.criar_textura(w, h, &rgba)?;
        // O PNG (pequeno) fica guardado para a silhueta; os pixels, não.
        self.pngs.insert(handle.0, bytes.to_vec());
        Ok(handle)
    }

    fn encostar_na_grade(&self, r: RetF) -> RetF {
        // Nos modos com escala própria (`esticar`, `preencher`) a conta é feita com a escala deles.
        let e = self.transf.map_or_else(|| self.canvas.scale(), |(e, _)| e);
        let f = na_grade(FRect::new(r.x, r.y, r.w, r.h), e);
        RetF {
            x: f.x(),
            y: f.y(),
            w: f.width(),
            h: f.height(),
        }
    }

    fn carregar_sprite_liso(&mut self, bytes: &[u8]) -> Result<SpriteHandle, String> {
        const HINT: &str = "SDL_RENDER_SCALE_QUALITY";
        let antes = sdl2::hint::get(HINT);
        sdl2::hint::set(HINT, "1");
        let r = self.carregar_sprite(bytes);
        sdl2::hint::set(HINT, antes.as_deref().unwrap_or("0"));
        if let Ok(h) = &r {
            self.lisas.insert(h.0);
        }
        r
    }

    fn carregar_mascara(&mut self, w: u32, h: u32, alfa: &[u8]) -> Result<SpriteHandle, String> {
        const HINT: &str = "SDL_RENDER_SCALE_QUALITY";
        let rgba: Vec<u8> = alfa.iter().flat_map(|a| [255, 255, 255, *a]).collect();
        let antes = sdl2::hint::get(HINT);
        sdl2::hint::set(HINT, "1");
        let r = self.criar_textura(w, h, &rgba);
        sdl2::hint::set(HINT, antes.as_deref().unwrap_or("0"));
        r
    }

    fn contorno(
        &mut self,
        p: crate::render::PedidoContorno,
    ) -> Result<Option<(SpriteHandle, f32)>, String> {
        let dez = |v: f32| (v * 10.0).round() as i32;
        let (f, k) = p.fatias.unwrap_or(([0.0; 4], 0.0));
        // Tamanho e grossura em degraus de meio pixel: um objeto a crescer aos poucos não cria um contorno por quadro.
        let meio = |v: f32| (v * 2.0).round() / 2.0;
        let (w, h, g) = (
            meio(p.w).max(1.0),
            meio(p.h).max(1.0),
            meio(p.grossura).max(0.5),
        );
        let chave = (
            p.imagem.map(|h| h.0),
            p.recorte,
            [dez(f[0]), dez(f[1]), dez(f[2]), dez(f[3]), dez(k * 100.0)],
            [dez(w), dez(h), dez(g)],
            p.lado,
        );
        if let Some(c) = self.contornos.get(&chave) {
            return Ok(*c);
        }
        if self.contornos.len() >= MAX_CONTORNOS {
            for (h, _) in std::mem::take(&mut self.contornos).into_values().flatten() {
                self.textures.remove(&h.0);
            }
        }
        // Desenha a forma maior do que aparece (até 2x) para a borda sair lisa.
        let nitidez = if p.lado == crate::contorno::Lado::Brilho {
            // Um halo é desfocado: basta uma imagem pequena.
            (240.0 / (w.max(h) + 2.0 * g)).clamp(0.1, 1.0)
        } else {
            (900.0 / w.max(h)).clamp(0.25, 2.0)
        };
        let (pw, ph) = (
            (w * nitidez).round().max(1.0) as usize,
            (h * nitidez).round().max(1.0) as usize,
        );
        let alfa = match p.imagem {
            None => vec![255; pw * ph],
            Some(handle) => {
                if !self.opacidades.contains_key(&handle.0) {
                    let Some(png) = self.pngs.get(&handle.0) else {
                        return Ok(None);
                    };
                    let (iw, ih, rgba) = decodificar(png)?;
                    let a = rgba.chunks(4).map(|p| p[3]).collect();
                    self.opacidades
                        .insert(handle.0, std::rc::Rc::new((iw, ih, a)));
                }
                let im = self.opacidades[&handle.0].clone();
                let lisa = self.lisas.contains(&handle.0) || p.fatias.is_some();
                let cheio = crate::render::RetF {
                    x: 0.0,
                    y: 0.0,
                    w: pw as f32,
                    h: ph as f32,
                };
                let pedacos = match p.fatias {
                    Some((f, k)) => crate::ui::fatiar_em(cheio, (im.0, im.1), f, k * nitidez),
                    None => {
                        let r = p
                            .recorte
                            .map_or((0, 0, im.0, im.1), |r| (r.x, r.y, r.w, r.h));
                        vec![(r, cheio)]
                    }
                };
                let mut a = vec![0u8; pw * ph];
                for ((x, y, sw, sh), d) in pedacos {
                    esticar(&im, (x, y, sw, sh), d, lisa, &mut a, (pw, ph));
                }
                a
            }
        };
        let (mw, mh, borda, m) = crate::contorno::mascara(&alfa, pw, ph, g * nitidez, p.lado);
        let feito = if m.iter().all(|a| *a == 0) {
            None
        } else {
            let t = self.carregar_mascara(mw as u32, mh as u32, &m)?;
            Some((t, borda as f32 / nitidez))
        };
        self.contornos.insert(chave, feito);
        Ok(feito)
    }

    fn mapa_de_luz(&mut self, w: u32, h: u32, rgba: &[u8]) -> Result<Option<SpriteHandle>, String> {
        if let Some((h_, tam)) = self.luz {
            if tam == (w, h) {
                if let Some(t) = self.textures.get_mut(&h_.0) {
                    t.update(None, rgba, w as usize * 4)
                        .map_err(|e| format!("mapa de luz: {e}"))?;
                    return Ok(Some(h_));
                }
            }
            self.textures.remove(&h_.0);
        }
        const HINT: &str = "SDL_RENDER_SCALE_QUALITY";
        let antes = sdl2::hint::get(HINT);
        sdl2::hint::set(HINT, "1");
        let r = self.criar_textura(w, h, rgba);
        sdl2::hint::set(HINT, antes.as_deref().unwrap_or("0"));
        let nova = r?;
        self.luz = Some((nova, (w, h)));
        Ok(Some(nova))
    }

    fn desenhar_misturado(
        &mut self,
        handle: SpriteHandle,
        multiplica: bool,
        cor: Cor,
        alfa: u8,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    ) -> Result<(), String> {
        use sdl2::render::BlendMode;
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_blend_mode(if multiplica {
                BlendMode::Mod
            } else {
                BlendMode::Add
            });
        }
        let r = self.desenhar_sprite_cor(handle, cor, alfa, None, destino, rotacao, flip_x, flip_y);
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_blend_mode(BlendMode::Blend);
        }
        r
    }

    fn silhueta(&mut self, handle: SpriteHandle) -> Result<SpriteHandle, String> {
        if let Some(h) = self.silhuetas.get(&handle.0) {
            return Ok(*h);
        }
        let png = self
            .pngs
            .get(&handle.0)
            .ok_or("silhueta: a imagem não foi carregada")?;
        let (w, h, mut rgba) = decodificar(png)?;
        for p in rgba.as_chunks_mut::<4>().0 {
            p[..3].fill(255);
        }
        let nova = self.criar_textura(w, h, &rgba)?;
        self.silhuetas.insert(handle.0, nova);
        Ok(nova)
    }

    fn recortar(&mut self, area: Option<RetF>) -> Result<(), String> {
        let rect = area.map(|a| {
            let f = rect_f(self.transf, a.x, a.y, a.w, a.h);
            let (x0, y0) = (f.x().floor() as i32, f.y().floor() as i32);
            let (x1, y1) = (
                (f.x() + f.width()).ceil() as i32,
                (f.y() + f.height()).ceil() as i32,
            );
            Rect::new(x0, y0, (x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32)
        });
        self.canvas.set_clip_rect(rect);
        Ok(())
    }

    fn desenhar_imagem_alfa(
        &mut self,
        handle: SpriteHandle,
        alfa: u8,
        recorte: Option<Recorte>,
        destino: RetF,
    ) -> Result<(), String> {
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_alpha_mod(alfa);
        }
        let r = self.desenhar_sprite(handle, recorte, destino, 0.0, false, false);
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_alpha_mod(255);
        }
        r
    }

    fn desenhar_sprite_com_alfa(
        &mut self,
        handle: SpriteHandle,
        alfa: u8,
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    ) -> Result<(), String> {
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_alpha_mod(alfa);
        }
        let r = self.desenhar_sprite(handle, recorte, destino, rotacao, flip_x, flip_y);
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_alpha_mod(255);
        }
        r
    }

    fn desenhar_sprite_cor(
        &mut self,
        handle: SpriteHandle,
        cor: Cor,
        alfa: u8,
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    ) -> Result<(), String> {
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_alpha_mod(alfa);
            t.set_color_mod(cor.0, cor.1, cor.2);
        }
        let r = self.desenhar_sprite(handle, recorte, destino, rotacao, flip_x, flip_y);
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_alpha_mod(255);
            t.set_color_mod(255, 255, 255);
        }
        r
    }

    fn desenhar_sprite_alfa(
        &mut self,
        handle: SpriteHandle,
        alfa: u8,
        destino: RetF,
    ) -> Result<(), String> {
        if alfa == 255 {
            return self.desenhar_sprite(handle, None, destino, 0.0, false, false);
        }
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_alpha_mod(alfa);
        }
        let r = self.desenhar_sprite(handle, None, destino, 0.0, false, false);
        if let Some(t) = self.textures.get_mut(&handle.0) {
            t.set_alpha_mod(255);
        }
        r
    }

    fn desenhar_sprite(
        &mut self,
        handle: SpriteHandle,
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    ) -> Result<(), String> {
        let textura = self
            .textures
            .get(&handle.0)
            .ok_or_else(|| format!("handle de Sprite inexistente: {}", handle.0))?;
        // Retângulo fracionário: com a tela lógica escalada, arredondar em unidades lógicas fazia letras e sprites
        // tremerem 1–2 pixels da janela. Assim a posição cai exatamente onde o chamador calculou.
        let rect = rect_f(
            self.transf,
            destino.x,
            destino.y,
            destino.w.max(0.01),
            destino.h.max(0.01),
        );
        let origem = recorte.map(|r| Rect::new(r.x, r.y, r.w, r.h));
        self.canvas
            .copy_ex_f(
                textura,
                origem,
                rect,
                rotacao.to_degrees(),
                None,
                flip_x,
                flip_y,
            )
            .map_err(|e| format!("não foi possível desenhar Sprite: {e}"))
    }

    fn desenhar_janela(&mut self, c: Cor, rects: &[Ret]) -> Result<(), String> {
        // Desliga a tela lógica só para este desenho: coordenadas em pixels da janela (texto nítido).
        let transf = self.transf.take();
        self.coordenadas_da_janela()?;
        let r = self.desenhar(c, rects);
        self.transf = transf;
        self.aplicar_modo()?;
        r
    }

    fn tamanho_janela(&self) -> (u32, u32) {
        self.canvas.window().size()
    }

    fn apresentar(&mut self) {
        self.canvas.present();
    }

    fn capturar(&mut self, caminho: &str) -> Result<(), String> {
        use sdl2::pixels::PixelFormatEnum;
        let (w, h) = self.canvas.output_size()?;
        let mut pixels = self.canvas.read_pixels(None, PixelFormatEnum::ARGB8888)?;
        let superficie =
            sdl2::surface::Surface::from_data(&mut pixels, w, h, w * 4, PixelFormatEnum::ARGB8888)?;
        superficie.save_bmp(caminho)
    }
}
