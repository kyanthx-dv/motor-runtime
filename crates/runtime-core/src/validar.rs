//! Validação de entidade na criação. Porta o subconjunto coberto pelo contrato v1
//! (Transform, Velocity, Attr, Etiquetas, Pai, Modelo), na MESMA ordem do JS.
//! Os demais componentes (Tiles, Corpo, Body, Junta, Campo, Lista, Barra, Alternar, Controller, Animacao)
//! ainda não são validados aqui: veja "Fora do escopo v1" em contracts/CONTRATO.md.

use crate::erro::{Codigo, Erro};
use crate::hash::Construtor;
use indexmap::IndexMap;
use serde_json::Value;

/// "Verdadeiro" no sentido do JavaScript (o JS testa `if (e.Transform)`).
pub(crate) fn verdadeiro(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `Number.isInteger` do JS: número finito sem parte fracionária (`5.0` conta como inteiro).
pub(crate) fn inteiro(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite() && x.fract() == 0.0),
        _ => None,
    }
}

fn campo<'a>(v: &'a Value, chave: &str) -> Option<&'a Value> {
    v.as_object().and_then(|m| m.get(chave))
}

fn numero(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Number(_)))
}

/// Tamanho em unidades UTF-16, como `String.length` do JS.
pub(crate) fn tamanho16(s: &str) -> usize {
    s.encode_utf16().count()
}

pub(crate) fn nome_simples(s: &str) -> bool {
    let mut cs = s.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn validar(
    id: u64,
    nome: &str,
    comp: &IndexMap<String, Value, Construtor>,
) -> Result<(), Erro> {
    let n = if nome.is_empty() {
        id.to_string()
    } else {
        nome.to_string()
    };
    let e = |codigo: Codigo, msg: &str| Erro::novo(codigo, format!("entidade \"{n}\": {msg}"));

    if let Some(t) = comp.get("Transform").filter(|v| verdadeiro(v)) {
        if !numero(campo(t, "x")) {
            return Err(e(
                Codigo::TransformInvalido,
                "Transform.x precisa ser um número válido",
            ));
        }
        if !numero(campo(t, "y")) {
            return Err(e(
                Codigo::TransformInvalido,
                "Transform.y precisa ser um número válido",
            ));
        }
        if let Some(esc) = campo(t, "escala") {
            if !esc.as_f64().is_some_and(|x| x > 0.0 && x <= 100.0) {
                return Err(e(
                    Codigo::TransformInvalido,
                    "Transform.escala precisa ser número maior que 0 (até 100)",
                ));
            }
        }
    }

    if let Some(v) = comp.get("Velocity").filter(|v| verdadeiro(v)) {
        for k in ["vx", "vy"] {
            if !numero(campo(v, k)) {
                return Err(e(
                    Codigo::VelocityInvalido,
                    &format!("Velocity.{k} precisa ser um número válido"),
                ));
            }
        }
    }

    if let Some(Value::Object(anim)) = comp
        .get("Animacao")
        .filter(|v| verdadeiro(v))
        .and_then(|a| campo(a, "animacoes"))
    {
        for (nome_anim, d) in anim {
            let quadros_ok = campo(d, "quadros")
                .and_then(inteiro)
                .is_some_and(|q| q >= 1.0);
            if !quadros_ok {
                return Err(e(
                    Codigo::AnimacaoQuadrosInvalido,
                    &format!("Animacao \"{nome_anim}\": quadros precisa ser inteiro >= 1"),
                ));
            }
            if let Some(f) = campo(d, "fps") {
                let fps_ok = f.as_f64().is_some_and(|x| x.is_finite() && x > 0.0);
                if !fps_ok {
                    return Err(e(
                        Codigo::AnimacaoFpsInvalido,
                        &format!("Animacao \"{nome_anim}\": fps precisa ser maior que 0"),
                    ));
                }
            }
        }
    }

    // O motor JS legado usava `Sprite` como componente aberto com outras formas.
    // Para preservar os vetores antigos, só aplicamos a validação v1 quando há
    // um descritor de arquivo; o player de pacote valida Sprite estritamente.
    if let Some(Value::Object(m)) = comp.get("Sprite") {
        if m.contains_key("arquivo") {
            let Some(arquivo) = m.get("arquivo").and_then(Value::as_str) else {
                return Err(e(
                    Codigo::SpriteInvalido,
                    "Sprite.arquivo precisa ser texto",
                ));
            };
            crate::sprite::validar_caminho(arquivo).map_err(|d| e(Codigo::SpriteInvalido, &d))?;
            if let Some(o) = m.get("origem") {
                let Some(o) = o.as_object() else {
                    return Err(e(
                        Codigo::SpriteInvalido,
                        "Sprite.origem precisa ser um objeto",
                    ));
                };
                for k in ["x", "y"] {
                    if !o
                        .get(k)
                        .and_then(Value::as_f64)
                        .is_some_and(|v| (0.0..=1.0).contains(&v))
                    {
                        return Err(e(
                            Codigo::SpriteInvalido,
                            &format!("Sprite.origem.{k} precisa estar entre 0 e 1"),
                        ));
                    }
                }
            }
            for k in ["flip_x", "flip_y"] {
                if m.get(k).is_some_and(|v| !v.is_boolean()) {
                    return Err(e(
                        Codigo::SpriteInvalido,
                        &format!("Sprite.{k} precisa ser verdadeiro/falso"),
                    ));
                }
            }
            if let Some(q) = m.get("quadro") {
                let lado_ok = |k: &str| {
                    q.get(k)
                        .and_then(Value::as_u64)
                        .is_some_and(|v| (1..=4096).contains(&v))
                };
                if !q.is_object() || !lado_ok("w") || !lado_ok("h") {
                    return Err(e(
                        Codigo::SpriteInvalido,
                        "Sprite.quadro precisa ser {w, h} com inteiros de 1 a 4096",
                    ));
                }
            }
        }
    }

    if let Some(a) = comp.get("Attr") {
        let Value::Object(m) = a else {
            return Err(e(Codigo::AttrInvalido, "Attr precisa ser um objeto"));
        };
        if m.len() > 50 {
            return Err(e(Codigo::AttrInvalido, "Attr aceita até 50 atributos"));
        }
        for (k, v) in m.iter() {
            if !nome_simples(k) {
                return Err(e(Codigo::AttrInvalido, "nome de atributo inválido"));
            }
            let ok = match v {
                Value::Number(_) | Value::Bool(_) => true,
                Value::String(s) => tamanho16(s) <= 200,
                _ => false,
            };
            if !ok {
                return Err(e(
                    Codigo::AttrInvalido,
                    "valor de Attr precisa ser número, texto (até 200) ou verdadeiro/falso",
                ));
            }
        }
    }

    if let Some(t) = comp.get("Etiquetas") {
        let ok = t.as_array().is_some_and(|l| {
            l.len() <= 20
                && l.iter()
                    .all(|x| x.as_str().is_some_and(|s| (1..=30).contains(&tamanho16(s))))
        });
        if !ok {
            return Err(e(
                Codigo::EtiquetasInvalido,
                "Etiquetas precisa ser uma lista de até 20 textos (1 a 30 letras)",
            ));
        }
    }

    if let Some(p) = comp.get("Pai") {
        let Value::Object(m) = p else {
            return Err(e(Codigo::PaiInvalido, "Pai precisa ser um objeto"));
        };
        let valido = m
            .get("id")
            .and_then(inteiro)
            .is_some_and(|x| x >= 0.0 && x != id as f64);
        if !valido {
            return Err(e(
                Codigo::PaiInvalido,
                "Pai.id precisa ser inteiro >= 0 de OUTRA entidade",
            ));
        }
        if m.get("girar").is_some_and(|g| !g.is_boolean()) {
            return Err(e(
                Codigo::PaiInvalido,
                "Pai.girar precisa ser verdadeiro/falso",
            ));
        }
        for k in ["dx", "dy", "rot"] {
            if m.get(k).is_some_and(|v| !v.is_number()) {
                return Err(e(
                    Codigo::PaiInvalido,
                    &format!("Pai.{k} precisa ser número"),
                ));
            }
        }
    }

    // O JS aceita qualquer objeto ou lista (typeof 'object') e recusa nulo e primitivos.
    if comp
        .get("Modelo")
        .is_some_and(|m| !matches!(m, Value::Object(_) | Value::Array(_)))
    {
        return Err(e(Codigo::ModeloInvalido, "Modelo precisa ser um objeto"));
    }

    Ok(())
}
