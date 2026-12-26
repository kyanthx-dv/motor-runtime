//! O máximo de cada coisa tem de funcionar, não só ser aceito na carga.
use player_nativo::{dialogo, dialogo::MAX_ESCOLHAS, pacote, quests, quests::MAX_OBJETIVOS};
use serde_json::{json, Value};

#[test]
fn respostas_e_objetivos_no_maximo() {
    let escolhas: Vec<Value> = (1..=MAX_ESCOLHAS)
        .map(|i| json!({"texto": format!("Lugar {i}"), "emitir": format!("l{i}")}))
        .collect();
    let objetivos: Vec<Value> = (1..=MAX_OBJETIVOS)
        .map(|i| json!({"texto": format!("Item {i}"), "variavel": "n", "alvo": 2}))
        .collect();
    let j = json!({"formato": 1, "entidades": [], "estado": {"vars": {"n": 1},
        "dialogos": {"falas": {"a": [{"quem": "Ana", "texto": "Onde?", "escolhas": escolhas}]}},
        "quests": {"q": {"nome": "Q", "objetivos": objetivos}}}});
    let mut c = pacote::carregar_texto(&j.to_string()).unwrap().cena;
    let mut d = dialogo::Controle::novo(dialogo::ler(&c.estado).unwrap().unwrap());
    d.iniciar("a").unwrap();
    d.confirmar();
    let vars = d.variaveis();
    let ultima = format!("dialogo_op{MAX_ESCOLHAS}");
    assert!(vars
        .iter()
        .any(|(n, v)| *n == ultima && *v == json!(format!("Lugar {MAX_ESCOLHAS}"))));
    for (n, v) in vars {
        c.var_definir(n, &v).unwrap();
    }
    d.escolher(MAX_ESCOLHAS);
    assert!(!d.aberto());

    let mut q = quests::Quests::ler(&c.estado).unwrap().unwrap();
    c.var_definir("quest_q", &json!(1)).unwrap();
    q.passo(&mut c);
    let texto = c.var_ler(&format!("quest_q_o{MAX_OBJETIVOS}")).unwrap();
    assert!(texto.as_str().unwrap().contains("1/2"), "{texto}");
    c.var_definir("n", &json!(2)).unwrap();
    assert!(q.passo(&mut c).iter().any(|n| n == "quest.q.completa"));
}
