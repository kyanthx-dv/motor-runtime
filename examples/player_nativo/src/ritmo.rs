//! Velocidade do tempo de um objeto só (`Ritmo`): câmera lenta num inimigo, congelar um, acelerar outro.
//!
//! ```json
//! {"nome": "lobo", ..., "Ritmo": {"valor": 0.5}}
//! {"ritmo": {"alvo": "b", "valor": 0.3, "duracao": 2}}   // ação de regra; sem `duracao`, fica
//! ```
//! - `valor` de 0 (parado) a 4; 1 é o normal. Vale para o movimento e a física, a animação, a IA, as armas que ele usa
//!   e o script dele (`dt`, `a_cada` e `esperar`). A `Velocity` não muda: é o tempo que passa mais devagar.
//! - Não vale para efeitos visuais (`interpolar`, `tingir`), sons e textos. O jogo inteiro: ação `velocidade`.
//! - Nos scripts: `e:ritmo(0.3, 2)`, e o mesmo em pais, filhos e outros objetos.
use runtime_core::Cena;
use serde_json::{json, Value};

pub const COMPONENTE: &str = "Ritmo";
pub const VALOR_MAX: f64 = 4.0;
pub const DUR_MIN: f64 = 0.01;
pub const DUR_MAX: f64 = 3600.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pedido {
    pub valor: f64,
    pub duracao: Option<f64>,
}

pub fn conferir(valor: f64, duracao: Option<f64>) -> Result<Pedido, String> {
    if !(0.0..=VALOR_MAX).contains(&valor) {
        return Err(format!("ritmo: `valor` vai de 0 a {VALOR_MAX}"));
    }
    if duracao.is_some_and(|d| !(DUR_MIN..=DUR_MAX).contains(&d)) {
        return Err(format!(
            "ritmo: `duracao` vai de {DUR_MIN} a {DUR_MAX} segundos"
        ));
    }
    Ok(Pedido { valor, duracao })
}

/// Muda o ritmo de um objeto. Com duração, volta depois ao que era antes do primeiro pedido.
pub fn aplicar(cena: &mut Cena, id: u64, p: Pedido) {
    let Some(e) = cena.get(id) else { return };
    let volta = e
        .componente(COMPONENTE)
        .and_then(|r| r.get("_volta").and_then(Value::as_f64))
        .unwrap_or_else(|| cena.ritmo(id));
    let novo = match p.duracao {
        Some(d) => json!({"valor": p.valor, "_falta": d, "_volta": volta}),
        None => json!({"valor": p.valor}),
    };
    cena.anexar(id, COMPONENTE, novo);
}

/// Conta o tempo dos pedidos com duração (tempo do jogo, não o do objeto).
pub fn antes(cena: &mut Cena, dt: f64) {
    for id in cena.query(&[COMPONENTE]) {
        let Some(falta) = cena.numero(id, COMPONENTE, "_falta") else {
            continue;
        };
        if falta - dt > 1e-9 {
            cena.definir_numero(id, COMPONENTE, "_falta", falta - dt);
        } else {
            let volta = cena.numero(id, COMPONENTE, "_volta").unwrap_or(1.0);
            cena.anexar(id, COMPONENTE, json!({"valor": volta}));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn um(ritmo: Value) -> (Cena, u64) {
        let mut c = Cena::nova();
        let mut o = json!({"nome": "o", "Transform": {"x": 0, "y": 0}});
        if !ritmo.is_null() {
            o["Ritmo"] = ritmo;
        }
        let id = c.create(&o).unwrap();
        (c, id)
    }

    #[test]
    fn com_duracao_volta_ao_que_era() {
        let (mut c, id) = um(json!({"valor": 2}));
        let p = |v, d| conferir(v, Some(d)).unwrap();
        aplicar(&mut c, id, p(0.5, 0.2));
        assert_eq!(c.ritmo(id), 0.5);
        antes(&mut c, 0.1);
        // Outro pedido a meio não faz esquecer o ritmo do começo.
        aplicar(&mut c, id, p(0.0, 0.2));
        antes(&mut c, 0.1);
        assert_eq!(c.ritmo(id), 0.0);
        antes(&mut c, 0.1);
        assert_eq!(c.ritmo(id), 2.0);
    }

    #[test]
    fn sem_duracao_fica_e_sem_componente_nasce() {
        let (mut c, id) = um(Value::Null);
        aplicar(&mut c, id, conferir(0.3, None).unwrap());
        antes(&mut c, 10.0);
        assert_eq!(c.ritmo(id), 0.3);
    }

    #[test]
    fn limites() {
        assert!(conferir(0.0, None).is_ok());
        assert!(conferir(-0.1, None).is_err());
        assert!(conferir(4.1, None).is_err());
        assert!(conferir(f64::NAN, None).is_err());
        assert!(conferir(1.0, Some(0.0)).is_err());
    }
}
