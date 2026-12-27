//! Spike do player nativo: janela, input e desenho temporário em SDL2 sobre o `runtime-core`.
//! O núcleo não conhece SDL2; tudo que é de janela fica aqui. Não é o renderer definitivo.

pub mod acoes;
pub mod animacao_auto;
pub mod animacao_sprite;
pub mod ao_vivo;
pub mod aparencia;
#[cfg(not(target_os = "android"))]
pub mod apk;
pub mod armas;
pub mod audio;
pub mod brilho;
pub mod camadas;
pub mod camera_vista;
pub mod celular;
pub mod coletaveis;
pub mod componentes;
pub mod contorno;
pub mod cursor;
pub mod dados;
pub mod dialogo;
pub mod efeitos;
pub mod empacotar;
pub mod erros;
pub mod espelho;
pub mod falar;
pub mod filtros;
pub mod fonte;
pub mod forma;
pub mod formas;
pub mod hitbox;
pub mod hud_jogo;
pub mod ia;
pub mod icone;
pub mod input;
pub mod interfaces;
pub mod interpolacao;
pub mod inventario;
pub mod luz;
pub mod matematica;
pub mod menu;
pub mod mira;
pub mod nascer;
pub mod pacote;
pub mod padroes;
pub mod parentes;
pub mod particulas;
pub mod pedidos;
pub mod progresso;
pub mod props;
pub mod quests;
pub mod recursos;
pub mod regras;
pub mod relogio;
pub mod remendos;
pub mod render;
pub mod ritmo;
pub mod scripts;
pub mod tela;
pub mod tempo;
pub mod texto_mapa;
pub mod texto_ttf;
pub mod tilemap;
pub mod tintas;
pub mod transicoes;
pub mod ui;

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
    // Um erro inesperado (panic) vira uma caixa de mensagem com o texto, em vez de o app fechar sem dizer nada.
    std::panic::set_hook(Box::new(|info| {
        let texto = format!("{info}");
        eprintln!("player: falha inesperada: {texto}");
        let _ = sdl2::messagebox::show_simple_message_box(
            sdl2::messagebox::MessageBoxFlag::ERROR,
            "Falha inesperada do jogo",
            &texto,
            None,
        );
    }));
    // No celular o jogo vem de dentro do APK (assets/jogo/cena.json), sem rede nem arquivos externos.
    let op = Opcoes {
        pacote: Some("jogo".to_string()),
        ..Opcoes::padrao()
    };
    let codigo = match executar(op) {
        Ok(()) => 0,
        Err(_) => 1, // `executar` já mostrou o erro (log e caixa de mensagem)
    };
    // Fim do jogo = fim do processo. Se só voltasse, o Android deixaria o app vivo com o SDL "ligado" dentro dele e a
    // próxima abertura falharia com "Cannot initialize `Sdl` from more than one thread".
    std::process::exit(codigo)
}
