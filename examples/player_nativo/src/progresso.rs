//! Cenas e progresso salvo. Sem SDL: a leitura do contrato, a passagem de variáveis entre cenas e o arquivo de save
//! são testáveis sozinhos.
//!
//! Contrato (tudo no `cena.json` principal, a primeira cena):
//! ```json
//! "id_jogo": "pulo-das-moedas",
//! "cenas": ["fase2", "fase3"],
//! "persistir": ["pontos", "vidas"]
//! ```
//! - `cenas`: nomes das outras cenas; cada uma é o arquivo `cenas/<nome>.json` (mesmo formato do `cena.json`).
//!   Nome: letras minúsculas, números, `_` e `-` (até 40); `principal` é reservado (é o `cena.json`, e serve de
//!   destino do `ir_para`). Todas são lidas e conferidas na carga do jogo.
//! - Regra: `{"ir_para":{"cena":"fase2"}}` troca de cena; `{"salvar":{}}` grava o progresso.
//! - `persistir`: variáveis (de `estado.vars`) que passam de uma cena para a próxima e vão para o save.
//!   Cena nova começa com as variáveis dela, e as persistidas recebem o valor que tinham.
//! - `id_jogo`: nome da pasta do save (letras, números, `_` e `-`). Sem ele o jogo não grava nada.
//! - `salvar_ao_trocar: false`: `ir_para` deixa de gravar sozinho; só `salvar` (regra ou script) grava. Serve a jogos
//!   com cena de menu, em que ir do menu para a fase 1 apagaria o progresso antes de o jogador o carregar.
//! - Só a cena principal define `tela`, `controles`, `menus`, `sons`, `botao_acao`, `cursor`, `cenas`, `persistir` e `id_jogo`:
//!   as outras cenas com essas chaves são recusadas (uma configuração só, sem surpresas).
//! - Save: `{"cena":"fase2","vars":{"pontos":12}}`; a cena vazia é a principal. Arquivo ilegível ou de outro jogo é
//!   ignorado (começa do zero); nunca trava o jogo.
use runtime_core::Cena;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub const MAX_CENAS: usize = 256;
pub const MAX_NOME: usize = 40;
pub const MAX_PERSISTIR: usize = 256;
const MAX_SAVE: u64 = 1024 * 1024;
const PREFIXO_DADOS: &str = "dados:";
const PROIBIDAS_NAS_EXTRAS: &[&str] = &[
    "tela",
    "controles",
    "menus",
    "sons",
    "botao_acao",
    "cenas",
    "persistir",
    "id_jogo",
    "salvar_ao_trocar",
    "cursor",
    "acoes",
    "pausa_padrao",
    "esc",
    "pausa_congela",
    "persistir_dados",
];

/// Nome de cena ou de jogo: `a-z`, `0-9`, `_`, `-` (e maiúsculas só no id do jogo).
pub fn nome_valido(n: &str, maiusculas: bool) -> bool {
    !n.is_empty()
        && n.chars().count() <= MAX_NOME
        && n.chars().all(|c| {
            c.is_ascii_lowercase()
                || c.is_ascii_digit()
                || c == '_'
                || c == '-'
                || (maiusculas && c.is_ascii_uppercase())
        })
}

fn tipo(v: &Value) -> &'static str {
    match v {
        Value::Number(_) => "número",
        Value::String(_) => "texto",
        Value::Bool(_) => "booleano",
        _ => "outro",
    }
}

fn lista_de_nomes(estado: &Value, chave: &str, max: usize) -> Result<Vec<String>, String> {
    let Some(v) = estado.get(chave) else {
        return Ok(Vec::new());
    };
    let arr = v
        .as_array()
        .ok_or_else(|| format!("estado.{chave}: precisa ser uma lista de nomes"))?;
    if arr.len() > max {
        return Err(format!("estado.{chave}: no máximo {max} itens"));
    }
    let mut saida: Vec<String> = Vec::new();
    for (i, n) in arr.iter().enumerate() {
        let n = n
            .as_str()
            .ok_or_else(|| format!("estado.{chave}[{i}]: precisa ser texto"))?;
        if saida.iter().any(|s| s == n) {
            return Err(format!("estado.{chave}[{i}]: \"{n}\" repetido"));
        }
        saida.push(n.to_string());
    }
    Ok(saida)
}

/// Como as outras cenas chamam o `cena.json` no `ir_para`: `"principal"`, ou `estado.nome_da_cena`.
pub fn nome_da_principal(estado: &Value) -> Result<String, String> {
    match estado.get("nome_da_cena") {
        None => Ok("principal".into()),
        Some(v) => v
            .as_str()
            .filter(|n| nome_valido(n, false))
            .map(str::to_string)
            .ok_or_else(|| {
                format!("estado.nome_da_cena: use a-z, 0-9, _ e - (até {MAX_NOME} letras)")
            }),
    }
}

/// `estado.cenas` da cena principal. Ausente = só uma cena.
pub fn ler_cenas(estado: &Value) -> Result<Vec<String>, String> {
    let l = lista_de_nomes(estado, "cenas", MAX_CENAS)?;
    let principal = nome_da_principal(estado)?;
    for (i, n) in l.iter().enumerate() {
        if *n == principal || !nome_valido(n, false) {
            return Err(format!(
                "estado.cenas[{i}]: \"{n}\" não é um nome válido (a-z, 0-9, _ e -, até {MAX_NOME})"
            ));
        }
    }
    Ok(l)
}

/// `estado.persistir`: cada nome precisa ser uma variável de `estado.vars` (número, texto ou booleano).
pub fn ler_persistir(estado: &Value) -> Result<Vec<String>, String> {
    let mut l = lista_de_nomes(estado, "persistir", MAX_PERSISTIR)?;
    for (i, n) in l.iter().enumerate() {
        let v = estado.get("vars").and_then(|v| v.get(n)).ok_or_else(|| {
            format!("estado.persistir[{i}]: variável \"{n}\" não existe em estado.vars")
        })?;
        if tipo(v) == "outro" {
            return Err(format!(
                "estado.persistir[{i}]: \"{n}\" precisa ser número, texto ou booleano"
            ));
        }
    }
    // `persistir_dados`: entradas de `estado.dados` guardadas no mesmo save, com o prefixo `dados:`.
    crate::dados::ler(estado)?;
    if estado.get("persistir_dados").is_some() {
        lista_de_nomes(estado, "persistir_dados", MAX_PERSISTIR)?;
    }
    if crate::dados::bytes_persistidos(estado) > 32 * 1024 {
        return Err(
            "estado.persistir_dados: as entradas persistidas passam de 32 KB (o save tem limite)"
                .into(),
        );
    }
    for n in crate::dados::nomes_persistidos(estado) {
        l.push(format!("{PREFIXO_DADOS}{n}"));
    }
    if l.len() > MAX_PERSISTIR {
        return Err(format!(
            "persistir + persistir_dados: no máximo {MAX_PERSISTIR} nomes"
        ));
    }
    Ok(l)
}

/// `estado.id_jogo` (opcional).
pub fn ler_id(estado: &Value) -> Result<Option<String>, String> {
    match estado.get("id_jogo") {
        None => Ok(None),
        Some(v) => {
            let n = v.as_str().filter(|n| nome_valido(n, true)).ok_or_else(|| {
                format!("estado.id_jogo: use letras, números, _ e - (até {MAX_NOME})")
            })?;
            Ok(Some(n.to_string()))
        }
    }
}

/// Cenas que não são a principal não podem trazer as configurações globais.
pub fn conferir_extra(estado: &Value, nome: &str) -> Result<(), String> {
    // Só a orientação é aceita: ela chega aqui copiada da cena principal (`tela::herdar_orientacao`).
    let so_orientacao = |v: &Value| {
        v.as_object()
            .is_some_and(|o| o.keys().all(|c| c == "orientacao"))
    };
    for k in PROIBIDAS_NAS_EXTRAS {
        if estado
            .get(k)
            .is_some_and(|v| *k != "tela" || !so_orientacao(v))
        {
            return Err(format!(
                "cena \"{nome}\": `estado.{k}` só vale no cena.json principal"
            ));
        }
    }
    Ok(())
}

/// Toda variável de `persistir` precisa existir, com o mesmo tipo, em cada cena extra (senão o valor se perderia
/// em silêncio ao passar por ela).
pub fn conferir_persistidas(
    estado_extra: &Value,
    nomes: &[String],
    cena: &str,
    principal: &Value,
) -> Result<(), String> {
    for n in nomes {
        if let Some(d) = n.strip_prefix(PREFIXO_DADOS) {
            let forma = |e: &Value| e.get("dados").and_then(|x| x.get(d)).map(|v| v.is_array());
            if forma(estado_extra) != forma(principal) {
                return Err(format!(
                    "cena \"{cena}\": o dado persistido \"{d}\" precisa existir em estado.dados, com a mesma forma (lista ou tabela) do cena.json principal"
                ));
            }
            continue;
        }
        let esperado = principal.get("vars").and_then(|v| v.get(n)).map(tipo);
        let achado = estado_extra.get("vars").and_then(|v| v.get(n)).map(tipo);
        if achado != esperado {
            return Err(format!(
                "cena \"{cena}\": a variável persistida \"{n}\" precisa existir em estado.vars com o mesmo tipo do cena.json principal"
            ));
        }
    }
    Ok(())
}

/// Valores atuais das variáveis persistidas.
pub fn capturar(cena: &Cena, nomes: &[String]) -> Map<String, Value> {
    let mut m = Map::new();
    for n in nomes {
        let fonte = match n.strip_prefix(PREFIXO_DADOS) {
            Some(d) => cena.estado.get("dados").and_then(|v| v.get(d)),
            None => cena.estado.get("vars").and_then(|v| v.get(n)),
        };
        if let Some(v) = fonte {
            m.insert(n.clone(), v.clone());
        }
    }
    m
}

/// Põe os valores guardados nas variáveis da cena. Só entra o que existe na cena com o mesmo tipo e, para número,
/// que seja finito: o resto é ignorado (a cena nova pode não usar todas as variáveis).
pub fn aplicar(cena: &mut Cena, nomes: &[String], vars: &Map<String, Value>) {
    for n in nomes {
        let Some(novo) = vars.get(n) else { continue };
        if let Some(d) = n.strip_prefix(PREFIXO_DADOS) {
            // Só entra se a cena tem o dado, com a mesma forma (lista ou tabela) e dentro dos limites.
            let mesma = cena
                .estado
                .get("dados")
                .and_then(|x| x.get(d))
                .is_some_and(|a| {
                    a.is_array() == novo.is_array() && a.is_object() == novo.is_object()
                });
            if mesma && crate::dados::validar(novo, d).is_ok() {
                let anterior = cena.estado["dados"][d].clone();
                cena.estado["dados"][d] = novo.clone();
                // O conjunto também precisa caber: se o save inflou os dados, a entrada fica como a cena trouxe.
                let total =
                    serde_json::to_string(&cena.estado["dados"]).map_or(usize::MAX, |t| t.len());
                if total > crate::dados::MAX_BYTES {
                    cena.estado["dados"][d] = anterior;
                }
            }
            continue;
        }
        let Some(atual) = cena.estado.get("vars").and_then(|v| v.get(n)) else {
            continue;
        };
        if tipo(atual) != tipo(novo) || novo.as_f64().is_some_and(|x| !x.is_finite()) {
            continue;
        }
        let novo = novo.clone();
        let _ = cena.var_definir(n, &novo);
    }
    crate::dados::sincronizar_tamanhos(cena);
}

/// Progresso gravado.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Save {
    /// Nome da cena (vazio = a principal).
    pub cena: String,
    pub vars: Map<String, Value>,
}

impl Save {
    pub fn para_json(&self) -> String {
        serde_json::json!({"cena": self.cena, "vars": self.vars}).to_string()
    }

    /// Lê o save; qualquer problema vira `None`. `cenas` são as cenas que o jogo conhece hoje: se uma atualização
    /// tirou a cena onde o jogador estava, ele volta à principal sem perder as variáveis.
    pub fn de_json(texto: &str, cenas: &[String]) -> Option<Save> {
        let v: Value = serde_json::from_str(texto).ok()?;
        let cena = v.get("cena")?.as_str()?;
        let cena = if cenas.iter().any(|c| c == cena) {
            cena.to_string()
        } else {
            String::new()
        };
        let vars = v.get("vars")?.as_object()?.clone();
        Some(Save { cena, vars })
    }
}

fn arquivo(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.save.json"))
}

/// Grava com arquivo temporário + renomear (queda de luz no meio não deixa save pela metade).
pub fn gravar(dir: &Path, id: &str, s: &Save) -> Result<(), String> {
    if !nome_valido(id, true) {
        return Err("id do jogo inválido".into());
    }
    let texto = s.para_json();
    if texto.len() as u64 > MAX_SAVE {
        return Err(format!(
            "save de {} KB passa do limite de {} KB (reduza os dados persistidos)",
            texto.len() / 1024,
            MAX_SAVE / 1024
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("pasta de save {}: {e}", dir.display()))?;
    let destino = arquivo(dir, id);
    let tmp = dir.join(format!("{id}.save.tmp"));
    std::fs::write(&tmp, texto).map_err(|e| format!("save {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &destino).map_err(|e| format!("save {}: {e}", destino.display()))
}

pub fn ler_save(dir: &Path, id: &str, cenas: &[String]) -> Option<Save> {
    let caminho = arquivo(dir, id);
    if std::fs::metadata(&caminho).ok()?.len() > MAX_SAVE {
        return None;
    }
    Save::de_json(&std::fs::read_to_string(caminho).ok()?, cenas)
}

pub fn existe(dir: &Path, id: &str) -> bool {
    arquivo(dir, id).is_file()
}

/// `estado.salvar_ao_trocar` (padrão: `true`).
pub fn ler_salvar_ao_trocar(estado: &Value) -> Result<bool, String> {
    match estado.get("salvar_ao_trocar") {
        None => Ok(true),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| "estado.salvar_ao_trocar: use true ou false".into()),
    }
}

pub fn apagar(dir: &Path, id: &str) {
    let _ = std::fs::remove_file(arquivo(dir, id));
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn cena(estado: Value) -> Cena {
        let mut c = Cena::nova();
        c.estado = estado;
        c
    }

    fn temp(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("motor-prog-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn nomes_de_cena_e_de_jogo() {
        assert!(nome_valido("fase-2_b", false));
        assert!(!nome_valido("Fase", false));
        assert!(nome_valido("Meu-Jogo", true));
        assert!(!nome_valido("", false));
        assert!(!nome_valido("a/b", true));
        assert!(!nome_valido("..", true));
        assert!(!nome_valido(&"a".repeat(41), false));
    }

    #[test]
    fn le_cenas_persistir_e_id() {
        let e = json!({"vars":{"p":1,"t":"x","b":true},"cenas":["fase2","fase3"],"persistir":["p","b"],"id_jogo":"Jogo-1"});
        assert_eq!(ler_cenas(&e).unwrap(), vec!["fase2", "fase3"]);
        assert_eq!(ler_persistir(&e).unwrap(), vec!["p", "b"]);
        assert_eq!(ler_id(&e).unwrap().as_deref(), Some("Jogo-1"));
        assert!(ler_cenas(&json!({})).unwrap().is_empty());
        assert_eq!(ler_id(&json!({})).unwrap(), None);
    }

    #[test]
    fn rejeita_contrato_ruim() {
        assert!(ler_cenas(&json!({"cenas":"fase2"})).is_err());
        assert!(ler_cenas(&json!({"cenas":["Fase 2"]})).is_err());
        assert!(ler_cenas(&json!({"cenas":["a","a"]})).is_err());
        assert!(ler_cenas(&json!({"cenas":["principal"]})).is_err());
        // O `cena.json` com outro nome libera "principal" para uma cena comum.
        let e = json!({"nome_da_cena": "menu", "cenas": ["principal"]});
        assert_eq!(ler_cenas(&e).unwrap(), ["principal"]);
        assert!(ler_cenas(&json!({"nome_da_cena": "menu", "cenas": ["menu"]})).is_err());
        assert!(nome_da_principal(&json!({"nome_da_cena": "Meu Menu"})).is_err());
        assert!(ler_cenas(&json!({"cenas":[1]})).is_err());
        let muitas: Vec<String> = (0..=MAX_CENAS).map(|i| format!("c{i}")).collect();
        assert!(ler_cenas(&json!({"cenas":muitas})).is_err());
        assert!(ler_persistir(&json!({"vars":{},"persistir":["x"]})).is_err());
        assert!(ler_persistir(&json!({"vars":{"x":[1]},"persistir":["x"]})).is_err());
        assert!(ler_id(&json!({"id_jogo":"../x"})).is_err());
        assert!(ler_id(&json!({"id_jogo":3})).is_err());
    }

    #[test]
    fn cena_extra_nao_traz_configuracao_global() {
        assert!(conferir_extra(&json!({"vars":{},"regras":[]}), "fase2").is_ok());
        let herdada = crate::tela::herdar_orientacao(
            r#"{"estado":{}}"#.into(),
            r#"{"estado":{"tela":{"orientacao":"vertical","modo":"expandir"}}}"#,
        );
        let herdada: Value = serde_json::from_str(&herdada).unwrap();
        assert!(conferir_extra(&herdada["estado"], "fase2").is_ok());
        assert!(conferir_extra(&json!({"tela": {"modo": "caber"}}), "fase2").is_err());
        for k in PROIBIDAS_NAS_EXTRAS {
            let e = json!({ *k: 1 });
            let m = conferir_extra(&e, "fase2").unwrap_err();
            assert!(m.contains(k) && m.contains("fase2"), "{m}");
        }
    }

    #[test]
    fn variavel_persistida_precisa_existir_na_cena_extra() {
        let nomes = vec!["pontos".to_string()];
        let p = json!({"vars":{"pontos":0}});
        assert!(conferir_persistidas(&json!({"vars":{"pontos":5}}), &nomes, "f2", &p).is_ok());
        assert!(conferir_persistidas(&json!({"vars":{}}), &nomes, "f2", &p).is_err());
        assert!(conferir_persistidas(&json!({"vars":{"pontos":"x"}}), &nomes, "f2", &p).is_err());
        assert!(conferir_persistidas(&json!({}), &nomes, "f2", &p).is_err());
    }

    #[test]
    fn variaveis_passam_para_a_cena_nova() {
        let nomes = vec![
            "pontos".to_string(),
            "nome".to_string(),
            "sumiu".to_string(),
        ];
        let antiga = cena(json!({"vars":{"pontos":12,"nome":"ana","sumiu":3}}));
        let m = capturar(&antiga, &nomes);
        assert_eq!(m.len(), 3);
        // A cena nova não tem "sumiu", e "nome" mudou de tipo: só "pontos" passa.
        let mut nova = cena(json!({"vars":{"pontos":0,"nome":7,"outra":9}}));
        aplicar(&mut nova, &nomes, &m);
        assert_eq!(nova.estado["vars"]["pontos"].as_f64(), Some(12.0));
        assert_eq!(nova.estado["vars"]["nome"], json!(7));
        assert_eq!(nova.estado["vars"]["outra"], json!(9));
        assert!(nova.estado["vars"].get("sumiu").is_none());
        // Só o que está em `persistir` entra.
        let mut c2 = cena(json!({"vars":{"pontos":0,"x":0}}));
        let mut m2 = Map::new();
        m2.insert("x".into(), json!(5));
        aplicar(&mut c2, &["pontos".to_string()], &m2);
        assert_eq!(c2.estado["vars"]["x"], json!(0));
    }

    #[test]
    fn save_ida_e_volta_e_apagar() {
        let d = temp("ida");
        let cenas = vec!["fase2".to_string()];
        let mut vars = Map::new();
        vars.insert("pontos".into(), json!(7));
        let s = Save {
            cena: "fase2".into(),
            vars,
        };
        assert!(ler_save(&d, "jogo", &cenas).is_none());
        gravar(&d, "jogo", &s).unwrap();
        assert_eq!(ler_save(&d, "jogo", &cenas), Some(s.clone()));
        // Gravar de novo troca o conteúdo e não deixa arquivo temporário.
        let s2 = Save {
            cena: String::new(),
            vars: Map::new(),
        };
        gravar(&d, "jogo", &s2).unwrap();
        assert_eq!(ler_save(&d, "jogo", &cenas), Some(s2));
        assert!(!d.join("jogo.save.tmp").exists());
        apagar(&d, "jogo");
        assert!(ler_save(&d, "jogo", &cenas).is_none());
        assert!(gravar(&d, "../x", &s).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn save_estragado_ou_de_cena_que_nao_existe_e_ignorado() {
        let cenas = vec!["fase2".to_string()];
        assert!(Save::de_json("não é json", &cenas).is_none());
        assert!(Save::de_json("{}", &cenas).is_none());
        // Uma atualização tirou a cena do save: volta à principal com as variáveis.
        let s = Save::de_json(r#"{"cena":"fase9","vars":{"moedas":7}}"#, &cenas).unwrap();
        assert_eq!((s.cena.as_str(), &s.vars["moedas"]), ("", &json!(7)));
        assert!(Save::de_json(r#"{"cena":"fase2","vars":[]}"#, &cenas).is_none());
        assert!(Save::de_json(r#"{"cena":"","vars":{"a":1}}"#, &cenas).is_some());
        let d = temp("estragado");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("j.save.json"), vec![b'x'; 70_000]).unwrap();
        assert!(ler_save(&d, "j", &cenas).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dados_persistidos_vao_e_voltam_pelo_save_e_so_na_mesma_forma() {
        let estado = json!({"vars": {"placar_tamanho": 0}, "dados": {"placar": [1, 2], "loja": {"a": 1}},
                            "persistir_dados": ["placar"]});
        let nomes = ler_persistir(&estado).unwrap();
        assert_eq!(nomes, vec!["dados:placar"]);
        let c = cena(estado.clone());
        let m = capturar(&c, &nomes);
        assert_eq!(m["dados:placar"], json!([1, 2]));
        let mut nova = cena(json!({"vars": {"placar_tamanho": 0}, "dados": {"placar": []}}));
        aplicar(&mut nova, &nomes, &m);
        assert_eq!(nova.estado["dados"]["placar"], json!([1, 2]));
        assert_eq!(nova.var_ler("placar_tamanho").unwrap().as_f64(), Some(2.0));
        // Forma diferente (tabela no lugar da lista) ou valor inválido no save: ignorado.
        let mut outra = cena(json!({"dados": {"placar": {}}}));
        aplicar(&mut outra, &nomes, &m);
        assert_eq!(outra.estado["dados"]["placar"], json!({}));
        let mut ruim = Map::new();
        ruim.insert("dados:placar".into(), json!([null]));
        let mut c3 = cena(json!({"dados": {"placar": [9]}}));
        aplicar(&mut c3, &nomes, &ruim);
        assert_eq!(c3.estado["dados"]["placar"], json!([9]));
        assert!(ler_persistir(&json!({"dados": {}, "persistir_dados": ["x"]})).is_err());
    }
}
