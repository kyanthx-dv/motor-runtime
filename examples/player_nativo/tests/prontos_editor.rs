//! `dados/cena-prontos.json` é gerado pelos testes do editor: uma cena com cada objeto e componente que ele oferece
//! pronto. Tem de abrir no jogo sem nada a consertar, menos o `Falar`, que nasce sem um diálogo escolhido.
use player_nativo::pacote::abrir_texto_com_assets;

#[test]
fn tudo_o_que_o_editor_cria_abre_no_jogo() {
    let p =
        abrir_texto_com_assets(include_str!("dados/cena-prontos.json"), |c| Err(c.into())).unwrap();
    assert!(p.cena.len() > 10);
    assert_eq!(p.avisos.len(), 1, "{:?}", p.avisos);
    assert!(p.avisos[0].contains("com-Falar"), "{:?}", p.avisos);
}
