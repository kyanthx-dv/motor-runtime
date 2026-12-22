//! Exemplo `exemplo-ia`: caçador contorna a parede pela porta (A*), guarda patrulha, medroso foge.
use player_nativo::{ia, pacote};
use std::path::Path;

fn x_de(p: &pacote::Pacote, nome: &str) -> (f64, f64) {
    let id = p.cena.find(nome).unwrap().id;
    (
        p.cena.numero(id, "Transform", "x").unwrap(),
        p.cena.numero(id, "Transform", "y").unwrap(),
    )
}

fn rodar(p: &mut pacote::Pacote, passos: usize) {
    for _ in 0..passos {
        ia::antes(&mut p.cena, 1.0 / 60.0);
        p.cena.avancar(1.0 / 60.0 + 1e-9, (800.0, 450.0)).unwrap();
    }
}

fn carregar() -> pacote::Pacote {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-ia");
    pacote::carregar_pasta(&pasta).expect("exemplo-ia carrega")
}

#[test]
fn cacador_atravessa_a_porta_e_alcanca_o_jogador() {
    let mut p = carregar();
    // Sem o movimento nativo do jogador no teste, o caçador o empurraria; massa 0 o deixa firme.
    let jogador = p.cena.find("jogador").unwrap().id;
    p.cena.definir_numero(jogador, "Body", "massa", 0.0);
    rodar(&mut p, 60 * 10);
    let (cx, cy) = x_de(&p, "cacador");
    let (jx, jy) = x_de(&p, "jogador");
    assert!(
        (cx - jx).hypot(cy - jy) < 40.0,
        "caçador em ({cx}, {cy}), jogador em ({jx}, {jy})"
    );
}

#[test]
fn guarda_patrulha_pelos_pontos() {
    let mut p = carregar();
    rodar(&mut p, 60 * 4);
    let (gx, gy) = x_de(&p, "guarda");
    assert!(
        gx > 600.0 || gy > 250.0,
        "guarda continua parado em ({gx}, {gy})"
    );
}

#[test]
fn medroso_foge_so_quando_o_jogador_chega_perto() {
    let mut p = carregar();
    let medroso = p.cena.find("medroso").unwrap().id;
    let jogador = p.cena.find("jogador").unwrap().id;
    rodar(&mut p, 60);
    assert_eq!(p.cena.numero(medroso, "Transform", "x"), Some(250.0));
    p.cena.definir_numero(jogador, "Transform", "x", 200.0);
    p.cena.definir_numero(jogador, "Transform", "y", 330.0);
    rodar(&mut p, 30);
    assert!(p.cena.numero(medroso, "Transform", "x").unwrap() > 250.0);
}
