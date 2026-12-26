//! Pathfinding A* numa grade de `Tiles` (`core/systems/caminho.js`) e seguidor de rota.
//! O desempate do heap é idêntico ao do JS (mesma ordem de visita => mesma rota).

use crate::cena::Cena;
use crate::tiles::Mapa;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// Rota lida do componente: pontos, índice atual e velocidade.
type RotaLida = (Vec<(f64, f64)>, usize, f64);

const MAX_NOS: usize = 20000;
const SQ2: f64 = std::f64::consts::SQRT_2;

#[derive(Clone, Copy)]
struct No {
    c: i64,
    r: i64,
    f: f64,
}

struct Heap(Vec<No>);

impl Heap {
    fn push(&mut self, x: No) {
        let a = &mut self.0;
        a.push(x);
        let mut i = a.len() - 1;
        while i > 0 {
            let p = (i - 1) >> 1;
            if a[p].f <= a[i].f {
                break;
            }
            a.swap(p, i);
            i = p;
        }
    }

    fn pop(&mut self) -> Option<No> {
        let a = &mut self.0;
        if a.is_empty() {
            return None;
        }
        let t = a[0];
        let u = a.pop()?;
        if !a.is_empty() {
            a[0] = u;
            let mut i = 0;
            loop {
                let (l, r) = (2 * i + 1, 2 * i + 2);
                let mut m = i;
                if l < a.len() && a[l].f < a[m].f {
                    m = l;
                }
                if r < a.len() && a[r].f < a[m].f {
                    m = r;
                }
                if m == i {
                    break;
                }
                a.swap(m, i);
                i = m;
            }
        }
        Some(t)
    }
}

fn bloqueada(m: &Mapa, c: i64, r: i64) -> bool {
    if c < 0 || r < 0 || c >= m.colunas || r >= m.linhas {
        return true;
    }
    m.solido(m.valor(c, r))
}

/// O ponto (com folga `raio`) não toca parede.
fn livre_em(m: &Mapa, x: f64, y: f64, raio: f64) -> bool {
    let pts: &[(f64, f64)] = if raio > 0.0 {
        &[
            (0.0, 0.0),
            (raio, 0.0),
            (-raio, 0.0),
            (0.0, raio),
            (0.0, -raio),
        ]
    } else {
        &[(0.0, 0.0)]
    };
    for (dx, dy) in pts {
        let c = ((x + dx - m.ox) / m.tamanho).floor() as i64;
        let r = ((y + dy - m.oy) / m.tamanho).floor() as i64;
        if bloqueada(m, c, r) {
            return false;
        }
    }
    true
}

fn visivel(m: &Mapa, a: (f64, f64), b: (f64, f64), raio: f64) -> bool {
    let d = (b.0 - a.0).hypot(b.1 - a.1);
    let n = ((d / (m.tamanho / 4.0)).ceil()).max(1.0) as i64;
    for i in 1..n {
        let t = i as f64 / n as f64;
        if !livre_em(m, a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, raio) {
            return false;
        }
    }
    true
}

impl Cena {
    /// A*: rota alisada em coordenadas do mundo (sem o ponto de partida), ou `None` se não há caminho.
    /// `mapa`: entidade com `Tiles` (padrão: a primeira com `Transform` e `Tiles`).
    pub fn caminho_achar(
        &self,
        de: (f64, f64),
        para: (f64, f64),
        raio: f64,
        mapa: Option<u64>,
    ) -> Option<Vec<(f64, f64)>> {
        let id = mapa.or_else(|| self.query(&["Transform", "Tiles"]).first().copied())?;
        let m = Mapa::de(self, id)?;
        if !(de.0 + de.1 + para.0 + para.1).is_finite() {
            return None;
        }
        let s = m.tamanho;
        let cel = |x: f64, y: f64| {
            (
                ((x - m.ox) / s).floor() as i64,
                ((y - m.oy) / s).floor() as i64,
            )
        };
        let (c0, r0) = cel(de.0, de.1);
        let (mut c1, mut r1) = cel(para.0, para.1);
        let mut para = para;
        if bloqueada(&m, c0, r0) {
            return None;
        }
        if bloqueada(&m, c1, r1) {
            let mut melhor = None;
            let mut md = i64::MAX;
            for dr in -3..=3i64 {
                for dc in -3..=3i64 {
                    if !bloqueada(&m, c1 + dc, r1 + dr) {
                        let d = dc * dc + dr * dr;
                        if d < md {
                            md = d;
                            melhor = Some((c1 + dc, r1 + dr));
                        }
                    }
                }
            }
            let (nc, nr) = melhor?;
            c1 = nc;
            r1 = nr;
            para = (m.ox + (c1 as f64 + 0.5) * s, m.oy + (r1 as f64 + 0.5) * s);
        }
        let id_de = |c: i64, r: i64| r * m.colunas + c;
        let heur = |c: i64, r: i64| {
            let (dx, dy) = ((c - c1).abs() as f64, (r - r1).abs() as f64);
            (dx + dy) + (SQ2 - 2.0) * dx.min(dy)
        };
        let mut g: HashMap<i64, f64> = HashMap::new();
        let mut pai: HashMap<i64, i64> = HashMap::new();
        let mut fechado: HashSet<i64> = HashSet::new();
        let mut h = Heap(Vec::new());
        g.insert(id_de(c0, r0), 0.0);
        h.push(No {
            c: c0,
            r: r0,
            f: heur(c0, r0),
        });
        let mut nos = 0usize;
        let mut fim: Option<i64> = None;
        while let Some(cur) = h.pop() {
            let k = id_de(cur.c, cur.r);
            if !fechado.insert(k) {
                continue;
            }
            if cur.c == c1 && cur.r == r1 {
                fim = Some(k);
                break;
            }
            nos += 1;
            if nos > MAX_NOS {
                return None;
            }
            for dr in -1..=1i64 {
                for dc in -1..=1i64 {
                    if dc == 0 && dr == 0 {
                        continue;
                    }
                    let (nc, nr) = (cur.c + dc, cur.r + dr);
                    if bloqueada(&m, nc, nr) {
                        continue;
                    }
                    if dc != 0
                        && dr != 0
                        && (bloqueada(&m, cur.c + dc, cur.r) || bloqueada(&m, cur.c, cur.r + dr))
                    {
                        continue;
                    }
                    let nk = id_de(nc, nr);
                    if fechado.contains(&nk) {
                        continue;
                    }
                    let ng = g[&k] + if dc != 0 && dr != 0 { SQ2 } else { 1.0 };
                    if g.get(&nk).is_none_or(|&antigo| ng < antigo) {
                        g.insert(nk, ng);
                        pai.insert(nk, k);
                        h.push(No {
                            c: nc,
                            r: nr,
                            f: ng + heur(nc, nr),
                        });
                    }
                }
            }
        }
        let fim = fim?;
        let mut celulas: Vec<(f64, f64)> = Vec::new();
        let mut k = Some(fim);
        while let Some(x) = k {
            celulas.push((
                m.ox + ((x % m.colunas) as f64 + 0.5) * s,
                m.oy + ((x / m.colunas) as f64 + 0.5) * s,
            ));
            k = pai.get(&x).copied();
        }
        celulas.reverse();
        let ultimo = celulas.len() - 1;
        celulas[0] = de;
        celulas[ultimo] = para;
        let mut rota = Vec::new();
        let mut a = 0usize;
        while a < celulas.len() - 1 {
            let mut b = celulas.len() - 1;
            while b > a + 1 && !visivel(&m, celulas[a], celulas[b], raio) {
                b -= 1;
            }
            rota.push(celulas[b]);
            a = b;
        }
        Some(rota)
    }

    /// `Caminho.ir`: calcula a rota e põe `Rota { pontos, i, vel }` (e `Velocity`) na entidade.
    /// `vel` ausente ou não positiva vira 100.
    pub fn caminho_ir(
        &mut self,
        id: u64,
        x: f64,
        y: f64,
        vel: Option<f64>,
        raio: f64,
        mapa: Option<u64>,
    ) -> bool {
        let Some(origem) = self.entidades.get(&id).and_then(|e| e.transform) else {
            return false;
        };
        let Some(rota) = self.caminho_achar(origem, (x, y), raio, mapa) else {
            return false;
        };
        let vel = vel.filter(|v| *v > 0.0).unwrap_or(100.0);
        let pontos: Vec<Value> = rota
            .iter()
            .map(|&(px, py)| {
                let mut p = Map::new();
                p.insert("x".into(), Value::from(px));
                p.insert("y".into(), Value::from(py));
                Value::Object(p)
            })
            .collect();
        let mut r = Map::new();
        r.insert("pontos".into(), Value::Array(pontos));
        r.insert("i".into(), Value::from(0.0));
        r.insert("vel".into(), Value::from(vel));
        self.por_componente(id, "Rota", Value::Object(r));
        self.garantir_velocity(id);
        true
    }

    /// `Caminho.parar`: cancela a rota e zera a velocidade.
    pub fn caminho_parar(&mut self, id: u64) {
        let tem = self
            .entidades
            .get(&id)
            .is_some_and(|e| e.componentes.contains_key("Rota"));
        if tem {
            self.tirar_componente(id, "Rota");
            if let Some(v) = self.velocity_mut(id) {
                *v = (0.0, 0.0);
            }
        }
    }

    /// Sistema `caminho`: move cada entidade com `Rota` em direção ao próximo ponto; ao chegar emite `chegou`.
    pub fn caminho(&mut self, dt: f64) {
        for id in self.query(&["Transform", "Rota"]) {
            let Some((tx, ty)) = self.entidades.get(&id).and_then(|e| e.transform) else {
                continue;
            };
            let Some((pontos, mut i, vel)) = self.ler_rota(id) else {
                continue;
            };
            self.garantir_velocity(id);
            let dt = dt * self.ritmo(id);
            while i < pontos.len() {
                let p = pontos[i];
                if (p.0 - tx).hypot(p.1 - ty) <= 2.0_f64.max(vel * dt) {
                    i += 1;
                } else {
                    break;
                }
            }
            if i >= pontos.len() {
                self.tirar_componente(id, "Rota");
                if let Some(v) = self.velocity_mut(id) {
                    *v = (0.0, 0.0);
                }
                let mut d = Map::new();
                d.insert("para".into(), Value::from(id));
                self.eventos.push(("chegou".to_string(), Value::Object(d)));
                continue;
            }
            let p = pontos[i];
            let d = (p.0 - tx).hypot(p.1 - ty);
            if let Some(Value::Object(r)) = self.comp_mut(id, "Rota") {
                r.insert("i".into(), Value::from(i as f64));
            }
            if let Some(v) = self.velocity_mut(id) {
                *v = ((p.0 - tx) / d * vel, (p.1 - ty) / d * vel);
            }
        }
    }

    fn ler_rota(&self, id: u64) -> Option<RotaLida> {
        let r = self
            .entidades
            .get(&id)?
            .componentes
            .get("Rota")?
            .as_object()?;
        let pontos = r
            .get("pontos")?
            .as_array()?
            .iter()
            .map(|p| Some((p.get("x")?.as_f64()?, p.get("y")?.as_f64()?)))
            .collect::<Option<Vec<_>>>()?;
        Some((
            pontos,
            r.get("i")?.as_f64()? as usize,
            r.get("vel")?.as_f64()?,
        ))
    }
}
