//! Descuidos comuns no editor não impedem o jogo de abrir, e um jogo certo não ganha avisos.
use player_nativo::pacote::{abrir_pasta_cena, abrir_texto_com_assets, carregar_texto_com_assets};
use player_nativo::{interfaces, regras};
use serde_json::{json, Value};
use std::path::Path;

fn jogo() -> Value {
    json!({
        "formato": 1,
        "estado": {
            "vars": {"moedas": 5},
            "interface": [
                {"tipo": "texto", "id": "t", "texto": "{moedas}"},
                {"tipo": "botao", "id": "abrir", "texto": "Loja", "w": 80, "h": 30}
            ],
            "interfaces": {"loja": {"elementos": [
                {"tipo": "botao", "id": "fechar", "texto": "X", "w": 30, "h": 30}
            ]}},
            "regras": [
                {"quando": {"evento": "ui", "nome": "abrir"}, "fazer": [
                    {"abrir_interface": {"nome": "loja"}}, {"somar": {"variavel": "moedas", "valor": 1}}]},
                {"quando": {"evento": "ui", "nome": "fechar"}, "fazer": [{"fechar_interface": {"nome": "loja"}}]}
            ]
        },
        "entidades": [{"id": 1, "nome": "a", "Transform": {"x": 1, "y": 2}}]
    })
}

fn sem_arquivos(c: &str) -> Result<Vec<u8>, String> {
    Err(format!("asset não encontrado: assets/{c}"))
}

/// Abre e lê tudo o que o player lê na carga; devolve os avisos e quantas regras sobraram.
fn abrir(j: &Value) -> (Vec<String>, usize) {
    let pk = abrir_texto_com_assets(&j.to_string(), sem_arquivos).expect("o jogo tem de abrir");
    interfaces::ler(&pk.cena.estado).expect("interface");
    let r = regras::ler(&pk.cena.estado).expect("regras");
    (pk.avisos, r.len())
}

#[test]
fn jogo_certo_nao_ganha_avisos() {
    assert_eq!(abrir(&jogo()), (Vec::new(), 2));
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos");
    for d in std::fs::read_dir(raiz).unwrap() {
        let d = d.unwrap().path();
        let mut cenas = vec![None];
        if let Ok(l) = std::fs::read_dir(d.join("cenas")) {
            cenas.extend(l.map(|f| {
                let f = f.unwrap().path();
                Some(f.file_stem().unwrap().to_string_lossy().into_owned())
            }));
        }
        for c in cenas {
            let pk = abrir_pasta_cena(&d, c.as_deref()).unwrap();
            assert!(pk.avisos.is_empty(), "{d:?} {c:?}: {:?}", pk.avisos);
        }
    }
}

#[test]
fn apagar_botao_interface_ou_variavel_em_uso() {
    let mut j = jogo();
    j["estado"]["interface"].as_array_mut().unwrap().pop();
    let (avisos, regras) = abrir(&j);
    assert_eq!((avisos.len(), regras), (1, 1), "{avisos:?}");

    // Sem a loja sobra a regra do botão, só com a ação que ainda faz sentido.
    let mut j = jogo();
    j["estado"]["interfaces"] = json!({});
    let (avisos, regras) = abrir(&j);
    assert!(avisos.iter().any(|a| a.contains("\"loja\"")), "{avisos:?}");
    assert_eq!(regras, 1);

    let mut j = jogo();
    j["estado"]["vars"] = json!({});
    let pk = abrir_texto_com_assets(&j.to_string(), sem_arquivos).unwrap();
    assert_eq!(pk.cena.estado["vars"]["moedas"], json!(0));
    assert_eq!(pk.avisos.len(), 1);
}

#[test]
fn falar_sem_dialogo_e_valores_incompletos() {
    let mut j = jogo();
    j["estado"]["interface"][1]["w"] = json!(0);
    j["estado"]["interface"][0]["cor"] = json!([]);
    j["estado"]["regras"][0]["fazer"][0] = json!({"dialogo": {"nome": "sumido"}});
    j["entidades"] = json!([
        {"id": 1, "nome": "ana", "Transform": {"x": 1, "y": 2}, "Falar": {"dialogo": ""}},
        {"id": 2, "nome": "b", "Transform": {"x": 1, "y": 2}, "Retangulo": {"w": 0, "h": 9, "cor": []}}
    ]);
    let (avisos, regras) = abrir(&j);
    assert!(avisos.iter().any(|a| a.contains("ana")), "{avisos:?}");
    assert!(avisos.iter().any(|a| a.contains("sumido")), "{avisos:?}");
    assert_eq!(regras, 2);

    // Com o diálogo criado, a Ana fala e não há aviso.
    let mut j = jogo();
    j["estado"]["dialogos"] =
        json!({"falas": {"oi": [{"quem": "Ana", "texto": "Olá!", "emitir": "falou"}]}});
    j["entidades"][0]["Falar"] =
        json!({"dialogo": "oi", "chamar": ["tecla", "toque"], "distancia": 70, "texto": "Falar"});
    assert!(abrir(&j).0.is_empty());
}

#[test]
fn arquivos_em_falta_ganham_substituto() {
    let mut j = jogo();
    j["estado"]["sons"] = json!({"pulo": "sons/pulo.wav"});
    j["estado"]["interface"][0]["fonte"] = json!("letra.ttf");
    j["entidades"] = json!([
        {"id": 1, "Transform": {"x": 1, "y": 2}, "Sprite": {"arquivo": "a.png", "quadro": {"w": 20, "h": 18}}},
        {"id": 2, "Transform": {"x": 1, "y": 2}, "Script": {"arquivo": "a.luau"}},
        {"id": 3, "Transform": {"x": 1, "y": 2}, "Aparencia": {"imagem": "b.png"}}
    ]);
    let (avisos, _) = abrir(&j);
    assert_eq!(avisos.len(), 5, "{avisos:?}");
    // Quem não é o player continua a receber o erro.
    assert!(carregar_texto_com_assets(&j.to_string(), sem_arquivos).is_err());
}
