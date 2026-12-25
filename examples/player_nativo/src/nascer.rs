//! Objetos que nascem durante o jogo sem um original no mapa: descritos no script (`e:criar{...}`), guardados como
//! modelo (`estado.modelos`) ou refeitos a partir dos últimos dados de um objeto que já não existe.
use runtime_core::Cena;
use serde_json::{json, Map, Value};

pub const MAX_MODELOS: usize = 256;
/// Objetos de um modelo só (a raiz e os filhos).
pub const MAX_PARTES: usize = 64;

/// Formas que vêm no player, para `criar{forma = ...}`.
pub const FORMAS: &[&str] = &["retangulo", "circulo", "arredondado"];

const OPCOES: &[&str] = &[
    "nome",
    "x",
    "y",
    "w",
    "h",
    "cor",
    "forma",
    "imagem",
    "vx",
    "vy",
    "etiqueta",
    "corpo",
    "script",
    "opacidade",
    "vida",
    "texto",
];

/// O JSON do objeto pedido por `e:criar{...}`.
pub fn objeto(o: &Map<String, Value>) -> Result<Value, String> {
    let onde = "script: criar";
    if let Some(k) = o.keys().find(|k| !OPCOES.contains(&k.as_str())) {
        return Err(format!(
            "{onde}: não existe a opção \"{k}\" (use {})",
            OPCOES.join(", ")
        ));
    }
    let numero = |k: &str, padrao: f64| match o.get(k) {
        None => Ok(padrao),
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("{onde}: `{k}` precisa ser um número")),
    };
    let texto = |k: &str| match o.get(k) {
        None => Ok(None),
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.as_str())),
        Some(_) => Err(format!("{onde}: `{k}` precisa ser um texto")),
    };
    let lado = |k: &str| -> Result<f64, String> {
        let n = numero(k, 32.0)?.round();
        if (1.0..=1000.0).contains(&n) {
            Ok(n)
        } else {
            Err(format!("{onde}: `{k}` vai de 1 a 1000"))
        }
    };
    let cor = match o.get("cor") {
        None => json!([255, 255, 255]),
        Some(Value::String(s)) => crate::aparencia::cor_hex(s)
            .map(|c| json!(c))
            .ok_or_else(|| format!("{onde}: `cor` é {{r, g, b}} ou \"#RRGGBB\""))?,
        Some(v) => v
            .as_array()
            .filter(|a| a.len() == 3)
            .and_then(|a| {
                a.iter()
                    .map(|n| n.as_f64().map(|n| json!(n.clamp(0.0, 255.0).round() as u8)))
                    .collect::<Option<Vec<_>>>()
            })
            .map(Value::Array)
            .ok_or_else(|| format!("{onde}: `cor` é {{r, g, b}} ou \"#RRGGBB\""))?,
    };
    let (w, h) = (lado("w")?, lado("h")?);
    let mut e = json!({
        "nome": texto("nome")?.unwrap_or("criado"),
        "Transform": {"x": numero("x", 0.0)?, "y": numero("y", 0.0)?},
        "Retangulo": {"w": w as u32, "h": h as u32, "cor": cor},
    });
    if let Some(arq) = texto("imagem")? {
        runtime_core::sprite::validar_caminho(arq).map_err(|m| format!("{onde}: imagem: {m}"))?;
        e["Sprite"] = json!({ "arquivo": arq });
    } else if let Some(f) = texto("forma")? {
        if !FORMAS.contains(&f) {
            return Err(format!("{onde}: `forma` é {}", FORMAS.join(", ")));
        }
        if f != "retangulo" {
            e["Aparencia"] = json!({"imagem": format!("motor/{f}.png"), "cor": cor});
        }
    }
    if o.contains_key("vx") || o.contains_key("vy") {
        e["Velocity"] = json!({"vx": numero("vx", 0.0)?, "vy": numero("vy", 0.0)?});
    }
    match o.get("corpo") {
        None | Some(Value::Bool(false)) => {}
        Some(v) => {
            let (massa, sensor) = match v.as_str() {
                None if v == &Value::Bool(true) => (1, false),
                Some("solido") => (1, false),
                Some("parado") => (0, false),
                Some("sensor") => (0, true),
                _ => {
                    return Err(format!(
                        "{onde}: `corpo` é true, \"solido\", \"parado\" ou \"sensor\""
                    ))
                }
            };
            let mut b = json!({"w": w, "h": h, "massa": massa, "sensor": sensor});
            if o.get("forma").and_then(Value::as_str) == Some("circulo") {
                b = json!({"forma": "circulo", "raio": w.min(h) / 2.0, "massa": massa, "sensor": sensor});
            }
            e["Body"] = b;
            if massa > 0 && e.get("Velocity").is_none() {
                e["Velocity"] = json!({"vx": 0, "vy": 0});
            }
        }
    }
    if let Some(t) = texto("etiqueta")? {
        e["Etiquetas"] = json!([t]);
    }
    if let Some(s) = texto("script")? {
        e["Script"] = json!({ "arquivo": s });
    }
    if o.contains_key("vida") {
        let v = numero("vida", 1.0)?;
        e["vida"] = json!({"atual": v, "max": v});
    }
    if let Some(t) = texto("texto")? {
        e["Texto"] = json!({"texto": t, "cor": cor});
        // Só o texto, sem um quadrado atrás, a não ser que se peça um desenho.
        if !["forma", "imagem", "w", "h"]
            .iter()
            .any(|k| o.contains_key(*k))
        {
            if let Some(m) = e.as_object_mut() {
                m.remove("Retangulo");
            }
        }
    }
    Ok(e)
}

/// Põe a raiz em (x, y) e os filhos junto dela. Devolve os ids novos, a raiz primeiro.
pub fn criar(cena: &mut Cena, lista: &[Value], x: f64, y: f64) -> Result<Vec<u64>, String> {
    let raiz = lista.first().ok_or("modelo vazio")?;
    let pos = |e: &Value, k: &str| e["Transform"][k].as_f64().unwrap_or(0.0);
    let (dx, dy) = (x - pos(raiz, "x"), y - pos(raiz, "y"));
    let mut novos: Vec<(u64, u64)> = Vec::new();
    for e in lista.iter().take(MAX_PARTES) {
        let mut n = e.clone();
        let antigo = e.get("id").and_then(Value::as_u64).unwrap_or(0);
        let Some(m) = n.as_object_mut() else {
            return Err("modelo com um objeto inválido".into());
        };
        m.remove("id");
        if let Some(Value::Object(t)) = m.get_mut("Transform") {
            t.insert("x".into(), json!(pos(e, "x") + dx));
            t.insert("y".into(), json!(pos(e, "y") + dy));
            t.remove("px");
            t.remove("py");
        }
        let pai = e["Pai"]["id"].as_u64();
        match pai.and_then(|p| novos.iter().find(|(a, _)| *a == p)) {
            Some((_, p)) => m["Pai"]["id"] = json!(p),
            None => {
                m.remove("Pai");
            }
        }
        let id = cena.create(&n).map_err(|e| e.detalhe)?;
        novos.push((antigo, id));
    }
    Ok(novos.into_iter().map(|(_, n)| n).collect())
}

/// `estado.modelos`: nome → lista de objetos (a raiz primeiro, os filhos ligados por `Pai.id`).
pub fn ler_modelos(estado: &Value) -> Result<(), String> {
    let Some(m) = estado.get("modelos") else {
        return Ok(());
    };
    let m = m
        .as_object()
        .filter(|m| m.len() <= MAX_MODELOS)
        .ok_or_else(|| format!("estado.modelos precisa ser um objeto com até {MAX_MODELOS}"))?;
    for (n, l) in m {
        let bom = l.as_array().is_some_and(|l| {
            !l.is_empty() && l.len() <= MAX_PARTES && l.iter().all(|e| e.get("Transform").is_some())
        });
        if !bom {
            return Err(format!(
                "estado.modelos.{n}: precisa ser uma lista de 1 a {MAX_PARTES} objetos com Transform"
            ));
        }
    }
    Ok(())
}

pub fn modelo<'a>(estado: &'a Value, nome: &str) -> Option<&'a Vec<Value>> {
    estado.get("modelos")?.get(nome)?.as_array()
}

/// Objetos de todos os modelos (para carregar imagens e scripts).
pub fn partes(estado: &Value) -> impl Iterator<Item = &Value> {
    estado
        .get("modelos")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(Value::as_array)
        .flatten()
}

/// Textos entre aspas do script que terminam em `fim`: imagens e scripts que ele pode usar ao criar objetos.
pub fn citados(texto: &str, fim: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for linha in texto.lines().take_while(|l| !l.starts_with("--[==[")) {
        for aspas in ['"', '\''] {
            for p in linha.split(aspas).skip(1).step_by(2) {
                if p.ends_with(fim)
                    && runtime_core::sprite::validar_caminho(p).is_ok()
                    && !v.iter().any(|x| x == p)
                {
                    v.push(p.to_string());
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    fn opcoes(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn objeto_descrito_no_script() {
        let e = objeto(&opcoes(json!({
            "nome": "bala", "x": 5, "y": 6, "w": 10, "h": 10, "cor": [255, 0, 0], "forma": "circulo",
            "vx": 90, "corpo": "sensor", "etiqueta": "tiro"
        })))
        .unwrap();
        assert_eq!(e["Aparencia"]["imagem"], "motor/circulo.png");
        assert_eq!(e["Body"]["raio"], 5.0);
        assert_eq!(e["Velocity"]["vx"], 90.0);
        assert!(objeto(&opcoes(json!({"cor": "vermelho"}))).is_err());
        assert!(objeto(&opcoes(json!({"w": 0}))).is_err());
        assert!(objeto(&opcoes(json!({"tamanho": 3})))
            .unwrap_err()
            .contains("tamanho"));
        assert!(objeto(&opcoes(json!({"imagem": "../fora.png"}))).is_err());
        assert_eq!(objeto(&opcoes(json!({}))).unwrap()["nome"], "criado");
    }

    #[test]
    fn modelo_com_filhos_nasce_inteiro_e_no_lugar() {
        let mut c = Cena::nova();
        let l = vec![
            json!({"id": 7, "nome": "arvore", "Transform": {"x": 100, "y": 50}}),
            json!({"id": 8, "nome": "copa", "Transform": {"x": 100, "y": 20}, "Pai": {"id": 7, "dx": 0, "dy": -30}}),
        ];
        let ids = criar(&mut c, &l, 300.0, 80.0).unwrap();
        assert_eq!(ids.len(), 2);
        assert_eq!(c.numero(ids[1], "Transform", "y"), Some(50.0));
        assert_eq!(crate::parentes::pai(&c, ids[1]), Some(ids[0]));
        let outra = criar(&mut c, &l, 0.0, 0.0).unwrap();
        assert_eq!(crate::parentes::pai(&c, outra[1]), Some(outra[0]));
        assert!(criar(&mut c, &[], 0.0, 0.0).is_err());
    }

    #[test]
    fn acha_os_arquivos_que_o_script_cita() {
        let t = "e:criar{imagem = \"sprites/a.png\"}\nx('sprites/b.png', \"nada\")\n--[==[VEYRA {\"c.png\"}";
        assert_eq!(citados(t, ".png"), ["sprites/a.png", "sprites/b.png"]);
    }
}
