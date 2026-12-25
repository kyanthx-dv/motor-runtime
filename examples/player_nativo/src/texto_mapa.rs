//! Texto escrito no mapa (componente `Texto`): placas, nomes em cima dos personagens, números de dano.
//!
//! ```json
//! "Texto": {"texto": "Loja de {dono}", "tamanho": 14, "cor": [255,255,255], "fonte": "motor/padrao.ttf",
//!           "contorno": {"grossura": 2, "cor": [0,0,0]}, "dy": -20}
//! ```
//! Fica centrado no objeto (`dx`/`dy` afastam), cresce com o zoom da câmera e desenha por cima do mundo e por baixo da
//! interface. `so: true` mostra só o texto, sem a caixa do objeto. `{variavel}` vira o valor de `estado.vars`.
use crate::camera_vista::VistaCamera;
use crate::render::{Cor, RetF};
use crate::texto_ttf::{Fonte, TextoTtf};
use runtime_core::Cena;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

/// Tamanho máximo de um texto do mapa.
pub const MAX_LETRAS: usize = 200;
const CHAVES: &[&str] = &[
    "texto", "tamanho", "cor", "fonte", "contorno", "dx", "dy", "abreviar", "brilho", "so",
];

#[derive(Debug, Clone, PartialEq)]
pub struct TextoMapa {
    pub texto: String,
    pub tamanho: f32,
    pub cor: Cor,
    pub fonte: String,
    pub contorno: Option<crate::contorno::Contorno>,
    pub desvio: (f64, f64),
    /// 1000 aparece como 1K.
    pub abreviar: bool,
    pub brilho: Option<crate::brilho::Brilho>,
}

pub fn ler(v: &Value, onde: &str) -> Result<TextoMapa, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: Texto precisa ser um objeto com `texto`"))?;
    if let Some(k) = m.keys().find(|k| !CHAVES.contains(&k.as_str())) {
        return Err(format!("{onde}: Texto não tem a chave \"{k}\""));
    }
    if m.get("so").is_some_and(|v| !v.is_boolean()) {
        return Err(format!("{onde}: Texto.so é true ou false"));
    }
    let texto = match m.get("texto") {
        Some(Value::String(s)) if s.chars().count() <= MAX_LETRAS => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => return Err(format!("{onde}: Texto.texto precisa ter até 200 letras")),
    };
    let numero = |k: &str, padrao: f64, min: f64, max: f64| match m.get(k) {
        None => Ok(padrao),
        Some(v) => v
            .as_f64()
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| format!("{onde}: Texto.{k} vai de {min} a {max}")),
    };
    let cor = match m.get("cor") {
        None => Cor(255, 255, 255),
        Some(v) => {
            let c: Option<Vec<u8>> = v.as_array().and_then(|a| {
                a.iter()
                    .map(|n| n.as_f64().map(|n| n.clamp(0.0, 255.0).round() as u8))
                    .collect()
            });
            match c.as_deref() {
                Some([r, g, b]) => Cor(*r, *g, *b),
                _ => return Err(format!("{onde}: Texto.cor é [r, g, b]")),
            }
        }
    };
    Ok(TextoMapa {
        texto,
        tamanho: numero("tamanho", 16.0, 4.0, 200.0)? as f32,
        cor,
        fonte: match m.get("fonte") {
            None => crate::pacote::FONTE_PADRAO.to_string(),
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            Some(_) => return Err(format!("{onde}: Texto.fonte é o caminho de uma fonte")),
        },
        contorno: m
            .get("contorno")
            .map(|c| crate::contorno::ler(c, &format!("{onde}.Texto.contorno")))
            .transpose()?,
        desvio: (
            numero("dx", 0.0, -2000.0, 2000.0)?,
            numero("dy", 0.0, -2000.0, 2000.0)?,
        ),
        brilho: m
            .get("brilho")
            .map(|b| crate::brilho::ler(b, &format!("{onde}.Texto.brilho"), true))
            .transpose()?,
        abreviar: match m.get("abreviar") {
            None => false,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("{onde}: Texto.abreviar é true ou false"))?,
        },
    })
}

/// O objeto é só o texto (`"so": true`): a caixa dele não se desenha. Cenas antigas do editor diziam isto com
/// `Aparencia.opacidade: 0`.
pub fn so_texto(e: &runtime_core::Entidade) -> bool {
    let Some(t) = e.componente("Texto") else {
        return false;
    };
    t["so"] == true
        || e.componente("Aparencia")
            .is_some_and(|a| a["opacidade"] == 0)
}

/// Fontes usadas pelos textos da cena e dos modelos. Erro de escrita aparece aqui, na carga.
pub fn fontes(cena: &Cena) -> Result<Vec<String>, String> {
    let mut v = Vec::new();
    let da_cena = cena
        .query(&["Texto"])
        .into_iter()
        .filter_map(|id| Some((format!("entidade {id}"), cena.get(id)?.componente("Texto")?)));
    let dos_modelos = crate::nascer::partes(&cena.estado)
        .filter_map(|e| Some(("estado.modelos".to_string(), e.get("Texto")?.clone())));
    for (onde, t) in da_cena.chain(dos_modelos) {
        let f = ler(&t, &onde)?.fonte;
        if !v.contains(&f) {
            v.push(f);
        }
    }
    Ok(v)
}

/// Os textos do quadro, em pixels da tela lógica. Cada letra do contorno vem antes da letra. `vista` é a câmera da camada do objeto; `opacidade` é a do objeto:
/// o texto some junto com ele.
pub fn montar(
    cena: &Cena,
    vista: impl Fn(u64) -> Option<VistaCamera>,
    fontes: &HashMap<String, Arc<Fonte>>,
    tela: (f32, f32),
    opacidade: impl Fn(u64) -> f64,
    tempo: f64,
) -> Vec<(TextoTtf, u8)> {
    let mut saida = Vec::new();
    for id in cena.query(&["Transform", "Texto"]) {
        let Some(t) = cena.get(id).and_then(|e| e.componente("Texto")) else {
            continue;
        };
        let Ok(t) = ler(&t, "") else { continue };
        let (Some(x), Some(y), Some(f)) = (
            cena.numero(id, "Transform", "x"),
            cena.numero(id, "Transform", "y"),
            fontes.get(&t.fonte),
        ) else {
            continue;
        };
        // Camada escondida: o texto some com ela.
        let Some(cam) = vista(id) else { continue };
        let a = (opacidade(id).clamp(0.0, 1.0) * 255.0).round() as u8;
        if a == 0 {
            continue;
        }
        let p = cam.retangulo(RetF {
            x: (x + t.desvio.0) as f32,
            y: (y + t.desvio.1) as f32,
            w: 1.0,
            h: 1.0,
        });
        // Meio ponto de cada vez: o zoom suave não cria uma textura de letra por quadro.
        let px = ((t.tamanho * p.w * 2.0).round() / 2.0).clamp(4.0, 300.0);
        let mut texto = crate::hud_jogo::trocar_variaveis(&t.texto, &cena.estado);
        if t.abreviar {
            texto = crate::hud_jogo::abreviar_texto(&texto);
        }
        let largura = f.avanco(&texto, px);
        let (x, y) = (p.x - largura / 2.0, p.y - px * 0.6);
        if x > tela.0 || x + largura < 0.0 || y > tela.1 || y + px * 1.3 < 0.0 {
            continue;
        }
        let letra = TextoTtf {
            fonte: t.fonte,
            texto,
            x,
            y,
            tamanho: px,
            cor: t.cor,
            traco: None,
        };
        if let Some(b) = t.brilho.filter(crate::brilho::Brilho::aparece) {
            let n = |i: usize| b.cor[i].round().clamp(0.0, 255.0) as u8;
            let halo = TextoTtf {
                cor: Cor(n(0), n(1), n(2)),
                traco: Some((b.tamanho as f32 * p.w, crate::contorno::Lado::Brilho)),
                ..letra.clone()
            };
            let forca = f64::from(a) * b.forca_agora(tempo);
            saida.push((halo, forca.round() as u8));
        }
        if let Some(c) = t.contorno {
            let n = |i: usize| c.cor[i].round().clamp(0.0, 255.0) as u8;
            let traco = TextoTtf {
                cor: Cor(n(0), n(1), n(2)),
                traco: Some((c.grossura as f32 * p.w, c.lado)),
                ..letra.clone()
            };
            saida.push((traco, a));
        }
        saida.push((letra, a));
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_com_padroes_e_recusa_o_errado() {
        let t = ler(&json!({"texto": "Oi"}), "e").unwrap();
        assert_eq!((t.tamanho, t.cor), (16.0, Cor(255, 255, 255)));
        assert!(ler(&json!({}), "e").is_err());
        assert!(ler(&json!({"texto": "a", "tamanho": 900}), "e").is_err());
        assert!(ler(&json!({"texto": "a", "cores": 1}), "e").is_err());
    }
}
