//! Inventário pronto (`estado.itens`): itens com limite, variáveis `item_<id>` e uma "mochila" na interface.
//! Sem SDL. A contagem de cada item é a variável `item_<id>` (número inteiro de 0 até `max`), então vale em `se`,
//! em `persistir` (salva sozinha) e em objetivos de quest.
//!
//! ```json
//! "itens": {
//!   "chave":  {"nome": "Chave", "max": 1, "icone": "sprites/chave.png"},
//!   "pocao":  {"nome": "Poção", "max": 9}
//! }
//! ```
//! - Regras: `{"dar_item": {"item": "pocao", "quantidade": 2}}` e `{"tirar_item": {"item": "pocao"}}` (quantidade
//!   padrão 1). Passou do `max` ou de 0, trava no limite. Para "só se tiver": `"se": [{"variavel": "item_pocao", "op": ">=", "valor": 1}]`.
//! - A mochila (canto de cima, à esquerda) mostra só os itens que você tem: ícone (ou o nome) e a quantidade.
//!   Para não desenhar a mochila (você faz a sua com `item_<id>`), ponha `"_mochila": false` dentro de `itens`.
//! - Os itens entram sozinhos em `estado.vars` e em `estado.persistir` (quando a cena já tem `persistir` ou é a
//!   principal, com `cenas`). Declare os mesmos `itens` em toda cena que usa a mochila.
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const MAX_ITENS: usize = 24;
const MAX_PADRAO: u64 = 99;

#[derive(Debug, Clone, PartialEq)]
pub struct Def {
    pub nome: String,
    pub max: u64,
    pub icone: Option<String>,
}

pub fn variavel(id: &str) -> String {
    format!("item_{id}")
}

fn id_valido(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 30
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Lê `estado.itens`. A chave `_mochila: false` só desliga o desenho.
pub fn ler(estado: &Value) -> Result<BTreeMap<String, Def>, String> {
    let mut saida = BTreeMap::new();
    let Some(d) = estado.get("itens") else {
        return Ok(saida);
    };
    let o = d.as_object().ok_or("estado.itens precisa ser um objeto")?;
    for (id, v) in o {
        if id == "_mochila" {
            continue;
        }
        let onde = format!("estado.itens.{id}");
        if !id_valido(id) {
            return Err(format!(
                "{onde}: o id usa só letras minúsculas sem acento, números e _ (até 30)"
            ));
        }
        let m = v
            .as_object()
            .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
        for k in m.keys() {
            if !["nome", "max", "icone"].contains(&k.as_str()) {
                return Err(format!("{onde}: chave desconhecida \"{k}\""));
            }
        }
        let nome = match m.get("nome") {
            None => id.clone(),
            Some(Value::String(s)) if !s.is_empty() && s.chars().count() <= 24 => s.clone(),
            Some(_) => return Err(format!("{onde}: `nome` de 1 a 24 letras")),
        };
        let max = match m.get("max") {
            None => MAX_PADRAO,
            Some(v) => v
                .as_u64()
                .filter(|n| (1..=9999).contains(n))
                .ok_or_else(|| format!("{onde}: `max` é um inteiro de 1 a 9999"))?,
        };
        let icone = match m.get("icone") {
            None => None,
            Some(Value::String(s)) => {
                runtime_core::sprite::validar_caminho(s)
                    .map_err(|e| format!("{onde}: icone: {e}"))?;
                Some(s.clone())
            }
            Some(_) => return Err(format!("{onde}: `icone` é o caminho de uma imagem")),
        };
        saida.insert(id.clone(), Def { nome, max, icone });
    }
    if saida.len() > MAX_ITENS {
        return Err(format!("estado.itens: no máximo {MAX_ITENS} itens"));
    }
    Ok(saida)
}

/// Acrescenta nomes em `estado.persistir` (se a cena já tem a lista ou é a principal).
pub fn persistir_mais(estado: &mut Map<String, Value>, nomes: &[String]) {
    let principal = estado.contains_key("cenas");
    if !estado.contains_key("persistir") && !principal {
        return;
    }
    if let Some(l) = estado
        .entry("persistir")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
    {
        for n in nomes {
            if !l.iter().any(|x| x.as_str() == Some(n)) {
                l.push(json!(n));
            }
        }
    }
}

/// Antes de ler a cena: declara `item_<id>`, salva junto do progresso e põe a mochila na interface.
pub fn preparar(json: &mut Value) -> Result<(), String> {
    let Some(estado) = json.get_mut("estado").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    if !estado.contains_key("itens") {
        return Ok(());
    }
    let defs = ler(&Value::Object(estado.clone()))?;
    let mochila = estado["itens"].get("_mochila") != Some(&Value::Bool(false));
    let largura = crate::tela::orientacao(&Value::Object(estado.clone()))
        .base()
        .0 as u32
        - 20;
    let vars = estado
        .entry("vars")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or("estado.vars precisa ser um objeto")?;
    for id in defs.keys() {
        vars.entry(variavel(id)).or_insert_with(|| json!(0));
    }
    let nomes: Vec<String> = defs.keys().map(|i| variavel(i)).collect();
    persistir_mais(estado, &nomes);
    if mochila && !defs.is_empty() {
        let lista = estado
            .entry("interface")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or("estado.interface precisa ser uma lista")?;
        lista.push(painel_mochila(&defs, largura));
    }
    Ok(())
}

fn painel_mochila(defs: &BTreeMap<String, Def>, largura: u32) -> Value {
    let filhos: Vec<Value> = defs
        .iter()
        .map(|(id, d)| {
            let v = variavel(id);
            let mut f = vec![json!({"tipo": "texto", "texto": format!("{{{v}}}"), "ancora": "dir", "x": -8, "tamanho": 14})];
            if let Some(ic) = &d.icone {
                f.push(json!({"tipo": "imagem", "arquivo": ic, "w": 24, "h": 24, "ancora": "esq", "x": 6}));
            } else {
                f.push(json!({"tipo": "texto", "texto": d.nome, "ancora": "esq", "x": 8, "tamanho": 14}));
            }
            let w = if d.icone.is_some() { 64 } else { 24 + 9 * d.nome.chars().count().max(4) as u32 };
            json!({"tipo": "painel", "w": w, "h": 34,
              "se": [{"variavel": v, "op": ">", "valor": 0}],
              "estilo": crate::ui::estilo_vidro(8),
              "filhos": f})
        })
        .collect();
    json!({"id": "mochila", "tipo": "painel", "ancora": "topo_esq", "x": 10, "y": 10, "w": largura, "h": 34,
           "layout": "linha", "espaco": 6, "filhos": filhos})
}

#[cfg(test)]
mod testes {
    use super::*;

    fn estado() -> Value {
        json!({"itens": {"chave": {"nome": "Chave", "max": 1}, "pocao": {"max": 9}}})
    }

    #[test]
    fn le_defs_com_padroes() {
        let d = ler(&estado()).unwrap();
        assert_eq!(d["chave"].max, 1);
        assert_eq!(d["pocao"].nome, "pocao");
        assert_eq!(d["pocao"].max, 9);
        assert!(ler(&json!({})).unwrap().is_empty());
    }

    #[test]
    fn erros_claros() {
        let e = |v: Value| ler(&json!({"itens": v})).unwrap_err();
        assert!(e(json!({"Chave": {}})).contains("minúsculas"));
        assert!(e(json!({"a": {"max": 0}})).contains("max"));
        assert!(e(json!({"a": {"foo": 1}})).contains("foo"));
        assert!(e(json!({"a": {"icone": "../x.png"}})).contains("icone"));
        assert!(e(json!({"a": 3})).contains("objeto"));
    }

    #[test]
    fn preparar_declara_variaveis_persiste_e_poe_mochila_valida() {
        let mut j = json!({"estado": estado()});
        j["estado"]["cenas"] = json!({"fase2": "cenas/fase2.json"});
        preparar(&mut j).unwrap();
        assert_eq!(j["estado"]["vars"]["item_chave"], json!(0));
        assert_eq!(
            j["estado"]["persistir"],
            json!(["item_chave", "item_pocao"])
        );
        assert_eq!(j["estado"]["interface"][0]["id"], "mochila");
        crate::ui::ler(&j["estado"]).expect("mochila válida na interface");
        // Sem `cenas` nem `persistir` (cena extra): não cria `persistir`.
        let mut x = json!({"estado": estado()});
        preparar(&mut x).unwrap();
        assert!(x["estado"].get("persistir").is_none());
        // `_mochila: false` não desenha.
        let mut y = json!({"estado": estado()});
        y["estado"]["itens"]["_mochila"] = json!(false);
        preparar(&mut y).unwrap();
        assert!(y["estado"].get("interface").is_none());
    }
}
