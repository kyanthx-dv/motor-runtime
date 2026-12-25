//! Exemplo `exemplo-lua-jogo`: conversa com escolha, lista, partículas, câmera e troca de cena só com Lua.
use player_nativo::{pacote, pedidos::Pedido, scripts::Scripts};
use serde_json::json;
use std::path::Path;

/// O jogador (1) encosta na Ana (2).
fn toque() -> Vec<(String, serde_json::Value)> {
    vec![("colisao".into(), json!({"para": 2, "outro": 1}))]
}

#[test]
fn ana_convida_e_o_jogo_vai_para_a_caverna() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-lua-jogo");
    let mut p = pacote::carregar_pasta(&pasta).expect("o exemplo carrega");
    assert!(
        p.cena.estado["interface"]
            .to_string()
            .contains("dialogo_caixa"),
        "a caixa de fala vem sozinha"
    );
    let mut s = Scripts::novo(&p.scripts, &p.cena).unwrap();
    let mut pedidos = Vec::new();
    for i in 0..200 {
        let ev = if i == 1 { toque() } else { Vec::new() };
        let r = s.passo(&mut p.cena, 1.0 / 60.0, &ev, false);
        assert!(r.erros.is_empty(), "{:?}", r.erros);
        for x in r.jogo {
            // Responde "Quero!" na hora.
            if matches!(&x, Pedido::Fala { opcoes, .. } if !opcoes.is_empty()) {
                p.cena.var_definir("dialogo_resposta", &json!(1)).unwrap();
            }
            pedidos.push(x);
        }
    }
    assert!(
        matches!(pedidos.last(), Some(Pedido::IrPara(n, Some(_))) if n == "caverna"),
        "{pedidos:?}"
    );
    assert_eq!(p.cena.estado["dados"]["mochila"], json!(["lanterna"]));
    pacote::carregar_pasta_cena(&pasta, Some("caverna")).expect("a caverna carrega");
}
