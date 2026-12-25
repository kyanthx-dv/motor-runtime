//! Contador de cliques com um script só: no próprio objeto de texto, e na cena sem objeto nenhum.
use player_nativo::{
    pacote,
    scripts::{EntradaScripts, Scripts},
};
use serde_json::json;

fn conta(script: &str, da_cena: bool) -> Vec<String> {
    let mut ents = vec![
        json!({"id": 1, "nome": "t", "Transform": {"x": 50, "y": 50}, "Script": {"arquivo": "scripts/c.luau"}}),
    ];
    let mut estado = json!({});
    if da_cena {
        ents.clear();
        estado = json!({"scripts": ["scripts/c.luau"]});
    }
    let cena = json!({"formato": 1, "estado": estado, "entidades": ents}).to_string();
    let s = script.to_string();
    let mut p = pacote::carregar_texto_com_assets(&cena, move |a| match a {
        "scripts/c.luau" => Ok(s.clone().into_bytes()),
        a => Err(format!("falta {a}")),
    })
    .unwrap();
    assert!(
        p.fontes.iter().any(|(n, _)| n == pacote::FONTE_PADRAO),
        "a letra do texto está carregada"
    );
    let mut sc = Scripts::novo(&p.scripts, &p.cena).unwrap();
    let mut vistos = Vec::new();
    for passo in 0..12 {
        // Um clique no passo 4 e outro no 8.
        sc.definir_entrada(EntradaScripts {
            toque: (passo % 4 == 0 && passo > 0).then_some((10.0, 10.0)),
            ..Default::default()
        });
        let r = sc.passo(&mut p.cena, 1.0 / 60.0, &[], false);
        assert!(r.erros.is_empty(), "{:?}", r.erros);
        for id in p.cena.query(&["Texto"]) {
            let t = p.cena.get(id).unwrap().componente("Texto").unwrap()["texto"]
                .as_str()
                .unwrap()
                .to_string();
            if vistos.last() != Some(&t) {
                vistos.push(t);
            }
        }
    }
    vistos
}

#[test]
fn no_objeto_e_na_cena() {
    let no_objeto = r#"
        quando("comecar", function(e) e:escrever("Cliques: 0") end)
        quando("tela", function(e)
            e.vars.cliques = (e.vars.cliques or 0) + 1
            e:escrever("Cliques: " .. e.vars.cliques)
        end)"#;
    assert_eq!(
        conta(no_objeto, false),
        ["Cliques: 0", "Cliques: 1", "Cliques: 2"]
    );
    // O script pronto do editor, sem objeto nenhum na cena.
    assert_eq!(
        conta(include_str!("dados/contador.luau"), true),
        ["Cliques: 0", "Cliques: 1", "Cliques: 2"]
    );
}
