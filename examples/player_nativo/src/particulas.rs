//! Partículas: explosões de quadradinhos que mudam de cor, tamanho e opacidade (faíscas, poeira, fumaça, confete).
//! Sem SDL: o contrato, a simulação e as cores são testáveis sozinhos.
//!
//! Os emissores são definidos em `estado.particulas` (cada cena tem os seus) e disparados por regras:
//! ```json
//! "particulas": {
//!   "faisca": {"cor": [255,214,64], "cor_fim": [255,80,0], "tamanho": 6, "tamanho_fim": 1,
//!              "vida": [0.4, 0.8], "velocidade": [60, 200], "angulo": [0, 360],
//!              "gravidade": 300, "quantidade": 12, "opacidade": 1, "opacidade_fim": 0}
//! }
//! ...
//! {"particulas": {"emissor": "faisca", "em": "b"}}        // na posição da entidade `a` ou `b` da regra
//! {"particulas": {"emissor": "faisca", "x": 400, "y": 120}} // num ponto do mundo
//! ```
//! - Números com `[min, max]` sorteiam um valor por partícula (`vida`, `velocidade`, `angulo`, `tamanho`); um número só
//!   vale sempre. `angulo` em graus (0 = direita, 90 = para baixo, porque o `y` cresce para baixo).
//! - `gravidade` em pixels/s² (positivo puxa para baixo). `cor_fim`, `tamanho_fim` e `opacidade_fim` são onde a
//!   partícula chega no fim da vida (se faltarem, ficam iguais ao começo).
//! - Limites: até 32 emissores, 200 partículas por disparo e 3000 vivas ao mesmo tempo (as mais antigas saem).
//! - `forma`: `"quadrado"` (padrão), `"circulo"`, `"triangulo"`, `"losango"`, `"estrela"`, `"linha"` ou `"imagem"`
//!   (com `"imagem": "sprites/x.png"`, que precisa estar na cena ou em `estado.sprites_extra`). O `tamanho` é o lado
//!   (a altura, na imagem). `rotacao` (graus, número ou `[min, max]`) é o ângulo de partida, `giro` (graus por segundo)
//!   faz girar e `"alinhar": true` aponta a partícula para onde ela anda (fagulhas, flechas).
//! - As partículas são desenhadas no mundo (a câmera vale), por cima das entidades, e param junto com o jogo.
use crate::render::Cor;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const MAX_EMISSORES: usize = 32;
pub const MAX_POR_DISPARO: u32 = 200;
pub const MAX_VIVAS: usize = 3000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Faixa(pub f64, pub f64);

/// Desenho de cada partícula.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Forma {
    Quadrado,
    Circulo,
    Triangulo,
    Losango,
    Estrela,
    Linha,
    Imagem,
}

impl Forma {
    fn de_nome(n: &str) -> Option<Forma> {
        Some(match n {
            "quadrado" => Forma::Quadrado,
            "circulo" => Forma::Circulo,
            "triangulo" => Forma::Triangulo,
            "losango" => Forma::Losango,
            "estrela" => Forma::Estrela,
            "linha" => Forma::Linha,
            "imagem" => Forma::Imagem,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Emissor {
    pub cor: Cor,
    pub cor_fim: Cor,
    pub tamanho: Faixa,
    pub tamanho_fim: f64,
    pub vida: Faixa,
    pub velocidade: Faixa,
    pub angulo: Faixa,
    pub gravidade: f64,
    pub quantidade: u32,
    pub opacidade: f64,
    pub opacidade_fim: f64,
    pub forma: Forma,
    /// Só com `forma: "imagem"`.
    pub imagem: Option<String>,
    /// Ângulo de partida e giro, em graus e graus por segundo.
    pub rotacao: Faixa,
    pub giro: Faixa,
    /// Aponta a partícula para onde ela anda.
    pub alinhar: bool,
}

const CHAVES: &[&str] = &[
    "cor",
    "cor_fim",
    "tamanho",
    "tamanho_fim",
    "vida",
    "velocidade",
    "angulo",
    "gravidade",
    "quantidade",
    "opacidade",
    "opacidade_fim",
    "forma",
    "imagem",
    "rotacao",
    "giro",
    "alinhar",
];

fn cor(m: &Map<String, Value>, k: &str, onde: &str) -> Result<Option<Cor>, String> {
    let Some(v) = m.get(k) else { return Ok(None) };
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{onde}.{k}: use [r, g, b]"))?;
    let c = |i: usize| {
        a[i].as_u64()
            .filter(|n| *n <= 255)
            .map(|n| n as u8)
            .ok_or_else(|| format!("{onde}.{k}: use inteiros de 0 a 255"))
    };
    Ok(Some(Cor(c(0)?, c(1)?, c(2)?)))
}

fn num(v: &Value, onde: &str, k: &str, min: f64, max: f64) -> Result<f64, String> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= min && *n <= max)
        .ok_or_else(|| format!("{onde}.{k}: precisa ser um número de {min} a {max}"))
}

fn faixa(
    m: &Map<String, Value>,
    k: &str,
    onde: &str,
    min: f64,
    max: f64,
    padrao: Faixa,
) -> Result<Faixa, String> {
    let Some(v) = m.get(k) else { return Ok(padrao) };
    if let Some(a) = v.as_array() {
        if a.len() != 2 {
            return Err(format!("{onde}.{k}: use um número ou [min, max]"));
        }
        let (x, y) = (
            num(&a[0], onde, k, min, max)?,
            num(&a[1], onde, k, min, max)?,
        );
        if x > y {
            return Err(format!("{onde}.{k}: o mínimo não pode passar do máximo"));
        }
        return Ok(Faixa(x, y));
    }
    let x = num(v, onde, k, min, max)?;
    Ok(Faixa(x, x))
}

fn numero(
    m: &Map<String, Value>,
    k: &str,
    onde: &str,
    min: f64,
    max: f64,
    padrao: f64,
) -> Result<f64, String> {
    match m.get(k) {
        None => Ok(padrao),
        Some(v) => num(v, onde, k, min, max),
    }
}

fn emissor(v: &Value, onde: &str) -> Result<Emissor, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    for k in m.keys() {
        if !CHAVES.contains(&k.as_str()) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let c0 = cor(m, "cor", onde)?.unwrap_or(Cor(255, 255, 255));
    let c1 = cor(m, "cor_fim", onde)?.unwrap_or(c0);
    let tamanho = faixa(m, "tamanho", onde, 1.0, 64.0, Faixa(4.0, 4.0))?;
    let quantidade = numero(m, "quantidade", onde, 1.0, f64::from(MAX_POR_DISPARO), 10.0)?;
    if quantidade.fract() != 0.0 {
        return Err(format!("{onde}.quantidade: precisa ser inteiro"));
    }
    let opacidade = numero(m, "opacidade", onde, 0.0, 1.0, 1.0)?;
    let forma = match m.get("forma") {
        None => Forma::Quadrado,
        Some(v) => v.as_str().and_then(Forma::de_nome).ok_or_else(|| {
            format!(
                "{onde}.forma: use quadrado, circulo, triangulo, losango, estrela, linha ou imagem"
            )
        })?,
    };
    let imagem = match m.get("imagem") {
        None => None,
        Some(v) => {
            let c = v
                .as_str()
                .ok_or_else(|| format!("{onde}.imagem: precisa ser o caminho de um PNG (texto)"))?;
            runtime_core::sprite::validar_caminho(c).map_err(|e| format!("{onde}.imagem: {e}"))?;
            Some(c.to_string())
        }
    };
    if forma == Forma::Imagem && imagem.is_none() {
        return Err(format!("{onde}: forma \"imagem\" precisa de `imagem`"));
    }
    if forma != Forma::Imagem && imagem.is_some() {
        return Err(format!("{onde}: `imagem` só vale com forma \"imagem\""));
    }
    let alinhar = match m.get("alinhar") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{onde}.alinhar: true ou false"))?,
    };
    Ok(Emissor {
        forma,
        imagem,
        rotacao: faixa(m, "rotacao", onde, -3600.0, 3600.0, Faixa(0.0, 0.0))?,
        giro: faixa(m, "giro", onde, -3600.0, 3600.0, Faixa(0.0, 0.0))?,
        alinhar,
        cor: c0,
        cor_fim: c1,
        tamanho,
        tamanho_fim: numero(m, "tamanho_fim", onde, 0.0, 64.0, tamanho.1)?,
        vida: faixa(m, "vida", onde, 0.05, 10.0, Faixa(0.5, 0.5))?,
        velocidade: faixa(m, "velocidade", onde, 0.0, 2000.0, Faixa(80.0, 80.0))?,
        angulo: faixa(m, "angulo", onde, -720.0, 720.0, Faixa(0.0, 360.0))?,
        gravidade: numero(m, "gravidade", onde, -3000.0, 3000.0, 0.0)?,
        quantidade: quantidade as u32,
        opacidade,
        opacidade_fim: numero(m, "opacidade_fim", onde, 0.0, 1.0, opacidade)?,
    })
}

/// Lê `estado.particulas`. Ausente = nenhum emissor.
impl Emissor {
    /// Muda quantidade, cor, tamanho ou velocidade para um disparo só.
    pub fn ajustado(&self, m: &Map<String, Value>) -> Result<Emissor, String> {
        let onde = "script: particulas";
        if let Some(k) = m
            .keys()
            .find(|k| !["quantidade", "cor", "tamanho", "velocidade"].contains(&k.as_str()))
        {
            return Err(format!(
                "{onde}: não existe a opção \"{k}\" (use quantidade, cor, tamanho, velocidade)"
            ));
        }
        let mut e = self.clone();
        let max = f64::from(MAX_POR_DISPARO);
        e.quantidade =
            numero(m, "quantidade", onde, 1.0, max, f64::from(e.quantidade))?.round() as u32;
        if let Some(c) = cor(m, "cor", onde)? {
            e.cor = c;
            e.cor_fim = c;
        }
        e.tamanho = faixa(m, "tamanho", onde, 1.0, 64.0, e.tamanho)?;
        e.velocidade = faixa(m, "velocidade", onde, 0.0, 4000.0, e.velocidade)?;
        Ok(e)
    }
}

/// Emissores que já vêm no player, para o `particulas` dos scripts. Um de mesmo nome em `estado.particulas` vence.
pub fn prontos() -> &'static BTreeMap<String, Emissor> {
    static P: std::sync::OnceLock<BTreeMap<String, Emissor>> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        ler(&serde_json::json!({"particulas": {
            "faisca": {"cor": [255, 214, 64], "cor_fim": [255, 80, 0], "tamanho": [3, 6], "tamanho_fim": 0,
                "vida": [0.3, 0.6], "velocidade": [60, 220], "gravidade": 420, "quantidade": 14, "forma": "losango"},
            "explosao": {"cor": [255, 190, 60], "cor_fim": [90, 40, 30], "tamanho": [8, 18], "tamanho_fim": 2,
                "vida": [0.3, 0.7], "velocidade": [80, 320], "quantidade": 30, "opacidade_fim": 0, "forma": "circulo"},
            "fumaca": {"cor": [170, 170, 170], "cor_fim": [90, 90, 90], "tamanho": [8, 14], "tamanho_fim": 26,
                "vida": [0.7, 1.3], "velocidade": [10, 45], "angulo": [240, 300], "gravidade": -30,
                "quantidade": 10, "opacidade": 0.6, "opacidade_fim": 0, "forma": "circulo"},
            "poeira": {"cor": [190, 165, 130], "tamanho": [3, 7], "tamanho_fim": 1, "vida": [0.25, 0.5],
                "velocidade": [20, 80], "angulo": [190, 350], "quantidade": 8, "opacidade": 0.7,
                "opacidade_fim": 0, "forma": "circulo"},
            "brilho": {"cor": [255, 245, 170], "tamanho": [4, 9], "tamanho_fim": 0, "vida": [0.4, 0.9],
                "velocidade": [15, 70], "gravidade": -40, "quantidade": 10, "forma": "estrela"},
            "folhas": {"cor": [96, 170, 70], "cor_fim": [170, 140, 50], "tamanho": [5, 9], "vida": [0.7, 1.3],
                "velocidade": [40, 130], "angulo": [200, 340], "gravidade": 160, "quantidade": 12,
                "opacidade_fim": 0, "forma": "losango"},
            "confete": {"cor": [255, 90, 140], "cor_fim": [90, 170, 255], "tamanho": [4, 8], "vida": [0.8, 1.5],
                "velocidade": [120, 320], "angulo": [230, 310], "gravidade": 380, "quantidade": 30,
                "opacidade_fim": 0}
        }}))
        .unwrap_or_default()
    })
}

pub fn ler(estado: &Value) -> Result<BTreeMap<String, Emissor>, String> {
    let mut saida = BTreeMap::new();
    let Some(v) = estado.get("particulas") else {
        return Ok(saida);
    };
    let m = v.as_object().ok_or_else(|| {
        "estado.particulas: precisa ser um objeto (nome do emissor → definição)".to_string()
    })?;
    if m.len() > MAX_EMISSORES {
        return Err(format!(
            "estado.particulas: no máximo {MAX_EMISSORES} emissores"
        ));
    }
    for (nome, def) in m {
        if !crate::progresso::nome_valido(nome, false) {
            return Err(format!(
                "estado.particulas: nome \"{nome}\" inválido (a-z, 0-9, _ e -)"
            ));
        }
        saida.insert(
            nome.clone(),
            emissor(def, &format!("estado.particulas.{nome}"))?,
        );
    }
    Ok(saida)
}

#[derive(Debug, Clone)]
struct Particula {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    t: f64,
    vida: f64,
    tam0: f64,
    /// Ângulo atual (radianos) e giro (radianos por segundo).
    ang: f64,
    giro: f64,
    emissor: usize,
}

/// Uma partícula pronta para desenhar: centro no mundo, lado, cor e opacidade (0 a 255).
#[derive(Debug, Clone, PartialEq)]
pub struct Desenho {
    pub x: f64,
    pub y: f64,
    pub lado: f64,
    pub cor: Cor,
    pub alfa: u8,
    pub forma: Forma,
    /// Ângulo em radianos (sentido horário, como o `y` da tela).
    pub angulo: f64,
    /// Caminho do PNG (forma `imagem`).
    pub imagem: Option<String>,
}

#[derive(Debug, Default)]
pub struct Sistema {
    vivas: Vec<Particula>,
    /// Emissores usados pelas vivas (cada disparo guarda uma cópia, para a cena poder mudar sem quebrar nada).
    usados: Vec<Emissor>,
    semente: u64,
}

fn mistura(a: Cor, b: Cor, k: f64) -> Cor {
    let m = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * k).round() as u8;
    Cor(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

impl Sistema {
    fn sorteio(&mut self) -> f64 {
        let mut x = self.semente | 1;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.semente = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }

    fn entre(&mut self, f: Faixa) -> f64 {
        f.0 + (f.1 - f.0) * self.sorteio()
    }

    pub fn vazio(&self) -> bool {
        self.vivas.is_empty()
    }

    pub fn contar(&self) -> usize {
        self.vivas.len()
    }

    pub fn limpar(&mut self) {
        self.vivas.clear();
        self.usados.clear();
    }

    /// Dispara um emissor no ponto (x, y) do mundo.
    pub fn emitir(&mut self, e: &Emissor, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        let idx = self.usados.len();
        self.usados.push(e.clone());
        for _ in 0..e.quantidade {
            let ang = self.entre(e.angulo).to_radians();
            let vel = self.entre(e.velocidade);
            let p = Particula {
                x,
                y,
                vx: ang.cos() * vel,
                vy: ang.sin() * vel,
                t: 0.0,
                vida: self.entre(e.vida),
                tam0: self.entre(e.tamanho),
                ang: self.entre(e.rotacao).to_radians(),
                giro: self.entre(e.giro).to_radians(),
                emissor: idx,
            };
            self.vivas.push(p);
        }
        if self.vivas.len() > MAX_VIVAS {
            let sobra = self.vivas.len() - MAX_VIVAS;
            self.vivas.drain(..sobra);
        }
        self.compactar();
    }

    /// Joga fora as cópias de emissor que nenhuma partícula viva usa mais.
    fn compactar(&mut self) {
        let mut usado = vec![false; self.usados.len()];
        for p in &self.vivas {
            usado[p.emissor] = true;
        }
        if usado.iter().all(|u| *u) {
            return;
        }
        let mut novo = Vec::new();
        let mut mapa = vec![0usize; self.usados.len()];
        for (i, e) in self.usados.drain(..).enumerate() {
            if usado[i] {
                mapa[i] = novo.len();
                novo.push(e);
            }
        }
        for p in &mut self.vivas {
            p.emissor = mapa[p.emissor];
        }
        self.usados = novo;
    }

    pub fn avancar(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.1);
        for p in &mut self.vivas {
            let g = self.usados[p.emissor].gravidade;
            p.vy += g * dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.t += dt;
            p.ang += p.giro * dt;
        }
        let antes = self.vivas.len();
        self.vivas.retain(|p| p.t < p.vida);
        if self.vivas.len() != antes {
            self.compactar();
        }
    }

    pub fn desenhos(&self) -> Vec<Desenho> {
        self.vivas
            .iter()
            .map(|p| {
                let e = &self.usados[p.emissor];
                let k = (p.t / p.vida).clamp(0.0, 1.0);
                let lado = p.tam0 + (e.tamanho_fim - p.tam0) * k;
                let a = e.opacidade + (e.opacidade_fim - e.opacidade) * k;
                let angulo = if e.alinhar && (p.vx != 0.0 || p.vy != 0.0) {
                    p.vy.atan2(p.vx) + p.ang
                } else {
                    p.ang
                };
                Desenho {
                    forma: e.forma,
                    angulo,
                    imagem: e.imagem.clone(),
                    x: p.x,
                    y: p.y,
                    lado: lado.max(0.0),
                    cor: mistura(e.cor, e.cor_fim, k),
                    alfa: (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                }
            })
            .filter(|d| d.lado > 0.0 && d.alfa > 0)
            .collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn faisca() -> Emissor {
        let e = json!({"particulas": {"faisca": {
            "cor": [255, 200, 0], "cor_fim": [255, 0, 0], "tamanho": [4, 8], "tamanho_fim": 0,
            "vida": 1, "velocidade": [50, 100], "angulo": [0, 360], "gravidade": 200,
            "quantidade": 20, "opacidade": 1, "opacidade_fim": 0}}});
        ler(&e).unwrap().remove("faisca").unwrap()
    }

    #[test]
    fn sem_particulas_nada() {
        assert!(ler(&json!({})).unwrap().is_empty());
    }

    #[test]
    fn le_e_usa_padroes() {
        let m = ler(&json!({"particulas": {"a": {}}})).unwrap();
        let e = &m["a"];
        assert_eq!(e.cor, Cor(255, 255, 255));
        assert_eq!(e.cor_fim, e.cor);
        assert_eq!(e.quantidade, 10);
        assert_eq!(e.angulo, Faixa(0.0, 360.0));
        assert_eq!(e.opacidade_fim, 1.0);
        assert_eq!(e.tamanho_fim, 4.0);
        let e = faisca();
        assert_eq!(e.tamanho, Faixa(4.0, 8.0));
        assert_eq!(e.vida, Faixa(1.0, 1.0));
        assert_eq!(e.quantidade, 20);
    }

    #[test]
    fn rejeita_contrato_ruim() {
        let ruim = |d: Value| ler(&json!({"particulas": {"a": d}})).unwrap_err();
        assert!(ruim(json!(1)).contains("objeto"));
        assert!(ruim(json!({"raio": 1})).contains("raio"));
        assert!(ruim(json!({"cor": [1, 2]})).contains("cor"));
        assert!(ruim(json!({"cor": [1, 2, 300]})).contains("cor"));
        assert!(ruim(json!({"tamanho": 0})).contains("tamanho"));
        assert!(ruim(json!({"tamanho": [8, 4]})).contains("mínimo"));
        assert!(ruim(json!({"vida": [1, 2, 3]})).contains("vida"));
        assert!(ruim(json!({"vida": 0})).contains("vida"));
        assert!(ruim(json!({"quantidade": 201})).contains("quantidade"));
        assert!(ruim(json!({"quantidade": 2.5})).contains("inteiro"));
        assert!(ruim(json!({"opacidade": 2})).contains("opacidade"));
        assert!(ruim(json!({"gravidade": "x"})).contains("gravidade"));
        assert!(ler(&json!({"particulas": []})).is_err());
        assert!(ler(&json!({"particulas": {"Nome Ruim": {}}})).is_err());
        let muitos: Map<String, Value> = (0..33).map(|i| (format!("e{i}"), json!({}))).collect();
        assert!(ler(&json!({ "particulas": muitos })).is_err());
    }

    #[test]
    fn forma_imagem_giro_e_alinhar() {
        let m = ler(&json!({"particulas": {
            "a": {"forma": "estrela", "giro": [90, 90], "rotacao": 10},
            "b": {"forma": "imagem", "imagem": "sprites/x.png", "alinhar": true, "velocidade": 100, "angulo": 0, "quantidade": 1}}}))
        .unwrap();
        assert_eq!(m["a"].forma, Forma::Estrela);
        assert_eq!(m["a"].giro, Faixa(90.0, 90.0));
        let mut s = Sistema::default();
        let mut e = m["a"].clone();
        e.quantidade = 1;
        s.emitir(&e, 0.0, 0.0);
        let a0 = s.desenhos()[0].angulo;
        assert!((a0 - 10f64.to_radians()).abs() < 1e-9);
        s.avancar(0.1);
        let a1 = s.desenhos()[0].angulo;
        assert!(
            (a1 - a0 - 9f64.to_radians()).abs() < 1e-9,
            "giro de 90°/s por 0,1 s"
        );
        // `alinhar`: aponta para onde anda (direita = 0 rad; com gravidade sobe o ângulo).
        let mut s = Sistema::default();
        s.emitir(&m["b"], 0.0, 0.0);
        let d = &s.desenhos()[0];
        assert_eq!(d.angulo, 0.0);
        assert_eq!(d.imagem.as_deref(), Some("sprites/x.png"));
        assert_eq!(d.forma, Forma::Imagem);
    }

    #[test]
    fn forma_e_imagem_com_contrato_ruim() {
        let ruim = |d: Value| ler(&json!({"particulas": {"a": d}})).unwrap_err();
        assert!(ruim(json!({"forma": "cubo"})).contains("forma"));
        assert!(ruim(json!({"forma": "imagem"})).contains("imagem"));
        assert!(ruim(json!({"imagem": "x.png"})).contains("só vale"));
        assert!(ruim(json!({"forma": "imagem", "imagem": "../x.png"})).contains("imagem"));
        assert!(ruim(json!({"alinhar": 1})).contains("alinhar"));
        assert!(ruim(json!({"giro": "x"})).contains("giro"));
    }

    #[test]
    fn disparo_cria_a_quantidade_e_tudo_some_no_fim_da_vida() {
        let mut s = Sistema::default();
        s.emitir(&faisca(), 100.0, 50.0);
        assert_eq!(s.contar(), 20);
        for d in s.desenhos() {
            assert!((4.0..=8.0).contains(&d.lado));
            assert_eq!(d.cor, Cor(255, 200, 0));
            assert_eq!(d.alfa, 255);
        }
        for _ in 0..9 {
            s.avancar(0.1);
        }
        assert_eq!(s.contar(), 20);
        s.avancar(0.1);
        s.avancar(0.1);
        assert!(s.vazio());
        assert!(s.usados.is_empty(), "cópias de emissor sem uso saem");
    }

    #[test]
    fn cor_tamanho_e_opacidade_andam_ate_o_fim() {
        let mut e = faisca();
        e.tamanho = Faixa(8.0, 8.0);
        e.quantidade = 1;
        let mut s = Sistema::default();
        s.emitir(&e, 0.0, 0.0);
        for _ in 0..5 {
            s.avancar(0.1);
        }
        let d = &s.desenhos()[0];
        assert!((d.lado - 4.0).abs() < 1e-9, "{d:?}");
        assert!((126..=129).contains(&d.alfa), "{d:?}");
        assert_eq!(d.cor, Cor(255, 100, 0));
    }

    #[test]
    fn gravidade_puxa_e_o_movimento_segue_o_angulo() {
        let mut e = faisca();
        e.quantidade = 1;
        e.angulo = Faixa(90.0, 90.0); // para baixo
        e.velocidade = Faixa(100.0, 100.0);
        e.gravidade = 0.0;
        e.vida = Faixa(5.0, 5.0);
        let mut s = Sistema::default();
        s.emitir(&e, 10.0, 10.0);
        s.avancar(0.1);
        let d = &s.desenhos()[0];
        assert!(
            (d.x - 10.0).abs() < 1e-6 && (d.y - 20.0).abs() < 1e-6,
            "{d:?}"
        );
        let mut e2 = e.clone();
        e2.velocidade = Faixa(0.0, 0.0);
        e2.gravidade = 1000.0;
        let mut s = Sistema::default();
        s.emitir(&e2, 0.0, 0.0);
        s.avancar(0.1);
        s.avancar(0.1);
        assert!(s.desenhos()[0].y > 10.0);
    }

    #[test]
    fn limite_de_vivas_tira_as_mais_antigas() {
        let mut e = faisca();
        e.quantidade = MAX_POR_DISPARO;
        e.vida = Faixa(10.0, 10.0);
        let mut s = Sistema::default();
        for _ in 0..30 {
            s.emitir(&e, 0.0, 0.0);
        }
        assert_eq!(s.contar(), MAX_VIVAS);
    }

    #[test]
    fn ponto_invalido_e_ignorado_e_limpar_zera() {
        let mut s = Sistema::default();
        s.emitir(&faisca(), f64::NAN, 0.0);
        assert!(s.vazio());
        s.emitir(&faisca(), 1.0, 1.0);
        s.limpar();
        assert!(s.vazio() && s.usados.is_empty());
    }

    #[test]
    fn mesma_explosao_em_toda_maquina() {
        let (mut a, mut b) = (Sistema::default(), Sistema::default());
        a.emitir(&faisca(), 1.0, 2.0);
        b.emitir(&faisca(), 1.0, 2.0);
        assert_eq!(a.desenhos(), b.desenhos());
    }

    #[test]
    fn quadro_gigante_nao_teleporta() {
        let mut e = faisca();
        e.quantidade = 1;
        e.angulo = Faixa(0.0, 0.0);
        e.velocidade = Faixa(100.0, 100.0);
        e.gravidade = 0.0;
        let mut s = Sistema::default();
        s.emitir(&e, 0.0, 0.0);
        s.avancar(50.0);
        assert!(s.desenhos()[0].x <= 10.0 + 1e-9);
    }

    #[test]
    fn emissores_prontos_sao_validos() {
        assert_eq!(prontos().len(), 7);
    }
}
