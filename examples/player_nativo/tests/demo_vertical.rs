//! Exemplo `chuva-de-estrelas`: jogo em pé (450x800) com controles, menu e scripts em Lua.
use player_nativo::{input, menu, pacote, regras, tela};
use std::path::Path;

fn pasta() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/chuva-de-estrelas")
}

#[test]
fn abre_em_pe_e_tudo_cabe_na_tela_estreita() {
    let p = pacote::carregar_pasta(&pasta()).expect("chuva-de-estrelas carrega");
    let cfg = tela::ler(&p.cena.estado).unwrap();
    assert_eq!(cfg.orientacao, tela::Orientacao::Vertical);
    let (w, h) = cfg.orientacao.base();
    let fontes = p.fontes.iter().cloned().collect();
    menu::ler_na_tela(&p.cena.estado, (w as f32, h as f32))
        .unwrap()
        .unwrap()
        .conferir(&fontes)
        .unwrap();
    regras::ler(&p.cena.estado).unwrap();
    for c in input::ler_controles(&p.cena.estado).unwrap().unwrap() {
        let r = c.raio * w as f32;
        let x = c.x * w as f32;
        assert!(x - r >= 0.0 && x + r <= w as f32, "{c:?} sai da tela");
    }
}
