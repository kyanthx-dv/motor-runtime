//! O que os painéis Diálogos e Missões do editor gravam, e o Lua dos blocos de missão e de recado, funcionam no jogo.
use player_nativo::{pacote, quests, scripts::Scripts};
use serde_json::json;

const LUA: &str = r#"
quando("evento", "dialogo.aceitou", function(e)
    if jogo.quest_moedas_do_velho == 0 then jogo.quest_moedas_do_velho = 1 end
end)
quando("evento", "quest.moedas_do_velho.completa", function(e)
    jogo.premio = 1
end)
"#;

#[test]
fn recado_comeca_a_missao_e_o_fim_acorda_o_script() {
    let jogo = json!({
        "formato": 1,
        "estado": {
            "vars": {"moedas": 0, "premio": 0},
            "dialogos": {"fonte": "motor/padrao.ttf", "falas": {"velho": [
                {"quem": "velho", "texto": "Olá!", "escolhas": [
                    {"texto": "Sim", "ir": "fala1", "emitir": "aceitou"}, {"texto": "Não", "ir": "fim"}]},
                {"id": "fala1", "quem": "velho", "texto": "Ótimo!", "emitir": "aceitou"}]}},
            "quests": {"moedas_do_velho": {"nome": "Moedas do Velho", "objetivos": [
                {"texto": "Moedas", "variavel": "moedas", "alvo": 3}]}}
        },
        "entidades": [{"id": 1, "nome": "velho", "Transform": {"x": 10, "y": 10},
            "Falar": {"dialogo": "velho", "chamar": ["tecla", "toque"], "distancia": 70, "texto": "Falar"},
            "Script": {"arquivo": "a.luau"}}]
    });
    let ler = |c: &str| match c {
        "a.luau" => Ok(LUA.as_bytes().to_vec()),
        _ => Err("asset não encontrado".to_string()),
    };
    let pk = pacote::abrir_texto_com_assets(&jogo.to_string(), ler).unwrap();
    assert!(pk.avisos.is_empty(), "{:?}", pk.avisos);
    let mut cena = pk.cena;
    let mut q = quests::Quests::ler(&cena.estado).unwrap().unwrap();
    let mut s = Scripts::novo(&pk.scripts, &cena).unwrap();
    let mut passo = |cena: &mut _, eventos: Vec<String>| {
        let ev: Vec<_> = eventos
            .into_iter()
            .map(|n| ("componente".to_string(), json!({"nome": n, "entidade": 0})))
            .collect();
        let r = s.passo(cena, 0.016, &ev, false);
        assert!(r.erros.is_empty(), "{:?}", r.erros);
    };
    q.passo(&mut cena);
    passo(&mut cena, vec!["dialogo.aceitou".into()]);
    assert_eq!(
        cena.var_ler("quest_moedas_do_velho").unwrap().as_f64(),
        Some(1.0)
    );
    cena.var_definir("moedas", &json!(3)).unwrap();
    let fim = q.passo(&mut cena);
    assert_eq!(fim, ["quest.moedas_do_velho.completa"]);
    passo(&mut cena, fim);
    assert_eq!(cena.var_ler("premio").unwrap().as_f64(), Some(1.0));
}
