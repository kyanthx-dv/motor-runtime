//! Coletáveis: componente `Coletavel` em qualquer objeto (moeda, poção, caixa de munição, página de diário...).
//! Nada é obrigatório: cada campo é opcional e dá para combinar como quiser.
//!
//! ```json
//! "Coletavel": {
//!   "quem": ["jogador"], "modo": ["tocar", "ima"], "distancia": 24,
//!   "ima": {"raio": 120, "velocidade": 240},
//!   "dar": {"item": "moeda", "quantidade": 1},
//!   "variavel": {"nome": "pontos", "somar": 10},
//!   "chamar": [{"comando": "vida.curar", "args": {"valor": 20}}],
//!   "som": "moeda", "particulas": "brilho", "some": true
//! }
//! ```
//! - `quem`: etiquetas de quem pode coletar (padrão `["jogador"]`); `"*"` = qualquer objeto com posição.
//! - `modo` (lista; padrão `["tocar"]`): `tocar` (chegar a `distancia` px, padrão 24), `ima` (o coletável vai até quem
//!   está a `ima.raio` px, com `ima.velocidade` px/s, e é coletado ao chegar), `tecla` (E, Espaço ou Enter, perto) e
//!   `botao` (a variável `botao_<nome>` fica verdadeira, perto; o nome vem de `"botao": "pegar"` e a interface liga um
//!   botão com `"entrada": "pegar"`; o jeito do celular).
//! - Ao coletar, em ordem: `dar` (item de `estado.itens`, respeita o máximo), `variavel` (`somar` ou `definir`),
//!   `chamar` (comandos de componentes em quem coletou, ou em `"alvo": "coletavel"`), `som`, `particulas`
//!   (emissor de `estado.particulas`, nasce no coletável) e, se `some` não for `false`, o objeto some.
//! - Sempre sai o evento `coletavel.coletou` para as regras: `a` = o coletável, `b` = quem coletou. Qualquer coisa
//!   que o jogo queira (diálogo, quest, efeito, soltar outro objeto) cabe numa regra:
//!   `{"quando": {"evento": "componente", "nome": "coletavel.coletou", "a": {"etiqueta": "chave"}}, "fazer": [...]}`.
use crate::componentes::Chamada;
use crate::regras::Etiquetas;
use runtime_core::Cena;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

const MODOS: [&str; 4] = ["tocar", "ima", "tecla", "botao"];
const CHAVES: [&str; 12] = [
    "quem",
    "modo",
    "distancia",
    "ima",
    "botao",
    "dar",
    "variavel",
    "chamar",
    "som",
    "particulas",
    "some",
    "tecla",
];

#[derive(Debug, Clone)]
struct Config {
    quem: Vec<String>,
    tocar: bool,
    ima: Option<(f64, f64)>,
    tecla: bool,
    botao: Option<String>,
    distancia: f64,
    dar: Option<(String, f64)>,
    variavel: Option<(String, Op, f64)>,
    chamar: Vec<(String, Map<String, Value>, bool)>,
    som: Option<String>,
    particulas: Option<String>,
    some: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Somar,
    Definir,
}

fn texto<'a>(m: &'a Map<String, Value>, k: &str, onde: &str) -> Result<Option<&'a str>, String> {
    match m.get(k) {
        None => Ok(None),
        Some(Value::String(s)) if !s.is_empty() && s.chars().count() <= 40 => Ok(Some(s)),
        Some(_) => Err(format!("{onde}.{k}: texto de 1 a 40 letras")),
    }
}

fn ler_config(v: &Value, onde: &str, estado: &Value) -> Result<Config, String> {
    let o = v
        .as_object()
        .ok_or_else(|| format!("{onde}: Coletavel precisa ser um objeto"))?;
    if let Some(k) = o.keys().find(|k| !CHAVES.contains(&k.as_str())) {
        return Err(format!("{onde}: chave desconhecida \"{k}\""));
    }
    let quem = match o.get("quem") {
        None => vec!["jogador".to_string()],
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        Some(Value::Array(l)) if !l.is_empty() && l.len() <= 8 => l
            .iter()
            .map(|e| {
                e.as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .ok_or_else(|| format!("{onde}.quem: lista de etiquetas (texto)"))
            })
            .collect::<Result<_, _>>()?,
        Some(_) => {
            return Err(format!(
                "{onde}.quem: uma etiqueta, uma lista delas, ou \"*\""
            ))
        }
    };
    let modos: Vec<&str> = match o.get("modo") {
        None => vec!["tocar"],
        Some(Value::String(s)) if MODOS.contains(&s.as_str()) => vec![s.as_str()],
        Some(Value::Array(l)) if !l.is_empty() && l.len() <= 4 => l
            .iter()
            .map(|m| {
                m.as_str()
                    .filter(|s| MODOS.contains(s))
                    .ok_or_else(|| format!("{onde}.modo: aceita {MODOS:?}"))
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(format!("{onde}.modo: uma lista com {MODOS:?}")),
    };
    let distancia = match o.get("distancia") {
        None => 24.0,
        Some(d) => d
            .as_f64()
            .filter(|d| (1.0..=400.0).contains(d))
            .ok_or_else(|| format!("{onde}.distancia: de 1 a 400"))?,
    };
    let ima = if modos.contains(&"ima") {
        let i = o.get("ima").and_then(Value::as_object);
        let g = |k: &str, padrao: f64, min: f64, max: f64| -> Result<f64, String> {
            match i.and_then(|i| i.get(k)) {
                None => Ok(padrao),
                Some(v) => v
                    .as_f64()
                    .filter(|n| (min..=max).contains(n))
                    .ok_or_else(|| format!("{onde}.ima.{k}: de {min} a {max}")),
            }
        };
        Some((
            g("raio", 100.0, 1.0, 1000.0)?,
            g("velocidade", 220.0, 1.0, 3000.0)?,
        ))
    } else {
        if o.contains_key("ima") {
            return Err(format!("{onde}: `ima` só vale com o modo \"ima\""));
        }
        None
    };
    let botao = if modos.contains(&"botao") {
        Some(
            texto(o, "botao", onde)?
                .ok_or_else(|| format!("{onde}: o modo \"botao\" precisa de `botao` (nome)"))?
                .to_string(),
        )
    } else {
        None
    };
    let dar = match o.get("dar") {
        None => None,
        Some(d) => {
            let m = d
                .as_object()
                .ok_or_else(|| format!("{onde}.dar: {{\"item\": \"moeda\", \"quantidade\": 1}}"))?;
            let item = texto(m, "item", &format!("{onde}.dar"))?
                .ok_or_else(|| format!("{onde}.dar: falta `item`"))?;
            let defs = crate::inventario::ler(estado).map_err(|e| format!("{onde}.dar: {e}"))?;
            if !defs.contains_key(item) {
                return Err(format!(
                    "{onde}.dar: o item \"{item}\" não existe em estado.itens"
                ));
            }
            let q = match m.get("quantidade") {
                None => 1.0,
                Some(q) => q
                    .as_f64()
                    .filter(|q| q.fract() == 0.0 && (1.0..=9999.0).contains(q))
                    .ok_or_else(|| format!("{onde}.dar.quantidade: inteiro de 1 a 9999"))?,
            };
            Some((item.to_string(), q))
        }
    };
    let variavel = match o.get("variavel") {
        None => None,
        Some(d) => {
            let m = d.as_object().ok_or_else(|| {
                format!("{onde}.variavel: {{\"nome\": \"pontos\", \"somar\": 10}} ou {{\"nome\", \"definir\"}}")
            })?;
            let nome = texto(m, "nome", &format!("{onde}.variavel"))?
                .ok_or_else(|| format!("{onde}.variavel: falta `nome`"))?;
            if estado.get("vars").and_then(|v| v.get(nome)).is_none() {
                return Err(format!(
                    "{onde}.variavel: a variável \"{nome}\" não existe em estado.vars"
                ));
            }
            let (op, n) = match (m.get("somar"), m.get("definir")) {
                (Some(n), None) => (Op::Somar, n),
                (None, Some(n)) => (Op::Definir, n),
                _ => return Err(format!("{onde}.variavel: use `somar` ou `definir` (um só)")),
            };
            let n = n
                .as_f64()
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("{onde}.variavel: o valor é um número"))?;
            Some((nome.to_string(), op, n))
        }
    };
    let chamar = match o.get("chamar") {
        None => Vec::new(),
        Some(Value::Array(l)) if l.len() <= 8 => l
            .iter()
            .map(|c| {
                let m = c
                    .as_object()
                    .ok_or_else(|| format!("{onde}.chamar: lista de {{comando, args}}"))?;
                let cmd = texto(m, "comando", &format!("{onde}.chamar"))?
                    .filter(|c| c.contains('.'))
                    .ok_or_else(|| format!("{onde}.chamar: `comando` é \"componente.comando\""))?;
                let args = m.get("args").map_or(Ok(Map::new()), |a| {
                    a.as_object()
                        .cloned()
                        .ok_or_else(|| format!("{onde}.chamar.args: objeto"))
                })?;
                let no_coletavel = match m.get("alvo").and_then(Value::as_str) {
                    None | Some("coletor") => false,
                    Some("coletavel") => true,
                    Some(_) => {
                        return Err(format!("{onde}.chamar.alvo: \"coletor\" ou \"coletavel\""))
                    }
                };
                Ok((cmd.to_string(), args, no_coletavel))
            })
            .collect::<Result<_, String>>()?,
        Some(_) => return Err(format!("{onde}.chamar: lista de até 8 comandos")),
    };
    let som = texto(o, "som", onde)?.map(str::to_string);
    let particulas = match texto(o, "particulas", onde)? {
        None => None,
        Some(n) => {
            if estado.get("particulas").and_then(|p| p.get(n)).is_none() {
                return Err(format!(
                    "{onde}.particulas: o emissor \"{n}\" não existe em estado.particulas"
                ));
            }
            Some(n.to_string())
        }
    };
    let some = match o.get("some") {
        None => true,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{onde}.some: true ou false"))?,
    };
    Ok(Config {
        quem,
        tocar: modos.contains(&"tocar"),
        ima,
        tecla: modos.contains(&"tecla"),
        botao,
        distancia,
        dar,
        variavel,
        chamar,
        som,
        particulas,
        some,
    })
}

/// Confere todos os `Coletavel` da cena (na carga).
pub fn validar(cena: &Cena) -> Result<(), String> {
    for id in cena.query(&["Coletavel"]) {
        let nome = cena.get(id).map(|e| e.nome.clone()).unwrap_or_default();
        let c = cena
            .get(id)
            .and_then(|e| e.componente("Coletavel"))
            .unwrap_or(Value::Null);
        ler_config(&c, &format!("entidade \"{nome}\".Coletavel"), &cena.estado)?;
    }
    Ok(())
}

/// O que o jogo entrega a cada passo.
#[derive(Debug, Clone, Copy, Default)]
pub struct Entrada {
    /// E, Espaço ou Enter foi apertado neste passo.
    pub tecla: bool,
}

#[derive(Debug, Default)]
pub struct Saida {
    pub eventos: Vec<(String, Value)>,
    pub emitidos: Vec<String>,
    pub particulas: Vec<(String, f64, f64)>,
    pub chamadas: Vec<Chamada>,
    pub destruiu: bool,
    pub erros: Vec<String>,
}

/// Guarda as configurações lidas (por objeto) para não reler o JSON todo passo.
#[derive(Debug, Default)]
pub struct Coletaveis {
    cache: HashMap<u64, (Value, Option<Config>)>,
    /// Coletáveis com `some: false` que já foram pegos (não pegam de novo).
    coletados: HashSet<u64>,
}

fn pos(cena: &Cena, id: u64) -> Option<(f64, f64)> {
    cena.numero(id, "Transform", "x")
        .zip(cena.numero(id, "Transform", "y"))
}

impl Coletaveis {
    pub fn novo() -> Self {
        Self::default()
    }

    pub fn existe(cena: &Cena) -> bool {
        !cena.query(&["Coletavel"]).is_empty()
    }

    fn config(&mut self, cena: &Cena, id: u64, erros: &mut Vec<String>) -> Option<Config> {
        let atual = cena.get(id)?.componente("Coletavel")?;
        if let Some((v, c)) = self.cache.get(&id) {
            if *v == atual {
                return c.clone();
            }
        }
        let c = match ler_config(&atual, &format!("Coletavel (objeto {id})"), &cena.estado) {
            Ok(c) => Some(c),
            Err(e) => {
                erros.push(e);
                None
            }
        };
        self.cache.insert(id, (atual, c.clone()));
        c
    }

    pub fn passo(
        &mut self,
        cena: &mut Cena,
        etiquetas: &Etiquetas,
        entrada: Entrada,
        dt: f64,
    ) -> Saida {
        let mut s = Saida::default();
        let coletaveis = cena.query(&["Coletavel", "Transform"]);
        let eh_coletavel: HashSet<u64> = coletaveis.iter().copied().collect();
        if coletaveis.is_empty() {
            self.cache.clear();
            return s;
        }
        let todos: Vec<(u64, f64, f64)> = cena.posicoes().collect();
        for id in coletaveis {
            if self.coletados.contains(&id) {
                continue;
            }
            let Some(c) = self.config(cena, id, &mut s.erros) else {
                continue;
            };
            let Some((x, y)) = pos(cena, id) else {
                continue;
            };
            // Quem pode coletar, e o mais perto deles.
            let mut melhor: Option<(u64, f64)> = None;
            for &(o, ox, oy) in &todos {
                if o == id || eh_coletavel.contains(&o) {
                    continue;
                }
                if !(c.quem.iter().any(|q| q == "*") || c.quem.iter().any(|q| etiquetas.tem(o, q)))
                {
                    continue;
                }
                let d = (ox - x).hypot(oy - y);
                if melhor.is_none_or(|(_, m)| d < m) {
                    melhor = Some((o, d));
                }
            }
            let Some((coletor, dist)) = melhor else {
                continue;
            };
            let botao_on = c.botao.as_ref().is_some_and(|b| {
                cena.var_ler(&format!("botao_{b}"))
                    .ok()
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
            });
            let pega = dist <= c.distancia && (c.tocar || (c.tecla && entrada.tecla) || botao_on);
            if !pega {
                // Ímã: puxa o coletável até quem está perto.
                if let (Some((raio, vel)), Some((cx, cy))) = (c.ima, pos(cena, coletor)) {
                    if dist <= raio && dist > 0.0 {
                        let passo = (vel * dt).min(dist);
                        let (nx, ny) = (x + (cx - x) / dist * passo, y + (cy - y) / dist * passo);
                        cena.definir_numero(id, "Transform", "x", nx);
                        cena.definir_numero(id, "Transform", "y", ny);
                    }
                }
                continue;
            }
            self.coletar(cena, id, coletor, (x, y), &c, &mut s);
        }
        s
    }

    fn coletar(
        &mut self,
        cena: &mut Cena,
        id: u64,
        coletor: u64,
        p: (f64, f64),
        c: &Config,
        s: &mut Saida,
    ) {
        if let Some((item, q)) = &c.dar {
            let var = crate::inventario::variavel(item);
            let max = crate::inventario::ler(&cena.estado)
                .ok()
                .and_then(|d| d.get(item).map(|d| d.max as f64))
                .unwrap_or(99.0);
            let atual = cena
                .var_ler(&var)
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            if let Err(e) = cena.var_definir(&var, &json!((atual + q).clamp(0.0, max))) {
                s.erros
                    .push(format!("Coletavel: dar \"{item}\": {}", e.detalhe));
            }
        }
        if let Some((nome, op, n)) = &c.variavel {
            let atual = cena
                .var_ler(nome)
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let novo = if *op == Op::Somar { atual + n } else { *n };
            if let Err(e) = cena.var_definir(nome, &json!(novo)) {
                s.erros
                    .push(format!("Coletavel: variável \"{nome}\": {}", e.detalhe));
            }
        }
        for (cmd, args, no_coletavel) in &c.chamar {
            s.chamadas.push(Chamada {
                alvo: if *no_coletavel { id } else { coletor },
                origem: id,
                comando: cmd.clone(),
                args: args.clone(),
            });
        }
        if let Some(n) = &c.som {
            s.emitidos.push(n.clone());
        }
        if let Some(n) = &c.particulas {
            s.particulas.push((n.clone(), p.0, p.1));
        }
        s.eventos.push((
            "componente".into(),
            json!({"nome": "coletavel.coletou", "entidade": id, "outro": coletor}),
        ));
        if c.some {
            cena.destroy(id);
            self.cache.remove(&id);
            s.destruiu = true;
        } else {
            // Sem sumir, só coleta uma vez.
            self.coletados.insert(id);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cena(coletavel: Value) -> Cena {
        let mut c = Cena::nova();
        c.estado = json!({"vars": {"pontos": 0, "item_moeda": 0}, "itens": {"moeda": {"nome": "Moeda", "max": 5}},
            "particulas": {"brilho": {}}});
        c.create(&json!({"id": 1, "nome": "heroi", "Transform": {"x": 100.0, "y": 100.0}, "Etiquetas": ["jogador"]}))
            .unwrap();
        c.create(&json!({"id": 2, "nome": "moeda", "Transform": {"x": 150.0, "y": 100.0}, "Coletavel": coletavel}))
            .unwrap();
        c
    }

    fn rodar(c: &mut Cena, t: &mut Coletaveis, entrada: Entrada) -> Saida {
        let et = Etiquetas::de_cena(c);
        t.passo(c, &et, entrada, 1.0 / 60.0)
    }

    #[test]
    fn tocar_da_item_soma_variavel_chama_e_some() {
        let mut c = cena(
            json!({"distancia": 60, "dar": {"item": "moeda", "quantidade": 3},
            "variavel": {"nome": "pontos", "somar": 10}, "som": "moeda", "particulas": "brilho",
            "chamar": [{"comando": "vida.curar", "args": {"valor": 20}}]}),
        );
        let mut t = Coletaveis::novo();
        let s = rodar(&mut c, &mut t, Entrada::default());
        assert!(s.erros.is_empty(), "{:?}", s.erros);
        assert_eq!(c.var_ler("item_moeda").unwrap(), json!(3.0));
        assert_eq!(c.var_ler("pontos").unwrap(), json!(10.0));
        assert_eq!(s.emitidos, vec!["moeda".to_string()]);
        assert_eq!(s.particulas.len(), 1);
        assert_eq!(
            (s.chamadas[0].alvo, s.chamadas[0].origem),
            (1, 2),
            "cura quem coletou"
        );
        assert_eq!(s.eventos[0].1["nome"], "coletavel.coletou");
        assert_eq!(
            (
                s.eventos[0].1["entidade"].as_u64(),
                s.eventos[0].1["outro"].as_u64()
            ),
            (Some(2), Some(1))
        );
        assert!(s.destruiu);
    }

    #[test]
    fn respeita_o_maximo_do_item() {
        let mut c = cena(json!({"distancia": 60, "dar": {"item": "moeda", "quantidade": 99}}));
        rodar(&mut c, &mut Coletaveis::novo(), Entrada::default());
        assert_eq!(c.var_ler("item_moeda").unwrap(), json!(5.0));
    }

    #[test]
    fn longe_nao_pega_e_so_quem_tem_a_etiqueta_pega() {
        let mut c = cena(json!({"distancia": 10}));
        let mut t = Coletaveis::novo();
        assert!(rodar(&mut c, &mut t, Entrada::default()).eventos.is_empty());
        let mut c = cena(json!({"distancia": 60, "quem": ["aliado"]}));
        assert!(rodar(&mut c, &mut Coletaveis::novo(), Entrada::default())
            .eventos
            .is_empty());
        let mut c = cena(json!({"distancia": 60, "quem": "*"}));
        assert_eq!(
            rodar(&mut c, &mut Coletaveis::novo(), Entrada::default())
                .eventos
                .len(),
            1
        );
    }

    #[test]
    fn ima_puxa_ate_chegar_e_entao_coleta() {
        let mut c = cena(
            json!({"modo": ["tocar", "ima"], "distancia": 8, "ima": {"raio": 100, "velocidade": 600}}),
        );
        let mut t = Coletaveis::novo();
        let mut coletou = false;
        let mut ultimo = 50.0;
        for _ in 0..30 {
            let s = rodar(&mut c, &mut t, Entrada::default());
            if !s.eventos.is_empty() {
                coletou = true;
                break;
            }
            let d = c.numero(2, "Transform", "x").unwrap() - 100.0;
            assert!(d < ultimo, "chegando mais perto");
            ultimo = d;
        }
        assert!(coletou);
    }

    #[test]
    fn tecla_e_botao_so_valem_quando_acionados_e_some_false_coleta_uma_vez() {
        let mut c = cena(json!({"modo": ["tecla"], "distancia": 80, "some": false,
            "variavel": {"nome": "pontos", "somar": 1}}));
        let mut t = Coletaveis::novo();
        assert!(
            rodar(&mut c, &mut t, Entrada::default()).eventos.is_empty(),
            "sem apertar a tecla"
        );
        assert_eq!(
            rodar(&mut c, &mut t, Entrada { tecla: true }).eventos.len(),
            1
        );
        assert!(
            rodar(&mut c, &mut t, Entrada { tecla: true })
                .eventos
                .is_empty(),
            "uma vez só"
        );
        assert_eq!(c.var_ler("pontos").unwrap(), json!(1.0));
        assert!(c.get(2).is_some(), "não some");

        let mut c = cena(json!({"modo": "botao", "botao": "pegar", "distancia": 80}));
        c.estado["vars"]["botao_pegar"] = json!(false);
        let mut t = Coletaveis::novo();
        assert!(rodar(&mut c, &mut t, Entrada::default()).eventos.is_empty());
        c.var_definir("botao_pegar", &json!(true)).unwrap();
        assert_eq!(rodar(&mut c, &mut t, Entrada::default()).eventos.len(), 1);
    }

    #[test]
    fn contrato_ruim_da_mensagem_clara() {
        let ruim = |v: Value| validar(&cena(v)).unwrap_err();
        assert!(ruim(json!({"coisa": 1})).contains("coisa"));
        assert!(ruim(json!({"modo": ["voar"]})).contains("modo"));
        assert!(ruim(json!({"modo": "botao"})).contains("botao"));
        assert!(ruim(json!({"ima": {}})).contains("ima"));
        assert!(ruim(json!({"dar": {"item": "ouro"}})).contains("ouro"));
        assert!(ruim(json!({"variavel": {"nome": "nada", "somar": 1}})).contains("nada"));
        assert!(ruim(json!({"variavel": {"nome": "pontos"}})).contains("somar"));
        assert!(ruim(json!({"particulas": "fogo"})).contains("fogo"));
        assert!(ruim(json!({"distancia": 0})).contains("distancia"));
        assert!(ruim(json!({"chamar": [{"comando": "curar"}]})).contains("comando"));
        assert!(validar(&cena(json!({}))).is_ok());
    }
}
