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
    proximo_sprite: u32,
}

impl RendererSdl {
    /// Cria a janela e o canvas. A tela lógica (`largura` x `altura`) mantém a proporção; o SDL deixa faixas nos lados ou em cima.
    pub fn novo(video: &VideoSubsystem, cfg: &ConfigJanela) -> Result<Self, String> {
        let janela = video
            .window(cfg.titulo, cfg.largura, cfg.altura)
            .position_centered()
            .resizable()
            .build()
            .map_err(|e| e.to_string())?;
        let sem_tela = std::env::var("SDL_VIDEODRIVER")
            .map(|v| v == "dummy")
            .unwrap_or(false);
        let b = janela.into_canvas();
        let b = if cfg.software || sem_tela {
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
            proximo_sprite: 0,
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
        self.canvas
            .set_logical_size(self.logico.0, self.logico.1)
            .map_err(|e| e.to_string())
    }

    fn limpar(&mut self, c: Cor) -> Result<(), String> {
        self.canvas.set_draw_color(Color::RGB(c.0, c.1, c.2));
        self.canvas.clear();
        Ok(())
    }

    fn desenhar(&mut self, c: Cor, rects: &[Ret]) -> Result<(), String> {
        self.canvas.set_draw_color(Color::RGB(c.0, c.1, c.2));
        self.rects.clear();
        self.rects
            .extend(rects.iter().map(|r| Rect::new(r.x, r.y, r.w, r.h)));
        self.canvas.fill_rects(&self.rects)
    }

    fn desenhar_f(&mut self, c: Cor, rects: &[RetF]) -> Result<(), String> {
        self.canvas.set_draw_color(Color::RGB(c.0, c.1, c.2));
        self.frects.clear();
        self.frects
            .extend(rects.iter().map(|r| FRect::new(r.x, r.y, r.w, r.h)));
        self.canvas.fill_frects(&self.frects)
    }

    fn carregar_sprite(&mut self, bytes: &[u8]) -> Result<SpriteHandle, String> {
        let decoder = png::Decoder::new(Cursor::new(bytes));
        let mut reader = decoder
            .read_info()
            .map_err(|e| format!("não foi possível decodificar Sprite: {e}"))?;
        let tamanho = reader.output_buffer_size();
        let mut bruto = vec![0u8; tamanho];
        let info = reader
            .next_frame(&mut bruto)
            .map_err(|e| format!("não foi possível ler pixels do Sprite: {e}"))?;
        let rgba = match info.color_type {
            ColorType::Rgba => bruto[..info.buffer_size()].to_vec(),
            ColorType::Rgb => bruto[..info.buffer_size()]
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            _ => return Err("Sprite precisa ser PNG RGB ou RGBA".into()),
        };
        let mut textura = self
            .texture_creator
            .create_texture_streaming(
                sdl2::pixels::PixelFormatEnum::RGBA32, // bytes R,G,B,A na memória (independe da ordem do processador)
                info.width,
                info.height,
            )
            .map_err(|e| format!("não foi possível criar textura do Sprite: {e}"))?;
        // Sem isto o canal alfa é ignorado e a parte transparente do PNG sai como bloco sólido.
        textura.set_blend_mode(sdl2::render::BlendMode::Blend);
        textura
            .update(None, &rgba, info.width as usize * 4)
            .map_err(|e| format!("não foi possível enviar pixels do Sprite: {e}"))?;
        let handle = SpriteHandle(self.proximo_sprite);
        self.proximo_sprite = self.proximo_sprite.wrapping_add(1);
        self.textures.insert(handle.0, textura);
        Ok(handle)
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
        let rect = FRect::new(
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
        self.canvas
            .set_logical_size(0, 0)
            .map_err(|e| e.to_string())?;
        let r = self.desenhar(c, rects);
        self.canvas
            .set_logical_size(self.logico.0, self.logico.1)
            .map_err(|e| e.to_string())?;
        r
    }

    fn tamanho_janela(&self) -> (u32, u32) {
        self.canvas.window().size()
    }

    fn apresentar(&mut self) {
        self.canvas.present();
    }
}
