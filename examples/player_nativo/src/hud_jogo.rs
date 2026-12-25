//! HUD de jogo (`estado.hud` do `cena.json`): textos em coordenadas de tela (não seguem a câmera), desenhados
//! depois do mundo. Sem SDL: a leitura, a validação e a conversão em retângulos são testáveis sozinhas.
//!
//! Contrato v1: `[{ "id", "tipo":"texto", "texto":"Pontos: {pontos}", "x", "y", "escala":1..8, "cor":[r,g,b],
//! "visivel":true }]`. Só marcadores simples `{variavel}` (nome com letras, dígitos e `_`) lidos de `estado.vars`;
//! sem expressões e sem escape de chaves. Variável ausente aparece como `?`.
use crate::fonte;
use crate::regras::{avaliar, ler_condicoes, Condicao};
use crate::render::{Cor, RetF};
use crate::texto_ttf::{TextoTtf, TAMANHO_MAX, TAMANHO_MIN, TAMANHO_PADRAO};
use serde_json::Value;
use std::collections::HashSet;

pub const MAX_TEXTO: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Parte {
    Fixo(String),
    Var(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ElementoHud {
    pub id: String,
    partes: Vec<Parte>,
    pub x: f32,
    pub y: f32,
    pub escala: i32,
    pub cor: Cor,
    pub visivel: bool,
    /// Só aparece quando todas valem (ex.: tela de fim).
    se: Vec<Condicao>,
    /// Fonte TrueType/OpenType em `assets/` (ex.: `fontes/Titulo.ttf`); sem ela, usa a fonte de pixels.
    pub fonte: Option<String>,
    /// Tamanho da fonte TTF em pixels da tela lógica (6 a 200).
    pub tamanho: f32,
}

/// Texto pronto para desenhar: cor e retângulos em pixels lógicos da tela.
#[derive(Debug, Clone, PartialEq)]
pub struct TextoPronto {
    pub cor: Cor,
    /// Opacidade de 0 (invisível) a 255 (opaco).
    pub alfa: u8,
    pub rects: Vec<RetF>,
}

pub(crate) fn analisar_texto(t: &str) -> Result<Vec<Parte>, String> {
    if t.chars().count() > MAX_TEXTO {
        return Err(format!("texto passa de {MAX_TEXTO} caracteres"));
    }
    let mut partes = Vec::new();
    let mut fixo = String::new();
    let mut it = t.chars();
    while let Some(c) = it.next() {
        match c {
            '{' => {
                let mut nome = String::new();
                let mut fechou = false;
                for d in it.by_ref() {
                    if d == '}' {
                        fechou = true;
                        break;
                    }
                    nome.push(d);
                }
                if !fechou
                    || nome.is_empty()
                    || !nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err(format!("marcador inválido em \"{t}\" (use {{variavel}})"));
                }
                if !fixo.is_empty() {
                    partes.push(Parte::Fixo(std::mem::take(&mut fixo)));
                }
                partes.push(Parte::Var(nome));
            }
            '}' => return Err(format!("'}}' sem '{{' em \"{t}\"")),
            _ => fixo.push(c),
        }
    }
    if !fixo.is_empty() {
        partes.push(Parte::Fixo(fixo));
    }
    Ok(partes)
}

fn numero(v: &Value, campo: &str, id: &str) -> Result<f32, String> {
    v.as_f64()
        .filter(|n| n.is_finite())
        .map(|n| n as f32)
        .ok_or_else(|| format!("hud \"{id}\": `{campo}` precisa ser número finito"))
}

/// Lê e valida `estado.hud`. Ausente = sem HUD. Qualquer erro é explícito (o player não adivinha).
pub fn ler(estado: &Value) -> Result<Vec<ElementoHud>, String> {
    let Some(lista) = estado.get("hud") else {
        return Ok(Vec::new());
    };
    let lista = lista.as_array().ok_or("estado.hud precisa ser uma lista")?;
    let mut ids = HashSet::new();
    let mut saida = Vec::with_capacity(lista.len());
    for (i, e) in lista.iter().enumerate() {
        let id = e
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("hud[{i}]: `id` é obrigatório (texto não vazio)"))?
            .to_string();
        if !ids.insert(id.clone()) {
            return Err(format!("hud: id \"{id}\" repetido"));
        }
        match e.get("tipo").and_then(Value::as_str) {
            Some("texto") => {}
            other => {
                return Err(format!(
                    "hud \"{id}\": tipo {:?} não suportado (só \"texto\")",
                    other
                ))
            }
        }
        let texto = e
            .get("texto")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("hud \"{id}\": `texto` é obrigatório"))?;
        let partes = analisar_texto(texto).map_err(|m| format!("hud \"{id}\": {m}"))?;
        let x = numero(e.get("x").unwrap_or(&Value::Null), "x", &id)?;
        let y = numero(e.get("y").unwrap_or(&Value::Null), "y", &id)?;
        let escala = match e.get("escala") {
            None => 1,
            Some(v) => v
                .as_i64()
                .filter(|n| (1..=8).contains(n))
                .ok_or_else(|| format!("hud \"{id}\": `escala` precisa ser inteiro de 1 a 8"))?
                as i32,
        };
        let cor = match e.get("cor") {
            None => Cor(255, 255, 255),
            Some(v) => {
                let a = v
                    .as_array()
                    .filter(|a| a.len() == 3)
                    .ok_or_else(|| format!("hud \"{id}\": `cor` precisa ser [r,g,b]"))?;
                let c = |k: usize| {
                    a[k].as_u64()
                        .filter(|n| *n <= 255)
                        .map(|n| n as u8)
                        .ok_or_else(|| {
                            format!("hud \"{id}\": `cor` precisa ter inteiros de 0 a 255")
                        })
                };
                Cor(c(0)?, c(1)?, c(2)?)
            }
        };
        let visivel = match e.get("visivel") {
            None => true,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("hud \"{id}\": `visivel` precisa ser true/false"))?,
        };
        let fonte = match e.get("fonte") {
            None => None,
            Some(v) => {
                let f = v.as_str().ok_or_else(|| {
                    format!("hud \"{id}\": `fonte` precisa ser o caminho de um .ttf/.otf")
                })?;
                runtime_core::sprite::validar_caminho(f)
                    .map_err(|m| format!("hud \"{id}\": fonte: {m}"))?;
                let minus = f.to_ascii_lowercase();
                if !(minus.ends_with(".ttf") || minus.ends_with(".otf")) {
                    return Err(format!(
                        "hud \"{id}\": `fonte` precisa terminar em .ttf ou .otf"
                    ));
                }
                Some(f.to_string())
            }
        };
        let tamanho = match e.get("tamanho") {
            None => TAMANHO_PADRAO,
            Some(v) => v
                .as_f64()
                .filter(|n| (TAMANHO_MIN as f64..=TAMANHO_MAX as f64).contains(n))
                .ok_or_else(|| format!("hud \"{id}\": `tamanho` precisa ser número de {TAMANHO_MIN} a {TAMANHO_MAX}"))?
                as f32,
        };
        let vars = estado.get("vars").cloned().unwrap_or(Value::Null);
        let se = ler_condicoes(e.get("se"), &format!("hud \"{id}\""), &vars)?;
        saida.push(ElementoHud {
            se,
            fonte,
            tamanho,
            id,
            partes,
            x,
            y,
            escala,
            cor,
            visivel,
        });
    }
    Ok(saida)
}

fn formatar(v: &Value) -> String {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 => {
                format!("{}", f as i64)
            }
            Some(f) if f.is_finite() => {
                let s = format!("{f:.2}");
                s.trim_end_matches('0').trim_end_matches('.').to_string()
            }
            _ => "?".into(),
        },
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        _ => "?".into(),
    }
}

impl ElementoHud {
    /// Texto final, com os marcadores trocados pelos valores de `estado.vars`.
    pub fn texto(&self, estado: &Value) -> String {
        expandir(&self.partes, estado)
    }
}

/// 1000 vira 1K, 1540 vira 1.5K, 2000000 vira 2M (e depois B e T). Nunca arredonda para cima: 999999 é 999.9K.
pub fn abreviar_numero(n: f64) -> String {
    let a = n.abs();
    if !n.is_finite() || a < 1000.0 {
        return formatar(&serde_json::json!(n));
    }
    let (mut v, mut letra) = (a, "");
    for l in ["K", "M", "B", "T"] {
        if v < 1000.0 {
            break;
        }
        (v, letra) = (v / 1000.0, l);
    }
    let v = ((v * 10.0 + 1e-9).floor() / 10.0).copysign(n);
    format!("{v}{letra}")
}

/// Abrevia todos os números de um texto pronto.
pub(crate) fn abreviar_texto(t: &str) -> String {
    let mut s = String::new();
    let mut resto = t;
    while let Some(i) = resto.find(|c: char| c.is_ascii_digit()) {
        s.push_str(&resto[..i]);
        resto = &resto[i..];
        let mut fim = resto
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(resto.len());
        // Os decimais só contam quando há número depois do ponto.
        if let Some(d) = resto[fim..].strip_prefix('.') {
            let n = d.find(|c: char| !c.is_ascii_digit()).unwrap_or(d.len());
            if n > 0 {
                fim += 1 + n;
            }
        }
        match resto[..fim].parse::<f64>() {
            Ok(n) if n >= 1000.0 => s.push_str(&abreviar_numero(n)),
            _ => s.push_str(&resto[..fim]),
        }
        resto = &resto[fim..];
    }
    s + resto
}

/// `{variavel}` trocada pelo valor; texto com chaves mal fechadas sai como foi escrito.
pub(crate) fn trocar_variaveis(t: &str, estado: &Value) -> String {
    if !t.contains('{') {
        return t.to_string();
    }
    analisar_texto(t).map_or_else(|_| t.to_string(), |p| expandir(&p, estado))
}

/// Troca os `{variavel}` pelos valores de `estado.vars` (`?` se a variável não existe).
pub(crate) fn expandir(partes: &[Parte], estado: &Value) -> String {
    let vars = estado.get("vars");
    let mut s = String::new();
    for p in partes {
        match p {
            Parte::Fixo(t) => s.push_str(t),
            Parte::Var(n) => s.push_str(&vars.and_then(|v| v.get(n)).map_or("?".into(), formatar)),
        }
    }
    s
}

/// Monta os textos visíveis do quadro. `buf` é reaproveitado entre quadros para não alocar à toa.
pub fn montar(elementos: &[ElementoHud], estado: &Value) -> Vec<TextoPronto> {
    let mut saida = Vec::new();
    let mut tmp = Vec::new();
    for e in elementos
        .iter()
        .filter(|e| e.visivel && e.fonte.is_none() && avaliar(&e.se, estado))
    {
        tmp.clear();
        fonte::retangulos(&e.texto(estado), 0, 0, e.escala, &mut tmp);
        saida.push(TextoPronto {
            cor: e.cor,
            alfa: 255,
            rects: tmp
                .iter()
                .map(|&(x, y, w, h)| RetF {
                    x: e.x + x as f32,
                    y: e.y + y as f32,
                    w: w as f32,
                    h: h as f32,
                })
                .collect(),
        });
    }
    saida
}

/// Textos com fonte TTF visíveis neste quadro (os de pixels saem em `montar`).
pub fn montar_ttf(elementos: &[ElementoHud], estado: &Value) -> Vec<TextoTtf> {
    elementos
        .iter()
        .filter(|e| e.visivel && avaliar(&e.se, estado))
        .filter_map(|e| {
            Some(TextoTtf {
                traco: None,
                fonte: e.fonte.clone()?,
                texto: e.texto(estado),
                x: e.x,
                y: e.y,
                tamanho: e.tamanho,
                cor: e.cor,
            })
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn est(hud: Value, vars: Value) -> Value {
        json!({ "hud": hud, "vars": vars })
    }

    #[test]
    fn sem_hud_e_lista_vazia() {
        assert!(ler(&json!({})).unwrap().is_empty());
        assert!(ler(&json!({"hud": []})).unwrap().is_empty());
    }

    #[test]
    fn le_com_padroes_e_troca_marcadores() {
        let e = est(
            json!([{"id":"p","tipo":"texto","texto":"Pontos: {pontos}/{max}","x":16,"y":8}]),
            json!({"pontos": 3, "max": 10.5}),
        );
        let h = ler(&e).unwrap();
        assert_eq!(h[0].escala, 1);
        assert_eq!(h[0].cor, Cor(255, 255, 255));
        assert!(h[0].visivel);
        assert_eq!(h[0].texto(&e), "Pontos: 3/10.5");
    }

    #[test]
    fn variavel_ausente_vira_interrogacao_e_formata_tipos() {
        let e = est(
            json!([{"id":"a","tipo":"texto","texto":"{x} {b} {s} {n}","x":0,"y":0}]),
            json!({"b": true, "s": "oi", "n": 2.0}),
        );
        assert_eq!(ler(&e).unwrap()[0].texto(&e), "? true oi 2");
    }

    #[test]
    fn rejeita_dados_invalidos() {
        let base = |extra: Value| {
            let mut o = json!({"id":"a","tipo":"texto","texto":"t","x":0,"y":0});
            for (k, v) in extra.as_object().unwrap() {
                o[k] = v.clone();
            }
            json!({"hud":[o]})
        };
        assert!(ler(&json!({"hud": 1})).is_err());
        assert!(ler(&base(json!({"id": ""}))).is_err());
        assert!(ler(&base(json!({"tipo": "barra"}))).is_err());
        assert!(ler(&base(json!({"escala": 0}))).is_err());
        assert!(ler(&base(json!({"escala": 9}))).is_err());
        assert!(ler(&base(json!({"escala": 1.5}))).is_err());
        assert!(ler(&base(json!({"cor": [1, 2]}))).is_err());
        assert!(ler(&base(json!({"cor": [1, 2, 256]}))).is_err());
        assert!(ler(&base(json!({"visivel": "sim"}))).is_err());
        assert!(ler(&base(json!({"x": "a"}))).is_err());
        assert!(ler(&base(json!({"texto": "a{b"}))).is_err());
        assert!(ler(&base(json!({"texto": "a{}"}))).is_err());
        assert!(ler(&base(json!({"texto": "a{1+1}"}))).is_err());
        assert!(ler(&base(json!({"texto": "a}"}))).is_err());
        assert!(ler(&base(json!({"texto": "x".repeat(201)}))).is_err());
        assert!(ler(&base(json!({"texto": "x".repeat(200)}))).is_ok());
    }

    #[test]
    fn se_controla_a_visibilidade_pelas_variaveis() {
        let mut e = est(
            json!([{"id":"fim","tipo":"texto","texto":"FIM","x":0,"y":0,
                    "se":[{"variavel":"fim","op":"==","valor":true}]}]),
            json!({"fim": false}),
        );
        let h = ler(&e).unwrap();
        assert!(montar(&h, &e).is_empty());
        e["vars"]["fim"] = json!(true);
        assert_eq!(montar(&h, &e).len(), 1);
        // variável inexistente ou tipo errado: erro na carga
        let ruim = est(
            json!([{"id":"a","tipo":"texto","texto":"x","x":0,"y":0,
                    "se":[{"variavel":"nada","op":"==","valor":true}]}]),
            json!({}),
        );
        assert!(ler(&ruim).is_err());
    }

    #[test]
    fn fonte_ttf_separa_do_texto_de_pixels_e_valida() {
        let e = est(
            json!([
                {"id":"a","tipo":"texto","texto":"Pontos {p}","x":1,"y":2,"fonte":"fontes/x.ttf","tamanho":30,"cor":[1,2,3]},
                {"id":"b","tipo":"texto","texto":"pix","x":0,"y":0}
            ]),
            json!({"p": 4}),
        );
        let h = ler(&e).unwrap();
        assert_eq!(montar(&h, &e).len(), 1); // só o de pixels
        let t = montar_ttf(&h, &e);
        assert_eq!(t.len(), 1);
        assert_eq!(
            (t[0].fonte.as_str(), t[0].texto.as_str(), t[0].tamanho),
            ("fontes/x.ttf", "Pontos 4", 30.0)
        );
        let ruim = |extra: Value| {
            let mut o = json!({"id":"a","tipo":"texto","texto":"t","x":0,"y":0,"fonte":"f.ttf"});
            for (k, v) in extra.as_object().unwrap() {
                o[k] = v.clone();
            }
            ler(&json!({"hud":[o]}))
        };
        assert!(ruim(json!({"fonte": "f.png"})).is_err());
        assert!(ruim(json!({"fonte": "../f.ttf"})).is_err());
        assert!(ruim(json!({"fonte": 3})).is_err());
        assert!(ruim(json!({"tamanho": 3})).is_err());
        assert!(ruim(json!({"tamanho": 500})).is_err());
        assert!(ruim(json!({"tamanho": 40})).is_ok());
    }

    #[test]
    fn rejeita_id_repetido() {
        let o = json!({"id":"a","tipo":"texto","texto":"t","x":0,"y":0});
        assert!(ler(&json!({"hud":[o.clone(), o]})).is_err());
    }

    #[test]
    fn montar_posiciona_na_tela_e_pula_invisiveis() {
        let e = est(
            json!([
                {"id":"a","tipo":"texto","texto":"I","x":100,"y":50,"escala":2,"cor":[1,2,3]},
                {"id":"b","tipo":"texto","texto":"I","x":0,"y":0,"visivel":false}
            ]),
            json!({}),
        );
        let h = ler(&e).unwrap();
        let m = montar(&h, &e);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].cor, Cor(1, 2, 3));
        assert!(!m[0].rects.is_empty());
        for r in &m[0].rects {
            assert!(r.x >= 100.0 && r.x + r.w <= 100.0 + 14.0);
            assert!(r.y >= 50.0 && r.y + r.h <= 50.0 + 24.0);
        }
    }

    #[test]
    fn camera_nao_mexe_no_hud() {
        // O HUD não lê `estado.camera`: mesmo texto, mesma posição com ou sem câmera.
        let mut e = est(
            json!([{"id":"a","tipo":"texto","texto":"Ola","x":10,"y":10}]),
            json!({}),
        );
        let h = ler(&e).unwrap();
        let sem = montar(&h, &e);
        e["camera"] = json!({"x": 999.0, "y": -50.0, "zoom": 3.0});
        assert_eq!(sem, montar(&h, &e));
    }
}
