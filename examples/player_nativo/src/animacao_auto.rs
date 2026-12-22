//! Animação por estados (opcional, em cima do componente `Animacao` do core): estado automático pelo movimento,
//! animação forçada por regra e eventos em quadros específicos. Sem SDL.
//!
//! ```json
//! "Animacao": {"atual": "parado",
//!   "auto": {"parado": "parado", "andando": "andar", "subindo": "pulo", "caindo": "queda"},
//!   "animacoes": {
//!     "parado": {"linha": 0, "quadros": 4, "fps": 6},
//!     "andar":  {"linha": 1, "quadros": 6, "fps": 12},
//!     "pulo":   {"linha": 2, "quadros": 2, "fps": 8},
//!     "queda":  {"linha": 3, "quadros": 2, "fps": 8},
//!     "ataque": {"linha": 4, "quadros": 6, "fps": 14, "repetir": false, "eventos": {"3": "golpe"}}}}
//! ```
//! - `auto` (opcional): a cada passo o player escolhe a animação pela velocidade (`Velocity`): `subindo` (vy < -30),
//!   `caindo` (vy > 60), `andando` (|vx| > 10) ou `parado`. Estado que falta no `auto` cai em `parado`; sem `parado`
//!   a animação não muda. Sem `auto`, nada é trocado sozinho (como antes).
//! - Ação de regra `{"animar": {"alvo": "a", "nome": "ataque"}}`: toca essa animação por cima do `auto`. Se ela tem
//!   `"repetir": false`, ao terminar o `auto` volta sozinho; se repete, segue até `{"animar": {"alvo": "a", "nome": "auto"}}`.
//! - `eventos` (dentro de uma animação): `{"3": "golpe"}` dispara, ao entrar no quadro 3, o evento de regra
//!   `{"evento": "componente", "nome": "animacao.golpe", "a": {"etiqueta": "..."}}` (`a` = a entidade que animou).
use runtime_core::Cena;
use serde_json::Value;

const ANDANDO: f64 = 10.0;
const SUBINDO: f64 = -30.0;
const CAINDO: f64 = 60.0;

/// Estado pelo movimento: `"subindo" | "caindo" | "andando" | "parado"`.
pub fn estado_pelo_movimento(vx: f64, vy: f64) -> &'static str {
    if vy < SUBINDO {
        "subindo"
    } else if vy > CAINDO {
        "caindo"
    } else if vx.abs() > ANDANDO {
        "andando"
    } else {
        "parado"
    }
}

/// Escolhe a animação das entidades com `Animacao.auto` (chamar ANTES do passo do core).
pub fn antes(cena: &mut Cena) {
    for id in cena.query(&["Animacao"]) {
        let Some(a) = cena.get(id).and_then(|e| e.componente("Animacao")) else {
            continue;
        };
        let Some(auto) = a.get("auto").and_then(Value::as_object) else {
            continue;
        };
        if a.get("_forca") == Some(&Value::Bool(true)) {
            let terminou = a.get("terminou") == Some(&Value::Bool(true));
            if !terminou {
                continue;
            }
            cena.definir_livre(id, "Animacao", "_forca", Value::Bool(false));
        }
        let vx = cena.numero(id, "Velocity", "vx").unwrap_or(0.0);
        let vy = cena.numero(id, "Velocity", "vy").unwrap_or(0.0);
        let estado = estado_pelo_movimento(vx, vy);
        let nome = auto
            .get(estado)
            .or_else(|| auto.get("parado"))
            .and_then(Value::as_str);
        let Some(nome) = nome else { continue };
        let existe = a.get("animacoes").and_then(|m| m.get(nome)).is_some();
        if existe && a.get("atual").and_then(Value::as_str) != Some(nome) {
            cena.definir_valor(id, "Animacao", "atual", &Value::from(nome));
        }
    }
}

/// Toca `nome` na entidade por cima do `auto` (`"auto"` devolve o controle ao automático). Animação que não existe
/// é ignorada. Devolve se mudou algo.
pub fn forcar(cena: &mut Cena, id: u64, nome: &str) -> bool {
    let Some(a) = cena.get(id).and_then(|e| e.componente("Animacao")) else {
        return false;
    };
    if nome == "auto" {
        return cena.definir_livre(id, "Animacao", "_forca", Value::Bool(false));
    }
    if a.get("animacoes").and_then(|m| m.get(nome)).is_none() {
        return false;
    }
    // Recomeça mesmo se já for essa (ataque de novo): troca o `_ult` para o core zerar o tempo.
    cena.definir_livre(id, "Animacao", "_ult", Value::Null);
    cena.definir_livre(id, "Animacao", "terminou", Value::Bool(false));
    cena.definir_livre(id, "Animacao", "_forca", Value::Bool(true));
    cena.definir_livre(id, "Animacao", "atual", Value::from(nome))
}

/// Eventos de quadro do passo que acabou de rodar (chamar DEPOIS do passo do core):
/// `("componente", {"nome": "animacao.golpe", "entidade": id})`.
pub fn depois(cena: &mut Cena) -> Vec<(String, Value)> {
    let mut eventos = Vec::new();
    for id in cena.query(&["Animacao"]) {
        let Some(a) = cena.get(id).and_then(|e| e.componente("Animacao")) else {
            continue;
        };
        let (Some(atual), Some(quadro)) = (
            a.get("atual").and_then(Value::as_str),
            a.get("quadro").and_then(Value::as_f64),
        ) else {
            continue;
        };
        let marca = format!("{atual}:{quadro}");
        if a.get("_ev").and_then(Value::as_str) == Some(marca.as_str()) {
            continue;
        }
        let nome_evento = a
            .get("animacoes")
            .and_then(|m| m.get(atual))
            .and_then(|d| d.get("eventos"))
            .and_then(|e| e.get(format!("{}", quadro as i64)))
            .and_then(Value::as_str)
            .map(str::to_string);
        cena.definir_livre(id, "Animacao", "_ev", Value::from(marca));
        if let Some(n) = nome_evento {
            eventos.push((
                "componente".to_string(),
                serde_json::json!({"nome": format!("animacao.{n}"), "entidade": id}),
            ));
        }
    }
    eventos
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn heroi(vx: f64, vy: f64, extra: Value) -> (Cena, u64) {
        let mut c = Cena::nova();
        let mut a = json!({"atual": "parado",
            "auto": {"parado": "parado", "andando": "andar", "caindo": "queda"},
            "animacoes": {
                "parado": {"linha": 0, "quadros": 2, "fps": 10},
                "andar": {"linha": 1, "quadros": 4, "fps": 10},
                "queda": {"linha": 2, "quadros": 2, "fps": 10},
                "ataque": {"linha": 3, "quadros": 4, "fps": 10, "repetir": false, "eventos": {"2": "golpe"}}}});
        if let Value::Object(e) = extra {
            for (k, v) in e {
                a[k] = v;
            }
        }
        let id = c
            .create(&json!({"nome": "heroi", "Transform": {"x": 0, "y": 0}, "Velocity": {"vx": vx, "vy": vy}, "Animacao": a}))
            .unwrap();
        (c, id)
    }

    fn atual(c: &Cena, id: u64) -> String {
        c.get(id).unwrap().componente("Animacao").unwrap()["atual"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn estados_pelo_movimento() {
        assert_eq!(estado_pelo_movimento(0.0, 0.0), "parado");
        assert_eq!(estado_pelo_movimento(100.0, 0.0), "andando");
        assert_eq!(estado_pelo_movimento(-100.0, 20.0), "andando");
        assert_eq!(estado_pelo_movimento(0.0, -200.0), "subindo");
        assert_eq!(estado_pelo_movimento(50.0, 300.0), "caindo");
    }

    #[test]
    fn auto_troca_e_cai_em_parado_quando_falta() {
        let (mut c, id) = heroi(120.0, 0.0, json!({}));
        antes(&mut c);
        assert_eq!(atual(&c, id), "andar");
        c.definir_numero(id, "Velocity", "vy", -300.0); // `subindo` não está no auto: cai em `parado`
        antes(&mut c);
        assert_eq!(atual(&c, id), "parado");
    }

    #[test]
    fn sem_auto_nada_muda() {
        let (mut c, id) = heroi(120.0, 0.0, json!({"auto": null}));
        antes(&mut c);
        assert_eq!(atual(&c, id), "parado");
    }

    #[test]
    fn forcada_segura_o_auto_ate_terminar() {
        let (mut c, id) = heroi(120.0, 0.0, json!({}));
        assert!(forcar(&mut c, id, "ataque"));
        assert!(!forcar(&mut c, id, "nao_existe"));
        for _ in 0..10 {
            antes(&mut c);
            c.animacao(1.0 / 60.0);
        }
        assert_eq!(
            atual(&c, id),
            "ataque",
            "ainda tocando: o auto não interfere"
        );
        for _ in 0..40 {
            c.animacao(1.0 / 60.0);
        }
        antes(&mut c);
        assert_eq!(atual(&c, id), "andar", "terminou: o auto voltou");
    }

    #[test]
    fn forcar_auto_solta_a_animacao_que_repete() {
        let (mut c, id) = heroi(0.0, 0.0, json!({}));
        forcar(&mut c, id, "queda");
        antes(&mut c);
        assert_eq!(atual(&c, id), "queda");
        forcar(&mut c, id, "auto");
        antes(&mut c);
        assert_eq!(atual(&c, id), "parado");
    }

    #[test]
    fn evento_dispara_uma_vez_ao_entrar_no_quadro() {
        let (mut c, id) = heroi(0.0, 0.0, json!({}));
        forcar(&mut c, id, "ataque");
        let mut nomes = Vec::new();
        for _ in 0..60 {
            c.animacao(1.0 / 60.0);
            for (_, d) in depois(&mut c) {
                nomes.push((
                    d["nome"].as_str().unwrap().to_string(),
                    d["entidade"].as_u64().unwrap(),
                ));
            }
        }
        assert_eq!(nomes, vec![("animacao.golpe".to_string(), id)]);
    }
}
