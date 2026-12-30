//! Mudar o jogo com ele aberto (`--ao-vivo ARQUIVO`): o editor regrava o `cena.json` nesse arquivo a cada mudança e o
//! player aplica só o que mudou entre uma versão e a outra. O que o jogo já mexeu sozinho fica como está.
//!
//! Vale para campos de objetos que existem, variáveis, armas, gravidade e camadas de fundo. Objeto novo ou apagado,
//! scripts e interface só entram no próximo Play.
use runtime_core::Cena;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

/// Partes de `estado` que podem mudar com o jogo rodando.
const DO_ESTADO: &[&str] = &["armas", "gravidade", "camadas", "luz"];
/// Componentes que mudam o desenho pronto do objeto.
const DO_DESENHO: &[&str] = &["Retangulo", "Sprite", "Aparencia", "Contorno"];
/// De quanto em quanto tempo olha o arquivo, em segundos.
const A_CADA: f64 = 0.2;

#[derive(Debug, Default, PartialEq)]
pub struct Mudou {
    /// Objetos que precisam ser redesenhados.
    pub desenho: BTreeSet<u64>,
    /// Chaves de `estado` trocadas.
    pub estado: BTreeSet<String>,
    pub total: usize,
}

pub struct AoVivo {
    arquivo: PathBuf,
    texto: String,
    antes: Value,
    falta: f64,
}

impl AoVivo {
    /// O que está no arquivo agora é o ponto de partida.
    pub fn novo(arquivo: PathBuf) -> Self {
        let texto = std::fs::read_to_string(&arquivo).unwrap_or_default();
        Self {
            antes: crate::linguas::na_lingua(serde_json::from_str(&texto).unwrap_or(Value::Null)),
            arquivo,
            texto,
            falta: 0.0,
        }
    }

    /// `None` se não há nada novo. Um arquivo pela metade é lido de novo na próxima vez.
    pub fn olhar(&mut self, cena: &mut Cena, dt: f64) -> Option<Mudou> {
        self.falta -= dt;
        if self.falta > 0.0 {
            return None;
        }
        self.falta = A_CADA;
        let texto = std::fs::read_to_string(&self.arquivo).ok()?;
        if texto == self.texto {
            return None;
        }
        let depois = crate::linguas::na_lingua(serde_json::from_str(&texto).ok()?);
        self.texto = texto;
        let antes = std::mem::replace(&mut self.antes, depois);
        if antes.is_null() {
            return None;
        }
        let m = aplicar(cena, &antes, &self.antes);
        (m.total > 0).then_some(m)
    }
}

fn por_id(v: &Value) -> HashMap<u64, &Value> {
    let l = v["entidades"].as_array();
    l.into_iter()
        .flatten()
        .filter_map(|e| Some((e["id"].as_u64()?, e)))
        .collect()
}

fn aplicar(cena: &mut Cena, antes: &Value, depois: &Value) -> Mudou {
    let mut r = Mudou::default();
    let velhos = por_id(antes);
    for (id, novo) in por_id(depois) {
        let (Some(velho), Some(comps)) = (velhos.get(&id), novo.as_object()) else {
            continue;
        };
        // Trocar de camada põe ou tira o componente inteiro.
        let (antes, agora) = (
            velho["Camada"]["nome"].as_str(),
            novo["Camada"]["nome"].as_str(),
        );
        if antes != agora {
            let n = serde_json::json!(agora.unwrap_or_default());
            if cena.definir_livre(id, "Camada", "nome", n.clone())
                || cena.anexar(id, "Camada", serde_json::json!({ "nome": n }))
            {
                r.total += 1;
            }
        }
        // Luz e brilho: valem inteiros, mesmo postos ou tirados agora.
        for (c, chave) in [("Luz", "ligada"), ("Brilho", "ligado")] {
            if velho.get(c) == novo.get(c) {
                continue;
            }
            let v = novo.get(c).cloned();
            if cena.anexar(
                id,
                c,
                v.unwrap_or_else(|| serde_json::json!({ chave: false })),
            ) {
                r.total += 1;
            }
        }
        for (c, v) in comps {
            if matches!(
                c.as_str(),
                "Camada" | "Luz" | "Brilho" | "id" | "nome" | "Pai"
            ) || velho.get(c) == Some(v)
            {
                continue;
            }
            let (Some(Value::Object(a)), Value::Object(b)) = (velho.get(c), v) else {
                continue;
            };
            for (k, x) in b.iter().filter(|(k, x)| a.get(*k) != Some(*x)) {
                let ok = match x.as_f64() {
                    Some(n) => {
                        cena.definir_numero(id, c, k, n) || cena.definir_livre(id, c, k, x.clone())
                    }
                    None => cena.definir_livre(id, c, k, x.clone()),
                };
                if ok {
                    r.total += 1;
                    if DO_DESENHO.contains(&c.as_str()) {
                        r.desenho.insert(id);
                    }
                }
            }
        }
    }
    let (a, b) = (&antes["estado"], &depois["estado"]);
    if let Some(vars) = b["vars"].as_object() {
        for (n, v) in vars {
            if a["vars"].get(n).is_some_and(|x| x != v) && cena.var_definir(n, v).is_ok() {
                r.total += 1;
            }
        }
    }
    for k in DO_ESTADO {
        if let (Some(v), Some(e)) = (b.get(k), cena.estado.as_object_mut()) {
            if a.get(k) != Some(v) {
                e.insert((*k).to_string(), v.clone());
                r.estado.insert((*k).to_string());
                r.total += 1;
            }
        }
    }
    r
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn so_o_que_mudou_entra_e_o_que_o_jogo_mexeu_fica() {
        let antes = json!({"estado": {"vars": {"vidas": 3, "pontos": 0}, "gravidade": {"x": 0, "y": 900}}, "entidades": [
            {"id": 1, "nome": "a", "Transform": {"x": 10, "y": 20}, "IA": {"modo": "perseguir", "velocidade": 60},
             "Retangulo": {"w": 10, "h": 10, "cor": [1, 2, 3]}},
            {"id": 2, "nome": "b", "Transform": {"x": 0, "y": 0}}]});
        let mut c = crate::pacote::carregar_texto(
            &json!({"formato": 1, "estado": antes["estado"], "entidades": antes["entidades"]})
                .to_string(),
        )
        .unwrap()
        .cena;
        // O jogo andou e fez pontos.
        c.definir_numero(1, "Transform", "x", 77.0);
        c.var_definir("pontos", &json!(9)).unwrap();
        let mut depois = antes.clone();
        depois["entidades"][0]["IA"]["velocidade"] = json!(120);
        depois["entidades"][0]["Retangulo"]["cor"] = json!([9, 9, 9]);
        depois["entidades"][1]["Transform"]["y"] = json!(50);
        depois["estado"]["vars"]["vidas"] = json!(5);
        depois["estado"]["gravidade"]["y"] = json!(400);
        depois["entidades"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": 3, "nome": "novo", "Transform": {"x": 0, "y": 0}}));

        let dir = std::env::temp_dir().join(format!("ao-vivo-{}.json", std::process::id()));
        std::fs::write(&dir, antes.to_string()).unwrap();
        let mut v = AoVivo::novo(dir.clone());
        assert_eq!(v.olhar(&mut c, 1.0), None);
        std::fs::write(&dir, "{\"metade").unwrap();
        assert_eq!(v.olhar(&mut c, 1.0), None);
        std::fs::write(&dir, depois.to_string()).unwrap();
        assert_eq!(v.olhar(&mut c, 0.01), None, "ainda não é hora");
        let m = v.olhar(&mut c, 1.0).unwrap();
        std::fs::remove_file(dir).unwrap();
        assert_eq!((m.total, m.desenho), (5, BTreeSet::from([1])));
        assert_eq!(c.numero(1, "IA", "velocidade"), Some(120.0));
        assert_eq!(c.numero(1, "Transform", "x"), Some(77.0));
        assert_eq!(c.numero(2, "Transform", "y"), Some(50.0));
        assert_eq!(c.var_ler("vidas").unwrap().as_f64(), Some(5.0));
        assert_eq!(c.var_ler("pontos").unwrap().as_f64(), Some(9.0));
        assert_eq!(c.estado["gravidade"]["y"], 400);
        assert!(c.get(3).is_none());
    }
}
