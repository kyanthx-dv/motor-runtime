//! Objetos dentro das camadas: quem está em qual, imagem de fundo, vento e troca por script.
use player_nativo::{
    camadas,
    camera_vista::VistaCamera,
    pacote,
    render::{ItemDesenho, RetF, SpriteHandle},
    scripts::Scripts,
};
use serde_json::{json, Value};

const TELA: (f32, f32) = (800.0, 450.0);

fn vista(estado: &Value) -> VistaCamera {
    VistaCamera::ler(estado, 0.0, (800.0, 450.0))
}

fn larguras(v: &[ItemDesenho]) -> Vec<(f32, f32)> {
    v.iter()
        .map(|i| match i {
            ItemDesenho::Cor(_, r) | ItemDesenho::CorAlfa(_, _, r) => (r.x, r.w),
            _ => panic!("só cores"),
        })
        .collect()
}

#[test]
fn filhos_seguem_o_pai_e_nome_errado_fica_no_mundo() {
    let cena = pacote::carregar_texto(
        &json!({"formato": 1, "estado": {"camadas": [{"id": "longe", "fator": 0.5}, {"id": "perto", "frente": true}]},
        "entidades": [
            {"id": 1, "nome": "a", "Transform": {"x": 0, "y": 0}, "Camada": {"nome": "longe"}},
            {"id": 2, "nome": "b", "Transform": {"x": 0, "y": 0}, "Pai": {"id": 1}},
            {"id": 3, "nome": "c", "Transform": {"x": 0, "y": 0}, "Pai": {"id": 1}, "Camada": {"nome": "perto"}},
            {"id": 4, "nome": "d", "Transform": {"x": 0, "y": 0}, "Camada": {"nome": "nada"}},
            {"id": 5, "nome": "e", "Transform": {"x": 0, "y": 0}}
        ]})
        .to_string(),
    )
    .unwrap()
    .cena;
    let c = camadas::ler(&cena.estado).unwrap();
    let mut l: Vec<_> = camadas::dos_objetos(&c, &cena).into_iter().collect();
    l.sort();
    assert_eq!(l, [(1, 0), (2, 0), (3, 1)]);
}

#[test]
fn camada_sem_itens_vale_e_escondida_nao_desenha() {
    let e = json!({"camera": {"x": 600, "y": 225, "zoom": 1}, "camadas": [
        {"id": "objetos", "fator": 0.5},
        {"id": "ceu", "ativa": false, "itens": [{"x": 0, "y": 0, "w": 10, "h": 10, "cor": [1, 2, 3]}]}
    ]});
    let c = camadas::ler(&e).unwrap();
    let p = camadas::desenhar(&c, &vista(&e), TELA, &e, 0.0, |_| None);
    assert!(p[0].visivel && p[0].itens.is_empty());
    assert!(!p[1].visivel && p[1].itens.is_empty());
}

#[test]
fn vento_anda_e_da_a_volta() {
    let e = json!({"camadas": [{"id": "nuvens", "fator": 0, "vento": 100, "repetir": 400,
        "itens": [{"forma": "arredondado", "raio": 0, "x": 0, "y": 0, "w": 50, "h": 20, "cor": [1, 2, 3]}]}]});
    let c = camadas::ler(&e).unwrap();
    let em = |t: f64| larguras(&camadas::desenhar(&c, &vista(&e), TELA, &e, t, |_| None)[0].itens);
    assert_eq!(em(0.0), [(0.0, 50.0), (400.0, 50.0), (800.0, 50.0)]);
    assert_eq!(em(1.0), [(100.0, 50.0), (500.0, 50.0)]);
    assert_eq!(em(4.0), em(0.0));
}

#[test]
fn imagem_da_camada_e_lida_e_falta_avisa() {
    let cena = json!({"formato": 1, "estado": {"camadas": [{"id": "ceu", "itens":
        [{"forma": "imagem", "arquivo": "sprites/ceu.png", "x": 0, "y": 0, "w": 800, "h": 450}]}]}, "entidades": []})
    .to_string();
    let png = include_bytes!("../src/recursos/circulo.png").to_vec();
    let p = pacote::carregar_texto_com_assets(&cena, |_| Ok(png.clone())).unwrap();
    assert!(p.assets.png.contains_key("sprites/ceu.png"));
    let c = camadas::ler(&p.cena.estado).unwrap();
    assert_eq!(camadas::imagens(&c), ["sprites/ceu.png"]);
    let e = pacote::carregar_texto_com_assets(&cena, |a| Err(format!("falta {a}")))
        .err()
        .unwrap();
    assert!(e.contains("estado.camadas (sprites/ceu.png)"), "{e}");
}

#[test]
fn script_muda_de_camada() {
    let mut p = pacote::carregar_texto_com_assets(
        &json!({"formato": 1, "estado": {"scripts": ["scripts/c.luau"], "camadas": [{"id": "frente", "frente": true}]},
            "entidades": [{"id": 1, "nome": "a", "Transform": {"x": 0, "y": 0}}]})
        .to_string(),
        |_| {
            Ok(br#"quando("comecar", function(e) local a = e:objeto("a"); a:mudar_camada("frente"); esperar(0.1); a:mudar_camada() end)"#.to_vec())
        },
    )
    .unwrap();
    let mut s = Scripts::novo(&p.scripts, &p.cena).unwrap();
    let c = camadas::ler(&p.cena.estado).unwrap();
    let mut passo = |n: usize| {
        for _ in 0..n {
            let r = s.passo(&mut p.cena, 1.0 / 60.0, &[], false);
            assert!(r.erros.is_empty(), "{:?}", r.erros);
        }
        camadas::dos_objetos(&c, &p.cena).get(&1).copied()
    };
    assert_eq!(passo(1), Some(0));
    assert_eq!(passo(10), None);
}

#[test]
fn imagem_repetida_cobre_a_tela_do_celular_sem_buraco() {
    let e = json!({"camadas": [{"id": "ceu", "fator": 0, "repetir": 300, "itens":
        [{"forma": "imagem", "arquivo": "a.png", "x": 0, "y": 0, "w": 300, "h": 450}]}]});
    let c = camadas::ler(&e).unwrap();
    // Tela mais alta que a base: a imagem cresce por igual, e o passo cresce junto.
    let tela = (800.0, 900.0);
    let cam = VistaCamera::ler(&e, 0.0, (800.0, 900.0));
    let p = camadas::desenhar(&c, &cam, tela, &e, 0.0, |_| Some(SpriteHandle(0)));
    let mut l: Vec<RetF> = p[0]
        .itens
        .iter()
        .map(|i| match i {
            ItemDesenho::SpriteCor { destino, .. } => *destino,
            _ => panic!("só imagens"),
        })
        .collect();
    l.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert!(l[0].x <= 0.0 && l.last().map(|r| r.x + r.w).unwrap() >= 800.0);
    assert!((l[0].w / l[0].h - 300.0 / 450.0).abs() < 1e-3, "não estica");
    assert!(
        l.windows(2).all(|w| (w[0].x + w[0].w - w[1].x).abs() < 0.1),
        "{l:?}"
    );
}
