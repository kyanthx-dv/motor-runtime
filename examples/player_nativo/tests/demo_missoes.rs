//! Exemplo `exemplo-missoes`: item com limite, quest que completa sozinha e dá recompensa pelas regras.
use player_nativo::{pacote, quests::Quests, regras};
use serde_json::json;
use std::path::Path;

fn carregar() -> pacote::Pacote {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-missoes");
    pacote::carregar_pasta(&pasta).expect("exemplo-missoes carrega")
}

fn num(p: &mut pacote::Pacote, v: &str) -> f64 {
    p.cena.var_ler(v).unwrap().as_f64().unwrap()
}

fn evento(nome: &str) -> (String, serde_json::Value) {
    ("componente".into(), json!({"nome": nome, "entidade": 0}))
}

#[test]
fn quest_completa_sozinha_e_a_recompensa_chega_pelas_regras() {
    let mut p = carregar();
    let regras_jogo = regras::ler(&p.cena.estado).unwrap();
    let etiquetas = regras::Etiquetas::de_cena(&p.cena);
    let mut q = Quests::ler(&p.cena.estado).unwrap().unwrap();
    q.passo(&mut p.cena);
    let aplicar = |p: &mut pacote::Pacote, evs: &[(String, serde_json::Value)]| {
        regras::aplicar(&regras_jogo, &mut p.cena, &etiquetas, evs).unwrap();
    };
    aplicar(&mut p, &[evento("dialogo.aceitou")]);
    assert_eq!(num(&mut p, "quest_moedas"), 1.0);
    for moeda in [3, 4, 5] {
        aplicar(
            &mut p,
            &[("gatilho".into(), json!({"para": 1, "outro": moeda}))],
        );
    }
    assert_eq!(num(&mut p, "item_moeda"), 3.0);
    let evs = q.passo(&mut p.cena);
    assert_eq!(evs, vec!["quest.moedas.completa"]);
    let evs: Vec<_> = evs.iter().map(|n| evento(n)).collect();
    aplicar(&mut p, &evs);
    assert_eq!(num(&mut p, "item_moeda"), 0.0);
    assert_eq!(num(&mut p, "item_chave"), 1.0);
    assert_eq!(num(&mut p, "fim"), 1.0);
}

#[test]
fn item_trava_no_limite_e_nunca_fica_negativo() {
    let mut p = carregar();
    let mut j = p.cena.estado.clone();
    j["regras"] = json!([
        {"quando": {"evento": "gatilho", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": "moeda"}},
         "fazer": [{"dar_item": {"item": "chave", "quantidade": 5}}]},
        {"quando": {"evento": "gatilho", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": "velho"}},
         "fazer": [{"tirar_item": {"item": "moeda", "quantidade": 4}}]}]);
    let r = regras::ler(&j).unwrap();
    let et = regras::Etiquetas::de_cena(&p.cena);
    regras::aplicar(
        &r,
        &mut p.cena,
        &et,
        &[("gatilho".into(), json!({"para": 1, "outro": 3}))],
    )
    .unwrap();
    assert_eq!(num(&mut p, "item_chave"), 1.0, "max 1");
    regras::aplicar(
        &r,
        &mut p.cena,
        &et,
        &[("gatilho".into(), json!({"para": 1, "outro": 2}))],
    )
    .unwrap();
    assert_eq!(num(&mut p, "item_moeda"), 0.0, "não fica negativo");
}

#[test]
fn nomes_errados_nas_regras_dao_erro_na_carga() {
    let p = carregar();
    let com = |acao: serde_json::Value| {
        let mut j = p.cena.estado.clone();
        j["regras"] = json!([{"quando": {"evento": "gatilho", "a": {"etiqueta": "x"}, "b": {"etiqueta": "y"}}, "fazer": [acao]}]);
        regras::ler(&j).unwrap_err()
    };
    assert!(com(json!({"dar_item": {"item": "espada"}})).contains("espada"));
    assert!(com(json!({"dar_item": {"item": "chave", "quantidade": 0}})).contains("quantidade"));
    assert!(com(json!({"quest": {"iniciar": "nada"}})).contains("nada"));
    assert!(com(json!({"quest": {"pausar": "moedas"}})).contains("desconhecido"));
}
