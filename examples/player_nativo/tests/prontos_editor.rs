//! `tests/dados/cena-prontos.json` sai do editor (test/prontos_test.dart): todos os objetos e componentes que ele põe
//! prontos numa cena. Nenhum pode impedir o jogo de abrir.
use player_nativo::{armas, luz, pacote};

#[test]
fn tudo_o_que_o_editor_cria_abre_no_jogo() {
    let p = pacote::carregar_texto(include_str!("dados/cena-prontos.json")).unwrap();
    let cat = armas::ler(&p.cena.estado).unwrap();
    armas::validar(&p.cena, &cat).unwrap();
    luz::conferir(&p.cena).unwrap();
    // O objeto "texto" é só o texto; os outros aparecem.
    assert_eq!(p.visuais.iter().filter(|v| v.w == 0).count(), 1);
}
