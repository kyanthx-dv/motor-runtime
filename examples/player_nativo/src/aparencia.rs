//! Componente `Aparencia`: como o objeto é desenhado, seja `Sprite` ou `Retangulo`. Sem SDL.
//!
//! ```json
//! "Retangulo": {"w": 40, "h": 40, "cor": [255, 255, 255]},
//! "Aparencia": {"imagem": "motor/circulo.png", "cor": [160, 60, 220], "alfa": 0.8, "rot": 0.3}
//! ```
//! - `imagem` (só com `Retangulo`): PNG esticado no tamanho do retângulo. Há imagens brancas dentro do player
//!   (`recursos.rs`): `motor/quadrado.png`, `motor/circulo.png`, `motor/aro.png`, `motor/arredondado.png`.
//! - `cor`: num `Sprite` **multiplica** a imagem (branco = igual); num `Retangulo` é a cor dele.
//! - `modo`: `pintar` (padrão) ou `cobrir`: a `cor` cobre o desenho inteiro, só a silhueta fica; `forca` (0 a 1) diz
//!   quanto. Serve para o que `pintar` não alcança (um desenho preto) e para o brilho branco de dano.
//! - `arco_iris`: segundos de uma volta inteira na roda de cores (0 = desligado).
//! - `alfa` (0 a 1), `rot` (radianos) e `escala` (1 = normal).
//!
//! Tudo muda em jogo com `interpolar` (`Aparencia.cor`, `Aparencia.cobrir`, `Aparencia.forca`, `Aparencia.arco_iris`,
//! `Aparencia.alfa`, `Aparencia.rot`, `Aparencia.escala`) ou, mais curto, `colorir`, `cobrir` e `arco_iris`.
use crate::transicoes::Aparencia;
use runtime_core::Cena;
use serde_json::Value;
use std::collections::HashMap;

pub const COMPONENTE: &str = "Aparencia";

/// `Aparencia` de um objeto: o começo de tudo que as transições mudam, e a imagem do `Retangulo`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Base {
    pub visual: Aparencia,
    pub imagem: Option<String>,
}

pub fn ler(v: &Value, onde: &str) -> Result<Base, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: Aparencia precisa ser um objeto"))?;
    let mut b = Base::default();
    let num = |k: &str, min: f64, max: f64, padrao: f64| match m.get(k) {
        None => Ok(padrao),
        Some(v) => v
            .as_f64()
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| format!("{onde}: Aparencia.{k} é um número de {min} a {max}")),
    };
    for (k, v) in m {
        match k.as_str() {
            "alfa" | "rot" | "escala" | "forca" | "arco_iris" => {}
            // O editor já escreveu isto nos objetos de texto: hoje é `Texto.so` (ver `texto_mapa::so_texto`).
            "opacidade" => {}
            // Desligada, fica guardada na cena sem fazer nada (`e.ligar("aparencia")` liga em jogo).
            "ligado" => {
                b.visual.desligada = !v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: Aparencia.ligado é true ou false"))?;
            }
            "modo" => {
                b.visual.cobrir = match v.as_str() {
                    Some("pintar") => false,
                    Some("cobrir") => true,
                    _ => return Err(format!("{onde}: Aparencia.modo é pintar ou cobrir")),
                }
            }
            "cor" => {
                let c: Vec<f64> = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_f64)
                    .filter(|n| (0.0..=255.0).contains(n))
                    .collect();
                let c: [f64; 3] = c.try_into().map_err(|_| {
                    format!("{onde}: Aparencia.cor é [r, g, b] com números de 0 a 255")
                })?;
                b.visual.propria = Some(c);
            }
            "imagem" => {
                let a = v
                    .as_str()
                    .filter(|a| a.to_ascii_lowercase().ends_with(".png"))
                    .ok_or_else(|| {
                        format!("{onde}: Aparencia.imagem é o caminho de um PNG em assets/")
                    })?;
                runtime_core::sprite::validar_caminho(a)
                    .map_err(|e| format!("{onde}: Aparencia.imagem: {e}"))?;
                b.imagem = Some(a.to_string());
            }
            _ => return Err(format!("{onde}: Aparencia não tem o campo \"{k}\"")),
        }
    }
    b.visual.alfa = num("alfa", 0.0, 1.0, 1.0)?;
    b.visual.rot = num("rot", -1.0e6, 1.0e6, 0.0)?;
    b.visual.escala = num("escala", 0.0, 100.0, 1.0)?;
    b.visual.forca = num("forca", 0.0, 1.0, 1.0)?;
    b.visual.arco_iris = num("arco_iris", 0.0, 600.0, 0.0)?;
    Ok(b)
}

/// A `Aparencia` de cada objeto da cena que tem uma.
pub fn bases(cena: &Cena) -> Result<HashMap<u64, Base>, String> {
    let mut r = HashMap::new();
    for id in cena.ids() {
        if let Some(b) = base_de(cena, id)? {
            r.insert(id, b);
        }
    }
    Ok(r)
}

/// A `Aparencia` e o `Contorno` de um objeto só.
pub fn base_de(cena: &Cena, id: u64) -> Result<Option<Base>, String> {
    let Some(e) = cena.get(id) else {
        return Ok(None);
    };
    let (ap, traco) = (
        e.componente(COMPONENTE),
        e.componente(crate::contorno::COMPONENTE),
    );
    if ap.is_none() && traco.is_none() {
        return Ok(None);
    }
    let mut b = match ap {
        Some(v) => ler(&v, &format!("entidade {id}"))?,
        None => Base::default(),
    };
    if let Some(t) = traco {
        b.visual.traco = Some(crate::contorno::ler(
            &t,
            &format!("entidade {id}: Contorno"),
        )?);
    }
    Ok(Some(b))
}

/// `"#3A60BE"` -> `[58, 96, 190]`.
pub fn cor_hex(t: &str) -> Option<[u8; 3]> {
    let h = t
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// Troca as cores `"#RRGGBB"` da cena por `[r, g, b]`, em qualquer chave que comece por `cor`. Os textos e os dados do
/// dev (`vars`, `dados`) ficam como estão.
pub fn abrir_cores(v: &mut Value) {
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                match x {
                    Value::String(t) if k.starts_with("cor") => {
                        if let Some(c) = cor_hex(t) {
                            *x = serde_json::json!(c);
                        }
                    }
                    _ if k == "vars" || k == "dados" => {}
                    _ => abrir_cores(x),
                }
            }
        }
        Value::Array(l) => l.iter_mut().for_each(abrir_cores),
        _ => {}
    }
}

/// Imagens usadas, sem repetir e em ordem.
pub fn imagens(bases: &HashMap<u64, Base>) -> Vec<String> {
    let mut v: Vec<String> = bases.values().filter_map(|b| b.imagem.clone()).collect();
    v.sort();
    v.dedup();
    v
}

/// Cor da roda (saturação e brilho cheios) no instante `t`, com uma volta a cada `periodo` segundos.
pub fn arco_iris(t: f64, periodo: f64) -> [f64; 3] {
    let h = (t / periodo.max(0.01)).rem_euclid(1.0) * 6.0;
    let x = 255.0 * (1.0 - (h % 2.0 - 1.0).abs());
    match h as u8 {
        0 => [255.0, x, 0.0],
        1 => [x, 255.0, 0.0],
        2 => [0.0, 255.0, x],
        3 => [0.0, x, 255.0],
        4 => [x, 0.0, 255.0],
        _ => [255.0, 0.0, x],
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_e_recusa_com_o_campo_certo() {
        let b = ler(
            &json!({"imagem": "motor/circulo.png", "cor": [160, 60, 220], "modo": "cobrir", "forca": 0.5}),
            "x",
        )
        .unwrap();
        assert_eq!(b.visual.propria, Some([160.0, 60.0, 220.0]));
        assert!(b.visual.cobrir && b.visual.forca == 0.5);
        assert_eq!(ler(&json!({}), "x").unwrap(), Base::default());
        for (ruim, campo) in [
            (json!({"cor": [1, 2]}), "cor"),
            (json!({"cor": [1, 2, 300]}), "cor"),
            (json!({"modo": "x"}), "modo"),
            (json!({"alfa": 2}), "alfa"),
            (json!({"imagem": "../x.png"}), "imagem"),
            (json!({"nada": 1}), "nada"),
        ] {
            let e = ler(&ruim, "x").unwrap_err();
            assert!(e.contains(campo), "{ruim}: {e}");
        }
    }

    #[test]
    fn cores_em_hexadecimal_abrem_so_onde_sao_cores() {
        let mut v = json!({"cor": "#3A60be", "filhos": [{"cor_texto": "#FFFFFF", "texto": "#000000"}],
            "vars": {"cor": "#000000"}, "cor2": "azul"});
        abrir_cores(&mut v);
        assert_eq!(
            v,
            json!({"cor": [58, 96, 190], "filhos": [{"cor_texto": [255, 255, 255], "texto": "#000000"}],
                "vars": {"cor": "#000000"}, "cor2": "azul"})
        );
        assert!(cor_hex("#12345").is_none() && cor_hex("#12345é").is_none());
    }

    #[test]
    fn arco_iris_passa_por_todas_as_cores_e_da_a_volta() {
        assert_eq!(arco_iris(0.0, 6.0), [255.0, 0.0, 0.0]);
        assert_eq!(arco_iris(1.0, 6.0), [255.0, 255.0, 0.0]);
        assert_eq!(arco_iris(2.0, 6.0), [0.0, 255.0, 0.0]);
        assert_eq!(arco_iris(4.0, 6.0), [0.0, 0.0, 255.0]);
        assert_eq!(arco_iris(6.0, 6.0), arco_iris(0.0, 6.0));
        assert!(arco_iris(1.0, 0.0).iter().all(|c| c.is_finite()));
    }
}
