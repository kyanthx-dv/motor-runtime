//! `tests/dados/blocos_todos.luau` sai do editor (test/blocos_test.dart, `BLOCOS_SAIDA`): usa todos os blocos da
//! programação visual. Aqui ele roda no motor de verdade.
use player_nativo::{
    pacote,
    scripts::{EntradaScripts, Scripts},
    transicoes::Transicoes,
};
use serde_json::json;

#[test]
fn todos_os_blocos_do_editor_rodam_no_motor() {
    let texto = include_str!("dados/blocos_todos.luau");
    player_nativo::rede::preparar(Some(br#"{"Recorde": {}}"#.to_vec()));
    let mut cena = pacote::carregar_texto(&json!({
        "formato": 1,
        "estado": {
            "vars": {"pontos": 0, "nota": 0, "recebi": 0, "fim": 0, "passos": 0, "meios": 0, "itens": 0, "bichos": 0, "resposta": 0, "toque": 0, "tile": 0,
                "opaco": 0, "opaco_ui": 0, "curto": "", "nasceu": 0, "morreu": 0, "fui": 0, "acabou": 0, "largo": 0, "largo_ui": 0, "apagou": false, "angulos": 0},
            "dados": {"mochila": [], "gastos": [1]},
            "particulas": {},
            "interface": [{"id": "total", "tipo": "botao", "texto": "x", "x": 0, "y": 0, "w": 60, "h": 30}],
            "interfaces": {"loja": {"elementos": []}}
        },
        "entidades": [
            {"id": 8, "nome": "some", "Transform": {"x": 70, "y": 9}},
            {"id": 7, "nome": "chao", "Transform": {"x": 0, "y": 0},
             "Tiles": {"tamanho": 10, "colunas": 30, "linhas": 20, "paleta": [{"cor": [1, 2, 3]}, {"cor": [4, 5, 6]}], "dados": vec![0; 600]}},
            {"id": 5, "nome": "urso", "Etiquetas": ["bicho"], "Transform": {"x": 9, "y": 9}, "Velocity": {"vx": 1, "vy": 0}},
            {"id": 6, "nome": "bicho", "Transform": {"x": 900, "y": 900}, "Velocity": {"vx": 0, "vy": 0}},
            {"id": 1, "nome": "alvo", "Transform": {"x": 50, "y": 5}, "Retangulo": {"w": 8, "h": 8, "cor": [1, 2, 3]}},
            {"id": 2, "nome": "heroi", "Transform": {"x": 0, "y": 0}, "Velocity": {"vx": 0, "vy": 0},
             "Contorno": {"grossura": 2}, "vida": {"atual": 100}, "Script": {"arquivo": "scripts/a.luau"}}
        ]
    })
    .to_string())
    .unwrap()
    .cena;
    let mut s = Scripts::novo(&[("scripts/a.luau".into(), texto.into())], &cena).unwrap();
    let mut t = Transicoes::default();
    t.definir_natural(2, 20.0, 10.0);
    s.definir_tem_save(true);
    let mut pedidos = Vec::new();
    let (mut erros, mut criados) = (Vec::new(), 0);
    for i in 0..120 {
        s.definir_entrada(EntradaScripts {
            toque: (i == 3).then_some((500.0, 40.0)),
            tela: i == 3,
            ponteiro: (500.0, 40.0),
            ..EntradaScripts::default()
        });
        s.definir_visual(t.visuais(std::iter::empty()));
        let saida = s.passo(&mut cena, 1.0 / 60.0, &[], false);
        erros.extend(saida.erros);
        criados += saida.criados.len();
        pedidos.extend(saida.jogo);
        for (id, p) in saida.props {
            if let Err(e) = t.pedir(&mut cena, id, p) {
                erros.push(e);
            }
        }
        t.avancar(&mut cena, 1.0 / 60.0);
        cena.flush();
    }
    assert!(erros.is_empty(), "{erros:?}");
    // 8 + 3, até 15, meu bloco (+5) e a chance de 100% (+100).
    assert_eq!(cena.var_ler("pontos").unwrap().as_f64(), Some(120.0));
    assert_eq!(cena.var_ler("fim").unwrap().as_f64(), Some(1.0));
    assert_eq!(
        cena.var_ler("apagou").unwrap(),
        true,
        "o bloco trocou a luz"
    );
    assert!(cena
        .var_ler("angulos")
        .unwrap()
        .as_f64()
        .is_some_and(f64::is_finite));
    // 40% menos 10, lido de volta em %.
    let mut perto = |n: &str, v: f64| (cena.var_ler(n).unwrap().as_f64().unwrap() - v).abs() < 1e-6;
    assert!(perto("opaco", 30.0) && perto("opaco_ui", 30.0));
    assert!(perto("largo", 64.0) && perto("largo_ui", 90.0));
    assert_eq!(
        t.aparencia(2).unwrap().lados,
        [Some(64.0), Some(12.0)],
        "só o desenho"
    );
    assert!(perto("nasceu", 1.0) && perto("morreu", 1.0));
    // O objeto deste script continua vivo; a cena só acaba quando o jogo avisa.
    assert!(perto("fui", 0.0) && perto("acabou", 0.0));
    assert!(s.acabar(&mut cena).erros.is_empty());
    assert_eq!(cena.var_ler("acabou").unwrap().as_f64(), Some(1.0));
    assert_eq!(cena.var_ler("curto").unwrap(), json!("1.5K"));
    // A cada meio segundo, em 2 s; o bloco "ritmo" pôs este objeto a metade da velocidade pelo caminho.
    assert_eq!(cena.var_ler("meios").unwrap().as_f64(), Some(2.0));
    // chave + 30: 2 itens + 30, a "chave" vale 100 e a pergunta sem resposta soma 1000.
    assert_eq!(cena.var_ler("itens").unwrap().as_f64(), Some(1132.0));
    assert_eq!(
        cena.estado["dados"],
        json!({"mochila": ["chave", 30], "gastos": []})
    );
    assert_eq!(cena.estado["camera"]["modo"], "fixo");
    let comp = |id: u64, n: &str| cena.get(id).unwrap().componente(n).unwrap();
    assert_eq!(
        comp(2, "Luz"),
        json!({"ligada": true, "raio": 200, "cor": [255, 200, 120], "forca": 1.5, "tremor": 0.2})
    );
    assert_eq!(comp(7, "Luz")["ligada"], false);
    let neon = comp(7, "Brilho");
    assert_eq!(
        (&neon["ligado"], &neon["tamanho"]),
        (&json!(false), &json!(10))
    );
    assert_eq!(cena.estado["luz"]["escuro"].as_f64(), Some(0.8));
    assert_eq!(pedidos.len(), 20, "{pedidos:?}");
    assert_eq!(cena.numero(2, "Transform", "x"), Some(300.0));
    assert_eq!(cena.numero(2, "Transform", "y"), Some(120.0));
    // Duas somas seguidas no mesmo passo.
    assert_eq!(cena.numero(2, "vida", "atual"), Some(80.0));
    assert!(cena.get(1).is_none(), "o alvo foi destruído");
    assert_eq!(cena.var_ler("toque").unwrap().as_f64(), Some(540.0));
    assert_eq!(criados, 3);
    // Últimos dados, objeto novo e mapa pintado tile a tile.
    let volta = cena.find("some").unwrap().id;
    assert_eq!(cena.numero(volta, "Transform", "x"), Some(75.0));
    let bola = cena.find("bola").unwrap().id;
    assert_eq!(cena.numero(bola, "Transform", "y"), Some(44.0));
    assert_eq!(cena.var_ler("tile").unwrap().as_f64(), Some(3.0));
    let tiles = cena.get(7).unwrap().componente("Tiles").unwrap()["dados"].clone();
    assert!(tiles
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t.as_f64() >= Some(1.0)));
    // dois bichos, cada um soma 2; a cópia veio depois
    assert_eq!(cena.var_ler("bichos").unwrap().as_f64(), Some(4.0));
}
