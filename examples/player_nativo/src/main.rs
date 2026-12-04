//! Player nativo (computador). Uso: `player [--jogo PASTA] [--carga N] [--auto-sair SEGUNDOS] [--software]`.
use player_nativo::{executar, Opcoes};

fn main() {
    let mut o = Opcoes::padrao();
    let mut a = std::env::args().skip(1);
    while let Some(arg) = a.next() {
        match arg.as_str() {
            "--carga" => o.carga = a.next().and_then(|v| v.parse().ok()).unwrap_or(o.carga),
            "--auto-sair" => o.auto_sair = a.next().and_then(|v| v.parse().ok()),
            "--software" => o.software = true,
            "--jogo" => match a.next() {
                Some(pasta) => o.pacote = Some(pasta),
                None => {
                    eprintln!("--jogo precisa de uma pasta (a que tem cena.json)");
                    std::process::exit(2);
                }
            },
            outro => {
                eprintln!("argumento desconhecido: {outro}");
                std::process::exit(2);
            }
        }
    }
    // `executar` já escreve o erro em stderr; aqui só sinalizamos a falha ao sistema.
    if executar(o).is_err() {
        std::process::exit(1);
    }
}
