//! O jogo desenhado dentro da janela da app da Veyra (`--dentro JANELA`, só no Windows).
//!
//! O player continua a ser outro processo: a janela dele vira filha da janela da app e ocupa-a toda, sem barra própria.
//! Fica escondida até ao primeiro quadro, para se ver a tela de carregamento da app em vez de um retângulo preto.
//! O tamanho segue o da app a cada quadro, e se ela fechar o jogo fecha com ela.

/// Janela do Windows (`HWND`), como número.
pub type Janela = isize;

/// Antes de o SDL abrir: a janela filha tem de contar os pontos da tela como a app conta.
pub fn preparar() {
    sdl2::hint::set("SDL_WINDOWS_DPI_AWARENESS", "permonitorv2");
}

#[cfg(windows)]
mod win {
    use super::Janela;

    #[repr(C)]
    #[derive(Default)]
    struct Ret {
        e: i32,
        t: i32,
        d: i32,
        b: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetParent(filha: Janela, pai: Janela) -> Janela;
        fn SetWindowLongPtrW(j: Janela, qual: i32, valor: isize) -> isize;
        fn SetWindowPos(j: Janela, depois: Janela, x: i32, y: i32, l: i32, a: i32, f: u32) -> i32;
        fn GetClientRect(j: Janela, r: *mut Ret) -> i32;
        fn IsWindow(j: Janela) -> i32;
        fn GetWindow(j: Janela, qual: u32) -> Janela;
        fn IsWindowVisible(j: Janela) -> i32;
        fn ShowWindowAsync(j: Janela, como: i32) -> i32;
        fn GetForegroundWindow() -> Janela;
        fn GetFocus() -> Janela;
        fn SetFocus(j: Janela) -> Janela;
    }

    const ESTILO: i32 = -16;
    const ESTILO_EXTRA: i32 = -20;
    const FILHA: isize = 0x4000_0000;
    const RECORTA_IRMAS: isize = 0x0400_0000;
    const RECORTA_FILHAS: isize = 0x0200_0000;
    const VISIVEL: isize = 0x1000_0000;
    const SEM_ATIVAR: u32 = 0x10;
    const MUDOU_MOLDURA: u32 = 0x20;
    const MOSTRAR: u32 = 0x40;

    pub struct Dentro {
        pai: Janela,
        eu: Janela,
        tamanho: (i32, i32),
        visivel: bool,
        /// A tela da app, escondida enquanto o jogo está à frente.
        tapadas: Vec<Janela>,
    }

    fn medir(j: Janela) -> (i32, i32) {
        let mut r = Ret::default();
        // SAFETY: `r` vive durante a chamada; uma janela inválida só devolve 0.
        unsafe { GetClientRect(j, &mut r) };
        (r.d - r.e, r.b - r.t)
    }

    impl Dentro {
        pub fn novo(janela: &sdl2::video::Window, pai: Janela) -> Result<Dentro, String> {
            // SAFETY: `SysWMinfo` é uma estrutura simples; o SDL confere a versão antes de a preencher.
            let eu = unsafe {
                let mut i: sdl2::sys::SDL_SysWMinfo = std::mem::zeroed();
                sdl2::sys::SDL_GetVersion(&mut i.version);
                if sdl2::sys::SDL_GetWindowWMInfo(janela.raw(), &mut i)
                    != sdl2::sys::SDL_bool::SDL_TRUE
                {
                    return Err("a janela do jogo não abriu".into());
                }
                // No Windows o primeiro campo da união é o HWND.
                std::ptr::addr_of!(i.info).cast::<Janela>().read_unaligned()
            };
            // SAFETY: chamadas do Windows com janelas; as inválidas devolvem erro.
            unsafe {
                if IsWindow(pai) == 0 {
                    return Err("a app da Veyra fechou".into());
                }
                SetWindowLongPtrW(eu, ESTILO, FILHA | RECORTA_IRMAS | RECORTA_FILHAS);
                SetWindowLongPtrW(eu, ESTILO_EXTRA, 0);
                if SetParent(eu, pai) == 0 {
                    return Err("o jogo não coube na janela da app".into());
                }
            }
            let mut d = Dentro {
                pai,
                eu,
                tamanho: (0, 0),
                visivel: false,
                tapadas: Vec::new(),
            };
            d.ajustar(MUDOU_MOLDURA);
            Ok(d)
        }

        fn ajustar(&mut self, extra: u32) {
            let t = medir(self.pai);
            // Minimizada mede 0: fica com o tamanho de antes.
            if t.0 < 1 || t.1 < 1 || (t == self.tamanho && extra == 0) {
                return;
            }
            self.tamanho = t;
            // SAFETY: como acima. 0 = por cima das irmãs (a tela da app).
            unsafe { SetWindowPos(self.eu, 0, 0, 0, t.0, t.1, SEM_ATIVAR | extra) };
        }

        /// Um quadro já foi desenhado: aparece por cima da app.
        pub fn mostrar(&mut self) {
            if self.visivel {
                return;
            }
            self.visivel = true;
            self.ajustar(MOSTRAR);
            // SAFETY: como acima.
            unsafe {
                SetWindowLongPtrW(
                    self.eu,
                    ESTILO,
                    FILHA | RECORTA_IRMAS | RECORTA_FILHAS | VISIVEL,
                );
                SetFocus(self.eu);
            }
            self.tapar();
            // A app lê isto: já não precisa de animar a tela de carregamento.
            println!("player: à vista");
        }

        /// Esconde a tela da app: ela desenha por conta própria e apareceria por cima do jogo, a piscar.
        fn tapar(&mut self) {
            // SAFETY: percorre as filhas da janela da app; uma que feche a meio devolve 0 e acaba a volta.
            unsafe {
                let mut j = GetWindow(self.pai, 5);
                while j != 0 {
                    if j != self.eu && IsWindowVisible(j) != 0 {
                        ShowWindowAsync(j, 0);
                        self.tapadas.push(j);
                    }
                    j = GetWindow(j, 2);
                }
            }
        }

        /// Segue o tamanho da app e fica com o teclado enquanto ela está à frente. `false`: a app fechou.
        pub fn passo(&mut self) -> bool {
            // SAFETY: como acima.
            unsafe {
                if IsWindow(self.pai) == 0 {
                    return false;
                }
                // Ao voltar à app o Windows dá o teclado à tela dela, que está tapada pelo jogo.
                if self.visivel && GetForegroundWindow() == self.pai && GetFocus() != self.eu {
                    SetFocus(self.eu);
                }
            }
            self.ajustar(0);
            true
        }
    }

    impl Drop for Dentro {
        /// Devolve a tela à app. Se o jogo falhar antes disto, é a app que a volta a mostrar.
        fn drop(&mut self) {
            for j in &self.tapadas {
                // SAFETY: uma janela que já não exista só devolve erro.
                unsafe { ShowWindowAsync(*j, 5) };
            }
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::Janela;

    /// Fora do Windows não há: o jogo abre na sua janela.
    pub struct Dentro;

    impl Dentro {
        pub fn novo(_: &sdl2::video::Window, _: Janela) -> Result<Dentro, String> {
            Err("--dentro só existe no Windows".into())
        }
        pub fn mostrar(&mut self) {}
        pub fn passo(&mut self) -> bool {
            true
        }
    }
}

pub use win::Dentro;
