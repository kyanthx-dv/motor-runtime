//! Exemplo `exemplo-lua-eventos`: um botão faz o machado agir e a árvore quebra, tudo com eventos e esperas em Lua.
use player_nativo::{pacote, regras, scripts::Scripts, transicoes::Transicoes};
use serde_json::json;
use std::path::Path;

#[test]
fn tres_golpes_quebram_a_arvore_e_ela_volta() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-lua-eventos");
    let mut p = pacote::carregar_pasta(&pasta).expect("o exemplo carrega");
    regras::ler(&p.cena.estado).unwrap();
    let mut s = Scripts::novo(&p.scripts, &p.cena).unwrap();
    let mut t = Transicoes::default();
    let clique = vec![(
        "ui".to_string(),
        json!({"nome": "machado", "tipo": "clicou"}),
    )];
    let mut andar = |p: &mut pacote::Pacote, n: usize, ev: &[(String, serde_json::Value)]| {
        for i in 0..n {
            let saida = s.passo(
                &mut p.cena,
                1.0 / 60.0,
                if i == 0 { ev } else { &[] },
                false,
            );
            assert!(saida.erros.is_empty(), "{:?}", saida.erros);
            for (id, ped) in saida.props {
                t.pedir(&mut p.cena, id, ped).unwrap();
            }
            t.avancar(&mut p.cena, 1.0 / 60.0);
        }
    };
    andar(&mut p, 10, &[]);
    for _ in 0..3 {
        andar(&mut p, 50, &clique);
    }
    assert_eq!(p.cena.var_ler("madeira").unwrap(), json!(3.0));
    // Quebrada: outro golpe não dá mais madeira até ela nascer de novo.
    andar(&mut p, 50, &clique);
    assert_eq!(p.cena.var_ler("madeira").unwrap(), json!(3.0));
    andar(&mut p, 240, &[]);
    for _ in 0..3 {
        andar(&mut p, 50, &clique);
    }
    assert_eq!(p.cena.var_ler("madeira").unwrap(), json!(6.0));
}
