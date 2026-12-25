//! Exemplo `exemplo-mundo`: mundo gerado por ruído e semente, com árvores de um modelo e texto no mapa.
use player_nativo::{pacote, scripts::Scripts};
use serde_json::json;
use std::path::Path;

fn mundo(semente: i64) -> (serde_json::Value, usize) {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-mundo");
    let mut p = pacote::carregar_pasta(&pasta).expect("o exemplo carrega");
    assert!(
        p.assets.obter("sprites/pinheiro.png").is_some(),
        "imagem do modelo"
    );
    p.cena.var_definir("semente", &json!(semente)).unwrap();
    let mut s = Scripts::novo(&p.scripts, &p.cena).unwrap();
    let mut arvores = 0;
    for _ in 0..40 {
        let r = s.passo(&mut p.cena, 1.0 / 60.0, &[], false);
        assert!(r.erros.is_empty(), "{:?}", r.erros);
        arvores += r.nascidos.len();
    }
    let id = p.cena.find("mundo").unwrap().id;
    let t = p.cena.get(id).unwrap().componente("Tiles").unwrap();
    (t["dados"].clone(), arvores)
}

#[test]
fn a_mesma_semente_da_o_mesmo_mundo() {
    let (a, n) = mundo(42);
    assert_eq!((a.clone(), n), mundo(42));
    assert_ne!(a, mundo(7).0);
    let d = a.as_array().unwrap();
    assert!(n > 20);
    assert!(
        d.iter().all(|t| t.as_f64().is_some_and(|t| t >= 1.0)),
        "tudo pintado"
    );
    for tile in 1..=4 {
        assert!(
            d.iter().any(|t| t.as_f64() == Some(f64::from(tile))),
            "tem o tile {tile}"
        );
    }
}
