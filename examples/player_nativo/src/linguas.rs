//! Tradução dos jogos: `assets/linguas.json`, o mesmo para todas as cenas.
//!
//! ```json
//! {"base": "pt", "textos": {
//!   "Jogar": {"en": "Play", "es": "Jugar"},
//!   "Moedas: {moedas}": {"en": "Coins: {moedas}"}}}
//! ```
//! - A chave é o texto como está no jogo, com as variáveis. Um texto sem tradução fica como está.
//! - A língua é a de `--lingua` (a da app da Veyra) ou a do aparelho; se o jogo não a tiver, o inglês; se nem isso, a
//!   original. Não muda com o jogo aberto.
//! - Ao abrir uma cena trocam-se os textos que se leem: `texto`, `titulo`, `quem`, `descricao` e o `nome` de itens,
//!   quests e armas. O nome dos objetos nunca muda: é por ele que o jogo os acha.
//! - Nos scripts, `falar`, `perguntar`, `escrever` e `mudar_ui(.., "texto", ..)` traduzem sozinhos; para um texto
//!   guardado numa variável há `traduzir("...")`, e `lingua()` diz a língua em uso.
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

pub const ARQUIVO: &str = "linguas.json";
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_TEXTOS: usize = 4000;
const MAX_LETRAS: usize = 1000;

#[derive(Default)]
struct Estado {
    /// A que se quer (`pt`, `en`...); vazia = a original do jogo.
    pedida: String,
    /// A que ficou, depois de ver o que o jogo tem.
    atual: String,
    textos: HashMap<String, String>,
}

thread_local! {
    // Por linha de execução: o jogo corre todo numa só, e a app pode conferir outro ao mesmo tempo.
    static ESTADO: RefCell<Estado> = RefCell::default();
}

/// `pt-BR`, `pt_PT` e `PT` são todas `pt`.
fn curta(l: &str) -> String {
    l.split(['-', '_'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// A língua pedida, antes de abrir o jogo.
pub fn pedir(lingua: &str) {
    ESTADO.with_borrow_mut(|e| {
        *e = Estado {
            pedida: curta(lingua),
            ..Estado::default()
        }
    });
}

/// A língua em que o jogo está.
pub fn atual() -> String {
    ESTADO.with_borrow(|e| {
        if e.atual.is_empty() {
            e.pedida.clone()
        } else {
            e.atual.clone()
        }
    })
}

/// A língua da pessoa, mesmo que o jogo não a tenha.
pub fn pedida() -> String {
    ESTADO.with_borrow(|e| e.pedida.clone())
}

/// O texto na língua em uso, ou ele mesmo.
pub fn traduzir(t: &str) -> String {
    ESTADO.with_borrow(|e| e.textos.get(t).cloned().unwrap_or_else(|| t.to_string()))
}

fn ler_json(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!("{ARQUIVO}: passa de {} MB", MAX_BYTES / 1048576));
    }
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("{ARQUIVO}: {e}"))?;
    match v.get("textos").and_then(Value::as_object) {
        Some(t) if t.len() <= MAX_TEXTOS => Ok(v),
        Some(_) => Err(format!("{ARQUIVO}: no máximo {MAX_TEXTOS} textos")),
        None => Err(format!("{ARQUIVO}: falta \"textos\"")),
    }
}

/// As línguas de um jogo, além da original.
pub fn do_jogo(bytes: &[u8]) -> Result<BTreeSet<String>, String> {
    let v = ler_json(bytes)?;
    Ok(v["textos"]
        .as_object()
        .into_iter()
        .flat_map(|t| t.values())
        .filter_map(Value::as_object)
        .flat_map(|o| o.keys().cloned())
        .collect())
}

/// Escolhe a língua com o `linguas.json` do jogo (`None` = o jogo não tem).
fn carregar(bytes: Option<&[u8]>) -> Result<(), String> {
    let v = match bytes {
        Some(b) => ler_json(b)?,
        None => Value::Null,
    };
    let base = curta(v["base"].as_str().unwrap_or("pt"));
    let vazio = serde_json::Map::new();
    let textos = v["textos"].as_object().unwrap_or(&vazio);
    let tem = |l: &str| textos.values().any(|t| t.get(l).is_some());
    ESTADO.with_borrow_mut(|e| {
        e.atual = if bytes.is_none() {
            String::new()
        } else if e.pedida.is_empty() || e.pedida == base {
            base
        } else if tem(&e.pedida) {
            e.pedida.clone()
        } else if tem("en") {
            "en".into()
        } else {
            base
        };
        e.textos = textos
            .iter()
            .filter_map(|(k, t)| {
                let n = t.get(&e.atual)?.as_str()?;
                (!n.trim().is_empty() && n.chars().count() <= MAX_LETRAS)
                    .then(|| (k.clone(), n.to_string()))
            })
            .collect();
    });
    Ok(())
}

/// Troca os textos que se leem. `true` = mudou alguma coisa.
fn na_cena(v: &mut Value, nome: bool) -> bool {
    match v {
        Value::Array(l) => l.iter_mut().fold(false, |m, x| na_cena(x, nome) | m),
        Value::Object(o) => {
            let mut mudou = false;
            for (k, x) in o.iter_mut() {
                let le = matches!(k.as_str(), "texto" | "titulo" | "quem" | "descricao")
                    || (nome && k == "nome");
                match x {
                    Value::String(s) if le => {
                        let t = traduzir(s);
                        if t != *s {
                            *s = t;
                            mudou = true;
                        }
                    }
                    // Só dentro destes é que `nome` é para ler.
                    _ => {
                        mudou |= na_cena(
                            x,
                            nome || matches!(k.as_str(), "itens" | "quests" | "armas"),
                        )
                    }
                }
            }
            mudou
        }
        _ => false,
    }
}

/// Uma cena que chega com o jogo já aberto (o editor), na língua em uso.
pub fn na_lingua(mut cena: Value) -> Value {
    na_cena(&mut cena, false);
    cena
}

/// Prepara a língua e devolve a cena traduzida, se houver o que traduzir. Um `linguas.json` estragado só avisa.
pub fn preparar(cena: &Value, arquivo: Option<Vec<u8>>) -> (Option<Value>, Option<String>) {
    let aviso = carregar(arquivo.as_deref()).err();
    let mut c = cena.clone();
    (na_cena(&mut c, false).then_some(c), aviso)
}

/// Uma tradução que não cabe (o texto de um botão, por exemplo) não pode impedir o jogo de abrir: a cena volta ao original.
pub fn desistir() {
    ESTADO.with_borrow_mut(|e| e.textos.clear());
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::pacote;
    use serde_json::json;

    const LINGUAS: &str = r#"{"base": "pt", "textos": {
        "Jogar": {"en": "Play", "es": "Jugar"},
        "Moedas: {moedas}": {"en": "Coins: {moedas}"},
        "Chave": {"en": "Key"}, "porta": {"en": "door"},
        "Olá": {"en": "Hello"}, "Longo": {"es": "Um texto de botão que passa de todas as medidas possíveis"}}}"#;

    fn abrir(lingua: &str, cena: &Value) -> pacote::Pacote {
        pedir(lingua);
        pacote::abrir_texto_com_assets(&cena.to_string(), |n| match n {
            ARQUIVO => Ok(LINGUAS.as_bytes().to_vec()),
            _ => Err("não há".into()),
        })
        .unwrap()
    }

    fn cena() -> Value {
        json!({"formato": 1, "estado": {
            "vars": {"moedas": 0}, "itens": {"chave": {"nome": "Chave", "max": 1}},
            "interface": [{"id": "a", "tipo": "botao", "texto": "Jogar", "w": 90, "h": 30},
                          {"id": "Jogar", "tipo": "texto", "texto": "Moedas: {moedas}"}]},
            "entidades": [{"id": 1, "nome": "porta", "Transform": {"x": 0, "y": 0}}]})
    }

    #[test]
    fn traduz_o_que_se_le_e_nunca_os_nomes_dos_objetos() {
        let p = abrir("en-US", &cena());
        let i = &p.cena.estado["interface"];
        assert_eq!(i[0]["texto"], "Play");
        assert_eq!(i[1]["texto"], "Coins: {moedas}");
        assert_eq!(i[1]["id"], "Jogar");
        assert_eq!(p.cena.estado["itens"]["chave"]["nome"], "Key");
        let nome = p
            .cena
            .ids()
            .into_iter()
            .find_map(|id| Some(p.cena.get(id)?.nome.clone()));
        assert_eq!(nome.as_deref(), Some("porta"));
        assert_eq!(
            (atual().as_str(), traduzir("Olá").as_str()),
            ("en", "Hello")
        );
    }

    #[test]
    fn a_lingua_que_falta_cai_no_ingles_e_a_original_nao_muda() {
        assert_eq!(
            abrir("fr", &cena()).cena.estado["interface"][0]["texto"],
            "Play"
        );
        for l in ["pt_BR", "pt", ""] {
            assert_eq!(
                abrir(l, &cena()).cena.estado["interface"][0]["texto"],
                "Jogar"
            );
            assert_eq!(atual(), "pt");
        }
        let es = abrir("es", &cena());
        assert_eq!(es.cena.estado["interface"][0]["texto"], "Jugar");
        assert_eq!(es.cena.estado["interface"][1]["texto"], "Moedas: {moedas}");
    }

    #[test]
    fn uma_traducao_que_nao_cabe_nao_impede_o_jogo_de_abrir() {
        let mut c = cena();
        c["estado"]["menus"] = json!({"inicio": "p", "telas": {"p": {"botoes": [{"texto": "Longo", "acao": "jogar"}]}}});
        // O menu só é lido depois de o pacote abrir; é ele que recusa.
        let p = abrir("es", &c);
        assert_eq!(
            p.cena.estado["menus"]["telas"]["p"]["botoes"][0]["texto"],
            "Longo"
        );
        assert!(
            p.avisos.iter().any(|a| a.contains("tradução")),
            "{:?}",
            p.avisos
        );
    }

    #[test]
    fn um_arquivo_estragado_so_avisa() {
        for ruim in ["{", "[]", r#"{"textos": 3}"#] {
            pedir("en");
            let p = pacote::abrir_texto_com_assets(&cena().to_string(), |n| match n {
                ARQUIVO => Ok(ruim.as_bytes().to_vec()),
                _ => Err("não há".into()),
            })
            .unwrap();
            assert_eq!(p.cena.estado["interface"][0]["texto"], "Jogar");
            assert!(p.avisos.iter().any(|a| a.contains(ARQUIVO)));
        }
        assert_eq!(
            do_jogo(LINGUAS.as_bytes())
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["en", "es"]
        );
    }
}
