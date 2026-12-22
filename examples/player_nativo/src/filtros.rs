//! Filtros de tela leves (`estado.filtros`): vinheta, tom de cor, noite e linhas de TV. Ficam por cima do mundo e
//! atrás da interface; não são shaders, são camadas translúcidas baratas (rodam bem no celular).
//!
//! ```json
//! "filtros": [
//!   {"tipo": "vinheta", "forca": 0.6},
//!   {"tipo": "tom", "cor": [255, 140, 60], "alfa": 0.15},
//!   {"tipo": "noite", "forca": "escuridao"},
//!   {"tipo": "linhas", "alfa": 0.12}
//! ]
//! ```
//! - `vinheta`: cantos escurecidos (`forca` 0 a 1, padrão 0,5; `cor` padrão preto).
//! - `tom`: cobre a tela com uma cor translúcida (`cor`, `alfa` 0 a 1, padrão 0,2): pôr do sol, fogo, veneno, gelo.
//! - `noite`: azul escuro + vinheta suave (`forca` 0 a 1, padrão 0,6). Dia e noite = animar a `forca`.
//! - `linhas`: linhas de TV antiga a cada 3 pixels (`alfa` padrão 0,1).
//! - `forca` e `alfa` aceitam um **número** ou o **nome de uma variável** (0 a 1), lida a cada quadro: um script ou uma
//!   regra muda a variável e o filtro acompanha (ciclo dia e noite, dano, enjoo).
//! - Os filtros valem na ordem da lista. Variável que não existe dá erro na carga. Até 8 filtros.
use crate::render::{Cor, ItemDesenho, RetF};
use serde_json::Value;

const MAX_FILTROS: usize = 8;
/// Faixas da vinheta (mais faixas = degradê mais suave, mais retângulos).
const FAIXAS: usize = 24;

#[derive(Debug, Clone, PartialEq)]
enum Valor {
    Fixo(f32),
    Var(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Tipo {
    Vinheta { forca: Valor, cor: Cor },
    Tom { cor: Cor, alfa: Valor },
    Noite { forca: Valor },
    Linhas { alfa: Valor },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Filtros(Vec<Tipo>);

fn valor(
    v: Option<&Value>,
    padrao: f32,
    onde: &str,
    k: &str,
    vars: &Value,
) -> Result<Valor, String> {
    match v {
        None => Ok(Valor::Fixo(padrao)),
        Some(Value::Number(n)) => n
            .as_f64()
            .filter(|x| (0.0..=1.0).contains(x))
            .map(|x| Valor::Fixo(x as f32))
            .ok_or_else(|| format!("{onde}: `{k}` vai de 0 a 1")),
        Some(Value::String(s)) => {
            if vars.get(s).and_then(Value::as_f64).is_some() {
                Ok(Valor::Var(s.clone()))
            } else {
                Err(format!(
                    "{onde}: `{k}` aponta para \"{s}\", que não é variável numérica de estado.vars"
                ))
            }
        }
        Some(_) => Err(format!(
            "{onde}: `{k}` é um número de 0 a 1 ou o nome de uma variável"
        )),
    }
}

fn cor(v: Option<&Value>, padrao: Cor, onde: &str) -> Result<Cor, String> {
    let Some(v) = v else { return Ok(padrao) };
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{onde}: `cor` é [r, g, b]"))?;
    let c = |i: usize| {
        a[i].as_u64()
            .filter(|n| *n <= 255)
            .map(|n| n as u8)
            .ok_or_else(|| format!("{onde}: `cor` usa inteiros de 0 a 255"))
    };
    Ok(Cor(c(0)?, c(1)?, c(2)?))
}

/// Lê `estado.filtros`. Sem a chave, nenhum filtro.
pub fn ler(estado: &Value) -> Result<Filtros, String> {
    let Some(f) = estado.get("filtros") else {
        return Ok(Filtros::default());
    };
    let lista = f
        .as_array()
        .filter(|l| l.len() <= MAX_FILTROS)
        .ok_or_else(|| {
            format!("estado.filtros precisa ser uma lista de até {MAX_FILTROS} filtros")
        })?;
    let vars = estado.get("vars").cloned().unwrap_or(Value::Null);
    let mut saida = Vec::new();
    for (i, item) in lista.iter().enumerate() {
        let onde = format!("estado.filtros[{i}]");
        let o = item
            .as_object()
            .ok_or_else(|| format!("{onde}: precisa ser um objeto com `tipo`"))?;
        let tipo = o
            .get("tipo")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{onde}: falta `tipo`"))?;
        let permitidas: &[&str] = match tipo {
            "vinheta" => &["tipo", "forca", "cor"],
            "tom" => &["tipo", "cor", "alfa"],
            "noite" => &["tipo", "forca"],
            "linhas" => &["tipo", "alfa"],
            outro => {
                return Err(format!(
                    "{onde}: filtro desconhecido \"{outro}\" (vinheta, tom, noite, linhas)"
                ))
            }
        };
        if let Some(k) = o.keys().find(|k| !permitidas.contains(&k.as_str())) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
        saida.push(match tipo {
            "vinheta" => Tipo::Vinheta {
                forca: valor(o.get("forca"), 0.5, &onde, "forca", &vars)?,
                cor: cor(o.get("cor"), Cor(0, 0, 0), &onde)?,
            },
            "tom" => Tipo::Tom {
                cor: cor(o.get("cor"), Cor(255, 140, 60), &onde)?,
                alfa: valor(o.get("alfa"), 0.2, &onde, "alfa", &vars)?,
            },
            "noite" => Tipo::Noite {
                forca: valor(o.get("forca"), 0.6, &onde, "forca", &vars)?,
            },
            _ => Tipo::Linhas {
                alfa: valor(o.get("alfa"), 0.1, &onde, "alfa", &vars)?,
            },
        });
    }
    Ok(Filtros(saida))
}

fn a8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Valor {
    fn ler(&self, estado: &Value) -> f32 {
        match self {
            Valor::Fixo(x) => *x,
            Valor::Var(v) => estado
                .get("vars")
                .and_then(|vs| vs.get(v))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .clamp(0.0, 1.0) as f32,
        }
    }
}

pub fn vinheta(forca: f32, cor: Cor, tela: (f32, f32), saida: &mut Vec<ItemDesenho>) {
    if forca <= 0.0 {
        return;
    }
    let (w, h) = tela;
    let fundo = w.min(h) * 0.30 / FAIXAS as f32; // largura de cada faixa
    for i in 0..FAIXAS {
        // Da borda (i = 0, mais escura) para dentro (some).
        let t = 1.0 - i as f32 / FAIXAS as f32;
        let alfa = a8(forca * 0.85 * t * t);
        if alfa == 0 {
            continue;
        }
        let d = i as f32 * fundo;
        let (iw, ih) = (w - 2.0 * d, h - 2.0 * d);
        if iw <= 0.0 || ih <= 0.0 {
            break;
        }
        // Moldura de uma faixa: topo, base, esquerda e direita (sem sobrepor).
        for r in [
            RetF {
                x: d,
                y: d,
                w: iw,
                h: fundo,
            },
            RetF {
                x: d,
                y: h - d - fundo,
                w: iw,
                h: fundo,
            },
            RetF {
                x: d,
                y: d + fundo,
                w: fundo,
                h: ih - 2.0 * fundo,
            },
            RetF {
                x: w - d - fundo,
                y: d + fundo,
                w: fundo,
                h: ih - 2.0 * fundo,
            },
        ] {
            if r.w > 0.0 && r.h > 0.0 {
                saida.push(ItemDesenho::CorAlfa(cor, alfa, r));
            }
        }
    }
}

impl Filtros {
    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }

    /// Retângulos translúcidos de tela cheia, na ordem da lista, para desenhar por cima do mundo.
    pub fn desenhar(&self, estado: &Value, tela: (f32, f32)) -> Vec<ItemDesenho> {
        let mut s = Vec::new();
        let cheia = RetF {
            x: 0.0,
            y: 0.0,
            w: tela.0,
            h: tela.1,
        };
        for f in &self.0 {
            match f {
                Tipo::Vinheta { forca, cor } => vinheta(forca.ler(estado), *cor, tela, &mut s),
                Tipo::Tom { cor, alfa } => {
                    let a = a8(alfa.ler(estado));
                    if a > 0 {
                        s.push(ItemDesenho::CorAlfa(*cor, a, cheia));
                    }
                }
                Tipo::Noite { forca } => {
                    let k = forca.ler(estado);
                    let a = a8(k * 0.55);
                    if a > 0 {
                        s.push(ItemDesenho::CorAlfa(Cor(8, 14, 52), a, cheia));
                    }
                    vinheta(k * 0.6, Cor(0, 0, 20), tela, &mut s);
                }
                Tipo::Linhas { alfa } => {
                    let a = a8(alfa.ler(estado));
                    if a > 0 {
                        let mut y = 0.0;
                        while y < tela.1 {
                            s.push(ItemDesenho::CorAlfa(
                                Cor(0, 0, 0),
                                a,
                                RetF {
                                    x: 0.0,
                                    y,
                                    w: tela.0,
                                    h: 1.0,
                                },
                            ));
                            y += 3.0;
                        }
                    }
                }
            }
        }
        s
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn estado(f: Value) -> Value {
        json!({"vars": {"escuridao": 0.5, "texto": "x"}, "filtros": f})
    }

    #[test]
    fn le_os_quatro_tipos_e_variaveis() {
        let e = estado(json!([
            {"tipo": "vinheta", "forca": 0.7, "cor": [0, 0, 10]},
            {"tipo": "tom", "cor": [255, 0, 0], "alfa": "escuridao"},
            {"tipo": "noite"}, {"tipo": "linhas", "alfa": 0.2}]));
        let f = ler(&e).unwrap();
        assert_eq!(f.0.len(), 4);
        assert!(ler(&json!({})).unwrap().vazio());
    }

    #[test]
    fn erros_claros_na_carga() {
        let ruim = |f: Value| ler(&estado(f)).unwrap_err();
        assert!(ruim(json!([{"tipo": "blur"}])).contains("desconhecido"));
        assert!(ruim(json!([{"tipo": "tom", "alfa": 2}])).contains("0 a 1"));
        assert!(ruim(json!([{"tipo": "tom", "alfa": "naoexiste"}])).contains("variável"));
        assert!(ruim(json!([{"tipo": "tom", "alfa": "texto"}])).contains("numérica"));
        assert!(ruim(json!([{"tipo": "linhas", "forca": 1}])).contains("desconhecida"));
        assert!(ruim(json!([{"tipo": "tom", "cor": [1, 2]}])).contains("cor"));
        assert!(ruim(json!({})).contains("lista"));
        assert!(ruim(json!((0..9)
            .map(|_| json!({"tipo": "noite"}))
            .collect::<Vec<_>>()))
        .contains("até 8"));
    }

    #[test]
    fn variavel_muda_o_filtro_e_zero_nao_desenha() {
        let mut e = estado(json!([{"tipo": "tom", "cor": [10, 20, 30], "alfa": "escuridao"}]));
        let f = ler(&e).unwrap();
        let tela = (800.0, 450.0);
        match &f.desenhar(&e, tela)[0] {
            ItemDesenho::CorAlfa(c, a, r) => {
                assert_eq!(*c, Cor(10, 20, 30));
                assert_eq!(*a, 128);
                assert_eq!(r.w, 800.0);
            }
            _ => panic!(),
        }
        e["vars"]["escuridao"] = json!(0.0);
        assert!(f.desenhar(&e, tela).is_empty());
    }

    #[test]
    fn vinheta_escurece_mais_na_borda_e_fica_dentro_da_tela() {
        let e = estado(json!([{"tipo": "vinheta", "forca": 1}]));
        let itens = ler(&e).unwrap().desenhar(&e, (800.0, 450.0));
        assert!(itens.len() > 40 && itens.len() <= FAIXAS * 4);
        let mut maior_alfa = 0;
        let mut alfa_borda = 0;
        for i in &itens {
            if let ItemDesenho::CorAlfa(_, a, r) = i {
                assert!(
                    r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 800.01 && r.y + r.h <= 450.01,
                    "{r:?}"
                );
                maior_alfa = maior_alfa.max(*a);
                if r.x == 0.0 && r.y == 0.0 {
                    alfa_borda = *a;
                }
            }
        }
        assert_eq!(alfa_borda, maior_alfa, "a borda é a parte mais escura");
        let sem = estado(json!([{"tipo": "vinheta", "forca": 0}]));
        assert!(ler(&sem).unwrap().desenhar(&sem, (800.0, 450.0)).is_empty());
    }

    #[test]
    fn linhas_a_cada_3_pixels() {
        let e = estado(json!([{"tipo": "linhas"}]));
        assert_eq!(ler(&e).unwrap().desenhar(&e, (800.0, 450.0)).len(), 150);
    }
}
