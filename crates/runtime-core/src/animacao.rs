//! Sistema de animação (`core/systems/animacao.js`): só avança números (tempo, quadro, linha, terminou).
//! Quem escolhe a imagem é o renderizador. `Animacao.atual` precisa ser texto (o JS aceitaria qualquer chave).

use crate::cena::Cena;
use serde_json::{Map, Value};

fn ou(v: Option<&Value>, padrao: f64) -> f64 {
    match v.and_then(Value::as_f64) {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => padrao,
    }
}

impl Cena {
    /// Avança todas as `Animacao` em `dt` segundos.
    pub fn animacao(&mut self, dt: f64) {
        for id in self.query(&["Animacao"]) {
            let dt = dt * self.ritmo(id);
            let Some(Value::Object(a)) = self.comp_mut(id, "Animacao") else {
                continue;
            };
            let Some(atual) = a.get("atual").and_then(Value::as_str).map(str::to_string) else {
                continue;
            };
            let def: Map<String, Value> = match a.get("animacoes").and_then(|m| m.get(&atual)) {
                Some(Value::Object(d)) => d.clone(),
                _ => continue,
            };
            if a.get("_ult") != Some(&Value::from(atual.clone())) {
                a.insert("_ult".to_string(), Value::from(atual.clone()));
                a.insert("tempo".to_string(), Value::from(0.0));
            }
            let tempo = ou(a.get("tempo"), 0.0) + dt;
            a.insert("tempo".to_string(), Value::from(tempo));
            a.insert("linha".to_string(), Value::from(ou(def.get("linha"), 0.0)));
            let n = ou(def.get("quadros"), 1.0);
            let q = (tempo * ou(def.get("fps"), 8.0)).floor();
            let repete = !matches!(def.get("repetir"), Some(Value::Bool(false)));
            let quadro = if repete { q % n } else { q.min(n - 1.0) };
            a.insert("quadro".to_string(), Value::from(quadro));
            a.insert("terminou".to_string(), Value::from(!repete && q >= n - 1.0));
        }
    }
}
