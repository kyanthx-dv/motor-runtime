//! Scripts que leem a opacidade, o tamanho, o giro e a interface; eventos de criar, sumir e clicar por nome; números abreviados.
use player_nativo::{
    hud_jogo::abreviar_numero,
    pacote,
    scripts::{EntradaScripts, Scripts},
    transicoes::Transicoes,
};
use serde_json::{json, Value};

/// Roda `script` na cena, aplicando as transições, e devolve as variáveis no fim.
fn rodar(script: &str, ents: Value, estado: Value, passos: usize) -> Value {
    let mut estado = estado;
    estado["scripts"] = json!(["scripts/c.luau"]);
    let cena = json!({"formato": 1, "estado": estado, "entidades": ents}).to_string();
    let s = script.to_string();
    let mut p = pacote::carregar_texto_com_assets(&cena, move |a| match a {
        "scripts/c.luau" => Ok(s.clone().into_bytes()),
        a => Err(format!("falta {a}")),
    })
    .unwrap();
    let mut sc = Scripts::novo(&p.scripts, &p.cena).unwrap();
    let mut tr = Transicoes::default();
    for passo in 0..passos {
        sc.definir_entrada(EntradaScripts {
            toque: (passo == 3).then_some((50.0, 50.0)),
            ..Default::default()
        });
        sc.definir_visual(tr.visuais(std::iter::empty()));
        let r = sc.passo(&mut p.cena, 1.0 / 60.0, &[], false);
        assert!(r.erros.is_empty(), "{:?}", r.erros);
        for (id, x) in r.props {
            tr.pedir(&mut p.cena, id, x).unwrap();
        }
        tr.avancar(&mut p.cena, 1.0 / 60.0);
        p.cena.flush();
    }
    p.cena.var_todas()
}

fn caixa(id: u64, nome: &str, x: f64) -> Value {
    json!({"id": id, "nome": nome, "Transform": {"x": x, "y": 50}, "Retangulo": {"w": 40, "h": 40, "cor": [1, 2, 3]}})
}

#[test]
fn le_o_desenho_e_a_interface() {
    let v = rodar(
        r#"quando("comecar", function(e)
            local a = e:objeto("a")
            jogo.antes = a.opacidade
            a:interpolar("Sprite.alfa", 0.25, 0)
            a:interpolar("Sprite.escala", 2, 0)
            esperar_quadro()
            jogo.depois, jogo.tam, jogo.giro = a.opacidade, a.tamanho, a.giro
            jogo.ui = e:ler_ui("t", "opacidade")
            e:mudar_ui("t", "opacidade", 0.5)
            esperar_quadro()
            jogo.ui2, jogo.texto = e:ler_ui("t", "opacidade"), e:ler_ui("t", "texto")
            jogo.nada = e:ler_ui("zzz", "x") == nil
        end)"#,
        json!([caixa(1, "a", 50.0)]),
        json!({"vars": {"antes": 0, "depois": 0, "tam": 0, "giro": 9, "ui": 0, "ui2": 0, "texto": "", "nada": false},
            "interface": [{"tipo": "painel", "w": 100, "h": 100, "filhos": [{"id": "t", "tipo": "texto", "texto": "Oi"}]}]}),
        6,
    );
    assert_eq!(
        v,
        json!({"antes": 1.0, "depois": 0.25, "tam": 2.0, "giro": 0.0, "ui": 1.0, "ui2": 0.5, "texto": "Oi", "nada": true})
    );
}

#[test]
fn criado_sumiu_e_clicado_por_nome() {
    let v = rodar(
        r#"quando("criado", "a", function(e, outro) jogo.criados = jogo.criados + 1 end)
        quando("criado", function(e) jogo.todos = jogo.todos + 1 end)
        quando("sumiu", "a", function(e, outro) jogo.sumiu = outro.nome end)
        quando("clicado", "a", function(e, outro) jogo.clique = outro.nome; e:objeto(outro.id):destruir() end)
        quando("clicado", "b", function(e) jogo.errado = true end)"#,
        json!([caixa(1, "a", 50.0), caixa(2, "b", 300.0)]),
        json!({"vars": {"criados": 0, "todos": 0, "sumiu": "", "clique": "", "errado": false}}),
        8,
    );
    assert_eq!(
        v,
        json!({"criados": 1.0, "todos": 2.0, "sumiu": "a", "clique": "a", "errado": false})
    );
}

#[test]
fn numeros_abreviados() {
    for (n, t) in [
        (999.0, "999"),
        (1000.0, "1K"),
        (1540.0, "1.5K"),
        (999_999.0, "999.9K"),
        (2e6, "2M"),
        (-1500.0, "-1.5K"),
        (3.4e9, "3.4B"),
        (5e12, "5T"),
        (2.5, "2.5"),
    ] {
        assert_eq!(abreviar_numero(n), t);
    }
}
