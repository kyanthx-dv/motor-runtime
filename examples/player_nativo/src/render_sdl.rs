//! Única implementação de `Renderer` hoje: SDL2 (canvas acelerado com vsync; software sem tela ou se pedido).
use crate::render::{ConfigJanela, Cor, Renderer, Ret, RetF};
use sdl2::pixels::Color;
use sdl2::rect::{FRect, Rect};
use sdl2::render::WindowCanvas;
use sdl2::VideoSubsystem;

pub struct RendererSdl {
    canvas: WindowCanvas,
    logico: (u32, u32),
    vsync: bool,
    descricao: String,
    rects: Vec<Rect>,
    frects: Vec<FRect>,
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
        Ok(Self {
            canvas,
            logico: (cfg.largura, cfg.altura),
            vsync,
            descricao,
            rects: Vec::new(),
            frects: Vec::new(),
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
