//! Player nativo (computador). Uso: `player [--carga N] [--auto-sair SEGUNDOS] [--software]`.
use player_nativo::{executar, Opcoes};

fn main() {
    let mut o = Opcoes::padrao();
    let mut a = std::env::args().skip(1);
    while let Some(arg) = a.next() {
        match arg.as_str() {
            "--carga" => o.carga = a.next().and_then(|v| v.parse().ok()).unwrap_or(o.carga),
            "--auto-sair" => o.auto_sair = a.next().and_then(|v| v.parse().ok()),
            "--software" => o.software = true,
            outro => {
                eprintln!("argumento desconhecido: {outro}");
                std::process::exit(2);
            }
        }
    }
    if let Err(e) = executar(o) {
        eprintln!("player: erro: {e}");
        std::process::exit(1);
    }
}
