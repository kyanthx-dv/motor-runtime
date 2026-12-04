//! Spike do player nativo: janela, input e desenho temporário em SDL2 sobre o `runtime-core`.
//! O núcleo não conhece SDL2; tudo que é de janela fica aqui. Não é o renderer definitivo.

pub mod fonte;
pub mod relogio;
pub mod render;

#[cfg(feature = "sdl")]
mod render_sdl;

#[cfg(feature = "sdl")]
mod jogo;

#[cfg(feature = "sdl")]
pub use jogo::{executar, Opcoes};

/// Ponto de entrada no Android: `SDLActivity` carrega esta biblioteca e chama `SDL_main`.
#[cfg(all(feature = "sdl", target_os = "android"))]
#[no_mangle]
pub extern "C" fn SDL_main(
    _argc: std::os::raw::c_int,
    _argv: *mut *mut std::os::raw::c_char,
) -> std::os::raw::c_int {
    match executar(Opcoes::padrao()) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("player: erro: {e}");
            1
        }
    }
}
