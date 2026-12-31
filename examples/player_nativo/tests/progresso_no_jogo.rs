//! O progresso com o jogo a correr: atualizar não o apaga, e os scripts gravam, carregam e recomeçam.
#![cfg(feature = "bundled")]
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

fn pasta(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("veyra_prog_{nome}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("save")).unwrap();
    d
}

/// Um jogo com um quadrado de 40x20 e o script, a correr meio segundo.
fn rodar(d: &Path, estado: Value, script: &str) {
    rodar_com(d, estado, script, &[]);
}

fn rodar_com(d: &Path, estado: Value, script: &str, mais: &[&str]) {
    let jogo = d.join("jogo");
    let _ = std::fs::remove_dir_all(&jogo);
    std::fs::create_dir_all(jogo.join("assets/scripts")).unwrap();
    std::fs::create_dir_all(jogo.join("cenas")).unwrap();
    std::fs::write(jogo.join("assets/scripts/a.luau"), script).unwrap();
    let mut e =
        json!({"id_jogo": "com-veyra-teste", "salvar_ao_trocar": false, "pausa_padrao": false});
    let vars = json!({"moedas": 0, "largura": 0});
    e["vars"] = vars.clone();
    for (k, v) in estado.as_object().unwrap() {
        e[k] = v.clone();
    }
    let ent = json!([{"id": 1, "nome": "q", "Transform": {"x": 100, "y": 100}, "Retangulo": {"w": 40, "h": 20}, "Script": {"arquivo": "scripts/a.luau"}}]);
    let cena = |e: Value| json!({"formato": 1, "estado": e, "entidades": ent}).to_string();
    for n in e["cenas"].as_array().into_iter().flatten() {
        let extra = json!({"formato": 1, "estado": {"vars": vars}, "entidades": []});
        let arq = format!("cenas/{}.json", n.as_str().unwrap());
        std::fs::write(jogo.join(arq), extra.to_string()).unwrap();
    }
    std::fs::write(jogo.join("cena.json"), cena(e)).unwrap();
    let s = Command::new(env!("CARGO_BIN_EXE_player"))
        .env("SDL_VIDEODRIVER", "dummy")
        .env("SDL_AUDIODRIVER", "dummy")
        .args(["--jogo", jogo.to_str().unwrap()])
        .args(["--pasta-save", d.join("save").to_str().unwrap()])
        .args(["--console", "--software", "--auto-sair", "1"])
        .args(mais)
        .output()
        .unwrap();
    let erros = String::from_utf8_lossy(&s.stderr);
    assert!(s.status.success() && !erros.contains("erro"), "{erros}");
}

fn save(d: &Path) -> Option<Value> {
    let t = std::fs::read_to_string(d.join("save/com-veyra-teste.save.json")).ok()?;
    Some(serde_json::from_str(&t).unwrap())
}

#[test]
fn a_versao_nova_do_jogo_continua_o_progresso_da_antiga() {
    let d = pasta("atualizar");
    let persistir = json!({"persistir": ["moedas"]});
    rodar(
        &d,
        persistir.clone(),
        "quando('comecar', function(e) if not e:tem_jogo_salvo() then jogo.moedas = 7 e:salvar_jogo() end end)",
    );
    let s = save(&d).unwrap();
    assert_eq!(s["vars"]["moedas"], 7.0);
    // O jogador tinha parado numa fase que a versão nova já não tem.
    std::fs::write(
        d.join("save/com-veyra-teste.save.json"),
        json!({"cena": "fase-antiga", "vars": s["vars"]}).to_string(),
    )
    .unwrap();
    rodar(
        &d,
        json!({"vars": {"moedas": 0, "largura": 0, "nova": 3}, "persistir": ["moedas", "nova"]}),
        "quando('comecar', function(e)
            if jogo.moedas < 7 then e:carregar_jogo() return end
            jogo.moedas = jogo.moedas + 100
            e:salvar_jogo()
        end)",
    );
    let s = save(&d).unwrap();
    assert_eq!(s["vars"], json!({"moedas": 107.0, "nova": 3}));
    // Recomeçar apaga o progresso e volta às variáveis do começo.
    rodar(
        &d,
        persistir,
        "quando('comecar', function(e) if e:tem_jogo_salvo() then e:novo_jogo() end end)",
    );
    assert!(save(&d).is_none());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn trocar_de_cena_so_grava_se_o_jogo_quiser() {
    let d = pasta("trocar");
    let ir = "quando('comecar', function(e) e:ir_para('fase2') end)";
    rodar(&d, json!({"cenas": ["fase2"], "persistir": ["moedas"]}), ir);
    assert!(save(&d).is_none());
    rodar(
        &d,
        json!({"cenas": ["fase2"], "persistir": ["moedas"], "salvar_ao_trocar": true}),
        ir,
    );
    assert_eq!(save(&d).unwrap()["cena"], "fase2");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn o_script_estica_o_objeto_e_le_a_largura() {
    let d = pasta("largura");
    rodar(
        &d,
        json!({"persistir": ["largura", "moedas"]}),
        "quando('comecar', function(e)
            esperar(0.05)
            jogo.moedas = e.largura
            e:interpolar('Sprite.largura', 100, 0.2)
            esperar(0.4)
            jogo.largura = e.largura
            e:salvar_jogo()
        end)",
    );
    let s = save(&d).unwrap();
    assert_eq!(s["vars"], json!({"largura": 100.0, "moedas": 40.0}));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn qualquer_tecla_serve_ao_jogo_mesmo_as_que_o_player_usa() {
    let d = pasta("teclas");
    let teclas = ["R", "P", "H", "T", "enter", "F5", "tab", "Z"];
    let ganchos: String = teclas
        .iter()
        .map(|t| format!("quando('tecla', '{t}', function(e) jogo.moedas = jogo.moedas + 1 e:salvar_jogo() end)\n"))
        .collect();
    let roteiro = "0.1:R,0.2:P,0.3:H,0.4:T,0.5:Return,0.6:F5,0.7:Tab,0.8:Z";
    rodar_com(
        &d,
        json!({"persistir": ["moedas"], "pausa_padrao": true}),
        &ganchos,
        &["--teclas", roteiro],
    );
    assert_eq!(save(&d).unwrap()["vars"]["moedas"], 8.0);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn o_script_sabe_se_e_celular_e_para_onde_se_mira() {
    let d = pasta("mira");
    let script = "quando('comecar', function(e)
        esperar(0.3)
        jogo.largura = e:no_celular() and 1 or 2
        jogo.moedas = math.round(math.deg(e:mira() or 0))
        e:salvar_jogo()
    end)";
    let estado = json!({"persistir": ["largura", "moedas"]});
    // O objeto está em 100, 100; o clique fica logo abaixo dele.
    rodar_com(&d, estado.clone(), script, &["--cliques", "0.1:100:300"]);
    assert_eq!(
        save(&d).unwrap()["vars"],
        json!({"largura": 2.0, "moedas": 90.0})
    );
    rodar_com(&d, estado, script, &["--celular", "800x450"]);
    assert_eq!(save(&d).unwrap()["vars"]["largura"], 1.0);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_cena_avisa_que_acaba_antes_de_trocar_e_grava_o_que_mudou() {
    let d = pasta("fim_da_cena");
    let estado = json!({"persistir": ["moedas"], "cenas": ["loja"], "salvar_ao_trocar": true});
    rodar(
        &d,
        estado.clone(),
        "quando('fim_da_cena', function(e) jogo.moedas += 5 end)
         quando('comecar', function(e) esperar(0.1) e:ir_para('loja') end)",
    );
    let s = save(&d).unwrap();
    assert_eq!(s["cena"], "loja");
    assert_eq!(s["vars"]["moedas"], 5.0);
    let _ = std::fs::remove_dir_all(&d);
}
