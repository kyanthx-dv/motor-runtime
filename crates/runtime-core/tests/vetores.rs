//! Executor dos vetores dourados (`contracts/vetores/*.json`), gerados pelo motor JS legado.
//! Compara código de erro, retorno e estado observável de cada passo; nunca mensagens de texto.

use runtime_core::{serializador, Cena, Erro};
use serde_json::{Map, Value};
use std::fs;
use std::path::PathBuf;

/// Tolerância para números de ponto flutuante (seno/cosseno da hierarquia diferem nos últimos bits entre motores).
const TOLERANCIA: f64 = 1e-9;

fn quase(x: f64, y: f64) -> bool {
    x == y || (x - y).abs() <= TOLERANCIA * (1.0 + x.abs().max(y.abs()).min(1.0))
}

/// Igualdade de JSON onde `1` e `1.0` são o mesmo número (como no JS), números têm tolerância e a ordem das chaves não conta.
fn igual(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(a), Some(b)) => quase(a, b),
            _ => x == y,
        },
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

fn num(p: &Value, chave: &str, padrao: f64) -> f64 {
    p.get(chave).and_then(Value::as_f64).unwrap_or(padrao)
}

fn tela_de(p: &Value) -> (f64, f64) {
    let t = p.get("tela");
    let g = |k: &str, d: f64| {
        t.and_then(|t| t.get(k))
            .and_then(Value::as_f64)
            .unwrap_or(d)
    };
    (g("largura", 800.0), g("altura", 450.0))
}

fn ponto(p: &Value, chave: &str) -> (f64, f64) {
    let q = p.get(chave);
    let g = |k: &str| {
        q.and_then(|q| q.get(k))
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN)
    };
    (g("x"), g("y"))
}

fn pt_json(x: f64, y: f64) -> Value {
    let mut m = Map::new();
    m.insert("x".to_string(), Value::from(x));
    m.insert("y".to_string(), Value::from(y));
    Value::Object(m)
}

fn raio_de(opc: Option<&Value>) -> f64 {
    opc.and_then(|o| o.get("raio"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

fn ok_ou_nulo<T>(r: Result<T, Erro>, f: impl FnOnce(T) -> Value) -> Result<Value, Erro> {
    r.map(f)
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
        "hierarquia" => {
            c.hierarquia();
            Ok(Value::Null)
        }
        "var_declarar" => c.var_declarar(texto_de(p, "nome"), p.get("valor").unwrap_or(&nulo)),
        "var_ler" => c.var_ler(texto_de(p, "nome")),
        "var_definir" => c.var_definir(texto_de(p, "nome"), p.get("valor").unwrap_or(&nulo)),
        "var_somar" => c.var_somar(texto_de(p, "nome"), num(p, "n", 1.0)),
        "var_remover" => ok_ou_nulo(c.var_remover(texto_de(p, "nome")), |_| Value::Null),
        "var_todas" => Ok(c.var_todas()),
        "var_tipo" => Ok(c
            .var_tipo(texto_de(p, "nome"))
            .map_or(Value::Null, Value::from)),
        "var_existe" => Ok(Value::from(c.var_existe(texto_de(p, "nome")))),
        "lista_garantir" => ok_ou_nulo(c.lista_garantir(texto_de(p, "nome")), Value::Array),
        "lista_nomes" => Ok(Value::Array(
            c.lista_nomes().into_iter().map(Value::from).collect(),
        )),
        "lista_tamanho" => Ok(Value::from(c.lista_tamanho(texto_de(p, "nome")))),
        "lista_item" => Ok(c
            .lista_item(texto_de(p, "nome"), num(p, "i", f64::NAN))
            .unwrap_or(Value::Null)),
        "lista_todos" => Ok(Value::Array(c.lista_todos(texto_de(p, "nome")))),
        "lista_contem" => Ok(Value::from(
            c.lista_contem(texto_de(p, "nome"), p.get("valor").unwrap_or(&nulo)),
        )),
        "lista_adicionar" => ok_ou_nulo(
            c.lista_adicionar(texto_de(p, "nome"), p.get("valor").unwrap_or(&nulo)),
            Value::from,
        ),
        "lista_definir" => ok_ou_nulo(
            c.lista_definir(
                texto_de(p, "nome"),
                num(p, "i", f64::NAN),
                p.get("valor").unwrap_or(&nulo),
            ),
            |_| Value::Null,
        ),
        "lista_remover" => c.lista_remover(texto_de(p, "nome"), num(p, "i", f64::NAN)),
        "lista_limpar" => {
            c.lista_limpar(texto_de(p, "nome"));
            Ok(Value::Null)
        }
        "ler_estado" => Ok(c.estado.clone()),
        "animacao" => {
            c.animacao(num(p, "dt", 0.0));
            Ok(Value::Null)
        }
        "camera" => {
            c.camera(num(p, "dt", 0.0), tela_de(p));
            Ok(Value::Null)
        }
        "tiles" => {
            c.tiles();
            Ok(Value::Null)
        }
        "tile_em" => Ok(Value::from(c.tile_em(
            numero_de(p, "id"),
            num(p, "x", 0.0),
            num(p, "y", 0.0),
        ))),
        "tile_definir" => ok_ou_nulo(
            c.tile_definir(
                numero_de(p, "id"),
                num(p, "x", 0.0),
                num(p, "y", 0.0),
                num(p, "k", f64::NAN),
            ),
            Value::from,
        ),
        "tile_mascara" => Ok(Value::from(c.tile_mascara(
            numero_de(p, "id"),
            num(p, "c", 0.0) as i64,
            num(p, "r", 0.0) as i64,
        ) as f64)),
        "caminho_achar" => {
            let opc = p.get("opcoes");
            Ok(
                match c.caminho_achar(
                    ponto(p, "de"),
                    ponto(p, "para"),
                    raio_de(opc),
                    opc.and_then(|o| o.get("mapa")).and_then(Value::as_u64),
                ) {
                    Some(r) => Value::Array(r.into_iter().map(|(x, y)| pt_json(x, y)).collect()),
                    None => Value::Null,
                },
            )
        }
        "caminho_ir" => {
            let opc = p.get("opcoes");
            Ok(Value::from(c.caminho_ir(
                numero_de(p, "id"),
                num(p, "x", 0.0),
                num(p, "y", 0.0),
                p.get("vel").and_then(Value::as_f64),
                raio_de(opc),
                opc.and_then(|o| o.get("mapa")).and_then(Value::as_u64),
            )))
        }
        "caminho_parar" => {
            c.caminho_parar(numero_de(p, "id"));
            Ok(Value::Null)
        }
        "caminho" => {
            c.caminho(num(p, "dt", 0.0));
            Ok(Value::Null)
        }
        "fisica" => {
            c.fisica(num(p, "dt", 0.0));
            Ok(Value::Null)
        }
        "depois" => {
            c.depois(num(p, "seg", f64::NAN), numero_de(p, "token"))?;
            Ok(Value::Null)
        }
        "tween" => {
            c.tween(
                numero_de(p, "id"),
                texto_de(p, "comp"),
                texto_de(p, "campo"),
                num(p, "valor", f64::NAN),
                num(p, "dur", f64::NAN),
                p.get("curva").and_then(Value::as_str).unwrap_or(""),
                p.get("fim").and_then(Value::as_u64),
            )?;
            Ok(Value::Null)
        }
        "eixos" => {
            c.entrada = (num(p, "x", 0.0), num(p, "y", 0.0));
            Ok(Value::Null)
        }
        "passo" => {
            c.passo(num(p, "dt", f64::NAN), (800.0, 450.0))?;
            Ok(Value::Null)
        }
        "passos_tempo" => {
            let mut m = Map::new();
            m.insert("passos".to_string(), Value::from(c.passos));
            m.insert("tempo".to_string(), Value::from(c.tempo));
            Ok(Value::Object(m))
        }
        "pos" => {
            let id = numero_de(p, "id");
            c.definir_numero(id, "Transform", "x", num(p, "x", 0.0));
            c.definir_numero(id, "Transform", "y", num(p, "y", 0.0));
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
        arquivos.len() >= 71,
        "esperava ao menos 71 vetores, achei {}",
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
            let eventos_obtidos = Value::Array(
                cena.eventos_pendentes()
                    .into_iter()
                    .map(|(n, d)| Value::Array(vec![Value::from(n), d]))
                    .collect(),
            );
            let eventos_esperados = espera
                .get("eventos")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new()));
            if !igual(&eventos_obtidos, &eventos_esperados) {
                falhas.push(format!(
                    "{nome} #{i} ({op}): eventos {eventos_obtidos:?} != esperados {eventos_esperados:?}"
                ));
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
