//! Cena <-> JSON (formato 1). Porta `core/serializer.js`.
//!
//! Só a parte estrutural e as regras de entidade/pai estão cobertas pelo contrato v1.
//! As validações de `estado` (vars, scripts, matter, exportar, camadas, listas, imagens, sons, joystick, camera,
//! tamanho) ainda NÃO são portadas: aqui `estado` é aceito como objeto aberto.

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};
use crate::validar::inteiro;
use serde_json::{Map, Value};

pub const FORMATO: u64 = 1;

fn sem(m: &Map<String, Value>, chaves: &[&str]) -> Map<String, Value> {
    m.iter()
        .filter(|(k, _)| !chaves.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Troca `chave` por uma cópia sem `px`/`py` quando for objeto (campos só de runtime).
fn tirar_px_py(m: &mut Map<String, Value>, chave: &str) {
    let novo = match m.get(chave) {
        Some(Value::Object(o)) => Some(sem(o, &["px", "py"])),
        _ => None,
    };
    if let Some(n) = novo {
        m.insert(chave.to_string(), Value::Object(n));
    }
}

pub fn para_json(cena: &Cena) -> Value {
    let entidades: Vec<Value> = cena
        .entidades
        .values()
        .map(|e| {
            let mut j = e.para_json();
            if let Value::Object(m) = &mut j {
                tirar_px_py(m, "Transform");
            }
            j
        })
        .collect();
    let mut estado = cena.estado.clone();
    if let Value::Object(m) = &mut estado {
        tirar_px_py(m, "camera");
    }
    let mut raiz = Map::new();
    raiz.insert("formato".to_string(), Value::from(FORMATO));
    raiz.insert("estado".to_string(), estado);
    raiz.insert("entidades".to_string(), Value::from(entidades));
    Value::Object(raiz)
}

/// Transacional: monta tudo numa cena temporária e só troca a atual se TUDO for válido.
pub fn de_json(cena: &mut Cena, dados: &Value) -> Result<(), Erro> {
    let save = |d: &str| Erro::novo(Codigo::SaveInvalido, format!("save inválido: {d}"));
    let Value::Object(d) = dados else {
        return Err(save("raiz precisa ser um objeto"));
    };
    let Some(Value::Array(lista)) = d.get("entidades") else {
        return Err(save("entidades precisa ser uma lista"));
    };
    let formato = match d.get("formato") {
        None => 1.0,
        Some(x) => match inteiro(x) {
            Some(f) if f >= 1.0 => f,
            _ => {
                return Err(Erro::novo(
                    Codigo::FormatoInvalido,
                    "formato de save inválido",
                ))
            }
        },
    };
    if formato > FORMATO as f64 {
        return Err(Erro::novo(
            Codigo::FormatoFuturo,
            "save de uma versão mais nova do núcleo",
        ));
    }
    // Ainda não há migrações: FORMATO == 1 e todo formato aceito aqui já é o atual.
    let estado = match d.get("estado") {
        None => Value::Object(Map::new()),
        Some(e @ Value::Object(_)) => e.clone(),
        Some(_) => {
            return Err(Erro::novo(
                Codigo::EstadoInvalido,
                "save inválido: \"estado\" precisa ser um objeto",
            ))
        }
    };
    if let Value::Object(m) = &estado {
        if let Some(v) = m.get("vars") {
            crate::variaveis::validar_save(v)?;
        }
        if let Some(l) = m.get("listas") {
            crate::listas::validar_save(l)?;
        }
    }
    let mut tmp = Cena::nova();
    tmp.estado = estado;
    for (i, e) in lista.iter().enumerate() {
        if !e.is_object() {
            return Err(Erro::novo(
                Codigo::EntidadeInvalida,
                format!("save inválido: entidade #{i} não é um objeto"),
            ));
        }
        tmp.create(e)?;
    }
    for e in tmp.entidades.values() {
        if let Some(p) = e.pai() {
            let Some(pai) = tmp.entidades.get(&p) else {
                return Err(Erro::novo(
                    Codigo::PaiInexistente,
                    format!("entidade {} tem um pai que não existe (id {p})", e.id),
                ));
            };
            if tmp.descende_de(pai, e) {
                return Err(Erro::novo(
                    Codigo::PaiCiclo,
                    format!("ciclo de pais em {}", e.id),
                ));
            }
        }
    }
    cena.entidades = tmp.entidades;
    cena.filhos = tmp.filhos;
    cena.nomes = tmp.nomes;
    cena.sem_indice = tmp.sem_indice;
    cena.proximo = tmp.proximo;
    cena.estado = tmp.estado;
    cena.remover.clear();
    Ok(())
}
