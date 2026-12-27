//! Luz e brilho pelos scripts, e as luzes da cena vistas pela câmera.
use player_nativo::{
    camera_vista::VistaCamera, luz, pacote, scripts::Scripts, transicoes::Transicoes,
};
use serde_json::{json, Value};

fn carregar(script: &str, estado: Value, ents: Value) -> pacote::Pacote {
    let mut estado = estado;
    estado["scripts"] = json!(["scripts/c.luau"]);
    let s = script.to_string();
    pacote::carregar_texto_com_assets(
        &json!({"formato": 1, "estado": estado, "entidades": ents}).to_string(),
        move |_| Ok(s.clone().into_bytes()),
    )
    .unwrap()
}

fn rodar(p: &mut pacote::Pacote, passos: usize) -> Vec<String> {
    let mut s = Scripts::novo(&p.scripts, &p.cena).unwrap();
    let mut t = Transicoes::default();
    let mut erros = Vec::new();
    for _ in 0..passos {
        let r = s.passo(&mut p.cena, 1.0 / 60.0, &[], false);
        erros.extend(r.erros);
        for (id, x) in r.props {
            t.pedir(&mut p.cena, id, x).unwrap();
        }
        t.avancar(&mut p.cena, 1.0 / 60.0);
    }
    erros
}

#[test]
fn script_acende_e_escurece_sem_nada_na_cena() {
    let mut p = carregar(
        r#"quando("comecar", function(e)
            local a = e:objeto("a")
            a:mudar_luz{raio = 80, cor = {255, 0, 0}}
            a:mudar_luz{forca = 0.5}
            a:mudar_brilho{tamanho = 12}
            e:escurecer(0.8, 0.1)
        end)"#,
        json!({}),
        json!([{"id": 1, "nome": "a", "Transform": {"x": 0, "y": 0}}]),
    );
    assert_eq!(rodar(&mut p, 12), Vec::<String>::new());
    let e = p.cena.get(1).unwrap();
    let l = luz::ler(&e.componente("Luz").unwrap(), "").unwrap();
    assert_eq!((l.raio, l.forca, l.cor), (80.0, 0.5, [255.0, 0.0, 0.0]));
    assert!(e.componente("Brilho").is_some());
    assert!((luz::ambiente(&p.cena.estado).unwrap().unwrap().0 - 0.8).abs() < 1e-6);
}

#[test]
fn campo_errado_avisa_e_nao_estraga_a_luz() {
    let mut p = carregar(
        r#"quando("comecar", function(e) e:objeto("a"):mudar_luz{raio = -5} end)"#,
        json!({}),
        json!([{"id": 1, "nome": "a", "Transform": {"x": 0, "y": 0}, "Luz": {"raio": 50}}]),
    );
    let erros = rodar(&mut p, 2);
    assert!(erros[0].contains("raio"), "{erros:?}");
    let v = p.cena.get(1).unwrap().componente("Luz").unwrap();
    assert_eq!(v, json!({"raio": 50}));
}

#[test]
fn lanterna_segue_quem_anda_e_luz_apagada_nao_conta() {
    let mut p = carregar(
        "",
        json!({}),
        json!([
            {"id": 1, "nome": "a", "Transform": {"x": 100, "y": 50}, "Velocity": {"vx": 0, "vy": 40},
             "Luz": {"raio": 100, "abertura": 60, "aponta": "anda"}},
            {"id": 2, "nome": "b", "Transform": {"x": 0, "y": 0}, "Luz": {"ligada": false}}
        ]),
    );
    luz::conferir(&p.cena).unwrap();
    let cam = VistaCamera::ler(&p.cena.estado, 0.0, (800.0, 450.0));
    let mut l = luz::Lanternas::default();
    let mut dir = |c: &runtime_core::Cena| {
        let f = l.focos(
            c,
            0.0,
            &player_nativo::mira::Mira::default(),
            |_| Some(cam),
            |_| 0.0,
        );
        assert_eq!(f.len(), 1);
        f[0].cone.unwrap().0
    };
    let baixo = std::f32::consts::FRAC_PI_2;
    assert!((dir(&p.cena) - baixo).abs() < 1e-5);
    // Parou: continua virada para onde ia.
    p.cena.definir_numero(1, "Velocity", "vy", 0.0);
    assert!((dir(&p.cena) - baixo).abs() < 1e-5);
}

#[test]
fn a_lanterna_de_um_filho_segue_o_pai() {
    let p = carregar(
        "",
        json!({}),
        json!([
            {"id": 1, "nome": "a", "Transform": {"x": 100, "y": 50}, "Velocity": {"vx": -40, "vy": 0}},
            {"id": 2, "nome": "anda", "Transform": {"x": 110, "y": 50}, "Pai": {"id": 1, "dx": 10, "dy": 0},
             "Luz": {"raio": 100, "abertura": 60, "aponta": "anda"}},
            {"id": 3, "nome": "fixa", "Transform": {"x": 110, "y": 50}, "Pai": {"id": 1, "dx": 10, "dy": 0},
             "Luz": {"raio": 100, "abertura": 60, "angulo": 90}}
        ]),
    );
    let cam = VistaCamera::ler(&p.cena.estado, 0.0, (800.0, 450.0));
    let mira = player_nativo::mira::Mira::default();
    // O pai está virado meia volta.
    let giro = |id: u64| if id == 1 { std::f64::consts::PI } else { 0.0 };
    let f = luz::Lanternas::default().focos(&p.cena, 0.0, &mira, |_| Some(cam), giro);
    let dir: Vec<f32> = f.iter().map(|f| f.cone.unwrap().0.to_degrees()).collect();
    assert!(
        (dir[0] - 180.0).abs() < 1e-3 && (dir[1] - 270.0).abs() < 1e-3,
        "{dir:?}"
    );
}

#[test]
fn objeto_que_e_so_texto_nao_mostra_a_caixa() {
    let com = |extra: &str| {
        let mut c = json!({"formato": 1, "estado": {}, "entidades": [
            {"id": 1, "nome": "t", "Transform": {"x": 0, "y": 0}, "Retangulo": {"w": 120, "h": 28, "cor": [1, 2, 3]},
             "Texto": {"texto": "Oi"}}]});
        match extra {
            "so" => c["entidades"][0]["Texto"]["so"] = json!(true),
            // Como o editor escrevia: o jogo nem abria.
            "antigo" => c["entidades"][0]["Aparencia"] = json!({"opacidade": 0}),
            _ => {}
        }
        pacote::carregar_texto(&c.to_string()).unwrap().visuais[0].w
    };
    assert_eq!((com(""), com("so"), com("antigo")), (120, 0, 0));
}
