//! IA de inimigos pronta (componente `IA`): perseguir, fugir e patrulhar, com desvio de paredes opcional (A* nos
//! tiles). Sem SDL: roda no player antes de cada passo.
//!
//! ```json
//! "IA": {"modo": "patrulhar", "alvo": "jogador", "velocidade": 80,
//!        "pontos": [[100, 300], [400, 300]], "esperar": 0.5,
//!        "ver": 200, "parar_a": 10, "eixo": "x", "mapa": "chao", "raio": 12}
//! ```
//! - `modo`: `"perseguir"` (vai até o alvo), `"fugir"` (se afasta do alvo), `"patrulhar"` (anda entre `pontos` em
//!   ciclo) ou `"parado"`.
//! - `alvo`: nome da entidade ou uma etiqueta (padrão `"jogador"`). `velocidade` em px/s (padrão 80).
//! - `ver`: distância em que enxerga o alvo. Em `perseguir`/`fugir` o padrão é sem limite; em `patrulhar`, se houver
//!   `ver`, ao ver o alvo ele passa a perseguir e, ao perdê-lo (1,3 x `ver`), volta a patrulhar.
//! - `parar_a`: ao chegar a essa distância do alvo, para (padrão 4).
//! - `eixo`: `"xy"` (padrão, visão de cima) ou `"x"` (plataforma: só anda para os lados e a gravidade cuida do resto).
//! - `mapa`: nome de uma entidade com `Tiles`; com ele o inimigo contorna paredes sólidas (A*, refeito a cada 0,4 s;
//!   `raio` é o tamanho do corpo para caber nos corredores). Sem `mapa`, ele anda em linha reta. Ignorado com `eixo: "x"`.
//! - O inimigo precisa de `Velocity` (o player a acrescenta sozinho quando falta).
//!
//! Combina com `Animacao.auto` e `Sprite.espelhar: "auto"` (anda, anima e vira sem script).
use runtime_core::Cena;
use serde_json::Value;
use std::collections::HashMap;

const REFAZER_ROTA: f64 = 0.4;
const PERDER_DE_VISTA: f64 = 1.3;
const CHEGOU_NO_PONTO: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    Parado,
    Perseguir,
    Fugir,
    Patrulhar,
}

#[derive(Debug, Clone)]
struct Config {
    modo: Modo,
    alvo: String,
    velocidade: f64,
    ver: Option<f64>,
    parar_a: f64,
    so_x: bool,
    pontos: Vec<(f64, f64)>,
    esperar: f64,
    mapa: Option<String>,
    raio: f64,
}

fn num(o: &Value, k: &str) -> Option<f64> {
    o.get(k).and_then(Value::as_f64).filter(|n| n.is_finite())
}

/// Lê (e valida) um componente `IA`.
fn ler_config(ia: &Value, onde: &str) -> Result<Config, String> {
    let modo = match ia.get("modo").and_then(Value::as_str) {
        None | Some("parado") => Modo::Parado,
        Some("perseguir") => Modo::Perseguir,
        Some("fugir") => Modo::Fugir,
        Some("patrulhar") => Modo::Patrulhar,
        Some(m) => {
            return Err(format!(
                "{onde}: IA.modo \"{m}\" desconhecido (perseguir, fugir, patrulhar ou parado)"
            ))
        }
    };
    let velocidade = num(ia, "velocidade").unwrap_or(80.0);
    if !(0.0..=2000.0).contains(&velocidade) {
        return Err(format!(
            "{onde}: IA.velocidade precisa estar entre 0 e 2000"
        ));
    }
    let so_x = match ia.get("eixo").and_then(Value::as_str) {
        None | Some("xy") => false,
        Some("x") => true,
        Some(e) => {
            return Err(format!(
                "{onde}: IA.eixo \"{e}\" inválido (\"x\" ou \"xy\")"
            ))
        }
    };
    let mut pontos = Vec::new();
    if let Some(p) = ia.get("pontos") {
        let lista = p.as_array().filter(|l| l.len() <= 64).ok_or_else(|| {
            format!("{onde}: IA.pontos precisa ser uma lista de até 64 pontos [x, y]")
        })?;
        for v in lista {
            let xy = v
                .as_array()
                .filter(|a| a.len() == 2)
                .and_then(|a| Some((a[0].as_f64()?, a[1].as_f64()?)))
                .filter(|(x, y)| x.is_finite() && y.is_finite())
                .ok_or_else(|| format!("{onde}: cada ponto de IA.pontos é [x, y]"))?;
            pontos.push(xy);
        }
    }
    if modo == Modo::Patrulhar && pontos.is_empty() {
        return Err(format!("{onde}: IA.modo \"patrulhar\" precisa de `pontos`"));
    }
    Ok(Config {
        modo,
        alvo: ia
            .get("alvo")
            .and_then(Value::as_str)
            .unwrap_or("jogador")
            .to_string(),
        velocidade,
        ver: num(ia, "ver").filter(|v| *v > 0.0),
        parar_a: num(ia, "parar_a").unwrap_or(CHEGOU_NO_PONTO).max(0.0),
        so_x,
        pontos,
        esperar: num(ia, "esperar").unwrap_or(0.0).clamp(0.0, 60.0),
        mapa: ia.get("mapa").and_then(Value::as_str).map(str::to_string),
        raio: num(ia, "raio").unwrap_or(8.0).clamp(0.0, 256.0),
    })
}

/// Confere todos os componentes `IA` da cena (erro de escrita aparece na carga, não no meio do jogo).
pub fn validar(cena: &Cena) -> Result<(), String> {
    for id in cena.query(&["IA"]) {
        if let Some(ia) = cena.get(id).and_then(|e| e.componente("IA")) {
            ler_config(&ia, &format!("entidade {id}"))?;
        }
    }
    Ok(())
}

/// Primeira entidade com esse nome ou, se não houver, com essa etiqueta.
fn achar_alvo(cena: &Cena, alvo: &str) -> Option<u64> {
    if let Some(e) = cena.find(alvo) {
        return Some(e.id);
    }
    cena.query(&["Transform", "Etiquetas"])
        .into_iter()
        .find(|&id| {
            cena.get(id)
                .and_then(|e| e.componente("Etiquetas"))
                .and_then(|v| v.as_array().cloned())
                .is_some_and(|a| a.iter().any(|t| t.as_str() == Some(alvo)))
        })
}

fn pos(cena: &Cena, id: u64) -> Option<(f64, f64)> {
    Some((
        cena.numero(id, "Transform", "x")?,
        cena.numero(id, "Transform", "y")?,
    ))
}

fn velocidade(cena: &mut Cena, id: u64, vx: f64, vy: Option<f64>) {
    cena.definir_numero(id, "Velocity", "vx", vx);
    if let Some(vy) = vy {
        cena.definir_numero(id, "Velocity", "vy", vy);
    }
}

/// Anda em linha reta em direção a `(x, y)` (ou, com `afastar`, no sentido contrário). Devolve se chegou perto.
fn ir_reto(
    cena: &mut Cena,
    id: u64,
    de: (f64, f64),
    x: f64,
    y: f64,
    c: &Config,
    afastar: bool,
) -> bool {
    let (dx, dy) = (x - de.0, y - de.1);
    let d = if c.so_x { dx.abs() } else { dx.hypot(dy) };
    if d <= c.parar_a && !afastar {
        velocidade(cena, id, 0.0, (!c.so_x).then_some(0.0));
        return true;
    }
    let k = if afastar { -1.0 } else { 1.0 };
    if c.so_x {
        velocidade(cena, id, dx.signum() * k * c.velocidade, None);
    } else if d > 0.0 {
        velocidade(
            cena,
            id,
            dx / d * k * c.velocidade,
            Some(dy / d * k * c.velocidade),
        );
    }
    false
}

/// Roda a IA de todas as entidades com `IA` (chamar ANTES do passo do core). `dt` em segundos.
pub fn antes(cena: &mut Cena, dt: f64) {
    let ids = cena.query(&["IA", "Transform", "Velocity"]);
    if ids.is_empty() {
        return;
    }
    let mut alvos: HashMap<String, Option<u64>> = HashMap::new();
    for id in ids {
        let Some(ia) = cena.get(id).and_then(|e| e.componente("IA")) else {
            continue;
        };
        let Ok(c) = ler_config(&ia, "IA") else {
            continue;
        };
        if c.modo == Modo::Parado {
            continue;
        }
        let Some(eu) = pos(cena, id) else { continue };
        let alvo_id = *alvos
            .entry(c.alvo.clone())
            .or_insert_with(|| achar_alvo(cena, &c.alvo));
        let alvo_pos = alvo_id.filter(|a| *a != id).and_then(|a| pos(cena, a));
        let dist = alvo_pos.map(|a| (a.0 - eu.0).hypot(a.1 - eu.1));
        let cacando = ia.get("_cacando").and_then(Value::as_bool).unwrap_or(false);
        // O alvo está à vista? (`perseguir`/`fugir` sem `ver` enxergam sempre.)
        let ve = match (dist, c.ver) {
            (Some(d), Some(v)) => d <= if cacando { v * PERDER_DE_VISTA } else { v },
            (Some(_), None) => c.modo != Modo::Patrulhar,
            _ => false,
        };
        if c.modo == Modo::Patrulhar && ve != cacando {
            cena.definir_livre(id, "IA", "_cacando", Value::Bool(ve));
        }
        let dt = dt * cena.ritmo(id);
        let mut t = ia.get("_t").and_then(Value::as_f64).unwrap_or(0.0) - dt;
        let mapa = c
            .mapa
            .as_ref()
            .filter(|_| !c.so_x)
            .and_then(|n| cena.find(n).map(|e| e.id));
        match (c.modo, ve, alvo_pos) {
            (Modo::Fugir, true, Some(a)) => {
                cena.caminho_parar(id);
                ir_reto(cena, id, eu, a.0, a.1, &c, true);
            }
            (Modo::Perseguir | Modo::Patrulhar, true, Some(a)) => {
                if let Some(m) = mapa {
                    let perto = (a.0 - eu.0).hypot(a.1 - eu.1) <= c.parar_a.max(CHEGOU_NO_PONTO);
                    if perto {
                        cena.caminho_parar(id);
                    } else if t <= 0.0 {
                        t = REFAZER_ROTA;
                        let ok = cena.caminho_ir(id, a.0, a.1, Some(c.velocidade), c.raio, Some(m));
                        if !ok {
                            cena.caminho_parar(id);
                            ir_reto(cena, id, eu, a.0, a.1, &c, false);
                        }
                    }
                } else {
                    ir_reto(cena, id, eu, a.0, a.1, &c, false);
                }
            }
            (Modo::Patrulhar, false, _) => {
                if cacando {
                    cena.caminho_parar(id);
                }
                patrulhar(cena, id, eu, &ia, &c, dt, &mut t, mapa);
            }
            _ => {
                cena.caminho_parar(id);
                velocidade(cena, id, 0.0, (!c.so_x).then_some(0.0));
            }
        }
        cena.definir_livre(id, "IA", "_t", Value::from(t.max(0.0)));
    }
}

#[allow(clippy::too_many_arguments)]
fn patrulhar(
    cena: &mut Cena,
    id: u64,
    eu: (f64, f64),
    ia: &Value,
    c: &Config,
    dt: f64,
    t: &mut f64,
    mapa: Option<u64>,
) {
    let n = c.pontos.len();
    let i = ia.get("_p").and_then(Value::as_u64).unwrap_or(0) as usize % n;
    let espera = ia.get("_espera").and_then(Value::as_f64).unwrap_or(0.0);
    if espera > 0.0 {
        velocidade(cena, id, 0.0, (!c.so_x).then_some(0.0));
        cena.definir_livre(id, "IA", "_espera", Value::from((espera - dt).max(0.0)));
        return;
    }
    let (px, py) = c.pontos[i];
    let d = if c.so_x {
        (px - eu.0).abs()
    } else {
        (px - eu.0).hypot(py - eu.1)
    };
    if d <= CHEGOU_NO_PONTO.max(c.velocidade * dt) {
        cena.caminho_parar(id);
        cena.definir_livre(id, "IA", "_p", Value::from(((i + 1) % n) as u64));
        cena.definir_livre(id, "IA", "_espera", Value::from(c.esperar));
        velocidade(cena, id, 0.0, (!c.so_x).then_some(0.0));
        return;
    }
    if let Some(m) = mapa {
        if *t <= 0.0 {
            *t = REFAZER_ROTA;
            if !cena.caminho_ir(id, px, py, Some(c.velocidade), c.raio, Some(m)) {
                cena.caminho_parar(id);
                ir_reto(cena, id, eu, px, py, c, false);
            }
        }
    } else {
        ir_reto(cena, id, eu, px, py, c, false);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn cena() -> Cena {
        let mut c = Cena::nova();
        c.create(
            &json!({"nome": "jogador", "Transform": {"x": 300, "y": 100}, "Etiquetas": ["heroi"]}),
        )
        .unwrap();
        c
    }

    fn inimigo(c: &mut Cena, x: f64, y: f64, ia: Value) -> u64 {
        c.create(&json!({"nome": "inimigo", "Transform": {"x": x, "y": y}, "Velocity": {"vx": 0, "vy": 5}, "IA": ia}))
            .unwrap()
    }

    fn v(c: &Cena, id: u64) -> (f64, f64) {
        (
            c.numero(id, "Velocity", "vx").unwrap(),
            c.numero(id, "Velocity", "vy").unwrap(),
        )
    }

    #[test]
    fn perseguir_vai_na_direcao_do_alvo_com_a_velocidade_pedida() {
        let mut c = cena();
        let i = inimigo(
            &mut c,
            100.0,
            100.0,
            json!({"modo": "perseguir", "velocidade": 50}),
        );
        antes(&mut c, 1.0 / 60.0);
        assert_eq!(v(&c, i), (50.0, 0.0));
    }

    #[test]
    fn alvo_por_etiqueta_e_limite_de_visao() {
        let mut c = cena();
        let i = inimigo(
            &mut c,
            100.0,
            100.0,
            json!({"modo": "perseguir", "alvo": "heroi", "velocidade": 40, "ver": 150}),
        );
        antes(&mut c, 1.0 / 60.0);
        assert_eq!(v(&c, i).0, 0.0, "a 200 px, fora da visão de 150");
        let j = inimigo(
            &mut c,
            200.0,
            100.0,
            json!({"modo": "perseguir", "alvo": "heroi", "velocidade": 40, "ver": 150}),
        );
        antes(&mut c, 1.0 / 60.0);
        assert_eq!(v(&c, j).0, 40.0);
    }

    #[test]
    fn para_perto_do_alvo() {
        let mut c = cena();
        let i = inimigo(
            &mut c,
            295.0,
            100.0,
            json!({"modo": "perseguir", "parar_a": 10}),
        );
        antes(&mut c, 1.0 / 60.0);
        assert_eq!(v(&c, i), (0.0, 0.0));
    }

    #[test]
    fn fugir_vai_para_o_lado_contrario() {
        let mut c = cena();
        let i = inimigo(
            &mut c,
            250.0,
            100.0,
            json!({"modo": "fugir", "velocidade": 60}),
        );
        antes(&mut c, 1.0 / 60.0);
        assert_eq!(v(&c, i), (-60.0, 0.0));
    }

    #[test]
    fn eixo_x_nao_mexe_no_vy() {
        let mut c = cena();
        let i = inimigo(
            &mut c,
            100.0,
            50.0,
            json!({"modo": "perseguir", "eixo": "x", "velocidade": 70}),
        );
        antes(&mut c, 1.0 / 60.0);
        assert_eq!(v(&c, i), (70.0, 5.0));
    }

    #[test]
    fn patrulha_em_ciclo_com_espera() {
        let mut c = cena();
        let i = inimigo(
            &mut c,
            100.0,
            100.0,
            json!({"modo": "patrulhar", "velocidade": 60, "esperar": 0.1,
            "pontos": [[160, 100], [100, 100]]}),
        );
        let mut vistos = Vec::new();
        for _ in 0..600 {
            antes(&mut c, 1.0 / 60.0);
            let (vx, _) = v(&c, i);
            // integra à mão: o core não roda aqui
            let x = c.numero(i, "Transform", "x").unwrap() + vx / 60.0;
            c.definir_numero(i, "Transform", "x", x);
            let sinal = if vx == 0.0 { 0.0 } else { vx.signum() };
            if vistos.last() != Some(&sinal) {
                vistos.push(sinal);
            }
        }
        // ida (+), espera (0), volta (-), espera (0), ida... em ciclo
        assert!(
            vistos.windows(4).any(|w| w == [1.0, 0.0, -1.0, 0.0]),
            "{vistos:?}"
        );
    }

    #[test]
    fn patrulha_persegue_ao_ver_e_volta_ao_perder() {
        let mut c = cena();
        let i = inimigo(
            &mut c,
            100.0,
            100.0,
            json!({"modo": "patrulhar", "velocidade": 50, "ver": 250,
            "pontos": [[0, 100], [90, 100]]}),
        );
        antes(&mut c, 1.0 / 60.0);
        assert_eq!(
            v(&c, i).0,
            50.0,
            "viu o jogador a 200 px: persegue (para a direita)"
        );
        c.definir_numero(c.find("jogador").unwrap().id, "Transform", "x", 5000.0);
        antes(&mut c, 1.0 / 60.0);
        assert_eq!(
            v(&c, i).0,
            -50.0,
            "perdeu de vista: volta à patrulha (ponto 0 fica à esquerda)"
        );
    }

    #[test]
    fn com_mapa_contorna_a_parede_pelo_a_estrela() {
        let mut c = Cena::nova();
        // 5x3 tiles de 40: parede sólida na coluna 2, linhas 0 e 1; passagem na linha 2.
        let mut dados = vec![0; 15];
        dados[2] = 1;
        dados[7] = 1;
        c.create(&json!({"nome": "paredes", "Transform": {"x": 0, "y": 0},
            "Tiles": {"tamanho": 40, "colunas": 5, "linhas": 3, "dados": dados, "paleta": [{"solido": true}]}}))
            .unwrap();
        c.create(&json!({"nome": "jogador", "Transform": {"x": 180, "y": 20}}))
            .unwrap();
        let i = inimigo(
            &mut c,
            20.0,
            20.0,
            json!({"modo": "perseguir", "mapa": "paredes", "raio": 6}),
        );
        antes(&mut c, 1.0 / 60.0);
        let rota = c.get(i).unwrap().componente("Rota").expect("tem rota");
        let pontos = rota["pontos"].as_array().unwrap();
        assert!(
            pontos.iter().any(|p| p["y"].as_f64().unwrap() > 80.0),
            "desceu até a passagem: {pontos:?}"
        );
    }

    #[test]
    fn config_invalida_da_erro_claro() {
        let e = |ia: Value| ler_config(&ia, "x").unwrap_err();
        assert!(e(json!({"modo": "voar"})).contains("desconhecido"));
        assert!(e(json!({"modo": "patrulhar"})).contains("pontos"));
        assert!(e(json!({"eixo": "z"})).contains("inválido"));
        assert!(e(json!({"velocidade": -1})).contains("velocidade"));
        assert!(e(json!({"modo": "patrulhar", "pontos": [[1]]})).contains("[x, y]"));
    }
}
