//! Props e decoração: árvores, pedras, postes, tendas... objetos do mundo que não são tiles.
//!
//! `Prop` é um atalho que vira `Sprite` + `Body` na carga:
//!
//! ```json
//! {"nome": "arvore1", "Transform": {"x": 400, "y": 300},
//!  "Prop": {"arquivo": "sprites/arvore.png", "tronco": {"w": 10, "h": 8}, "esmaecer": true}}
//! ```
//! - `arquivo` (obrigatório): a imagem. `escala` (padrão 1): tamanho do desenho.
//! - A posição do objeto é o **pé** do desenho (`base`, padrão 0,92 = quase a borda de baixo da imagem). Assim a
//!   ordenação por Y (`estado.ordenar_por_y`, ligada nas cenas `rpg`) faz o jogador passar por trás da copa e por
//!   cima do tronco.
//! - `tronco {w, h}`: a hitbox, centrada no pé. Sem `tronco` o objeto é **só decoração** (flor, mato, mancha no chão):
//!   não bloqueia ninguém. `tronco {raio}` faz uma hitbox redonda.
//! - `esmaecer`: `true` ou a opacidade (0 a 1, padrão 0,4) que o desenho assume enquanto o jogador está atrás dele.
//!   A mudança é suave. Vale só para o jogador (etiqueta ou nome `jogador`).
//! - `tronco.sensor: true`: só avisa (`gatilho`), não bloqueia: item para coletar. `quadro {w, h}`: o `Prop` é uma folha
//!   de sprites (baú que abre com `Animacao` e a ação `animar`).
//! - Quem já tem `Sprite` ou `Body` próprios os mantém; o resto vem do `Prop`. Os mesmos campos valem direto em
//!   `Sprite.esmaecer` para quem monta o `Sprite` à mão.
use runtime_core::Cena;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// Opacidade de quem está coberto, quando `esmaecer` é `true`.
pub const ALFA_PADRAO: f32 = 0.4;
const BASE_PADRAO: f64 = 0.92;
/// Quanto do jogador (acima do pé) conta para ficar "atrás" do desenho, em pixels do mundo.
const ALTURA_JOGADOR: f64 = 22.0;
const LARGURA_JOGADOR: f64 = 8.0;
/// Opacidade ganha ou perdida por segundo.
const VELOCIDADE: f32 = 6.0;

/// Expande `Prop` em `Sprite` e `Body`. Erros citam a entidade.
pub fn preparar(json: &mut Value) -> Result<(), String> {
    let Some(lista) = json.get_mut("entidades").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for (i, ent) in lista.iter_mut().enumerate() {
        let Some(obj) = ent.as_object_mut() else {
            continue;
        };
        let Some(prop) = obj.remove("Prop") else {
            continue;
        };
        let quem = obj
            .get("nome")
            .and_then(Value::as_str)
            .map_or_else(|| format!("entidade {i}"), |n| format!("\"{n}\""));
        expandir(obj, &prop).map_err(|e| format!("{quem}: Prop {e}"))?;
    }
    Ok(())
}

fn expandir(obj: &mut Map<String, Value>, prop: &Value) -> Result<(), String> {
    let p = prop.as_object().ok_or("precisa ser um objeto")?;
    if let Some(k) = p.keys().find(|k| {
        !["arquivo", "base", "escala", "tronco", "esmaecer", "quadro"].contains(&k.as_str())
    }) {
        return Err(format!(
            "chave desconhecida \"{k}\" (arquivo, base, escala, tronco, esmaecer, quadro)"
        ));
    }
    let arquivo = p
        .get("arquivo")
        .and_then(Value::as_str)
        .filter(|a| !a.is_empty())
        .ok_or("falta `arquivo`")?;
    let base = match p.get("base") {
        None => BASE_PADRAO,
        Some(b) => b
            .as_f64()
            .filter(|b| (0.0..=1.0).contains(b))
            .ok_or("`base` vai de 0 a 1")?,
    };
    let mut sprite = json!({"arquivo": arquivo, "origem": {"x": 0.5, "y": base}});
    if let Some(e) = p.get("esmaecer") {
        sprite["esmaecer"] = e.clone();
    }
    if let Some(q) = p.get("quadro") {
        sprite["quadro"] = q.clone(); // folha de sprites: {w, h} de um quadro (a carga confere)
    }
    obj.entry("Sprite").or_insert(sprite);
    if let Some(e) = p.get("escala") {
        let escala = e
            .as_f64()
            .filter(|e| *e > 0.0)
            .ok_or("`escala` precisa ser maior que 0")?;
        let t = obj
            .entry("Transform")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("Transform inválido")?;
        t.insert("escala".into(), json!(escala));
    }
    if let Some(t) = p.get("tronco") {
        let t = t.as_object().ok_or("`tronco` é {w, h} ou {raio}")?;
        let num = |k: &str| -> Result<Option<f64>, String> {
            match t.get(k) {
                None => Ok(None),
                Some(v) => v
                    .as_f64()
                    .filter(|v| *v > 0.0 && *v <= 400.0)
                    .map(Some)
                    .ok_or_else(|| format!("`tronco.{k}` vai de 0 a 400")),
            }
        };
        if let Some(k) = t
            .keys()
            .find(|k| !["w", "h", "raio", "sensor"].contains(&k.as_str()))
        {
            return Err(format!(
                "`tronco` não tem a chave \"{k}\" (w, h, raio, sensor)"
            ));
        }
        let mut corpo = match (num("raio")?, num("w")?, num("h")?) {
            (Some(r), None, None) => json!({"raio": r, "massa": 0}),
            (None, Some(w), Some(h)) => json!({"w": w, "h": h, "massa": 0}),
            _ => return Err("`tronco` é {w, h} ou {raio}".into()),
        };
        match t.get("sensor") {
            None => {}
            Some(Value::Bool(s)) => corpo["sensor"] = json!(s),
            Some(_) => return Err("`tronco.sensor` é true ou false".into()),
        }
        obj.entry("Body").or_insert(corpo);
    }
    Ok(())
}

/// O jogador (ponto `jogador`, nos pés) está atrás do desenho? `ret` é `(esquerda, topo, largura, altura)` e
/// `y_base` o pé do objeto, ambos no mundo. "Atrás" = o jogador é desenhado antes (y menor) e cobre parte do retângulo.
pub fn atras(ret: (f64, f64, f64, f64), y_base: f64, jogador: (f64, f64)) -> bool {
    let (jx, jy) = jogador;
    let (x, topo, w, h) = ret;
    jy < y_base
        && jx + LARGURA_JOGADOR > x
        && jx - LARGURA_JOGADOR < x + w
        && jy > topo
        && jy - ALTURA_JOGADOR < topo + h
}

/// Posição (nos pés) do jogador: a entidade com etiqueta ou nome `jogador`.
pub fn posicao_do_jogador(cena: &Cena) -> Option<(f64, f64)> {
    let id = cena.find("jogador").map(|e| e.id).or_else(|| {
        cena.query(&["Transform", "Etiquetas"])
            .into_iter()
            .find(|&id| {
                cena.get(id)
                    .and_then(|e| e.componente("Etiquetas"))
                    .and_then(|v| v.as_array().cloned())
                    .is_some_and(|a| a.iter().any(|t| t.as_str() == Some("jogador")))
            })
    })?;
    Some((
        cena.numero(id, "Transform", "x")?,
        cena.numero(id, "Transform", "y")?,
    ))
}

/// Opacidade atual de cada objeto que esmaece (muda aos poucos, não de uma vez).
#[derive(Debug, Default)]
pub struct Esmaecer {
    atual: HashMap<u64, f32>,
}

impl Esmaecer {
    /// Avança `dt` segundos e devolve a opacidade (0 a 1) a usar agora.
    pub fn passo(&mut self, id: u64, minimo: f32, coberto: bool, dt: f64) -> f32 {
        let alvo = if coberto { minimo } else { 1.0 };
        let a = self.atual.entry(id).or_insert(1.0);
        let d = VELOCIDADE * dt as f32;
        *a = if *a < alvo {
            (*a + d).min(alvo)
        } else {
            (*a - d).max(alvo)
        };
        *a
    }

    pub fn limpar(&mut self) {
        self.atual.clear();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cena(ent: Value) -> Result<Value, String> {
        let mut j = json!({"entidades": [ent]});
        preparar(&mut j)?;
        Ok(j["entidades"][0].clone())
    }

    #[test]
    fn prop_vira_sprite_pelo_pe_e_corpo_no_tronco() {
        let e = cena(json!({"nome": "a", "Transform": {"x": 5, "y": 6},
            "Prop": {"arquivo": "sprites/arvore.png", "tronco": {"w": 10, "h": 8}, "esmaecer": 0.3, "escala": 2}}))
        .unwrap();
        assert!(e.get("Prop").is_none());
        assert_eq!(e["Sprite"]["arquivo"], "sprites/arvore.png");
        assert_eq!(e["Sprite"]["origem"]["y"], 0.92);
        assert_eq!(e["Sprite"]["esmaecer"], 0.3);
        assert_eq!(e["Body"], json!({"w": 10.0, "h": 8.0, "massa": 0}));
        assert_eq!(e["Transform"]["escala"], 2.0);
        assert_eq!(e["Transform"]["x"], 5);
    }

    #[test]
    fn sem_tronco_e_so_decoracao_e_raio_vira_circulo() {
        let e = cena(json!({"Prop": {"arquivo": "f.png"}})).unwrap();
        assert!(e.get("Body").is_none());
        let e = cena(json!({"Prop": {"arquivo": "p.png", "tronco": {"raio": 6}}})).unwrap();
        assert_eq!(e["Body"]["raio"], 6.0);
    }

    #[test]
    fn mantem_sprite_e_body_do_autor() {
        let e = cena(
            json!({"Sprite": {"arquivo": "meu.png"}, "Body": {"raio": 1, "massa": 0},
            "Prop": {"arquivo": "x.png", "tronco": {"raio": 9}}}),
        )
        .unwrap();
        assert_eq!(e["Sprite"]["arquivo"], "meu.png");
        assert_eq!(e["Body"]["raio"], 1);
    }

    #[test]
    fn erros_claros() {
        let ruim = |p: Value| cena(json!({"nome": "arv", "Prop": p})).unwrap_err();
        assert!(ruim(json!({})).contains("arquivo"));
        assert!(ruim(json!({"arquivo": "a.png", "cor": 1})).contains("desconhecida"));
        assert!(ruim(json!({"arquivo": "a.png", "base": 2})).contains("base"));
        assert!(ruim(json!({"arquivo": "a.png", "tronco": {"w": 4}})).contains("tronco"));
        assert!(ruim(json!({"arquivo": "a.png", "tronco": {"w": 4, "h": 0}})).contains("tronco.h"));
        assert!(ruim(json!({"arquivo": "a.png", "escala": 0})).contains("escala"));
        assert!(ruim(json!(3)).contains("objeto"));
        assert!(ruim(json!({})).starts_with("\"arv\""));
    }

    #[test]
    fn atras_so_quando_o_jogador_esta_acima_do_pe_e_sob_o_desenho() {
        // copa 60 x 70, pé em y = 100 (topo = 30)
        let r = (70.0, 30.0, 60.0, 70.0);
        assert!(
            atras(r, 100.0, (100.0, 80.0)),
            "dentro da copa, mais acima do pé"
        );
        assert!(!atras(r, 100.0, (100.0, 110.0)), "à frente (abaixo do pé)");
        assert!(!atras(r, 100.0, (30.0, 80.0)), "longe, à esquerda");
        assert!(atras(r, 100.0, (66.0, 80.0)), "a borda do corpo ainda toca");
        assert!(
            !atras(r, 100.0, (100.0, 20.0)),
            "acima do topo (a cabeça passa do alto, mas o pé não)"
        );
        assert!(atras(r, 100.0, (100.0, 40.0)), "perto do topo");
    }

    #[test]
    fn esmaece_aos_poucos_e_volta() {
        let mut e = Esmaecer::default();
        let a1 = e.passo(1, 0.4, true, 1.0 / 60.0);
        assert!(a1 < 1.0 && a1 > 0.8, "{a1}");
        let mut a = a1;
        for _ in 0..60 {
            a = e.passo(1, 0.4, true, 1.0 / 60.0);
        }
        assert!((a - 0.4).abs() < 1e-6, "chega no mínimo e para: {a}");
        for _ in 0..60 {
            a = e.passo(1, 0.4, false, 1.0 / 60.0);
        }
        assert_eq!(a, 1.0);
        assert_eq!(
            e.passo(2, 0.4, false, 0.016),
            1.0,
            "outro objeto começa opaco"
        );
    }
}
