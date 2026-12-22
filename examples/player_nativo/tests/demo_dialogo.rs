//! Exemplo `exemplo-dialogo`: carrega com a caixa padrão, a regra `dialogo` confere o nome e o diálogo roda de ponta a ponta.
use player_nativo::{dialogo, pacote, regras};
use serde_json::json;
use std::path::Path;

fn carregar() -> pacote::Pacote {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-dialogo");
    pacote::carregar_pasta(&pasta).expect("exemplo-dialogo carrega")
}

#[test]
fn a_cena_traz_as_variaveis_e_a_caixa_padrao() {
    let mut p = carregar();
    assert_eq!(p.cena.var_ler("dialogo_aberto").unwrap(), json!(false));
    let interface = p.cena.estado["interface"].as_array().unwrap();
    assert_eq!(interface[0]["id"], "dialogo_caixa");
    assert!(dialogo::ler(&p.cena.estado).unwrap().is_some());
}

#[test]
fn conversa_completa_dispara_o_evento_e_a_regra_grava_a_missao() {
    let mut p = carregar();
    let regras_jogo = regras::ler(&p.cena.estado).unwrap();
    let mut c = dialogo::Controle::novo(dialogo::ler(&p.cena.estado).unwrap().unwrap());
    c.iniciar("velho").unwrap();
    for _ in 0..3 {
        c.confirmar(); // completa o texto e segue
    }
    c.confirmar(); // completa a pergunta
    c.escolher(1); // "Claro, eu ajudo" -> evento `dialogo.aceitou`
    let evs: Vec<(String, serde_json::Value)> = c
        .tomar_eventos()
        .into_iter()
        .map(|n| ("componente".to_string(), json!({"nome": n, "entidade": 0})))
        .collect();
    assert!(
        evs.iter().any(|(_, d)| d["nome"] == "dialogo.aceitou"),
        "{evs:?}"
    );
    let etiquetas = regras::Etiquetas::default();
    regras::aplicar(&regras_jogo, &mut p.cena, &etiquetas, &evs).unwrap();
    assert_eq!(p.cena.var_ler("missao").unwrap(), json!(1));
}

#[test]
fn regra_com_dialogo_inexistente_da_erro_na_carga() {
    let estado = json!({
        "vars": {"x": 0},
        "dialogos": {"falas": {"a": [{"texto": "oi"}]}},
        "regras": [{"quando": {"evento": "gatilho", "a": {"etiqueta": "x"}, "b": {"etiqueta": "y"}}, "fazer": [{"dialogo": {"nome": "b"}}]}]
    });
    let e = regras::ler(&estado).unwrap_err();
    assert!(e.contains("\"b\"") && e.contains("dialogos"), "{e}");
}
