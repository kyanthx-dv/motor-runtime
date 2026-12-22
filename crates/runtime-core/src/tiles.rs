//! Mapa de tiles (`core/systems/tiles.js`): componente `Tiles { tamanho, colunas, linhas, paleta:[{solido?}], dados:[0|k], gerado? }`
//! com `Transform` no canto superior esquerdo. O sistema cria colisores estáticos (entidades `_tile`, etiqueta `solido`).

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};
use serde_json::{Map, Value};

/// Visão de um `Tiles` já lido do `Value` (sem copiar `dados`).
pub(crate) struct Mapa<'a> {
    pub ox: f64,
    pub oy: f64,
    pub tamanho: f64,
    pub colunas: i64,
    pub linhas: i64,
    pub dados: &'a [Value],
    pub paleta: &'a [Value],
}

impl<'a> Mapa<'a> {
    pub(crate) fn de(c: &'a Cena, id: u64) -> Option<Mapa<'a>> {
        let e = c.entidades.get(&id)?;
        let (ox, oy) = e.transform?;
        let t = e.componentes.get("Tiles")?.as_object()?;
        Some(Mapa {
            ox,
            oy,
            tamanho: t.get("tamanho")?.as_f64()?,
            colunas: t.get("colunas")?.as_f64()? as i64,
            linhas: t.get("linhas")?.as_f64()? as i64,
            dados: t.get("dados")?.as_array()?,
            paleta: t.get("paleta")?.as_array()?,
        })
    }

    /// Índice da célula que contém o ponto do mundo, ou `None` se fora do mapa.
    pub(crate) fn celula(&self, x: f64, y: f64) -> Option<usize> {
        let c = ((x - self.ox) / self.tamanho).floor();
        let r = ((y - self.oy) / self.tamanho).floor();
        if c < 0.0 || r < 0.0 || c >= self.colunas as f64 || r >= self.linhas as f64 {
            None
        } else {
            Some(r as usize * self.colunas as usize + c as usize)
        }
    }

    pub(crate) fn valor(&self, c: i64, r: i64) -> f64 {
        self.dados
            .get(r as usize * self.colunas as usize + c as usize)
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    }

    /// `paleta[k-1].lados` (quais lados do tile bloqueiam; ver `Body.lados`). `None` = todos.
    pub(crate) fn lados(&self, k: f64) -> Option<&'a Value> {
        if k > 0.0 {
            self.paleta.get(k as usize - 1)?.get("lados")
        } else {
            None
        }
    }

    /// `k > 0 && paleta[k-1].solido`.
    pub(crate) fn solido(&self, k: f64) -> bool {
        k > 0.0
            && self
                .paleta
                .get(k as usize - 1)
                .and_then(|p| p.get("solido"))
                .is_some_and(crate::validar::verdadeiro)
    }
}

impl Cena {
    /// `Tiles.em`: valor da célula no ponto do mundo (0 fora do mapa).
    pub fn tile_em(&self, id: u64, x: f64, y: f64) -> f64 {
        let Some(m) = Mapa::de(self, id) else {
            return 0.0;
        };
        m.celula(x, y)
            .and_then(|i| m.dados.get(i))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    }

    /// Autotile: máscara de vizinhos iguais (N=1, L=2, S=4, O=8).
    pub fn tile_mascara(&self, id: u64, c: i64, r: i64) -> u8 {
        let Some(m) = Mapa::de(self, id) else {
            return 0;
        };
        let k = m.valor(c, r);
        let v = |cc: i64, rr: i64| {
            cc >= 0 && rr >= 0 && cc < m.colunas && rr < m.linhas && m.valor(cc, rr) == k
        };
        u8::from(v(c, r - 1))
            | (u8::from(v(c + 1, r)) << 1)
            | (u8::from(v(c, r + 1)) << 2)
            | (u8::from(v(c - 1, r)) << 3)
    }

    /// `Tiles.definir`: pinta a célula (refaz os colisores se já gerados). `false` se fora do mapa.
    pub fn tile_definir(&mut self, id: u64, x: f64, y: f64, k: f64) -> Result<bool, Erro> {
        let (i, tam_paleta) = match Mapa::de(self, id) {
            Some(m) => match m.celula(x, y) {
                Some(i) => (i, m.paleta.len()),
                None => return Ok(false),
            },
            None => return Ok(false),
        };
        if k.fract() != 0.0 || !k.is_finite() || k < 0.0 || k > tam_paleta as f64 {
            return Err(Erro::novo(
                Codigo::TileForaDaPaleta,
                format!("tile {k} fora da paleta"),
            ));
        }
        let mut gerado = false;
        if let Some(Value::Object(t)) = self.comp_mut(id, "Tiles") {
            if let Some(Value::Array(d)) = t.get_mut("dados") {
                if let Some(v) = d.get_mut(i) {
                    *v = Value::from(k);
                }
            }
            gerado = matches!(t.get("gerado"), Some(Value::Bool(true)));
        }
        if gerado {
            self.tile_colisores(id);
        }
        Ok(true)
    }

    /// Sistema `tiles`: gera os colisores de cada mapa ainda não gerado.
    pub fn tiles(&mut self) {
        for id in self.query(&["Transform", "Tiles"]) {
            let gerado = matches!(
                self.entidades
                    .get(&id)
                    .and_then(|e| e.componentes.get("Tiles"))
                    .and_then(|t| t.get("gerado")),
                Some(Value::Bool(true))
            );
            if !gerado {
                self.tile_colisores(id);
            }
        }
    }

    /// Recria os colisores do mapa `id`: um retângulo por sequência horizontal de células sólidas.
    pub fn tile_colisores(&mut self, id: u64) {
        let antigos: Vec<u64> = self
            .entidades
            .values()
            .filter(|o| {
                o.nome == "_tile"
                    && o.componentes
                        .get("Tile")
                        .and_then(|t| t.get("dono"))
                        .and_then(Value::as_f64)
                        == Some(id as f64)
            })
            .map(|o| o.id)
            .collect();
        for o in antigos {
            self.destroy(o);
        }
        let mut novos: Vec<Value> = Vec::new();
        if let Some(m) = Mapa::de(self, id) {
            let s = m.tamanho;
            for r in 0..m.linhas {
                let mut c = 0;
                while c < m.colunas {
                    if !m.solido(m.valor(c, r)) {
                        c += 1;
                        continue;
                    }
                    // Uma sequência só junta células com os mesmos `lados` (tile "só por cima" não vira parede).
                    let lados = m.lados(m.valor(c, r));
                    let mut c1 = c;
                    while c1 < m.colunas
                        && m.solido(m.valor(c1, r))
                        && m.lados(m.valor(c1, r)) == lados
                    {
                        c1 += 1;
                    }
                    let mut obj = Map::new();
                    obj.insert("nome".into(), Value::from("_tile"));
                    obj.insert("Tile".into(), obj1("dono", Value::from(id)));
                    let mut t = Map::new();
                    t.insert("x".into(), Value::from(m.ox + (c + c1) as f64 * s / 2.0));
                    t.insert("y".into(), Value::from(m.oy + (r as f64 + 0.5) * s));
                    obj.insert("Transform".into(), Value::Object(t));
                    let mut b = Map::new();
                    b.insert("forma".into(), Value::from("retangulo"));
                    b.insert("w".into(), Value::from((c1 - c) as f64 * s));
                    b.insert("h".into(), Value::from(s));
                    b.insert("massa".into(), Value::from(0.0));
                    b.insert("elasticidade".into(), Value::from(0.0));
                    if let Some(l) = lados {
                        b.insert("lados".into(), l.clone());
                    }
                    obj.insert("Body".into(), Value::Object(b));
                    obj.insert(
                        "Etiquetas".into(),
                        Value::Array(vec![Value::from("solido")]),
                    );
                    novos.push(Value::Object(obj));
                    c = c1;
                }
            }
        }
        for n in novos {
            let _ = self.create(&n);
        }
        if let Some(Value::Object(t)) = self.comp_mut(id, "Tiles") {
            t.insert("gerado".to_string(), Value::Bool(true));
        }
    }
}

fn obj1(k: &str, v: Value) -> Value {
    let mut m = Map::new();
    m.insert(k.to_string(), v);
    Value::Object(m)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn colisores(c: &Cena) -> Vec<(f64, Option<Value>)> {
        let mut v: Vec<(f64, Option<Value>)> = c
            .find_all("_tile")
            .into_iter()
            .map(|id| {
                let e = c.get(id).unwrap();
                let b = e.componente("Body").unwrap();
                (b["w"].as_f64().unwrap(), b.get("lados").cloned())
            })
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    }

    fn mapa(paleta: Value) -> Cena {
        let mut c = Cena::nova();
        c.create(&json!({"nome": "mapa", "Transform": {"x": 0, "y": 0},
            "Tiles": {"tamanho": 10, "colunas": 4, "linhas": 1, "dados": [1, 1, 2, 2], "paleta": paleta}}))
            .unwrap();
        c.tiles();
        c
    }

    #[test]
    fn sem_lados_junta_a_sequencia_inteira() {
        let c = mapa(json!([{"solido": true}, {"solido": true}]));
        assert_eq!(colisores(&c), vec![(40.0, None)]);
    }

    #[test]
    fn lados_diferentes_nao_se_juntam_e_vao_para_o_body() {
        let c = mapa(json!([{"solido": true}, {"solido": true, "lados": ["cima"]}]));
        assert_eq!(
            colisores(&c),
            vec![(20.0, None), (20.0, Some(json!(["cima"])))]
        );
    }
}
