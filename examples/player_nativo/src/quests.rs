//! Quests prontas (`estado.quests`): estado (`quest_<id>`: 0 = não iniciada, 1 = ativa, 2 = completa), objetivos por
//! variável ou item, conclusão automática e um quadro de missões na interface. Sem SDL.
//!
//! ```json
//! "quests": {
//!   "moedas": {"nome": "Colecionar moedas", "objetivos": [
//!       {"texto": "Moedas", "variavel": "coletadas", "alvo": 3},
//!       {"texto": "Chave", "item": "chave", "alvo": 1}]}
//! }
//! ```
//! - Ações: `{"quest": {"iniciar": "moedas"}}` (só se ainda não começou), `{"quest": {"completar": "moedas"}}`
//!   (força o fim) e `{"quest": {"reiniciar": "moedas"}}` (volta a 0). Quando todos os objetivos chegam ao `alvo`
//!   (variável >= alvo), a quest ativa vira completa sozinha.
//! - Ao completar sai o gatilho `{"evento":"componente","nome":"quest.<id>.completa"}`: use para dar a recompensa.
//! - Objetivo: `variavel` (número de `estado.vars`) ou `item` (o `item_<id>` do inventário), mais `alvo` (inteiro >= 1).
//!   O progresso é contado a partir da variável (não zera ao iniciar): para "colete 3 a partir de agora", zere antes.
//! - O quadro (canto de cima, à direita) lista as quests ativas com "Texto 2/3". Para desenhar o seu, use
//!   `quest_<id>` e os textos `quest_<id>_o1`..`_o3`, e `"_quadro": false` dentro de `quests`.
//! - O estado vai para `estado.persistir` sozinho (como nos itens). Declare as mesmas quests em toda cena que as usa.
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const MAX_QUESTS: usize = 8;
pub const MAX_OBJETIVOS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Objetivo {
    pub texto: String,
    pub variavel: String,
    pub alvo: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Quest {
    pub nome: String,
    pub objetivos: Vec<Objetivo>,
}

pub fn var_estado(id: &str) -> String {
    format!("quest_{id}")
}

fn var_texto(id: &str, k: usize) -> String {
    format!("quest_{id}_o{}", k + 1)
}

fn id_valido(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 24
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Lê `estado.quests`. `vars` = `estado.vars` já com os itens declarados.
pub fn ler(estado: &Value) -> Result<BTreeMap<String, Quest>, String> {
    let mut saida = BTreeMap::new();
    let Some(d) = estado.get("quests") else {
        return Ok(saida);
    };
    let o = d.as_object().ok_or("estado.quests precisa ser um objeto")?;
    let vars = estado.get("vars").and_then(Value::as_object);
    for (id, v) in o {
        if id == "_quadro" {
            continue;
        }
        let onde = format!("estado.quests.{id}");
        if !id_valido(id) {
            return Err(format!(
                "{onde}: o id usa só letras minúsculas sem acento, números e _ (até 24)"
            ));
        }
        let m = v
            .as_object()
            .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
        for k in m.keys() {
            if !["nome", "objetivos"].contains(&k.as_str()) {
                return Err(format!("{onde}: chave desconhecida \"{k}\""));
            }
        }
        let nome = m
            .get("nome")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty() && s.chars().count() <= 40)
            .ok_or_else(|| format!("{onde}: `nome` de 1 a 40 letras"))?;
        let lista = m
            .get("objetivos")
            .and_then(Value::as_array)
            .filter(|l| !l.is_empty() && l.len() <= MAX_OBJETIVOS)
            .ok_or_else(|| format!("{onde}: `objetivos` tem de 1 a {MAX_OBJETIVOS} itens"))?;
        let mut objetivos = Vec::new();
        for (j, ob) in lista.iter().enumerate() {
            let onde = format!("{onde}.objetivos[{j}]");
            let om = ob
                .as_object()
                .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
            for k in om.keys() {
                if !["texto", "variavel", "item", "alvo"].contains(&k.as_str()) {
                    return Err(format!("{onde}: chave desconhecida \"{k}\""));
                }
            }
            let variavel = match (om.get("variavel"), om.get("item")) {
                (Some(Value::String(v)), None) => v.clone(),
                (None, Some(Value::String(i))) => crate::inventario::variavel(i),
                _ => {
                    return Err(format!(
                        "{onde}: precisa de `variavel` ou de `item` (só um dos dois)"
                    ))
                }
            };
            match vars.and_then(|v| v.get(&variavel)) {
                Some(Value::Number(_)) => {}
                Some(_) => return Err(format!("{onde}: \"{variavel}\" precisa ser numérica")),
                None => {
                    return Err(format!(
                        "{onde}: a variável \"{variavel}\" não existe em estado.vars (para `item`, declare o item em estado.itens)"
                    ))
                }
            }
            let alvo = om
                .get("alvo")
                .and_then(Value::as_u64)
                .filter(|n| (1..=1_000_000).contains(n))
                .ok_or_else(|| format!("{onde}: `alvo` é um inteiro de 1 a 1000000"))?;
            let texto = om
                .get("texto")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && s.chars().count() <= 30)
                .ok_or_else(|| format!("{onde}: `texto` de 1 a 30 letras"))?;
            objetivos.push(Objetivo {
                texto: texto.to_string(),
                variavel,
                alvo,
            });
        }
        saida.insert(
            id.clone(),
            Quest {
                nome: nome.to_string(),
                objetivos,
            },
        );
    }
    if saida.len() > MAX_QUESTS {
        return Err(format!("estado.quests: no máximo {MAX_QUESTS} quests"));
    }
    Ok(saida)
}

pub fn ids(estado: &Value) -> Vec<String> {
    estado
        .get("quests")
        .and_then(Value::as_object)
        .map(|o| o.keys().filter(|k| *k != "_quadro").cloned().collect())
        .unwrap_or_default()
}

/// Antes de ler a cena (depois do inventário): declara as variáveis, salva junto do progresso e põe o quadro.
pub fn preparar(json: &mut Value) -> Result<(), String> {
    let Some(estado) = json.get_mut("estado").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    if !estado.contains_key("quests") {
        return Ok(());
    }
    let quadro = estado["quests"].get("_quadro") != Some(&Value::Bool(false));
    let todos = ids(&Value::Object(estado.clone()));
    {
        let vars = estado
            .entry("vars")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("estado.vars precisa ser um objeto")?;
        for id in &todos {
            vars.entry(var_estado(id)).or_insert_with(|| json!(0));
            for k in 0..MAX_OBJETIVOS {
                vars.entry(var_texto(id, k)).or_insert_with(|| json!(""));
            }
        }
    }
    let copia = Value::Object(estado.clone());
    let defs = ler(&copia)?;
    // Na vertical o quadro desce para não ficar em cima da mochila (que ocupa a largura toda).
    let y = match crate::tela::orientacao(&copia) {
        crate::tela::Orientacao::Horizontal => 10,
        crate::tela::Orientacao::Vertical => 52,
    };
    let mut nomes = Vec::new();
    for id in defs.keys() {
        nomes.push(var_estado(id));
    }
    crate::inventario::persistir_mais(estado, &nomes);
    if quadro && !defs.is_empty() {
        let lista = estado
            .entry("interface")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or("estado.interface precisa ser uma lista")?;
        lista.push(painel_quadro(&defs, y));
    }
    Ok(())
}

fn painel_quadro(defs: &BTreeMap<String, Quest>, y: i32) -> Value {
    let filhos: Vec<Value> = defs
        .iter()
        .map(|(id, q)| {
            let mut f = vec![json!({"tipo": "texto", "texto": q.nome, "x": 12, "y": 8, "tamanho": 15, "cor": [255, 214, 64]})];
            for k in 0..q.objetivos.len() {
                f.push(json!({"tipo": "texto", "texto": format!("{{{}}}", var_texto(id, k)),
                              "x": 12, "y": 30 + 20 * k as i32, "tamanho": 14}));
            }
            json!({"tipo": "painel", "w": 250, "h": 36 + 20 * q.objetivos.len() as i32,
              "se": [{"variavel": var_estado(id), "op": "==", "valor": 1}],
              "estilo": crate::ui::estilo_vidro(10), "filhos": f})
        })
        .collect();
    json!({"id": "quadro_quests", "tipo": "painel", "ancora": "topo_dir", "x": -10, "y": y, "w": 250, "h": 420,
           "layout": "coluna", "espaco": 8, "filhos": filhos})
}

/// Acompanha as quests: atualiza os textos de progresso e completa as que cumpriram tudo.
pub struct Quests {
    defs: BTreeMap<String, Quest>,
    textos: BTreeMap<String, String>,
    /// Último estado visto de cada quest (`None` antes do primeiro passo: ler um save já completo não dá recompensa de novo).
    vistos: Option<BTreeMap<String, f64>>,
}

impl Quests {
    pub fn ler(estado: &Value) -> Result<Option<Self>, String> {
        let defs = ler(estado)?;
        Ok((!defs.is_empty()).then_some(Quests {
            defs,
            textos: BTreeMap::new(),
            vistos: None,
        }))
    }

    /// Chamar uma vez por passo. Devolve os gatilhos (`quest.<id>.completa`) para as regras do próximo passo.
    /// Completar à força (`{"quest": {"completar": ...}}`) também dispara o gatilho.
    pub fn passo(&mut self, cena: &mut runtime_core::Cena) -> Vec<String> {
        let ler = |cena: &mut runtime_core::Cena, nome: &str| {
            cena.var_ler(nome)
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
        };
        let mut eventos = Vec::new();
        let primeira = self.vistos.is_none();
        let mut vistos = self.vistos.take().unwrap_or_default();
        for (id, q) in &self.defs {
            let mut estado = ler(cena, &var_estado(id));
            if estado == 1.0 {
                let mut tudo = true;
                for (k, o) in q.objetivos.iter().enumerate() {
                    let atual = ler(cena, &o.variavel).max(0.0);
                    tudo &= atual >= o.alvo as f64;
                    let t = format!("{} {}/{}", o.texto, (atual as u64).min(o.alvo), o.alvo);
                    let chave = var_texto(id, k);
                    if self.textos.get(&chave) != Some(&t) {
                        let _ = cena.var_definir(&chave, &json!(t));
                        self.textos.insert(chave, t);
                    }
                }
                if tudo {
                    let _ = cena.var_definir(&var_estado(id), &json!(2));
                    estado = 2.0;
                }
            }
            let antes = vistos.insert(id.clone(), estado);
            if !primeira && estado == 2.0 && antes != Some(2.0) {
                eventos.push(format!("quest.{id}.completa"));
            }
        }
        self.vistos = Some(vistos);
        eventos
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn estado() -> Value {
        json!({"vars": {"coletadas": 0, "item_chave": 0}, "quests": {"moedas": {"nome": "Moedas", "objetivos": [
            {"texto": "Moedas", "variavel": "coletadas", "alvo": 3},
            {"texto": "Chave", "item": "chave", "alvo": 1}]}}})
    }

    fn cena_com(estado: &Value) -> runtime_core::Cena {
        let mut j = json!({"formato": 1, "estado": estado, "entidades": []});
        preparar(&mut j).unwrap();
        crate::pacote::carregar_texto(&j.to_string()).unwrap().cena
    }

    #[test]
    fn so_conclui_quest_ativa_com_todos_os_objetivos() {
        let mut c = cena_com(&estado());
        let mut q = Quests::ler(&c.estado).unwrap().unwrap();
        assert!(q.passo(&mut c).is_empty(), "primeiro passo só observa");
        c.var_definir("coletadas", &json!(5)).unwrap();
        c.var_definir("item_chave", &json!(1)).unwrap();
        assert!(q.passo(&mut c).is_empty(), "não iniciada: não conta");
        c.var_definir("quest_moedas", &json!(1)).unwrap();
        c.var_definir("item_chave", &json!(0)).unwrap();
        assert!(q.passo(&mut c).is_empty());
        assert_eq!(
            c.var_ler("quest_moedas_o1").unwrap(),
            json!("Moedas 3/3"),
            "limita no alvo"
        );
        assert_eq!(c.var_ler("quest_moedas_o2").unwrap(), json!("Chave 0/1"));
        c.var_definir("item_chave", &json!(1)).unwrap();
        assert_eq!(q.passo(&mut c), vec!["quest.moedas.completa"]);
        assert_eq!(c.var_ler("quest_moedas").unwrap(), json!(2));
        assert!(q.passo(&mut c).is_empty(), "completa só uma vez");
    }

    #[test]
    fn completar_a_forca_dispara_e_save_ja_completo_nao_repete() {
        let mut c = cena_com(&estado());
        let mut q = Quests::ler(&c.estado).unwrap().unwrap();
        q.passo(&mut c);
        c.var_definir("quest_moedas", &json!(2)).unwrap();
        assert_eq!(q.passo(&mut c), vec!["quest.moedas.completa"]);
        let mut c2 = cena_com(&estado());
        c2.var_definir("quest_moedas", &json!(2)).unwrap();
        let mut q2 = Quests::ler(&c2.estado).unwrap().unwrap();
        assert!(q2.passo(&mut c2).is_empty(), "veio completa do save");
    }

    #[test]
    fn erros_claros_na_carga() {
        let e = |f: &dyn Fn(&mut Value)| {
            let mut v = estado();
            f(&mut v);
            ler(&v).unwrap_err()
        };
        assert!(
            e(&|v| v["quests"]["moedas"]["objetivos"][0]["variavel"] = json!("nada"))
                .contains("não existe")
        );
        assert!(e(&|v| v["quests"]["moedas"]["objetivos"][0]["alvo"] = json!(0)).contains("alvo"));
        assert!(e(&|v| v["quests"]["moedas"]["objetivos"] = json!([])).contains("objetivos"));
        assert!(
            e(&|v| v["quests"]["moedas"]["objetivos"][0]["item"] = json!("chave"))
                .contains("só um")
        );
        assert!(e(&|v| v["quests"]["Moedas"] = json!({})).contains("minúsculas"));
        assert!(e(&|v| v["quests"]["moedas"]["x"] = json!(1)).contains("desconhecida"));
    }

    #[test]
    fn preparar_declara_persiste_e_poe_quadro_valido() {
        let mut j = json!({"estado": estado()});
        j["estado"]["cenas"] = json!({"f2": "cenas/f2.json"});
        preparar(&mut j).unwrap();
        assert_eq!(j["estado"]["vars"]["quest_moedas"], json!(0));
        assert_eq!(j["estado"]["vars"]["quest_moedas_o3"], json!(""));
        assert_eq!(j["estado"]["persistir"], json!(["quest_moedas"]));
        assert_eq!(j["estado"]["interface"][0]["id"], "quadro_quests");
        crate::ui::ler(&j["estado"]).expect("quadro válido na interface");
    }
}
