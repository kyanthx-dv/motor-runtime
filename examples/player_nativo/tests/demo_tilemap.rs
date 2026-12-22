//! Exemplo `exemplo-tilemap`: mapa com auto-tile, plataforma só por cima, água animada e tijolos que somem.
use player_nativo::{pacote, tilemap};
use std::path::Path;

fn carregar() -> pacote::Pacote {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-tilemap");
    pacote::carregar_pasta(&pasta).expect("exemplo-tilemap carrega")
}

#[test]
fn o_mapa_carrega_com_tileset_e_sem_desenho_proprio() {
    let p = carregar();
    let mapas = tilemap::ler(&p.cena).unwrap();
    assert_eq!(mapas.len(), 1);
    assert_eq!(tilemap::tilesets_usados(&mapas), vec!["sprites/tiles.png"]);
    assert!(p.assets.obter("sprites/tiles.png").is_some());
    let i = p
        .cena
        .posicoes()
        .position(|(id, _, _)| id == mapas[0].id)
        .unwrap();
    assert_eq!(
        (p.visuais[i].w, p.visuais[i].h),
        (0, 0),
        "o mapa não desenha um quadrado"
    );
}

#[test]
fn o_jogador_cai_e_pousa_no_chao_do_mapa() {
    let mut p = carregar();
    for _ in 0..180 {
        p.cena.avancar(1.0 / 60.0 + 1e-9, (800.0, 450.0)).unwrap();
    }
    let y = p
        .cena
        .numero(p.cena.find("jogador").unwrap().id, "Transform", "y")
        .unwrap();
    // topo do chão = 12 * 32 = 384; o jogador tem 28 de altura
    assert!((y - 370.0).abs() < 2.0, "y = {y}");
}
