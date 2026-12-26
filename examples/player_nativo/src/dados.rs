//! Listas e tabelas do jogo (`estado.dados`): dados estruturados que não cabem numa variável (placar, ondas de
//! inimigos, loja, histórico). Ficam em `estado.dados` (fora de `estado.vars`, que continua só com número, texto e
//! booleano), então o núcleo não muda. Sem SDL.
//!
//! ```json
//! "dados": {"placar": [], "ondas": [{"inimigo": "slime", "qtd": 3}], "loja": {"pocao": 5, "chave": 20}},
//! "persistir_dados": ["placar"]
//! ```
//! - Cada entrada é uma **lista** (`[]`) ou uma **tabela** (`{}`), com número, texto, booleano, listas e tabelas dentro.
//! - Regras: `{"dados": {"nome": "placar", "empurrar": 120}}` (fim da lista), `"remover": 0` (por posição),
//!   `"limpar": true`, `"definir": {"indice": 1, "valor": 5}` (lista) ou `{"chave": "pocao", "valor": 7}` (tabela),
//!   `"apagar": "pocao"` (tabela) e `"somar": {"chave": "kills", "valor": 1}` (tabela, número).
//! - Se existir a variável numérica `<nome>_tamanho` em `estado.vars`, o jogo a mantém com o tamanho da lista/tabela
//!   (serve em `se` e em `{texto}` da interface).
//! - Scripts leem `dados.placar[0]`, `dados.loja.pocao` e escrevem com `e.dados_empurrar("placar", 10)`,
//!   `e.dados_remover`, `e.dados_limpar`, `e.dados_definir`, `e.dados_apagar`, `e.dados_somar`.
//! - `persistir_dados: ["placar"]` grava essas entradas no save, junto das variáveis de `persistir`.
//! - Limites: 64 KB no total, 6 níveis, 4096 itens por lista, 1024 chaves por tabela, texto de até 256 letras.
use runtime_core::Cena;
use serde_json::{Map, Value};

pub const MAX_BYTES: usize = 64 * 1024;
const MAX_PROF: usize = 6;
const MAX_LISTA: usize = 4096;
const MAX_CHAVES: usize = 1024;
const MAX_TEXTO: usize = 256;

/// Uma mudança pedida (por regra ou script).
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Empurrar(Value),
    Remover(usize),
    Limpar,
    DefinirIndice(usize, Value),
    DefinirChave(String, Value),
    Apagar(String),
    Somar(String, f64),
}

/// Confere um valor: sem `null`, números finitos, limites de tamanho e profundidade.
pub fn validar(v: &Value, onde: &str) -> Result<(), String> {
    fn rec(v: &Value, prof: usize, onde: &str) -> Result<(), String> {
        if prof > MAX_PROF {
            return Err(format!("{onde}: mais de {MAX_PROF} níveis de profundidade"));
        }
        match v {
            Value::Bool(_) => Ok(()),
            Value::Number(n) if n.as_f64().is_some_and(f64::is_finite) => Ok(()),
            Value::String(s) if s.chars().count() <= MAX_TEXTO => Ok(()),
            Value::String(_) => Err(format!("{onde}: texto com mais de {MAX_TEXTO} letras")),
            Value::Array(_) | Value::Object(_) if prof >= MAX_PROF => {
                Err(format!("{onde}: mais de {MAX_PROF} níveis de profundidade"))
            }
            Value::Array(l) if l.len() <= MAX_LISTA => {
                l.iter().try_for_each(|x| rec(x, prof + 1, onde))
            }
            Value::Array(_) => Err(format!("{onde}: lista com mais de {MAX_LISTA} itens")),
            Value::Object(m) if m.len() <= MAX_CHAVES => m.iter().try_for_each(|(k, x)| {
                if !chave_ok(k) {
                    return Err(format!(
                        "{onde}: chave \"{k}\" precisa ter de 1 a 40 letras"
                    ));
                }
                rec(x, prof + 1, onde)
            }),
            Value::Object(_) => Err(format!("{onde}: tabela com mais de {MAX_CHAVES} chaves")),
            _ => Err(format!(
                "{onde}: só vale número, texto, booleano, lista e tabela"
            )),
        }
    }
    rec(v, 0, onde)
}

/// Lê e confere `estado.dados` (cada entrada é lista ou tabela) e `persistir_dados`.
pub fn ler(estado: &Value) -> Result<(), String> {
    let Some(d) = estado.get("dados") else {
        if estado.get("persistir_dados").is_some() {
            return Err("estado.persistir_dados precisa de estado.dados".into());
        }
        return Ok(());
    };
    let o = d.as_object().ok_or("estado.dados precisa ser um objeto")?;
    for (n, v) in o {
        let onde = format!("estado.dados.{n}");
        if !nome_valido(n) {
            return Err(format!(
                "{onde}: o nome usa só letras minúsculas sem acento, números e _ (até 30)"
            ));
        }
        if !v.is_array() && !v.is_object() {
            return Err(format!(
                "{onde}: precisa ser uma lista [] ou uma tabela {{}}"
            ));
        }
        validar(v, &onde)?;
    }
    if serde_json::to_string(d).map_or(true, |s| s.len() > MAX_BYTES) {
        return Err(format!("estado.dados: passou de {} KB", MAX_BYTES / 1024));
    }
    for (i, n) in nomes_persistidos(estado).iter().enumerate() {
        if !o.contains_key(n) {
            return Err(format!(
                "estado.persistir_dados[{i}]: \"{n}\" não existe em estado.dados"
            ));
        }
    }
    Ok(())
}

fn chave_ok(k: &str) -> bool {
    !k.is_empty() && k.chars().count() <= 40
}

pub fn nome_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 30
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub fn nomes(estado: &Value) -> Vec<String> {
    estado
        .get("dados")
        .and_then(Value::as_object)
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

/// Bytes do JSON das entradas persistidas (o save inteiro precisa caber no limite do save).
pub fn bytes_persistidos(estado: &Value) -> usize {
    nomes_persistidos(estado)
        .iter()
        .filter_map(|n| estado.get("dados").and_then(|d| d.get(n)))
        .map(|v| serde_json::to_string(v).map_or(0, |s| s.len()))
        .sum()
}

pub fn nomes_persistidos(estado: &Value) -> Vec<String> {
    estado
        .get("persistir_dados")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn tamanho(v: &Value) -> usize {
    match v {
        Value::Array(l) => l.len(),
        Value::Object(m) => m.len(),
        _ => 0,
    }
}

/// Aplica uma mudança em `estado.dados.<nome>`. Erro (e nada muda) se o tipo não combina, o índice não existe ou
/// passaria dos limites.
pub fn aplicar(cena: &mut Cena, nome: &str, op: &Op) -> Result<(), String> {
    let nada = Value::Null;
    let (dados, n) = calcular(cena.estado.get("dados").unwrap_or(&nada), nome, op)?;
    cena.estado["dados"] = dados;
    atualizar_tamanho(cena, nome, n);
    Ok(())
}

/// `dados` depois da operação e o novo tamanho de `nome`, sem mexer na cena.
pub fn calcular(todos: &Value, nome: &str, op: &Op) -> Result<(Value, usize), String> {
    let atual = todos
        .get(nome)
        .cloned()
        .ok_or_else(|| format!("dados: não existe \"{nome}\" em estado.dados"))?;
    let mut novo = atual.clone();
    match (&mut novo, op) {
        (Value::Array(l), Op::Empurrar(v)) => {
            validar(v, nome)?;
            l.push(v.clone());
        }
        (Value::Array(l), Op::Remover(i)) if *i < l.len() => {
            l.remove(*i);
        }
        (Value::Array(l), Op::Limpar) => l.clear(),
        (Value::Array(l), Op::DefinirIndice(i, v)) if *i < l.len() => {
            validar(v, nome)?;
            l[*i] = v.clone();
        }
        (Value::Object(m), Op::Limpar) => m.clear(),
        (Value::Object(m), Op::DefinirChave(k, v)) => {
            if !chave_ok(k) {
                return Err(format!(
                    "dados.{nome}: a chave precisa ter de 1 a 40 letras"
                ));
            }
            validar(v, nome)?;
            m.insert(k.clone(), v.clone());
        }
        (Value::Object(m), Op::Apagar(k)) => {
            // Reconstrói para manter a ordem das outras chaves.
            let resto: Map<String, Value> = m
                .iter()
                .filter(|(c, _)| *c != k)
                .map(|(c, v)| (c.clone(), v.clone()))
                .collect();
            *m = resto;
        }
        (Value::Object(m), Op::Somar(k, n)) => {
            let base = match m.get(k) {
                None => 0.0,
                Some(v) => v
                    .as_f64()
                    .ok_or_else(|| format!("dados.{nome}: \"{k}\" não é número"))?,
            };
            if !chave_ok(k) {
                return Err(format!(
                    "dados.{nome}: a chave precisa ter de 1 a 40 letras"
                ));
            }
            let r = base + n;
            // Inteiro continua inteiro (o script usa como posição de lista sem virar decimal).
            let inteiro = base.fract() == 0.0 && n.fract() == 0.0 && r.abs() < 9.0e15;
            let novo = if inteiro {
                Value::from(r as i64)
            } else {
                serde_json::Number::from_f64(r)
                    .map(Value::Number)
                    .ok_or_else(|| format!("dados.{nome}: a soma deu um número inválido"))?
            };
            m.insert(k.clone(), novo);
        }
        (Value::Array(l), Op::Remover(i) | Op::DefinirIndice(i, _)) => {
            return Err(format!(
                "dados.{nome}: a posição {i} não existe (a lista tem {} itens)",
                l.len()
            ))
        }
        (Value::Array(_), _) => {
            return Err(format!(
                "dados.{nome}: é uma lista; essa operação é de tabela"
            ))
        }
        (_, _) => {
            return Err(format!(
                "dados.{nome}: é uma tabela; essa operação é de lista"
            ))
        }
    }
    validar(&novo, &format!("dados.{nome}"))?;
    let n = tamanho(&novo);
    let mut dados = todos.clone();
    dados[nome] = novo;
    let bytes = |v: &Value| serde_json::to_string(v).map_or(usize::MAX, |s| s.len());
    // Passar do limite só barra quem faz crescer: encolher sempre vale (assim dá para sair de um excesso).
    let antes = bytes(todos);
    if bytes(&dados) > MAX_BYTES && bytes(&dados) > antes {
        return Err(format!("dados: passaria de {} KB", MAX_BYTES / 1024));
    }
    Ok((dados, n))
}

/// Mantém `<nome>_tamanho` (se a cena tem essa variável numérica).
pub fn atualizar_tamanho(cena: &mut Cena, nome: &str, n: usize) {
    let var = format!("{nome}_tamanho");
    if cena.var_tipo(&var) == Some("numero") {
        let _ = cena.var_definir(&var, &Value::from(n as f64));
    }
}

/// Depois de carregar a cena (ou restaurar um save): põe todos os `<nome>_tamanho`.
pub fn sincronizar_tamanhos(cena: &mut Cena) {
    let itens: Vec<(String, usize)> = cena
        .estado
        .get("dados")
        .and_then(Value::as_object)
        .map(|o| o.iter().map(|(k, v)| (k.clone(), tamanho(v))).collect())
        .unwrap_or_default();
    for (n, t) in itens {
        atualizar_tamanho(cena, &n, t);
    }
}

/// Lê a ação `dados` de uma regra (`corpo` = o objeto da ação). `existentes` = nomes de `estado.dados`.
pub fn ler_acao(corpo: &Value, onde: &str, existentes: &[String]) -> Result<(String, Op), String> {
    let o = corpo
        .as_object()
        .ok_or_else(|| format!("{onde}: dados precisa ser um objeto"))?;
    let nome = o
        .get("nome")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{onde}: dados precisa de `nome`"))?;
    if !existentes.iter().any(|n| n == nome) {
        return Err(format!("{onde}: não existe \"{nome}\" em estado.dados"));
    }
    let ops: Vec<(&String, &Value)> = o.iter().filter(|(k, _)| *k != "nome").collect();
    let [(k, v)] = ops[..] else {
        return Err(format!(
            "{onde}: dados tem `nome` e uma operação (empurrar, remover, limpar, definir, apagar, somar)"
        ));
    };
    let indice = |v: &Value| {
        v.as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| format!("{onde}: a posição é um inteiro >= 0"))
    };
    let op = match k.as_str() {
        "empurrar" => {
            validar(v, onde)?;
            Op::Empurrar(v.clone())
        }
        "remover" => Op::Remover(indice(v)?),
        "limpar" if v == &Value::Bool(true) => Op::Limpar,
        "limpar" => return Err(format!("{onde}: limpar precisa ser true")),
        "apagar" => Op::Apagar(
            v.as_str()
                .ok_or_else(|| format!("{onde}: apagar é o nome de uma chave"))?
                .to_string(),
        ),
        "definir" | "somar" => {
            let m = v.as_object().ok_or_else(|| {
                format!("{onde}: {k} precisa de um objeto com `valor` e `indice` ou `chave`")
            })?;
            let val = m
                .get("valor")
                .ok_or_else(|| format!("{onde}: {k} precisa de `valor`"))?;
            match (k.as_str(), m.get("indice"), m.get("chave")) {
                ("definir", Some(i), None) => {
                    validar(val, onde)?;
                    Op::DefinirIndice(indice(i)?, val.clone())
                }
                ("definir", None, Some(c)) => {
                    validar(val, onde)?;
                    Op::DefinirChave(chave(c, onde)?, val.clone())
                }
                ("somar", None, Some(c)) => Op::Somar(
                    chave(c, onde)?,
                    val.as_f64()
                        .filter(|n| n.is_finite())
                        .ok_or_else(|| format!("{onde}: somar precisa de `valor` numérico"))?,
                ),
                _ => {
                    return Err(format!(
                    "{onde}: {k} usa `indice` (lista, só definir) ou `chave` (tabela), um dos dois"
                ))
                }
            }
        }
        outro => {
            return Err(format!(
                "{onde}: operação de dados desconhecida \"{outro}\""
            ))
        }
    };
    Ok((nome.to_string(), op))
}

fn chave(v: &Value, onde: &str) -> Result<String, String> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.chars().count() <= 40)
        .map(String::from)
        .ok_or_else(|| format!("{onde}: `chave` é um texto de 1 a 40 letras"))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn cena() -> Cena {
        let mut c = Cena::nova();
        c.estado = json!({
            "vars": {"placar_tamanho": 0, "texto": "x"},
            "dados": {"placar": [], "loja": {"pocao": 5}},
            "persistir_dados": ["placar"]
        });
        c
    }

    #[test]
    fn lista_empurra_remove_define_e_mantem_o_tamanho() {
        let mut c = cena();
        for n in [10, 20, 30] {
            aplicar(&mut c, "placar", &Op::Empurrar(json!(n))).unwrap();
        }
        assert_eq!(c.var_ler("placar_tamanho").unwrap().as_f64(), Some(3.0));
        aplicar(&mut c, "placar", &Op::Remover(0)).unwrap();
        aplicar(&mut c, "placar", &Op::DefinirIndice(1, json!("x"))).unwrap();
        assert_eq!(c.estado["dados"]["placar"], json!([20, "x"]));
        aplicar(&mut c, "placar", &Op::Limpar).unwrap();
        assert_eq!(c.var_ler("placar_tamanho").unwrap().as_f64(), Some(0.0));
    }

    #[test]
    fn tabela_define_soma_e_apaga_mantendo_a_ordem() {
        let mut c = cena();
        aplicar(&mut c, "loja", &Op::DefinirChave("chave".into(), json!(20))).unwrap();
        aplicar(&mut c, "loja", &Op::Somar("pocao".into(), 2.0)).unwrap();
        aplicar(&mut c, "loja", &Op::Somar("novo".into(), 1.0)).unwrap();
        assert_eq!(c.estado["dados"]["loja"]["pocao"].as_f64(), Some(7.0));
        aplicar(&mut c, "loja", &Op::Apagar("pocao".into())).unwrap();
        let chaves: Vec<_> = c.estado["dados"]["loja"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(chaves, vec!["chave", "novo"]);
    }

    #[test]
    fn erros_nao_mudam_nada() {
        let mut c = cena();
        let antes = c.estado.clone();
        assert!(aplicar(&mut c, "placar", &Op::Remover(0))
            .unwrap_err()
            .contains("posição 0"));
        assert!(aplicar(&mut c, "placar", &Op::Apagar("x".into()))
            .unwrap_err()
            .contains("lista"));
        assert!(aplicar(&mut c, "loja", &Op::Empurrar(json!(1)))
            .unwrap_err()
            .contains("tabela"));
        assert!(aplicar(&mut c, "nada", &Op::Limpar).is_err());
        assert!(aplicar(&mut c, "loja", &Op::Somar("pocao".into(), f64::NAN)).is_err());
        assert!(aplicar(&mut c, "placar", &Op::Empurrar(json!(null))).is_err());
        assert_eq!(c.estado, antes);
    }

    #[test]
    fn somar_mantem_inteiro_e_chave_ruim_e_recusada() {
        let mut c = cena();
        aplicar(&mut c, "loja", &Op::Somar("pocao".into(), 1.0)).unwrap();
        assert!(c.estado["dados"]["loja"]["pocao"].is_i64());
        aplicar(&mut c, "loja", &Op::Somar("pocao".into(), 0.5)).unwrap();
        assert_eq!(c.estado["dados"]["loja"]["pocao"].as_f64(), Some(6.5));
        assert!(aplicar(&mut c, "loja", &Op::Somar("".into(), 1.0)).is_err());
        assert!(aplicar(&mut c, "loja", &Op::DefinirChave("k".repeat(41), json!(1))).is_err());
    }

    #[test]
    fn encolher_vale_mesmo_acima_do_limite() {
        let mut c = cena();
        let grande: Vec<Value> = (0..300).map(|_| json!("a".repeat(250))).collect();
        c.estado["dados"]["placar"] = json!(grande);
        assert!(aplicar(&mut c, "placar", &Op::Empurrar(json!(1))).is_err());
        aplicar(&mut c, "placar", &Op::Remover(0)).unwrap();
        aplicar(&mut c, "placar", &Op::Limpar).unwrap();
    }

    #[test]
    fn limites_de_lista_e_de_bytes() {
        let mut c = cena();
        for i in 0..MAX_LISTA {
            aplicar(&mut c, "placar", &Op::Empurrar(json!(i))).unwrap();
        }
        assert!(aplicar(&mut c, "placar", &Op::Empurrar(json!(1)))
            .unwrap_err()
            .contains("4096"));
        let mut c = cena();
        let texto = "a".repeat(250);
        let mut erro = None;
        for _ in 0..400 {
            if let Err(e) = aplicar(&mut c, "placar", &Op::Empurrar(json!(texto))) {
                erro = Some(e);
                break;
            }
        }
        assert!(erro.expect("deve estourar 64 KB").contains("KB"));
    }

    #[test]
    fn ler_confere_estado_e_persistidos() {
        assert!(
            ler(&json!({"dados": {"a": [[[[[[]]]]]]}})).is_ok(),
            "6 níveis valem"
        );
        assert!(ler(&json!({"dados": {"a": [[[[[[[]]]]]]]}}))
            .unwrap_err()
            .contains("níveis"));
        assert!(ler(&json!({"dados": {"a": {"": 1}}}))
            .unwrap_err()
            .contains("chave"));
        assert!(ler(&cena().estado).is_ok());
        assert!(ler(&json!({"dados": {"a": 3}}))
            .unwrap_err()
            .contains("lista"));
        assert!(ler(&json!({"dados": {"A": []}}))
            .unwrap_err()
            .contains("minúsculas"));
        assert!(ler(&json!({"dados": {"a": [null]}}))
            .unwrap_err()
            .contains("só vale"));
        assert!(ler(&json!({"dados": {"a": []}, "persistir_dados": ["b"]}))
            .unwrap_err()
            .contains("\"b\""));
        assert!(ler(&json!({"dados": {"a": [[[[[[[[1]]]]]]]]}}))
            .unwrap_err()
            .contains("níveis"));
    }

    #[test]
    fn acao_de_regra_le_cada_operacao_e_recusa_erros() {
        let ex = vec!["placar".to_string(), "loja".to_string()];
        let ok = |v: Value| ler_acao(&v, "r", &ex).unwrap().1;
        assert_eq!(
            ok(json!({"nome": "placar", "empurrar": 5})),
            Op::Empurrar(json!(5))
        );
        assert_eq!(ok(json!({"nome": "placar", "remover": 2})), Op::Remover(2));
        assert_eq!(ok(json!({"nome": "placar", "limpar": true})), Op::Limpar);
        assert_eq!(
            ok(json!({"nome": "placar", "definir": {"indice": 1, "valor": "a"}})),
            Op::DefinirIndice(1, json!("a"))
        );
        assert_eq!(
            ok(json!({"nome": "loja", "somar": {"chave": "k", "valor": 2}})),
            Op::Somar("k".into(), 2.0)
        );
        let e = |v: Value| ler_acao(&v, "r", &ex).unwrap_err();
        assert!(e(json!({"nome": "x", "limpar": true})).contains("\"x\""));
        assert!(e(json!({"nome": "loja"})).contains("operação"));
        assert!(e(json!({"nome": "loja", "limpar": false})).contains("limpar precisa"));
        assert!(e(json!({"nome": "loja", "empurrar": 1, "limpar": true})).contains("operação"));
        assert!(e(json!({"nome": "loja", "somar": {"valor": 1}})).contains("um dos dois"));
        assert!(e(json!({"nome": "loja", "voar": 1})).contains("desconhecida"));
    }
}
