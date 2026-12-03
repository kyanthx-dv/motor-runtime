//! Sistema de hierarquia (`core/systems/hierarquia.js`): entidade com `Pai = { id, dx, dy }` segue o pai.
//! Com `Pai.girar` o deslocamento é rotacionado por `Transform.rot` do pai e `Transform.rot` do filho vira
//! `rot` do pai + `Pai.rot`. Pais atualizam antes dos filhos; ciclos e pais sem `Transform` são ignorados.
//! Não suportado (o JS aceitaria): `Transform.rot/px/py` não numéricos; `Transform` nulo com `Pai` (o JS lança erro).

use crate::cena::{Cena, Entidade};
use serde_json::Value;
use std::collections::BTreeSet;

fn numero(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    }
}

impl Cena {
    /// Profundidade na cadeia de pais; `None` = infinita (ciclo ou cadeia longa demais), como no JS.
    fn profundidade(&self, e: &Entidade) -> Option<u32> {
        let mut n = 0u32;
        let mut x = Some(e);
        let mut visto = BTreeSet::new();
        while let Some(cur) = x {
            let Some(p) = cur.pai() else { break };
            if !visto.insert(cur.id) {
                break;
            }
            x = self.entidades.get(&p);
            n += 1;
            if n > 64 {
                return None;
            }
        }
        match x {
            Some(c) if c.pai().is_some() => None,
            _ => Some(n),
        }
    }

    /// Roda o sistema uma vez: cada filho passa a ficar na posição do pai + (dx, dy).
    pub fn hierarquia(&mut self) {
        let ids = self.query(&["Pai", "Transform"]);
        let mut lista: Vec<(u32, u64)> = ids
            .iter()
            .filter_map(|&id| {
                let e = self.entidades.get(&id)?;
                Some((self.profundidade(e)?, id))
            })
            .collect();
        lista.sort_by_key(|&(d, _)| d);
        for (_, id) in lista {
            self.seguir_pai(id);
        }
    }

    fn seguir_pai(&mut self, id: u64) -> Option<()> {
        let e = self.entidades.get(&id)?;
        let Some(Value::Object(pai)) = e.componentes.get("Pai") else {
            return None;
        };
        let pid = e.pai()?;
        let mut dx = numero(pai.get("dx")).unwrap_or(0.0);
        let mut dy = numero(pai.get("dy")).unwrap_or(0.0);
        let girar = matches!(pai.get("girar"), Some(Value::Bool(true)));
        let rot_extra = numero(pai.get("rot")).unwrap_or(0.0);
        e.transform?;

        let p = self.entidades.get(&pid)?;
        let (px_x, px_y) = p.transform?;
        let resto = match p.componentes.get("Transform") {
            Some(Value::Object(m)) => Some(m),
            _ => None,
        };
        let prot = numero(resto.and_then(|m| m.get("rot"))).unwrap_or(0.0);
        let base_px = p
            .prev
            .map(|t| t.0)
            .or_else(|| numero(resto.and_then(|m| m.get("px"))))
            .unwrap_or(px_x);
        let base_py = p
            .prev
            .map(|t| t.1)
            .or_else(|| numero(resto.and_then(|m| m.get("py"))))
            .unwrap_or(px_y);

        let mut nova_rot = None;
        if girar {
            let (c, sn) = (prot.cos(), prot.sin());
            let (rx, ry) = (dx * c - dy * sn, dx * sn + dy * c);
            dx = rx;
            dy = ry;
            nova_rot = Some(prot + rot_extra);
        }

        let e = self.entidades.get_mut(&id)?;
        e.prev = Some((base_px + dx, base_py + dy));
        if let Some(Value::Object(t)) = e.componentes.get_mut("Transform") {
            if let Some(r) = nova_rot {
                t.insert("rot".to_string(), Value::from(r));
            }
        }
        e.transform = Some((px_x + dx, px_y + dy));
        Some(())
    }
}
