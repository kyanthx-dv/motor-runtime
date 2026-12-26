//! O exemplo da arma na mão: abre sem avisos, a arma segue a mira e o golpe abranda só quem o leva.
use player_nativo::{armas, pacote, scripts::Scripts};
use serde_json::json;
use std::path::Path;

#[test]
fn a_arma_aparece_na_mao_e_o_lobo_atingido_fica_lento() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-arma-na-mao");
    let mut p = pacote::carregar_pasta(&pasta).unwrap();
    assert!(p.assets.obter("sprites/espada.png").is_some());
    let cat = armas::ler(&p.cena.estado).unwrap();
    let c = &mut p.cena;
    let (heroi, lobo) = (c.find("heroi").unwrap().id, c.find("lobo1").unwrap().id);
    c.mover_para(lobo, 290.0, 225.0);
    c.var_definir("mouse_x", &json!(400.0)).unwrap();
    c.var_definir("mouse_y", &json!(225.0)).unwrap();
    c.var_definir("botao_atacar", &json!(true)).unwrap();
    let mut a = armas::Armas::novo();
    let s = a.passo(c, &cat, 1.0 / 60.0, &[], false);
    let mao = &a.na_mao(&cat)[&heroi];
    assert_eq!(mao.imagem, "sprites/espada.png");
    assert!(mao.dx.hypot(mao.dy) > 25.0);
    let mut sc = Scripts::novo(&p.scripts, c).unwrap();
    let r = sc.passo(c, 1.0 / 60.0, &s.eventos, false);
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert_eq!(c.ritmo(lobo), 0.2);
    assert_eq!(c.ritmo(heroi), 1.0);
}
