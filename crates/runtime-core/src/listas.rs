//! Listas do jogo (`core/listas.js`): `estado.listas = { nome: [valores] }`. Itens: número finito, texto (até 200)
//! ou booleano. Até 50 listas com 1000 itens. Índices começam em 0. Leituras são tolerantes; escritas inválidas dão erro.
//! Como no JS, qualquer acesso cria `estado.listas` vazio.

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};
use crate::validar::{nome_simples, tamanho16};
use crate::variaveis::mapa_mut;
use serde_json::Value;

pub(crate) const MAX_LISTAS: usize = 50;
pub(crate) const MAX_ITENS: usize = 1000;

pub(crate) fn item_ok(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_f64().is_some_and(f64::is_finite),
        Value::Bool(_) => true,
        Value::String(s) => tamanho16(s) <= 200,
        _ => false,
    }
}

/// `Number.isInteger(i) && 0 <= i < len` do JS.
fn posicao(i: f64, len: usize) -> Option<usize> {
    (i.is_finite() && i.fract() == 0.0 && i >= 0.0 && i < len as f64).then_some(i as usize)
}

fn iguais(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

fn fora(nome: &str, i: f64) -> Erro {
    Erro::novo(
        Codigo::ListaPosicaoInvalida,
        format!("posição {i} fora da lista \"{nome}\""),
    )
}

impl Cena {
    fn lista(&mut self, nome: &str) -> Option<&mut Vec<Value>> {
        match mapa_mut(&mut self.estado, "listas").get_mut(nome) {
            Some(Value::Array(a)) => Some(a),
            _ => None,
        }
    }

    pub fn lista_garantir(&mut self, nome: &str) -> Result<Vec<Value>, Erro> {
        if !nome_simples(nome) {
            return Err(Erro::novo(
                Codigo::ListaNomeInvalido,
                format!("nome de lista inválido: \"{nome}\""),
            ));
        }
        let m = mapa_mut(&mut self.estado, "listas");
        if !m.contains_key(nome) {
            if m.len() >= MAX_LISTAS {
                return Err(Erro::novo(
                    Codigo::ListaLimite,
                    format!("limite de {MAX_LISTAS} listas"),
                ));
            }
            m.insert(nome.to_string(), Value::Array(Vec::new()));
        }
        Ok(self.lista(nome).map(|l| l.clone()).unwrap_or_default())
    }

    pub fn lista_nomes(&mut self) -> Vec<String> {
        mapa_mut(&mut self.estado, "listas")
            .iter()
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn lista_tamanho(&mut self, nome: &str) -> usize {
        self.lista(nome).map_or(0, |l| l.len())
    }

    pub fn lista_item(&mut self, nome: &str, i: f64) -> Option<Value> {
        let l = self.lista(nome)?;
        posicao(i, l.len()).map(|k| l[k].clone())
    }

    pub fn lista_todos(&mut self, nome: &str) -> Vec<Value> {
        self.lista(nome).map(|l| l.clone()).unwrap_or_default()
    }

    pub fn lista_contem(&mut self, nome: &str, v: &Value) -> bool {
        self.lista(nome)
            .is_some_and(|l| l.iter().any(|x| iguais(x, v)))
    }

    pub fn lista_adicionar(&mut self, nome: &str, v: &Value) -> Result<usize, Erro> {
        if !item_ok(v) {
            return Err(Erro::novo(
                Codigo::ListaItemInvalido,
                format!("item da lista \"{nome}\" inválido"),
            ));
        }
        self.lista_garantir(nome)?;
        let l = self.lista(nome).expect("lista acabou de ser garantida");
        if l.len() >= MAX_ITENS {
            return Err(Erro::novo(
                Codigo::ListaCheia,
                format!("lista \"{nome}\" cheia (limite {MAX_ITENS})"),
            ));
        }
        l.push(v.clone());
        Ok(l.len())
    }

    pub fn lista_definir(&mut self, nome: &str, i: f64, v: &Value) -> Result<(), Erro> {
        if !item_ok(v) {
            return Err(Erro::novo(
                Codigo::ListaItemInvalido,
                format!("item da lista \"{nome}\" inválido"),
            ));
        }
        let len = self.lista_tamanho(nome);
        let k = posicao(i, len).ok_or_else(|| fora(nome, i))?;
        if let Some(l) = self.lista(nome) {
            l[k] = v.clone();
        }
        Ok(())
    }

    pub fn lista_remover(&mut self, nome: &str, i: f64) -> Result<Value, Erro> {
        let len = self.lista_tamanho(nome);
        let k = posicao(i, len).ok_or_else(|| fora(nome, i))?;
        Ok(self.lista(nome).map(|l| l.remove(k)).unwrap_or(Value::Null))
    }

    pub fn lista_limpar(&mut self, nome: &str) {
        if let Some(l) = self.lista(nome) {
            l.clear();
        }
    }
}

/// Validação de `estado.listas` ao carregar um save (porta o trecho de `Serializer.deJSON`).
pub(crate) fn validar_save(listas: &Value) -> Result<(), Erro> {
    let bad = |d: &str| Erro::novo(Codigo::ListasInvalido, format!("save inválido: {d}"));
    let Value::Object(m): &Value = listas else {
        return Err(bad("estado.listas precisa ser um objeto"));
    };
    if m.len() > MAX_LISTAS {
        return Err(bad("estado.listas aceita até 50 listas"));
    }
    for (n, arr) in m.iter() {
        if !nome_simples(n) {
            return Err(bad("nome de lista inválido"));
        }
        let ok = match arr {
            Value::Array(a) => a.len() <= MAX_ITENS && a.iter().all(item_ok),
            _ => false,
        };
        if !ok {
            return Err(bad(&format!("lista \"{n}\" inválida")));
        }
    }
    Ok(())
}
