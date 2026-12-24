//! Exemplo `exemplo-cores`: tudo é imagem, com cores e interface mudadas por script.
use player_nativo::{
    aparencia, interfaces, pacote, regras, scripts::Scripts, transicoes::Transicoes,
};
use serde_json::json;
use std::path::Path;

#[test]
fn o_script_muda_a_cor_e_a_interface() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-cores");
    let mut p = pacote::carregar_pasta(&pasta).expect("exemplo-cores carrega");
    regras::ler(&p.cena.estado).unwrap();
    let mut t = Transicoes::default();
    t.definir_bases(aparencia::bases(&p.cena).unwrap());
    let mut s = Scripts::novo(&p.scripts, &p.cena).unwrap();
    s.passo(&mut p.cena, 1.0 / 60.0, &[], false);
    p.cena.var_definir("mudar", &json!(true)).unwrap();
    let saida = s.passo(&mut p.cena, 1.0 / 60.0, &[], false);
    assert!(saida.erros.is_empty(), "{:?}", saida.erros);
    assert_eq!(saida.props.len(), 3);
    for (id, ped) in saida.props {
        t.pedir(&mut p.cena, id, ped).unwrap();
    }
    for _ in 0..10 {
        let (_, erros) = t.avancar(&mut p.cena, 0.1);
        assert!(erros.is_empty(), "{erros:?}");
    }
    assert_eq!(t.aparencia(3).unwrap().propria, Some([160.0, 60.0, 220.0]));
    assert!(t.tomar_ui().is_some());
    let c = interfaces::ler(&p.cena.estado).expect("a interface continua válida");
    let cor = c.fixa[1].estilo.imagem.as_ref().unwrap().cor;
    assert_eq!((cor.0, cor.1, cor.2), (160, 60, 220));
}
