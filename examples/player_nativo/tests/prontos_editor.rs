//! `tests/dados/cena-prontos.json` sai do editor (test/prontos_test.dart): todos os objetos e componentes que ele põe
//! prontos numa cena. Nenhum pode impedir o jogo de abrir; só o `Falar` avisa, porque nasce sem um diálogo escolhido.
use player_nativo::{armas, luz, pacote};

#[test]
fn tudo_o_que_o_editor_cria_abre_no_jogo() {
    let p = pacote::abrir_texto_com_assets(include_str!("dados/cena-prontos.json"), |c| {
        Err(c.to_string())
    })
    .unwrap();
    assert_eq!(p.avisos.len(), 1, "{:?}", p.avisos);
    assert!(p.avisos[0].contains("com-Falar"), "{:?}", p.avisos);
    let cat = armas::ler(&p.cena.estado).unwrap();
    armas::validar(&p.cena, &cat).unwrap();
    luz::conferir(&p.cena).unwrap();
    // O objeto "texto" é só o texto; os outros aparecem.
    assert_eq!(p.visuais.iter().filter(|v| v.w == 0).count(), 1);
}
