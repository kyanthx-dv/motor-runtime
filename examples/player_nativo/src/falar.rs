//! Como um diálogo é chamado: componente `Falar` num objeto (NPC, placa, baú...).
//!
//! ```json
//! "Falar": {"dialogo": "velho", "chamar": ["tecla", "toque"], "distancia": 70, "texto": "Falar"}
//! ```
//! - `chamar` (lista; padrão `["tecla"]`): `aproximacao` (abre ao chegar perto, uma vez até se afastar), `tecla`
//!   (E, Espaço ou Enter perto do objeto), `toque` (clicar ou tocar no próprio objeto, estando perto) e `botao`
//!   (aparece um botão na tela, "Falar", que abre ao clicar ou tocar: o jeito mais fácil no celular).
//! - `dialogo` também aceita uma lista de `{"dialogo": "x", "se": [condições]}`: vale o primeiro cujas condições batem
//!   (o NPC fala coisas diferentes conforme a missão, por exemplo). Se nenhum bate, ele não fala agora.
//! - `distancia` (10 a 400, padrão 70): quão perto o jogador precisa estar. `texto` (padrão "Falar"): rótulo da dica.
//! - Com `tecla` ou `botao`, perto do objeto aparece a dica (painel clicável `falar_dica`, que também vale como botão).
//!   Variáveis: `falar_perto` (true/false) e `falar_texto` ("[E] Falar" ou "Falar"), para quem desenhar a própria dica.
//! - O diálogo chamado é um de `estado.dialogos.falas`; nome que não existe dá erro na carga.
//!
//! Também dá para chamar por regra (`{"dialogo": {"nome": ...}}`), por exemplo com um botão da interface.
use crate::regras::{self, Condicao};
use runtime_core::Cena;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

const MODOS: [&str; 4] = ["aproximacao", "tecla", "toque", "botao"];
/// Raio (px do mundo) em volta do objeto em que um clique conta como "toque nele".
const RAIO_TOQUE: f64 = 28.0;

#[derive(Debug, Clone)]
struct Config {
    /// Diálogos candidatos em ordem; vale o primeiro cujas condições (`se`) batem.
    dialogos: Vec<(String, Vec<Condicao>)>,
    aproximacao: bool,
    tecla: bool,
    toque: bool,
    botao: bool,
    distancia: f64,
    texto: String,
}

fn ler_config(
    v: &Value,
    onde: &str,
    nomes: Option<&[String]>,
    vars: &Value,
) -> Result<Config, String> {
    let o = v
        .as_object()
        .ok_or_else(|| format!("{onde}: Falar precisa ser um objeto"))?;
    for k in o.keys() {
        if !["dialogo", "chamar", "distancia", "texto"].contains(&k.as_str()) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let bruto = o.get("dialogo").ok_or_else(|| {
        format!("{onde}: falta `dialogo` (nome de um diálogo, ou lista de {{dialogo, se}})")
    })?;
    let itens: Vec<&Value> = match bruto {
        Value::Array(l) if !l.is_empty() && l.len() <= 8 => l.iter().collect(),
        Value::Array(_) => return Err(format!("{onde}: `dialogo` em lista tem de 1 a 8 itens")),
        v => vec![v],
    };
    let mut dialogos = Vec::new();
    for (i, item) in itens.into_iter().enumerate() {
        let (nome, se) = match item {
            Value::String(s) => (s.as_str(), None),
            Value::Object(m) => {
                if let Some(k) = m.keys().find(|k| *k != "dialogo" && *k != "se") {
                    return Err(format!("{onde}.dialogo[{i}]: chave desconhecida \"{k}\""));
                }
                (
                    m.get("dialogo").and_then(Value::as_str).unwrap_or(""),
                    m.get("se"),
                )
            }
            _ => ("", None),
        };
        if nome.is_empty() {
            return Err(format!(
                "{onde}: `dialogo` é um nome de diálogo (ou {{\"dialogo\", \"se\"}})"
            ));
        }
        if let Some(n) = nomes {
            if !n.iter().any(|x| x == nome) {
                return Err(format!("{onde}: não existe o diálogo \"{nome}\""));
            }
        }
        let cond = regras::ler_condicoes(se, &format!("{onde}.dialogo[{i}]"), vars)?;
        dialogos.push((nome.to_string(), cond));
    }
    let lista: Vec<&str> = match o.get("chamar") {
        None => vec!["tecla"],
        Some(Value::Array(l)) if !l.is_empty() && l.len() <= 4 => l
            .iter()
            .map(|m| {
                m.as_str()
                    .filter(|s| MODOS.contains(s))
                    .ok_or_else(|| format!("{onde}: `chamar` aceita {MODOS:?}"))
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(format!("{onde}: `chamar` é uma lista com {MODOS:?}")),
    };
    let distancia = match o.get("distancia") {
        None => 70.0,
        Some(d) => d
            .as_f64()
            .filter(|d| (10.0..=400.0).contains(d))
            .ok_or_else(|| format!("{onde}: `distancia` precisa estar entre 10 e 400"))?,
    };
    let texto = match o.get("texto") {
        None => match (
            crate::linguas::traduzir("Falar"),
            crate::linguas::atual().as_str(),
        ) {
            (t, "en") if t == "Falar" => "Talk".into(),
            (t, "es") if t == "Falar" => "Hablar".into(),
            (t, _) => t,
        },
        Some(Value::String(s)) if !s.is_empty() && s.chars().count() <= 24 => s.clone(),
        Some(_) => return Err(format!("{onde}: `texto` tem de 1 a 24 letras")),
    };
    Ok(Config {
        dialogos,
        aproximacao: lista.contains(&"aproximacao"),
        tecla: lista.contains(&"tecla"),
        toque: lista.contains(&"toque"),
        botao: lista.contains(&"botao"),
        distancia,
        texto,
    })
}

/// Confere todos os `Falar` da cena (na carga). `nomes`: diálogos existentes.
pub fn validar(cena: &Cena, nomes: &[String]) -> Result<(), String> {
    for id in cena.query(&["Falar"]) {
        let nome = cena.get(id).map(|e| e.nome.clone()).unwrap_or_default();
        let c = cena
            .get(id)
            .and_then(|e| e.componente("Falar"))
            .unwrap_or(Value::Null);
        ler_config(
            &c,
            &format!("entidade \"{nome}\".Falar"),
            Some(nomes),
            &cena.estado["vars"],
        )?;
    }
    Ok(())
}

/// Antes de ler a cena: se algum objeto tem `Falar` (com `tecla` ou `botao`), declara as variáveis da dica e
/// põe a dica padrão na interface (a menos que `estado.dialogos.interface` seja `"propria"`).
pub fn preparar(json: &mut Value) -> Result<(), String> {
    let usa = json
        .get("entidades")
        .and_then(Value::as_array)
        .is_some_and(|l| l.iter().any(|e| e.get("Falar").is_some()));
    if !usa {
        return Ok(());
    }
    let Some(estado) = json.get_mut("estado").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let (propria, fonte, tamanho) = match estado.get("dialogos") {
        Some(d) => (
            d.get("interface").and_then(Value::as_str) == Some("propria"),
            d.get("fonte").and_then(Value::as_str).map(str::to_string),
            d.get("tamanho").and_then(Value::as_u64).unwrap_or(16),
        ),
        None => return Ok(()), // sem diálogos a carga acusa o erro
    };
    let vars = estado
        .entry("vars")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or("estado.vars precisa ser um objeto")?;
    vars.entry("falar_perto").or_insert(json!(false));
    vars.entry("falar_texto").or_insert(json!(""));
    if propria {
        return Ok(());
    }
    let mut texto = json!({"tipo": "texto", "texto": "{falar_texto}", "ancora": "centro", "tamanho": tamanho,
                           "cor": [255, 240, 170]});
    if let Some(f) = fonte {
        texto["fonte"] = json!(f);
    }
    let dica = json!({"id": "falar_dica", "tipo": "painel", "ancora": "base", "y": -70, "w": 170, "h": 38,
        "se": [{"variavel": "falar_perto", "op": "==", "valor": true},
               {"variavel": "dialogo_aberto", "op": "==", "valor": false}],
        "estilo": {"cor": [0, 0, 0], "alfa": 0.6, "raio": 10, "borda": {"largura": 1, "cor": [255, 255, 255]}},
        "clicavel": true, "hover": {"cor": [50, 50, 50]}, "filhos": [texto]});
    estado
        .entry("interface")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or("estado.interface precisa ser uma lista")?
        .push(dica);
    Ok(())
}

/// O que aconteceu neste quadro e interessa a quem chama o diálogo.
#[derive(Debug, Default, Clone, Copy)]
pub struct Entrada {
    /// E, Espaço ou Enter acabou de ser apertado.
    pub tecla: bool,
    /// A dica (`falar_dica`) foi clicada ou tocada.
    pub botao: bool,
    /// Ponto do mundo clicado ou tocado neste quadro.
    pub toque: Option<(f64, f64)>,
    /// Já há diálogo ou menu aberto: nada abre.
    pub ocupado: bool,
}

#[derive(Debug, Default)]
pub struct Falar {
    /// Objetos cuja `aproximacao` já abriu e que o jogador ainda não deixou para trás.
    bloqueados: HashSet<u64>,
    perto: bool,
    texto: String,
}

fn pos(cena: &Cena, id: u64) -> Option<(f64, f64)> {
    Some((
        cena.numero(id, "Transform", "x")?,
        cena.numero(id, "Transform", "y")?,
    ))
}

impl Falar {
    pub fn novo() -> Self {
        Falar::default()
    }

    /// `true` se a cena tem algum `Falar` (o jogo só chama `passo` nesse caso).
    pub fn existe(cena: &Cena) -> bool {
        !cena.query(&["Falar"]).is_empty()
    }

    /// Um quadro: atualiza a dica e devolve o diálogo a abrir, se for o caso.
    pub fn passo(&mut self, cena: &mut Cena, e: Entrada) -> Option<String> {
        let jogador = cena
            .query(&["Etiquetas", "Transform"])
            .into_iter()
            .find(|id| {
                cena.get(*id)
                    .and_then(|x| x.componente("Etiquetas"))
                    .and_then(|t| t.as_array().cloned())
                    .is_some_and(|t| t.iter().any(|x| x == "jogador"))
            })
            .and_then(|id| pos(cena, id));
        let vars = cena.estado.get("vars").cloned().unwrap_or(Value::Null);
        let mut perto: Vec<(f64, u64, Config, String)> = Vec::new();
        if let Some(j) = jogador {
            for id in cena.query(&["Falar", "Transform"]) {
                let (Some(p), Some(c)) = (
                    pos(cena, id),
                    cena.get(id)
                        .and_then(|x| x.componente("Falar"))
                        .and_then(|v| ler_config(&v, "Falar", None, &vars).ok()),
                ) else {
                    continue;
                };
                let d = ((p.0 - j.0).powi(2) + (p.1 - j.1).powi(2)).sqrt();
                // O primeiro diálogo cujas condições valem; se nenhum vale, o objeto não fala agora.
                let estado = json!({"vars": vars});
                let Some(nome) = c
                    .dialogos
                    .iter()
                    .find(|(_, cond)| regras::avaliar(cond, &estado))
                    .map(|(n, _)| n.clone())
                else {
                    continue;
                };
                if d <= c.distancia {
                    perto.push((d, id, c, nome));
                }
            }
        }
        perto.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ids: HashSet<u64> = perto.iter().map(|p| p.1).collect();
        self.bloqueados.retain(|id| ids.contains(id));

        let dica = perto.iter().find(|p| p.2.tecla || p.2.botao);
        let (mostrar, texto) = match dica {
            Some((_, _, c, _)) if !e.ocupado => (
                true,
                if c.tecla {
                    format!("[E] {}", c.texto)
                } else {
                    c.texto.clone()
                },
            ),
            _ => (false, String::new()),
        };
        if mostrar != self.perto || texto != self.texto {
            let _ = cena.var_definir("falar_perto", &json!(mostrar));
            let _ = cena.var_definir("falar_texto", &json!(texto));
            self.perto = mostrar;
            self.texto = texto;
        }
        if e.ocupado {
            return None;
        }
        // Toque direto no objeto (precisa estar perto dele).
        if let Some((tx, ty)) = e.toque {
            for (_, id, c, nome) in &perto {
                if c.toque {
                    if let Some((x, y)) = pos(cena, *id) {
                        if (x - tx).hypot(y - ty) <= RAIO_TOQUE {
                            return Some(nome.clone());
                        }
                    }
                }
            }
        }
        for (_, id, c, nome) in &perto {
            if c.aproximacao && !self.bloqueados.contains(id) {
                self.bloqueados.insert(*id);
                return Some(nome.clone());
            }
        }
        let (_, _, c, nome) = perto.first()?;
        ((c.tecla && e.tecla) || (c.botao && e.botao)).then(|| nome.clone())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cena(falar: Value, jx: f64) -> Cena {
        let mut c = Cena::nova();
        c.estado = json!({"vars": {"falar_perto": false, "falar_texto": ""}});
        c.create(
            &json!({"nome": "jogador", "Transform": {"x": jx, "y": 0}, "Etiquetas": ["jogador"]}),
        )
        .unwrap();
        c.create(&json!({"nome": "velho", "Transform": {"x": 100, "y": 0}, "Falar": falar}))
            .unwrap();
        c
    }

    fn nomes() -> Vec<String> {
        vec!["velho".to_string()]
    }

    #[test]
    fn valida_modos_distancia_e_nome_do_dialogo() {
        let ok = |v: Value| validar(&cena(v, 0.0), &nomes());
        assert!(ok(json!({"dialogo": "velho"})).is_ok());
        assert!(ok(
            json!({"dialogo": "velho", "chamar": ["tecla", "toque", "botao", "aproximacao"]})
        )
        .is_ok());
        assert!(ok(json!({"dialogo": "outro"}))
            .unwrap_err()
            .contains("não existe"));
        assert!(ok(json!({"dialogo": "velho", "chamar": ["gritar"]}))
            .unwrap_err()
            .contains("chamar"));
        assert!(ok(json!({"dialogo": "velho", "chamar": []})).is_err());
        assert!(ok(json!({"dialogo": "velho", "distancia": 5}))
            .unwrap_err()
            .contains("distancia"));
        assert!(ok(json!({"dialogo": "velho", "x": 1}))
            .unwrap_err()
            .contains("desconhecida"));
        assert!(ok(json!({})).unwrap_err().contains("dialogo"));
    }

    #[test]
    fn dialogo_em_lista_escolhe_pelo_estado() {
        let mut f = Falar::novo();
        let mut c = cena(
            json!({"dialogo": [{"dialogo": "a", "se": [{"variavel": "missao", "op": "==", "valor": 1}]}, "velho"]}),
            80.0,
        );
        c.estado["vars"]["missao"] = json!(0);
        let tecla = Entrada {
            tecla: true,
            ..Entrada::default()
        };
        assert_eq!(
            f.passo(&mut c, tecla),
            Some("velho".into()),
            "missao 0 cai no padrão"
        );
        c.estado["vars"]["missao"] = json!(1);
        assert!(validar(&c, &["a".into(), "velho".into()]).is_ok());
        assert_eq!(f.passo(&mut c, tecla), Some("a".into()));
        assert!(validar(&c, &nomes()).unwrap_err().contains("não existe"));
    }

    #[test]
    fn tecla_so_perto_e_mostra_a_dica() {
        let mut f = Falar::novo();
        let mut c = cena(json!({"dialogo": "velho", "distancia": 50}), 0.0);
        let tecla = Entrada {
            tecla: true,
            ..Entrada::default()
        };
        assert_eq!(f.passo(&mut c, tecla), None, "longe");
        assert_eq!(c.var_ler("falar_perto").unwrap(), json!(false));
        let j = c.find("jogador").unwrap().id;
        c.definir_numero(j, "Transform", "x", 70.0);
        assert_eq!(
            f.passo(&mut c, Entrada::default()),
            None,
            "perto sem apertar nada"
        );
        assert_eq!(c.var_ler("falar_perto").unwrap(), json!(true));
        assert_eq!(c.var_ler("falar_texto").unwrap(), json!("[E] Falar"));
        assert_eq!(f.passo(&mut c, tecla), Some("velho".into()));
        // ocupado (diálogo aberto): some a dica e nada abre
        let ocupado = Entrada {
            tecla: true,
            ocupado: true,
            ..Entrada::default()
        };
        assert_eq!(f.passo(&mut c, ocupado), None);
        assert_eq!(c.var_ler("falar_perto").unwrap(), json!(false));
    }

    #[test]
    fn aproximacao_abre_uma_vez_ate_se_afastar() {
        let mut f = Falar::novo();
        let mut c = cena(json!({"dialogo": "velho", "chamar": ["aproximacao"]}), 0.0);
        let j = c.find("jogador").unwrap().id;
        assert_eq!(f.passo(&mut c, Entrada::default()), None);
        c.definir_numero(j, "Transform", "x", 60.0);
        assert_eq!(f.passo(&mut c, Entrada::default()), Some("velho".into()));
        assert_eq!(
            f.passo(&mut c, Entrada::default()),
            None,
            "ainda perto: não repete"
        );
        assert_eq!(
            c.var_ler("falar_perto").unwrap(),
            json!(false),
            "sem tecla nem botão não há dica"
        );
        c.definir_numero(j, "Transform", "x", 0.0);
        f.passo(&mut c, Entrada::default());
        c.definir_numero(j, "Transform", "x", 60.0);
        assert_eq!(
            f.passo(&mut c, Entrada::default()),
            Some("velho".into()),
            "voltou"
        );
    }

    #[test]
    fn toque_no_objeto_e_botao() {
        let mut f = Falar::novo();
        let mut c = cena(
            json!({"dialogo": "velho", "chamar": ["toque", "botao"], "texto": "Conversar"}),
            60.0,
        );
        let perto = |t| Entrada {
            toque: Some(t),
            ..Entrada::default()
        };
        assert_eq!(
            f.passo(&mut c, perto((300.0, 300.0))),
            None,
            "clique longe do objeto"
        );
        assert_eq!(f.passo(&mut c, perto((110.0, 10.0))), Some("velho".into()));
        assert_eq!(
            c.var_ler("falar_texto").unwrap(),
            json!("Conversar"),
            "só botão: sem [E]"
        );
        let botao = Entrada {
            botao: true,
            ..Entrada::default()
        };
        assert_eq!(f.passo(&mut c, botao), Some("velho".into()));
        // jogador longe: toque no objeto não abre
        let j = c.find("jogador").unwrap().id;
        c.definir_numero(j, "Transform", "x", -500.0);
        assert_eq!(f.passo(&mut c, perto((100.0, 0.0))), None);
    }

    #[test]
    fn preparar_poe_vars_e_dica_so_quando_ha_falar() {
        let mut sem = json!({"estado": {"dialogos": {"falas": {}}}, "entidades": [{"nome": "a"}]});
        preparar(&mut sem).unwrap();
        assert!(sem["estado"].get("interface").is_none());
        let mut com = json!({"estado": {"dialogos": {"falas": {}}}, "entidades": [{"nome": "a", "Falar": {}}]});
        preparar(&mut com).unwrap();
        assert_eq!(com["estado"]["vars"]["falar_perto"], json!(false));
        assert!(com["estado"]["interface"]
            .to_string()
            .contains("falar_dica"));
        let mut propria =
            json!({"estado": {"dialogos": {"interface": "propria"}}, "entidades": [{"Falar": {}}]});
        preparar(&mut propria).unwrap();
        assert!(propria["estado"].get("interface").is_none());
        assert!(propria["estado"]["vars"].get("falar_texto").is_some());
    }
}
