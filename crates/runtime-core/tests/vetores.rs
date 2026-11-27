//! Executor dos vetores dourados (`contracts/vetores/*.json`), gerados pelo motor JS legado.
//! Compara código de erro, retorno e estado observável de cada passo; nunca mensagens de texto.

use runtime_core::{serializador, Cena, Erro};
use serde_json::{Map, Value};
use std::fs;
use std::path::PathBuf;

/// Igualdade de JSON onde `1` e `1.0` são o mesmo número (como no JS) e a ordem das chaves não conta.
fn igual(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| igual(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k.as_str()).is_some_and(|w| igual(v, w)))
        }
        _ => a == b,
    }
}

fn ids_json(v: Vec<u64>) -> Value {
    Value::Array(v.into_iter().map(Value::from).collect())
}

fn estado_de(c: &Cena) -> Value {
    let mut m = Map::new();
    m.insert("proximo_id".to_string(), Value::from(c.proximo_id()));
    m.insert("ids".to_string(), ids_json(c.ids()));
    m.insert("remover".to_string(), ids_json(c.remover_ids()));
    m.insert("jogando".to_string(), Value::from(c.jogando));
    Value::Object(m)
}

fn entidade_json(c: &Cena, id: u64) -> Value {
    c.get(id).map(|e| e.para_json()).unwrap_or(Value::Null)
}

fn numero_de(p: &Value, chave: &str) -> u64 {
    p.get(chave)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("passo sem {chave}"))
}

fn texto_de<'a>(p: &'a Value, chave: &str) -> &'a str {
    p.get(chave)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("passo sem {chave}"))
}

fn passo(c: &mut Cena, p: &Value) -> Result<Value, Erro> {
    let nulo = Value::Null;
    match texto_de(p, "op") {
        "create" => {
            let id = c.create(p.get("dados").unwrap_or(&nulo))?;
            Ok(entidade_json(c, id))
        }
        "get" => Ok(entidade_json(c, numero_de(p, "id"))),
        "find" => Ok(c
            .find(texto_de(p, "nome"))
            .map(|e| e.para_json())
            .unwrap_or(Value::Null)),
        "find_all" => Ok(ids_json(c.find_all(texto_de(p, "nome")))),
        "query" => {
            let comp: Vec<&str> = p
                .get("comp")
                .and_then(Value::as_array)
                .expect("passo sem comp")
                .iter()
                .map(|x| x.as_str().expect("comp precisa ser texto"))
                .collect();
            Ok(ids_json(c.query(&comp)))
        }
        "destroy" => {
            c.destroy(numero_de(p, "id"));
            Ok(Value::Null)
        }
        "flush" => {
            c.flush();
            Ok(Value::Null)
        }
        "clonar" => {
            let ajustes = p
                .get("ajustes")
                .cloned()
                .unwrap_or_else(|| Value::Object(Map::new()));
            let id = c.clonar(numero_de(p, "origem"), &ajustes)?;
            Ok(entidade_json(c, id))
        }
        "clear" => {
            c.clear();
            Ok(Value::Null)
        }
        "jogar" => {
            c.jogando = p.get("valor").and_then(Value::as_bool).unwrap_or(false);
            Ok(Value::Null)
        }
        "estado" => {
            c.estado = p.get("valor").cloned().unwrap_or(Value::Null);
            Ok(Value::Null)
        }
        "serializar" => Ok(serializador::para_json(c)),
        "carregar" => {
            serializador::de_json(c, p.get("dados").unwrap_or(&nulo))?;
            Ok(Value::Null)
        }
        outra => panic!("op desconhecida: {outra}"),
    }
}

#[test]
fn vetores_dourados() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/vetores");
    let mut arquivos: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("pasta de vetores")
        .map(|e| e.expect("entrada da pasta").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    arquivos.sort();
    assert!(
        arquivos.len() >= 33,
        "esperava ao menos 33 vetores, achei {}",
        arquivos.len()
    );

    let nulo = Value::Null;
    let mut falhas: Vec<String> = Vec::new();
    let mut total = 0;
    for arq in &arquivos {
        let texto = fs::read_to_string(arq).expect("ler vetor");
        let v: Value = serde_json::from_str(&texto).expect("JSON do vetor");
        let nome = texto_de(&v, "nome").to_string();
        let mut cena = Cena::nova();
        let passos = v
            .get("passos")
            .and_then(Value::as_array)
            .expect("vetor sem passos");
        for (i, p) in passos.iter().enumerate() {
            total += 1;
            let espera = p.get("espera").expect("passo sem espera");
            let op = texto_de(p, "op");
            match (
                espera.get("erro").and_then(Value::as_str),
                passo(&mut cena, p),
            ) {
                (Some(cod), Err(e)) if e.codigo.como_str() == cod => {}
                (Some(cod), Err(e)) => falhas.push(format!(
                    "{nome} #{i} ({op}): esperava erro {cod}, veio {}",
                    e.codigo.como_str()
                )),
                (Some(cod), Ok(_)) => falhas.push(format!(
                    "{nome} #{i} ({op}): esperava erro {cod}, mas deu certo"
                )),
                (None, Err(e)) => falhas.push(format!("{nome} #{i} ({op}): erro inesperado: {e}")),
                (None, Ok(valor)) => {
                    let esperado = espera.get("ok").unwrap_or(&nulo);
                    if !igual(&valor, esperado) {
                        falhas.push(format!(
                            "{nome} #{i} ({op}): retorno {valor:?} != esperado {esperado:?}"
                        ));
                    }
                }
            }
            let obtido = estado_de(&cena);
            let esperado = espera.get("estado").expect("passo sem estado");
            if !igual(&obtido, esperado) {
                falhas.push(format!(
                    "{nome} #{i} ({op}): estado {obtido:?} != esperado {esperado:?}"
                ));
            }
        }
    }
    assert!(
        falhas.is_empty(),
        "{} divergência(s) em {total} passos:\n{}",
        falhas.len(),
        falhas.join("\n")
    );
}
