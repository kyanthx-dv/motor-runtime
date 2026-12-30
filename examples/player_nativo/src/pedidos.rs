//! Pedidos dos scripts que mexem no jogo todo: trocar de cena, falar, pausar, efeitos de tela, partículas, câmera e
//! salvar. Cada função confere os dados e devolve o pedido pronto; quem aplica é o laço do jogo (`jogo.rs`), menos a
//! câmera, que é só `estado.camera`.
use crate::efeitos::{Efeito, Transicao};
use runtime_core::Cena;
use serde_json::{json, Map, Value};

pub const MAX_FALA: usize = 1000;
const ZOOM: std::ops::RangeInclusive<f64> = 0.1..=10.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Pedido {
    IrPara(String, Option<Transicao>),
    Reiniciar,
    /// Diálogo pronto de `estado.dialogos`.
    Dialogo(String),
    /// Fala escrita no próprio script, com até 4 opções.
    Fala {
        quem: String,
        texto: String,
        opcoes: Vec<String>,
    },
    Pausar,
    Salvar,
    /// Volta ao progresso salvo; sem nenhum, não faz nada.
    Carregar,
    /// Apaga o progresso salvo e volta à cena principal, com as variáveis do começo.
    NovoJogo,
    Efeito(Efeito),
    /// (emissor, x, y) no mundo, com mudanças opcionais só para esta vez.
    Particulas(String, f64, f64, Option<Map<String, Value>>),
    /// (som, volume de 0 a 1, repetir). Repetir = música: troca a que estiver tocando.
    Som(String, f32, bool),
    PararMusica,
    /// Mostra um ranking de `assets/rankings.json` por cima do jogo, que espera.
    Ranking(String),
}

pub fn ir_para(cena: &str, tipo: Option<&str>, duracao: Option<f64>) -> Result<Pedido, String> {
    let onde = "script: ir_para";
    if !crate::progresso::nome_valido(cena, false) {
        return Err(format!(
            "{onde}: \"{cena}\" não é um nome de cena (a-z, 0-9, _ e -)"
        ));
    }
    let transicao = if tipo.is_some() || duracao.is_some() {
        let mut m = Map::new();
        if let Some(t) = tipo {
            m.insert("tipo".into(), json!(t));
        }
        if let Some(d) = duracao {
            m.insert("duracao".into(), json!(d));
        }
        Some(crate::efeitos::ler_transicao(&Value::Object(m), onde)?)
    } else {
        None
    };
    Ok(Pedido::IrPara(cena.to_string(), transicao))
}

pub fn fala(quem: String, texto: String, opcoes: Vec<String>) -> Result<Pedido, String> {
    if texto.trim().is_empty() || texto.chars().count() > MAX_FALA {
        return Err(format!(
            "script: falar: o texto precisa ter de 1 a {MAX_FALA} letras"
        ));
    }
    if quem.chars().count() > 40 {
        return Err("script: falar: o nome de quem fala tem até 40 letras".into());
    }
    let max = crate::dialogo::MAX_ESCOLHAS;
    if opcoes.len() > max
        || opcoes
            .iter()
            .any(|o| o.trim().is_empty() || o.chars().count() > 40)
    {
        return Err(format!(
            "script: perguntar: use de 1 a {max} respostas, cada uma com 1 a 40 letras"
        ));
    }
    Ok(Pedido::Fala {
        quem,
        texto,
        opcoes,
    })
}

pub fn efeito(tipo: &str, mut opcoes: Map<String, Value>) -> Result<Pedido, String> {
    opcoes.insert("tipo".into(), json!(tipo));
    crate::efeitos::ler_efeito(&Value::Object(opcoes), "script: efeito").map(Pedido::Efeito)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Camera {
    /// Nome do objeto (vazio = a câmera para onde está).
    Seguir(String),
    /// (zoom, segundos)
    Zoom(f64, f64),
}

impl Camera {
    pub fn zoom(z: f64, duracao: f64) -> Result<Camera, String> {
        if !ZOOM.contains(&z) || !(0.0..=60.0).contains(&duracao) {
            return Err(
                "script: camera_zoom: o zoom vai de 0.1 a 10 e o tempo de 0 a 60 segundos".into(),
            );
        }
        Ok(Camera::Zoom(z, duracao))
    }

    /// Muda `estado.camera` (cria uma, parada no meio da tela, se o jogo não tem). O zoom com tempo volta como
    /// transição para o jogo aplicar.
    pub fn aplicar(self, cena: &mut Cena) -> Result<Option<crate::transicoes::Pedido>, String> {
        let base = crate::tela::orientacao(&cena.estado).base();
        if let Camera::Seguir(n) = &self {
            if !n.is_empty() && cena.find(n).is_none() {
                return Err(format!("script: camera_seguir: não existe objeto \"{n}\""));
            }
        }
        let Some(estado) = cena.estado.as_object_mut() else {
            return Ok(None);
        };
        let cam = estado
            .entry("camera")
            .or_insert_with(|| json!({"modo": "fixo"}));
        let Some(cam) = cam.as_object_mut() else {
            return Err("script: estado.camera precisa ser um objeto".into());
        };
        for (k, v) in [("x", base.0 / 2.0), ("y", base.1 / 2.0), ("zoom", 1.0)] {
            if cam.get(k).and_then(Value::as_f64).is_none() {
                cam.insert(k.into(), json!(v));
            }
        }
        match self {
            Camera::Seguir(n) if n.is_empty() => {
                cam.insert("modo".into(), json!("fixo"));
            }
            Camera::Seguir(n) => {
                cam.insert("modo".into(), json!("seguir"));
                cam.insert("seguir".into(), json!(n));
            }
            Camera::Zoom(z, d) if d < 0.05 => {
                cam.insert("zoom".into(), json!(z));
            }
            Camera::Zoom(z, d) => {
                let Value::Object(m) =
                    json!({"prop": "estado.camera.zoom", "para": z, "duracao": d})
                else {
                    return Ok(None);
                };
                return crate::transicoes::ler(&m, "script: camera_zoom").map(Some);
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ir_para_confere_o_nome_e_o_efeito() {
        assert_eq!(
            ir_para("fase2", None, None).unwrap(),
            Pedido::IrPara("fase2".into(), None)
        );
        let Pedido::IrPara(_, Some(t)) = ir_para("fase2", Some("circulo"), Some(0.3)).unwrap()
        else {
            panic!()
        };
        assert_eq!(t.duracao, 0.3);
        assert!(ir_para("Fase 2", None, None).is_err());
        assert!(ir_para("fase2", Some("girar"), None).is_err());
    }

    #[test]
    fn fala_tem_limites() {
        let f = |t: &str, o: &[&str]| {
            fala(
                "Ana".into(),
                t.into(),
                o.iter().map(|s| s.to_string()).collect(),
            )
        };
        assert!(f("Oi", &["Sim", "Não"]).is_ok());
        assert!(f("  ", &[]).is_err());
        assert!(f("Oi", &["a", "b", "c", "d", "e", "f", "g"]).is_err());
        assert!(f("Oi", &[""]).is_err());
    }

    #[test]
    fn camera_nasce_no_meio_da_tela_e_segue_quem_existe() {
        let mut c = crate::pacote::carregar_texto(
            r#"{"formato":1,"estado":{},"entidades":[{"id":1,"nome":"heroi","Transform":{"x":9,"y":9}}]}"#,
        )
        .unwrap()
        .cena;
        assert!(Camera::Seguir("nada".into()).aplicar(&mut c).is_err());
        assert!(c.estado.get("camera").is_none());
        Camera::Seguir("heroi".into()).aplicar(&mut c).unwrap();
        assert_eq!(c.estado["camera"]["seguir"], "heroi");
        assert_eq!(c.estado["camera"]["zoom"], 1.0);
        assert!(c.estado["camera"]["x"].is_number());
        assert!(Camera::zoom(2.0, 0.5)
            .unwrap()
            .aplicar(&mut c)
            .unwrap()
            .is_some());
        Camera::zoom(2.0, 0.0).unwrap().aplicar(&mut c).unwrap();
        assert_eq!(c.estado["camera"]["zoom"], 2.0);
        Camera::Seguir(String::new()).aplicar(&mut c).unwrap();
        assert_eq!(c.estado["camera"]["modo"], "fixo");
        assert!(Camera::zoom(0.0, 1.0).is_err());
    }
}
