//! Sistema de física (`core/systems/fisica.js`): círculo, retângulo (sem rotação) e polígono convexo (SAT), corpos fixos
//! (`massa` 0), sensores (`gatilho`), camadas, gravidade em `estado.gravidade`, amortecimento e subpassos anti-tunneling.
//! Roda sobre cópias locais dos corpos e devolve posição/velocidade no fim (mesma ordem de operações do JS).
//! Não suportado (o JS daria NaN/erro): `raio`/`w`/`h`/`pontos` ausentes ou malformados.

use crate::cena::{Cena, ModoGrade};
use crate::hash::FxHasher;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::BuildHasherDefault;

/// Limite de velocidade quando ninguém escolhe outro (`Cena::vel_max`).
pub(crate) const VEL_MAX: f64 = 1600.0;
const REPOUSO: f64 = 25.0;
const ITERACOES: usize = 3;
const MAX_SUB: f64 = 32.0;
/// Abaixo disso a varredura de todos os pares é mais barata que montar a grade.
const MIN_GRADE: usize = 48;
/// O modo `Auto` reavalia se a grade compensa a cada tantos passos de física.
const REAVALIAR: u32 = 20;

#[derive(Clone)]
enum Forma {
    Circulo(f64),
    Ret(f64, f64),
    Poli(Vec<(f64, f64)>),
}

/// Campos quentes (lidos em todo candidato) primeiro e juntos; os frios (texto, listas) por último.
#[repr(C)]
struct Corpo {
    x: f64,
    y: f64,
    alc: f64,
    inv: f64,
    id: u64,
    sensor: bool,
    tem_body: bool,
    sem_grav: bool,
    v: Option<(f64, f64)>,
    elast: f64,
    amort: f64,
    /// Velocidade do tempo deste corpo (`Cena::ritmo`).
    ritmo: f64,
    forma: Forma,
    camada: Cow<'static, str>,
    colide: Option<Vec<String>>,
    /// Lados que bloqueiam (bits de `LADO_*`); `None` = todos (comportamento de sempre).
    lados: Option<u8>,
}

const LADO_CIMA: u8 = 1;
const LADO_BAIXO: u8 = 2;
const LADO_ESQ: u8 = 4;
const LADO_DIR: u8 = 8;

/// `Body.lados`: `"todos"`, `"nenhum"`, um nome de lado ou uma lista (`["cima"]`). Ausente ou inválido = todos.
fn lados_de(b: &Map<String, Value>) -> Option<u8> {
    let um = |n: &str| match n {
        "cima" => Some(LADO_CIMA),
        "baixo" => Some(LADO_BAIXO),
        "esq" | "esquerda" => Some(LADO_ESQ),
        "dir" | "direita" => Some(LADO_DIR),
        "todos" => Some(15),
        "nenhum" => Some(0),
        _ => None,
    };
    match b.get("lados")? {
        Value::String(s) => um(s),
        Value::Array(a) => a
            .iter()
            .map(|v| v.as_str().and_then(um))
            .try_fold(0u8, |acc, m| m.map(|m| acc | m)),
        _ => None,
    }
}

/// O corpo `c` bloqueia o contato vindo do lado em que `(dx, dy)` (de `c` para o outro corpo) aponta?
fn lado_bloqueia(c: &Corpo, dx: f64, dy: f64) -> bool {
    let Some(mascara) = c.lados else { return true };
    let lado = if dy.abs() >= dx.abs() {
        if dy < 0.0 {
            LADO_CIMA
        } else {
            LADO_BAIXO
        }
    } else if dx < 0.0 {
        LADO_ESQ
    } else {
        LADO_DIR
    };
    mascara & lado != 0
}

struct Mat {
    nx: f64,
    ny: f64,
    prof: f64,
}

fn num(b: &Map<String, Value>, k: &str) -> Option<f64> {
    b.get(k).and_then(Value::as_f64)
}

fn truthy(b: &Map<String, Value>, k: &str) -> bool {
    b.get(k).is_some_and(crate::validar::verdadeiro)
}

fn forma_de(b: &Map<String, Value>) -> Forma {
    let nome = match b.get("forma") {
        Some(Value::String(s)) if !s.is_empty() => s.as_str(),
        _ => {
            if num(b, "raio").is_some_and(|r| r != 0.0) {
                "circulo"
            } else {
                "retangulo"
            }
        }
    };
    match nome {
        "circulo" => Forma::Circulo(num(b, "raio").unwrap_or(f64::NAN)),
        "poligono" => Forma::Poli(
            b.get("pontos")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|q| {
                            let q = q.as_array()?;
                            Some((q.first()?.as_f64()?, q.get(1)?.as_f64()?))
                        })
                        .collect()
                })
                .unwrap_or_default(),
        ),
        _ => Forma::Ret(
            num(b, "w").unwrap_or(f64::NAN),
            num(b, "h").unwrap_or(f64::NAN),
        ),
    }
}

/// (menor dimensão, alcance máximo ao centro).
fn medidas(f: &Forma) -> (f64, f64) {
    match f {
        Forma::Circulo(r) => (2.0 * r, *r),
        Forma::Poli(p) => {
            let (mut x0, mut x1, mut y0, mut y1, mut al) = (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                0.0f64,
            );
            for q in p {
                x0 = x0.min(q.0);
                x1 = x1.max(q.0);
                y0 = y0.min(q.1);
                y1 = y1.max(q.1);
                al = al.max(q.0.hypot(q.1));
            }
            ((x1 - x0).min(y1 - y0), al)
        }
        Forma::Ret(w, h) => (w.min(*h), w.hypot(*h) / 2.0),
    }
}

fn limitar(v: f64, a: f64, b: f64) -> f64 {
    a.max(b.min(v))
}

fn sinal(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        1.0
    }
}

fn circ_circ(a: &Corpo, ra: f64, b: &Corpo, rb: f64) -> Option<Mat> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let r = ra + rb;
    let d2 = dx * dx + dy * dy;
    if d2 >= r * r || d2.is_nan() {
        return None;
    }
    let d = d2.sqrt();
    Some(if d == 0.0 {
        Mat {
            nx: 1.0,
            ny: 0.0,
            prof: r,
        }
    } else {
        Mat {
            nx: dx / d,
            ny: dy / d,
            prof: r - d,
        }
    })
}

fn rect_rect(a: &Corpo, wa: f64, ha: f64, b: &Corpo, wb: f64, hb: f64) -> Option<Mat> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let px = (wa + wb) / 2.0 - dx.abs();
    let py = (ha + hb) / 2.0 - dy.abs();
    if px <= 0.0 || py <= 0.0 || px.is_nan() || py.is_nan() {
        return None;
    }
    Some(if px < py {
        Mat {
            nx: sinal(dx),
            ny: 0.0,
            prof: px,
        }
    } else {
        Mat {
            nx: 0.0,
            ny: sinal(dy),
            prof: py,
        }
    })
}

/// a = círculo, b = retângulo; a normal aponta de a para b.
fn circ_rect(a: &Corpo, r: f64, b: &Corpo, w: f64, h: f64) -> Option<Mat> {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let cx = limitar(a.x, b.x - hw, b.x + hw);
    let cy = limitar(a.y, b.y - hh, b.y + hh);
    let (dx, dy) = (cx - a.x, cy - a.y);
    let d2 = dx * dx + dy * dy;
    if d2 > r * r {
        return None;
    }
    if d2 > 0.0 {
        let d = d2.sqrt();
        return Some(Mat {
            nx: dx / d,
            ny: dy / d,
            prof: r - d,
        });
    }
    let esq = a.x - (b.x - hw);
    let dir = (b.x + hw) - a.x;
    let topo = a.y - (b.y - hh);
    let base = (b.y + hh) - a.y;
    let m = esq.min(dir).min(topo).min(base);
    Some(if m == esq {
        Mat {
            nx: 1.0,
            ny: 0.0,
            prof: m + r,
        }
    } else if m == dir {
        Mat {
            nx: -1.0,
            ny: 0.0,
            prof: m + r,
        }
    } else if m == topo {
        Mat {
            nx: 0.0,
            ny: 1.0,
            prof: m + r,
        }
    } else {
        Mat {
            nx: 0.0,
            ny: -1.0,
            prof: m + r,
        }
    })
}

struct Sh {
    c: (f64, f64),
    r: Option<f64>,
    p: Option<Vec<(f64, f64)>>,
}

fn forma2(e: &Corpo) -> Sh {
    match &e.forma {
        Forma::Circulo(r) => Sh {
            c: (e.x, e.y),
            r: Some(*r),
            p: None,
        },
        f => {
            let p: Vec<(f64, f64)> = match f {
                Forma::Poli(q) => q.iter().map(|q| (e.x + q.0, e.y + q.1)).collect(),
                Forma::Ret(w, h) => {
                    let (hw, hh) = (w / 2.0, h / 2.0);
                    vec![
                        (e.x - hw, e.y - hh),
                        (e.x + hw, e.y - hh),
                        (e.x + hw, e.y + hh),
                        (e.x - hw, e.y + hh),
                    ]
                }
                Forma::Circulo(_) => unreachable!("tratado acima"),
            };
            let (mut sx, mut sy) = (0.0, 0.0);
            for q in &p {
                sx += q.0;
                sy += q.1;
            }
            let n = p.len() as f64;
            Sh {
                c: (sx / n, sy / n),
                r: None,
                p: Some(p),
            }
        }
    }
}

fn proj(s: &Sh, nx: f64, ny: f64) -> (f64, f64) {
    if let Some(r) = s.r {
        let m = s.c.0 * nx + s.c.1 * ny;
        return (m - r, m + r);
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for q in s.p.as_deref().unwrap_or(&[]) {
        let d = q.0 * nx + q.1 * ny;
        if d < lo {
            lo = d;
        }
        if d > hi {
            hi = d;
        }
    }
    (lo, hi)
}

fn eixos_de(s: &Sh, outro: &Sh, lista: &mut Vec<(f64, f64)>) {
    if let Some(p) = &s.p {
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            let l = ex.hypot(ey);
            if l > 1e-9 {
                lista.push((ey / l, -ex / l));
            }
        }
    } else if let Some(op) = &outro.p {
        let mut md = f64::INFINITY;
        let mut mq = (0.0, 0.0);
        for q in op {
            let d = (q.0 - s.c.0).hypot(q.1 - s.c.1);
            if d < md {
                md = d;
                mq = *q;
            }
        }
        if md > 1e-9 {
            lista.push(((mq.0 - s.c.0) / md, (mq.1 - s.c.1) / md));
        }
    }
}

fn sat(a: &Corpo, b: &Corpo) -> Option<Mat> {
    let (sa, sb) = (forma2(a), forma2(b));
    let mut eixos = Vec::new();
    eixos_de(&sa, &sb, &mut eixos);
    eixos_de(&sb, &sa, &mut eixos);
    let (mut prof, mut nx, mut ny) = (f64::INFINITY, 1.0, 0.0);
    for (x, y) in eixos {
        let (pa, pb) = (proj(&sa, x, y), proj(&sb, x, y));
        let ov = (pa.1 - pb.0).min(pb.1 - pa.0);
        if ov <= 0.0 {
            return None;
        }
        if ov < prof {
            prof = ov;
            nx = x;
            ny = y;
        }
    }
    if (sb.c.0 - sa.c.0) * nx + (sb.c.1 - sa.c.1) * ny < 0.0 {
        nx = -nx;
        ny = -ny;
    }
    Some(Mat { nx, ny, prof })
}

fn testar(a: &Corpo, b: &Corpo) -> Option<Mat> {
    match (&a.forma, &b.forma) {
        (Forma::Poli(_), _) | (_, Forma::Poli(_)) => sat(a, b),
        (Forma::Circulo(ra), Forma::Circulo(rb)) => circ_circ(a, *ra, b, *rb),
        (Forma::Circulo(r), Forma::Ret(w, h)) => circ_rect(a, *r, b, *w, *h),
        (Forma::Ret(w, h), Forma::Circulo(r)) => circ_rect(b, *r, a, *w, *h).map(|m| Mat {
            nx: -m.nx,
            ny: -m.ny,
            prof: m.prof,
        }),
        (Forma::Ret(wa, ha), Forma::Ret(wb, hb)) => rect_rect(a, *wa, *ha, b, *wb, *hb),
    }
}

fn colidem(a: &Corpo, b: &Corpo) -> bool {
    let aceita = |lista: &Option<Vec<String>>, camada: &str| {
        lista.as_ref().is_none_or(|l| l.iter().any(|c| c == camada))
    };
    aceita(&a.colide, &b.camada) && aceita(&b.colide, &a.camada)
}

fn resolver(a: &mut Corpo, b: &mut Corpo, m: &Mat) {
    let (ia, ib) = (a.inv, b.inv);
    let soma = ia + ib;
    if soma == 0.0 {
        return;
    }
    let corr = (m.prof - 0.01).max(0.0) / soma * 0.8;
    a.x -= m.nx * corr * ia;
    a.y -= m.ny * corr * ia;
    b.x += m.nx * corr * ib;
    b.y += m.ny * corr * ib;
    let va = a.v.unwrap_or((0.0, 0.0));
    let vb = b.v.unwrap_or((0.0, 0.0));
    let rv = (vb.0 - va.0) * m.nx + (vb.1 - va.1) * m.ny;
    if rv > 0.0 {
        return;
    }
    let el = if rv.abs() < REPOUSO {
        0.0
    } else {
        a.elast.min(b.elast)
    };
    let j = -(1.0 + el) * rv / soma;
    if ia > 0.0 {
        if let Some(v) = a.v.as_mut() {
            v.0 -= j * ia * m.nx;
            v.1 -= j * ia * m.ny;
        }
    }
    if ib > 0.0 {
        if let Some(v) = b.v.as_mut() {
            v.0 += j * ib * m.nx;
            v.1 += j * ib * m.ny;
        }
    }
}

fn dois_mut(v: &mut [Corpo], i: usize, k: usize) -> (&mut Corpo, &mut Corpo) {
    if i < k {
        let (l, r) = v.split_at_mut(k);
        (&mut l[i], &mut r[0])
    } else {
        let (l, r) = v.split_at_mut(i);
        (&mut r[0], &mut l[k])
    }
}

type Visto = HashSet<(&'static str, u64, u64), BuildHasherDefault<FxHasher>>;

struct Mundo {
    corpos: Vec<Corpo>,
    moveis: Vec<usize>,
    solidos: Vec<usize>,
    g: (f64, f64),
    modo: ModoGrade,
    vel_max: f64,
    /// Decisão do modo `Auto` (None = ainda não decidida neste passo).
    auto: Option<bool>,
}

impl Mundo {
    fn subpasso(&mut self, dt: f64, visto: &mut Visto, eventos: &mut Vec<(String, Value)>) {
        for &i in &self.moveis {
            let e = &mut self.corpos[i];
            let Some(mut v) = e.v else { continue };
            let dt = dt * e.ritmo;
            if e.tem_body {
                if e.inv == 0.0 {
                    continue;
                }
                if !e.sem_grav {
                    v.0 += self.g.0 * dt;
                    v.1 += self.g.1 * dt;
                }
                let f = 1.0 / (1.0 + e.amort * dt);
                v.0 *= f;
                v.1 *= f;
            }
            let s = v.0.hypot(v.1);
            if s > self.vel_max {
                v.0 *= self.vel_max / s;
                v.1 *= self.vel_max / s;
            }
            e.x += v.0 * dt;
            e.y += v.1 * dt;
            e.v = Some(v);
        }
        let mut avisar = |nome: &'static str, para: u64, outro: u64| {
            if visto.insert((nome, para, outro)) {
                let mut m = Map::new();
                m.insert("para".into(), Value::from(para));
                m.insert("outro".into(), Value::from(outro));
                eventos.push((nome.to_string(), Value::Object(m)));
            }
        };
        let n = self.solidos.len();
        for _ in 0..ITERACOES {
            let quer = match self.modo {
                ModoGrade::Nunca => false,
                ModoGrade::Sempre => n >= MIN_GRADE,
                ModoGrade::Auto => n >= MIN_GRADE && self.auto != Some(false),
            };
            let mut grade = if quer {
                Grade::nova(&self.corpos, &self.solidos, self.modo == ModoGrade::Auto)
            } else {
                None
            };
            if self.modo == ModoGrade::Auto && self.auto.is_none() && n >= MIN_GRADE {
                self.auto = Some(grade.is_some());
            }
            for i in 0..n {
                let mut cand: Vec<usize> = match &grade {
                    Some(g) => g.candidatos(i, n),
                    None => ((i + 1)..n).collect(),
                };
                let mut pos = 0;
                while pos < cand.len() {
                    let k = cand[pos];
                    pos += 1;
                    let (ia, ib) = (self.solidos[i], self.solidos[k]);
                    let (a, b) = (&self.corpos[ia], &self.corpos[ib]);
                    // Todos os filtros são puros (sem efeito colateral): a distância vem primeiro por ser a que mais poda
                    // e a que lê menos memória.
                    let lim = a.alc + b.alc;
                    if (a.x - b.x).abs() > lim || (a.y - b.y).abs() > lim {
                        continue;
                    }
                    if a.inv == 0.0 && b.inv == 0.0 {
                        continue;
                    }
                    if a.sensor && b.sensor {
                        continue;
                    }
                    if !colidem(a, b) {
                        continue;
                    }
                    let Some(m) = testar(a, b) else { continue };
                    // Lados que não bloqueiam deixam passar (plataforma que só vale por cima, passagem lateral...).
                    if !(a.sensor || b.sensor)
                        && !(lado_bloqueia(a, m.nx, m.ny) && lado_bloqueia(b, -m.nx, -m.ny))
                    {
                        continue;
                    }
                    if a.sensor || b.sensor {
                        if a.sensor {
                            avisar("gatilho", a.id, b.id);
                        }
                        if b.sensor {
                            avisar("gatilho", b.id, a.id);
                        }
                        continue;
                    }
                    let (ida, idb) = (a.id, b.id);
                    let (a, b) = dois_mut(&mut self.corpos, ia, ib);
                    resolver(a, b, &m);
                    avisar("colisao", ida, idb);
                    avisar("colisao", idb, ida);
                    if let Some(g) = grade.as_mut() {
                        let i_ficou_sujo = g.mover(i, &self.corpos[ia]);
                        g.mover(k, &self.corpos[ib]);
                        if i_ficou_sujo {
                            // `i` andou além da margem: os pares que faltam dele precisam olhar todos os corpos seguintes.
                            cand = ((k + 1)..n).collect();
                            pos = 0;
                        }
                    }
                }
            }
        }
    }
}

/// Grade uniforme só para podar pares (broadphase). Dá EXATAMENTE os mesmos resultados da varredura de todos os pares,
/// porque os candidatos saem na mesma ordem (i, k crescentes) e nenhum par que passaria no teste de alcance é perdido:
/// - corpos grandes (alcance > 3x a mediana) não entram na grade e são candidatos de todos;
/// - os demais entram na célula de onde estavam no começo da iteração; a célula tem 2.5x o maior alcance pequeno, o que
///   cobre alcance + 2 margens, onde a margem é 0.25x o maior alcance pequeno;
/// - corpo que se mexeu mais que a margem desde que a grade foi montada vira "sujo" e é candidato de todos.
struct Grade {
    cs: f64,
    margem: f64,
    x0: Vec<f64>,
    y0: Vec<f64>,
    celulas: HashMap<(i64, i64), Vec<usize>, BuildHasherDefault<FxHasher>>,
    grande: Vec<bool>,
    grandes: Vec<usize>,
    sujo: Vec<bool>,
    sujos: BTreeSet<usize>,
}

fn celula_de(cs: f64, x: f64, y: f64) -> (i64, i64) {
    ((x / cs).floor() as i64, (y / cs).floor() as i64)
}

impl Grade {
    /// `so_se_vale`: devolve `None` (varredura completa) quando a cena é densa demais para a grade compensar.
    fn nova(corpos: &[Corpo], solidos: &[usize], so_se_vale: bool) -> Option<Grade> {
        let mut alc: Vec<f64> = solidos.iter().map(|&i| corpos[i].alc).collect();
        if alc.iter().any(|a| a.is_nan()) {
            // alcance inválido: o teste de alcance do JS não poda nada, então não podamos também
            return None;
        }
        alc.sort_by(|a, b| a.total_cmp(b));
        let limite = alc[alc.len() / 2] * 3.0;
        let grande: Vec<bool> = solidos.iter().map(|&i| corpos[i].alc > limite).collect();
        let max_pequeno = solidos
            .iter()
            .zip(&grande)
            .filter(|(_, g)| !**g)
            .map(|(&i, _)| corpos[i].alc)
            .fold(0.0f64, f64::max);
        let margem = max_pequeno * 0.25;
        let cs = max_pequeno * 2.0 + margem * 2.0;
        if !(cs.is_finite() && cs > 0.0) {
            return None;
        }
        let n = solidos.len();
        let mut g = Grade {
            cs,
            margem,
            x0: Vec::with_capacity(n),
            y0: Vec::with_capacity(n),
            celulas: HashMap::default(),
            grande,
            grandes: Vec::new(),
            sujo: vec![false; n],
            sujos: BTreeSet::new(),
        };
        for (j, &i) in solidos.iter().enumerate() {
            let c = &corpos[i];
            g.x0.push(c.x);
            g.y0.push(c.y);
            if g.grande[j] {
                g.grandes.push(j);
            } else if c.x.is_finite() && c.y.is_finite() {
                g.celulas
                    .entry(celula_de(cs, c.x, c.y))
                    .or_default()
                    .push(j);
            } else {
                g.sujo[j] = true;
                g.sujos.insert(j);
            }
        }
        if so_se_vale && !g.compensa(n) {
            return None;
        }
        Some(g)
    }

    /// A grade só paga a montagem se cada corpo tiver poucos vizinhos: em média menos de 5% dos corpos
    /// (medido: monte denso perde para a varredura simples mesmo com 15% de vizinhos; corpos espalhados ganham 2x a 5x ou mais).
    fn compensa(&self, n: usize) -> bool {
        let mut soma = 0usize;
        let mut pequenos = 0usize;
        for (&(cx, cy), lista) in &self.celulas {
            let mut vizinhos = 0;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    vizinhos += self.celulas.get(&(cx + dx, cy + dy)).map_or(0, Vec::len);
                }
            }
            soma += vizinhos * lista.len();
            pequenos += lista.len();
        }
        if pequenos == 0 {
            return false;
        }
        let media = soma as f64 / pequenos as f64 + self.grandes.len() as f64;
        media < n as f64 * 0.05
    }

    /// Índices `k > i` que podem passar no teste de alcance com `i`, em ordem crescente.
    fn candidatos(&self, i: usize, n: usize) -> Vec<usize> {
        if self.grande[i] || self.sujo[i] {
            return ((i + 1)..n).collect();
        }
        let (cx, cy) = celula_de(self.cs, self.x0[i], self.y0[i]);
        let mut v: Vec<usize> = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(l) = self.celulas.get(&(cx + dx, cy + dy)) {
                    v.extend(l.iter().copied().filter(|&k| k > i));
                }
            }
        }
        v.extend(self.grandes.iter().copied().filter(|&k| k > i));
        v.extend(self.sujos.range((i + 1)..).copied());
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Avisa que o corpo `j` foi movido. Devolve `true` se ele acabou de ficar "sujo".
    fn mover(&mut self, j: usize, c: &Corpo) -> bool {
        if self.sujo[j] {
            return false;
        }
        let d = (c.x - self.x0[j]).abs().max((c.y - self.y0[j]).abs());
        if d > self.margem || d.is_nan() {
            self.sujo[j] = true;
            self.sujos.insert(j);
            return true;
        }
        false
    }
}

impl Cena {
    /// Um passo de física de `dt` segundos (dividido em subpassos). Emite `colisao` e `gatilho` em `eventos`.
    pub fn fisica(&mut self, dt: f64) {
        self.fisica_marcado(dt, &mut |_| {});
    }

    /// `fisica` com `marca(etapa)` ao fim de cada etapa (só para medir; ver `passo_marcado`).
    pub(crate) fn fisica_marcado(&mut self, dt: f64, marca: &mut dyn FnMut(&'static str)) {
        let ids_mov = self.query(&["Transform", "Velocity"]);
        let ids_sol = self.query(&["Transform", "Body"]);
        marca("fisica: consultas (query)");
        let cap = ids_mov.len() + ids_sol.len();
        let mut slot: HashMap<u64, usize, BuildHasherDefault<FxHasher>> =
            HashMap::with_capacity_and_hasher(cap, Default::default());
        let mut corpos: Vec<Corpo> = Vec::with_capacity(cap);
        let (mut moveis, mut solidos) = (
            Vec::with_capacity(ids_mov.len()),
            Vec::with_capacity(ids_sol.len()),
        );
        for (lista, destino) in [(&ids_mov, &mut moveis), (&ids_sol, &mut solidos)] {
            for &id in lista {
                let i = match slot.get(&id) {
                    Some(&i) => i,
                    None => {
                        let Some(c) = self.corpo_de(id) else { continue };
                        corpos.push(c);
                        slot.insert(id, corpos.len() - 1);
                        corpos.len() - 1
                    }
                };
                destino.push(i);
            }
        }
        marca("fisica: ler Transform/Velocity (corpo_de)");
        let gv = match &self.estado {
            Value::Object(m) => m
                .get("gravidade")
                .and_then(Value::as_object)
                .map(|g| (num(g, "x").unwrap_or(0.0), num(g, "y").unwrap_or(0.0))),
            _ => None,
        }
        .unwrap_or((0.0, 0.0));
        let dg = gv.0.hypot(gv.1) * dt;
        let mut fino = f64::INFINITY;
        let mut vmax = 0.0f64;
        for &i in &solidos {
            let c = &corpos[i];
            fino = fino.min(medidas(&c.forma).0);
            if c.inv > 0.0 {
                if let Some(v) = c.v {
                    vmax = vmax.max((v.0.hypot(v.1) + dg).min(self.vel_max) * c.ritmo);
                }
            }
        }
        let passo = 1.0f64.max(8.0f64.min(fino / 2.0));
        let n = MAX_SUB.min(1.0f64.max((vmax * dt / passo).ceil()));
        let mut mundo = Mundo {
            corpos,
            moveis,
            solidos,
            g: gv,
            modo: self.fisica_grade,
            vel_max: self.vel_max,
            // A decisão do modo Auto vale por REAVALIAR passos; antes disso reaproveita a anterior.
            auto: if self.grade_cache.0 > 0 {
                Some(self.grade_cache.1)
            } else {
                None
            },
        };
        let mut visto = Visto::default();
        let mut eventos = Vec::new();
        marca("fisica: preparo (gravidade, mundo)");
        for _ in 0..(n as usize) {
            mundo.subpasso(dt / n, &mut visto, &mut eventos);
        }
        marca("fisica: movimento e colisao (subpassos)");
        for c in &mundo.corpos {
            if let Some(e) = self.entidades.get_mut(&c.id) {
                e.transform = Some((c.x, c.y));
                if c.v.is_some() {
                    e.velocity = c.v;
                }
            }
        }
        marca("fisica: escrever Transform/Velocity");
        self.eventos.extend(eventos);
        if let Some(decisao) = mundo.auto {
            self.grade_cache = if self.grade_cache.0 > 0 {
                (self.grade_cache.0 - 1, decisao)
            } else {
                (REAVALIAR, decisao)
            };
        }
    }

    fn corpo_de(&self, id: u64) -> Option<Corpo> {
        let e = self.entidades.get(&id)?;
        let (x, y) = e.transform?;
        let Some(bm) = e.componentes.get("Body").and_then(Value::as_object) else {
            // Movimento puro (sem `Body`): só valores padrão, sem ler nenhum campo do Body (mesmo resultado de antes).
            let forma = Forma::Ret(0.0, 0.0);
            return Some(Corpo {
                id,
                x,
                y,
                v: e.velocity,
                tem_body: false,
                inv: 0.0,
                elast: 0.3,
                sensor: false,
                camada: Cow::Borrowed("padrao"),
                colide: None,
                lados: None,
                sem_grav: false,
                amort: 0.0,
                ritmo: e.ritmo(),
                alc: medidas(&forma).1,
                forma,
            });
        };
        let forma = forma_de(bm);
        let massa = num(bm, "massa").unwrap_or(0.0);
        Some(Corpo {
            id,
            x,
            y,
            v: e.velocity,
            tem_body: true,
            inv: if massa > 0.0 { 1.0 / massa } else { 0.0 },
            elast: match bm.get("elasticidade") {
                None | Some(Value::Null) => 0.3,
                v => v.and_then(Value::as_f64).unwrap_or(0.3),
            },
            sensor: truthy(bm, "sensor"),
            // "padrao" é o caso comum: não aloca.
            camada: match bm
                .get("camada")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                Some(c) => Cow::Owned(c.to_string()),
                None => Cow::Borrowed("padrao"),
            },
            colide: bm.get("colide").and_then(Value::as_array).map(|a| {
                a.iter()
                    .filter_map(|c| c.as_str().map(str::to_string))
                    .collect()
            }),
            lados: lados_de(bm),
            sem_grav: truthy(bm, "semGravidade"),
            amort: num(bm, "amortecimento").unwrap_or(0.0),
            ritmo: e.ritmo(),
            alc: medidas(&forma).1,
            forma,
        })
    }
}
