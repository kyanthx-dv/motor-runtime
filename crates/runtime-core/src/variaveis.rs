//! Variáveis do jogo (`core/variaveis.js`): ficam em `estado.vars`, tipadas (número, texto, booleano).
//! Atenção (igual ao JS): até uma leitura cria `estado.vars` vazio, por isso as leituras pedem `&mut self`.

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};
use crate::validar::nome_simples;
use serde_json::{Map, Value};

/// Tipo do valor como no JS: número finito, texto ou booleano.
pub(crate) fn tipo_de(v: &Value) -> Option<&'static str> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()).map(|_| "numero"),
        Value::String(_) => Some("texto"),
        Value::Bool(_) => Some("booleano"),
        _ => None,
    }
}

/// `a === b` do JS para valores já com o mesmo tipo.
fn igual_js(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

/// O mapa `estado[chave]`, criado vazio se não existir (como `s.vars || (s.vars = {})`).
pub(crate) fn mapa_mut<'a>(estado: &'a mut Value, chave: &str) -> &'a mut Map<String, Value> {
    if !estado.is_object() {
        *estado = Value::Object(Map::new());
    }
    let Value::Object(m) = estado else {
        unreachable!("acabou de virar objeto")
    };
    if !matches!(m.get(chave), Some(Value::Object(_))) {
        m.insert(chave.to_string(), Value::Object(Map::new()));
    }
    match m.get_mut(chave) {
        Some(Value::Object(o)) => o,
        _ => unreachable!("acabou de ser criado"),
    }
}

fn evento(nome: &str, valor: &Value, antes: Option<&Value>) -> Value {
    let mut m = Map::new();
    m.insert("nome".to_string(), Value::from(nome.to_string()));
    m.insert("valor".to_string(), valor.clone());
    if let Some(a) = antes {
        m.insert("antes".to_string(), a.clone());
    }
    Value::Object(m)
}

impl Cena {
    pub fn var_existe(&mut self, nome: &str) -> bool {
        mapa_mut(&mut self.estado, "vars").contains_key(nome)
    }

    pub fn var_tipo(&mut self, nome: &str) -> Option<&'static str> {
        mapa_mut(&mut self.estado, "vars")
            .get(nome)
            .and_then(tipo_de)
    }

    pub fn var_declarar(&mut self, nome: &str, inicial: &Value) -> Result<Value, Erro> {
        if !nome_simples(nome) {
            return Err(Erro::novo(
                Codigo::VariavelNomeInvalido,
                format!("nome de variável inválido: \"{nome}\""),
            ));
        }
        let vars = mapa_mut(&mut self.estado, "vars");
        if vars.contains_key(nome) {
            return Err(Erro::novo(
                Codigo::VariavelJaDeclarada,
                format!("variável já declarada: {nome}"),
            ));
        }
        if tipo_de(inicial).is_none() {
            return Err(Erro::novo(
                Codigo::VariavelValorInvalido,
                format!("valor inicial de \"{nome}\" inválido"),
            ));
        }
        vars.insert(nome.to_string(), inicial.clone());
        self.eventos
            .push(("variavel-mudou".to_string(), evento(nome, inicial, None)));
        Ok(inicial.clone())
    }

    pub fn var_ler(&mut self, nome: &str) -> Result<Value, Erro> {
        mapa_mut(&mut self.estado, "vars")
            .get(nome)
            .cloned()
            .ok_or_else(|| {
                Erro::novo(
                    Codigo::VariavelInexistente,
                    format!("variável não declarada: {nome}"),
                )
            })
    }

    pub fn var_definir(&mut self, nome: &str, valor: &Value) -> Result<Value, Erro> {
        let antes = self.var_ler(nome)?;
        if tipo_de(valor) != tipo_de(&antes) {
            return Err(Erro::novo(
                Codigo::VariavelTipoIncompativel,
                format!("variável \"{nome}\" é de outro tipo"),
            ));
        }
        if !igual_js(valor, &antes) {
            mapa_mut(&mut self.estado, "vars").insert(nome.to_string(), valor.clone());
            self.eventos.push((
                "variavel-mudou".to_string(),
                evento(nome, valor, Some(&antes)),
            ));
        }
        Ok(valor.clone())
    }

    /// Soma `n` a uma variável numérica. Resultado não finito (overflow) é recusado como tipo incompatível, como no JS.
    pub fn var_somar(&mut self, nome: &str, n: f64) -> Result<Value, Erro> {
        if self.var_tipo(nome) != Some("numero") {
            return Err(Erro::novo(
                Codigo::VariavelNaoNumerica,
                format!("somar só funciona com variável numérica: {nome}"),
            ));
        }
        let atual = self.var_ler(nome)?.as_f64().unwrap_or(0.0);
        self.var_definir(nome, &Value::from(atual + n))
    }

    pub fn var_remover(&mut self, nome: &str) -> Result<(), Erro> {
        self.var_ler(nome)?;
        let vars = mapa_mut(&mut self.estado, "vars");
        // Reconstrói em vez de `remove` (que no serde_json reordena): a ordem das demais é preservada.
        let resto: Map<String, Value> = vars
            .iter()
            .filter(|(k, _)| k.as_str() != nome)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        *vars = resto;
        Ok(())
    }

    pub fn var_todas(&mut self) -> Value {
        Value::Object(mapa_mut(&mut self.estado, "vars").clone())
    }
}

/// Validação de `estado.vars` ao carregar um save (porta o trecho de `Serializer.deJSON`).
pub(crate) fn validar_save(vars: &Value) -> Result<(), Erro> {
    let bad = |d: &str| Erro::novo(Codigo::VarsInvalido, format!("save inválido: {d}"));
    let Value::Object(m) = vars else {
        return Err(bad("estado.vars precisa ser um objeto"));
    };
    for (k, v) in m.iter() {
        if !nome_simples(k) || tipo_de(v).is_none() {
            return Err(bad(&format!("variável \"{k}\" com nome ou valor inválido")));
        }
    }
    Ok(())
}
