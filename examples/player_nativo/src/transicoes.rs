//! Propriedades universais e transições (tween): uma única forma de mudar, aos poucos ou de uma vez, qualquer valor
//! do jogo. Sem SDL.
//!
//! ```json
//! {"interpolar": {"alvo": "a", "prop": "Sprite.alfa", "para": 0, "duracao": 0.5, "curva": "suave"}}
//! {"interpolar": {"alvo": "a", "prop": "Sprite.cor", "de": [255,255,255], "para": [255,60,60], "duracao": 0.3, "vai_e_volta": true}}
//! {"interpolar": {"prop": "estado.camera.zoom", "para": 1.4, "duracao": 0.6, "curva": "sai", "ao_terminar": "zoom_pronto"}}
//! {"interpolar": {"prop": "vida_barra", "para": 0, "duracao": 2}}
//! ```
//! No script: `e.interpolar("Sprite.alfa", 0.0, 0.5)` ou `e.interpolar("Sprite.cor", [255, 60, 60], 0.3, #{vai_e_volta: true})`.
//!
//! **Caminho de propriedade** (`prop`):
//! - `Sprite.cor` (multiplica o desenho, `[r, g, b]` 0 a 255, padrão branco), `Sprite.alfa` (0 a 1), `Sprite.rot` (giro
//!   extra em radianos) e `Sprite.escala` (multiplicador, 1 = normal): vão direto para o desenho, em qualquer objeto
//!   (o giro e a escala valem para objetos com imagem).
//! - `Componente.campo` (ex. `Transform.x`, `vida.atual`, `Body.raio`): um número que o objeto já tem.
//! - `estado.caminho.até.o.numero` (ex. `estado.camera.zoom`): um número que já existe em `estado`.
//! - Qualquer outro nome (com ou sem `vars.` na frente) é uma variável do jogo.
//!
//! **Opções:** `para` (obrigatório), `de` (padrão: o valor de agora), `duracao` (segundos; 0 ou sem o campo = muda na
//! hora), `curva` (`linear`, `suave`, `entra`, `sai`, `entra_sai`, `quica`, `elastico`), `repetir` (número de idas, ou
//! `"sempre"`), `vai_e_volta` (volta ao valor de partida) e `ao_terminar` (nome: sai o evento `transicao.<nome>`, `a` =
//! o objeto). Pedir de novo a mesma propriedade do mesmo objeto troca a transição anterior.
use runtime_core::Cena;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const DUR_MAX: f64 = 600.0;
const MAX_ATIVAS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curva {
    Linear,
    Suave,
    Entra,
    Sai,
    EntraSai,
    Quica,
    Elastico,
}

impl Curva {
    fn nome(s: &str) -> Option<Self> {
        Some(match s {
            "linear" => Self::Linear,
            "suave" => Self::Suave,
            "entra" => Self::Entra,
            "sai" => Self::Sai,
            "entra_sai" => Self::EntraSai,
            "quica" => Self::Quica,
            "elastico" => Self::Elastico,
            _ => return None,
        })
    }

    /// Fração do caminho (0 a 1) na fração de tempo `t` (0 a 1). Quica e elástico passam um pouco do alvo.
    pub fn aplicar(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::Suave => t * t * (3.0 - 2.0 * t),
            Self::Entra => t * t,
            Self::Sai => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EntraSai => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Self::Quica => {
                let (n1, d1) = (7.5625, 2.75);
                if t < 1.0 / d1 {
                    n1 * t * t
                } else if t < 2.0 / d1 {
                    let t = t - 1.5 / d1;
                    n1 * t * t + 0.75
                } else if t < 2.5 / d1 {
                    let t = t - 2.25 / d1;
                    n1 * t * t + 0.9375
                } else {
                    let t = t - 2.625 / d1;
                    n1 * t * t + 0.984375
                }
            }
            Self::Elastico => {
                if t <= 0.0 || t >= 1.0 {
                    t
                } else {
                    let c = (2.0 * std::f64::consts::PI) / 3.0;
                    2f64.powf(-10.0 * t) * ((t * 10.0 - 0.75) * c).sin() + 1.0
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Campo {
    Cor,
    Alfa,
    Rot,
    Escala,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Caminho {
    Visual(Campo),
    Comp(String, String),
    Estado(Vec<String>),
    Var(String),
}

impl Caminho {
    /// Só precisa de um objeto alvo quem é `Visual` ou `Comp`.
    pub fn precisa_alvo(&self) -> bool {
        matches!(self, Self::Visual(_) | Self::Comp(..))
    }

    pub fn ler(texto: &str, onde: &str) -> Result<Self, String> {
        let t = texto.trim();
        if t.is_empty() || t.len() > 80 {
            return Err(format!(
                "{onde}: `prop` é um caminho curto (ex. \"Sprite.alfa\")"
            ));
        }
        let partes: Vec<&str> = t.split('.').collect();
        if partes.iter().any(|p| p.is_empty()) {
            return Err(format!("{onde}: `prop` \"{t}\" tem um pedaço vazio"));
        }
        Ok(match partes.as_slice() {
            ["Sprite", "cor"] => Self::Visual(Campo::Cor),
            ["Sprite", "alfa"] => Self::Visual(Campo::Alfa),
            ["Sprite", "rot"] => Self::Visual(Campo::Rot),
            ["Sprite", "escala"] => Self::Visual(Campo::Escala),
            ["Transform", "escala"] => {
                return Err(format!(
                    "{onde}: Transform.escala o núcleo não deixa mudar ao vivo; use Sprite.escala"
                ))
            }
            ["Sprite", outro] => {
                return Err(format!(
                    "{onde}: Sprite.{outro} não existe (cor, alfa, rot ou escala)"
                ))
            }
            ["estado", resto @ ..] if !resto.is_empty() => {
                Self::Estado(resto.iter().map(|s| (*s).to_string()).collect())
            }
            ["vars", nome] => Self::Var((*nome).to_string()),
            [nome] => Self::Var((*nome).to_string()),
            [comp, campo] => Self::Comp((*comp).to_string(), (*campo).to_string()),
            _ => {
                return Err(format!(
                    "{onde}: `prop` \"{t}\" não é reconhecida (Sprite.cor, Componente.campo, estado.a.b ou uma variável)"
                ))
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Valor {
    Num(f64),
    Cor([f64; 3]),
}

impl Valor {
    fn misturar(a: Self, b: Self, k: f64) -> Self {
        match (a, b) {
            (Self::Num(a), Self::Num(b)) => Self::Num(a + (b - a) * k),
            (Self::Cor(a), Self::Cor(b)) => Self::Cor([
                a[0] + (b[0] - a[0]) * k,
                a[1] + (b[1] - a[1]) * k,
                a[2] + (b[2] - a[2]) * k,
            ]),
            (_, b) => b,
        }
    }
}

/// Teto de magnitude dos números (evita infinito/NaN na mistura).
const LIMITE_NUM: f64 = 1e9;

fn valor_de(v: &Value, cor: bool, onde: &str, campo: &str) -> Result<Valor, String> {
    if cor {
        let a = v
            .as_array()
            .filter(|a| a.len() == 3)
            .ok_or_else(|| format!("{onde}: `{campo}` é uma cor [r, g, b]"))?;
        let mut c = [0.0; 3];
        for (i, x) in a.iter().enumerate() {
            c[i] = x
                .as_f64()
                .filter(|n| (0.0..=255.0).contains(n))
                .ok_or_else(|| format!("{onde}: `{campo}` usa números de 0 a 255"))?;
        }
        Ok(Valor::Cor(c))
    } else {
        v.as_f64()
            .filter(|n| n.is_finite() && n.abs() <= LIMITE_NUM)
            .map(Valor::Num)
            .ok_or_else(|| format!("{onde}: `{campo}` é um número"))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pedido {
    pub caminho: Caminho,
    pub de: Option<Valor>,
    pub para: Valor,
    pub duracao: f64,
    pub curva: Curva,
    /// Número de idas (0 = sempre).
    pub repetir: u32,
    pub vai_e_volta: bool,
    pub ao_terminar: Option<String>,
}

/// Lê o corpo de `interpolar` (sem o `alvo`, que quem chama já tratou).
pub fn ler(m: &Map<String, Value>, onde: &str) -> Result<Pedido, String> {
    if let Some(k) = m.keys().find(|k| {
        ![
            "alvo",
            "prop",
            "de",
            "para",
            "duracao",
            "curva",
            "repetir",
            "vai_e_volta",
            "ao_terminar",
        ]
        .contains(&k.as_str())
    }) {
        return Err(format!("{onde}: interpolar não tem a chave \"{k}\""));
    }
    let prop = m
        .get("prop")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{onde}: interpolar precisa de `prop`"))?;
    let caminho = Caminho::ler(prop, onde)?;
    let cor = caminho == Caminho::Visual(Campo::Cor);
    let para = valor_de(
        m.get("para")
            .ok_or_else(|| format!("{onde}: interpolar precisa de `para`"))?,
        cor,
        onde,
        "para",
    )?;
    let de = m
        .get("de")
        .map(|v| valor_de(v, cor, onde, "de"))
        .transpose()?;
    let duracao = match m.get("duracao") {
        None => 0.0,
        Some(v) => v
            .as_f64()
            .filter(|d| d.is_finite() && (0.0..=DUR_MAX).contains(d))
            .ok_or_else(|| format!("{onde}: `duracao` vai de 0 a {DUR_MAX} segundos"))?,
    };
    let curva = match m.get("curva") {
        None => Curva::Suave,
        Some(v) => v.as_str().and_then(Curva::nome).ok_or_else(|| {
            format!("{onde}: `curva` é linear, suave, entra, sai, entra_sai, quica ou elastico")
        })?,
    };
    let repetir = match m.get("repetir") {
        None => 1,
        Some(Value::String(s)) if s == "sempre" => 0,
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=1000).contains(n))
            .ok_or_else(|| format!("{onde}: `repetir` é um número de 1 a 1000 ou \"sempre\""))?
            as u32,
    };
    let vai_e_volta = match m.get("vai_e_volta") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("{onde}: `vai_e_volta` é true ou false")),
    };
    let ao_terminar = match m.get("ao_terminar") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .filter(|s| !s.is_empty() && s.len() <= 40)
                .ok_or_else(|| format!("{onde}: `ao_terminar` é um nome curto"))?
                .to_string(),
        ),
    };
    if (repetir != 1 || vai_e_volta) && duracao <= 0.0 {
        return Err(format!(
            "{onde}: `repetir` e `vai_e_volta` precisam de `duracao` maior que 0"
        ));
    }
    Ok(Pedido {
        caminho,
        de,
        para,
        duracao,
        curva,
        repetir,
        vai_e_volta,
        ao_terminar,
    })
}

/// Como o desenho de um objeto está alterado agora.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aparencia {
    pub cor: [f64; 3],
    pub alfa: f64,
    pub rot: f64,
    pub escala: f64,
}

impl Default for Aparencia {
    fn default() -> Self {
        Self {
            cor: [255.0; 3],
            alfa: 1.0,
            rot: 0.0,
            escala: 1.0,
        }
    }
}

impl Aparencia {
    /// Sem nenhuma alteração visível (pode sair da tabela).
    fn neutra(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug)]
struct Ativa {
    id: Option<u64>,
    ped: Pedido,
    de: Valor,
    t: f64,
}

#[derive(Debug, Default)]
pub struct Transicoes {
    ativas: Vec<Ativa>,
    visual: HashMap<u64, Aparencia>,
    /// `ao_terminar` de mudanças imediatas, entregues no próximo `avancar`.
    fim: Vec<(String, Option<u64>)>,
}

fn ler_estado<'a>(cena: &'a Cena, caminho: &[String]) -> Option<&'a Value> {
    let mut v = &cena.estado;
    for p in caminho {
        v = v.get(p)?;
    }
    Some(v)
}

/// Escreve um número em `estado`, só se o caminho já existir e for um número.
fn escrever_estado(cena: &mut Cena, caminho: &[String], n: f64) -> bool {
    let mut v = &mut cena.estado;
    for p in caminho {
        match v.get_mut(p) {
            Some(x) => v = x,
            None => return false,
        }
    }
    if v.is_number() {
        *v = json!(n);
        true
    } else {
        false
    }
}

impl Transicoes {
    pub fn limpar(&mut self) {
        self.ativas.clear();
        self.visual.clear();
        self.fim.clear();
    }

    pub fn vazio(&self) -> bool {
        self.ativas.is_empty() && self.visual.is_empty() && self.fim.is_empty()
    }

    /// Como o desenho do objeto está alterado (`None` = normal).
    pub fn aparencia(&self, id: u64) -> Option<&Aparencia> {
        if self.visual.is_empty() {
            return None;
        }
        self.visual.get(&id)
    }

    /// Valor de agora de uma propriedade (para o `de` automático e para testes).
    pub fn ler(&self, cena: &mut Cena, id: Option<u64>, c: &Caminho) -> Option<Valor> {
        match c {
            Caminho::Visual(campo) => {
                let a = id
                    .and_then(|i| self.visual.get(&i).copied())
                    .unwrap_or_default();
                Some(match campo {
                    Campo::Cor => Valor::Cor(a.cor),
                    Campo::Alfa => Valor::Num(a.alfa),
                    Campo::Rot => Valor::Num(a.rot),
                    Campo::Escala => Valor::Num(a.escala),
                })
            }
            Caminho::Comp(comp, campo) => cena.numero(id?, comp, campo).map(Valor::Num),
            Caminho::Estado(p) => ler_estado(cena, p)?.as_f64().map(Valor::Num),
            Caminho::Var(n) => cena.var_ler(n).ok()?.as_f64().map(Valor::Num),
        }
    }

    /// Aplica um valor. `Err` = a propriedade não existe ou não aceita o valor (vira erro do jogo).
    fn escrever(
        &mut self,
        cena: &mut Cena,
        id: Option<u64>,
        c: &Caminho,
        v: Valor,
    ) -> Result<(), String> {
        match (c, v) {
            (Caminho::Visual(campo), v) => {
                let id = id.ok_or("Sprite.* precisa de um objeto")?;
                let a = self.visual.entry(id).or_default();
                match (campo, v) {
                    (Campo::Cor, Valor::Cor(c)) => a.cor = c,
                    (Campo::Alfa, Valor::Num(n)) => a.alfa = n.clamp(0.0, 1.0),
                    (Campo::Rot, Valor::Num(n)) => a.rot = n,
                    (Campo::Escala, Valor::Num(n)) => a.escala = n.clamp(0.0, 100.0),
                    _ => return Err("tipo de valor errado para a propriedade".into()),
                }
                if a.neutra() {
                    self.visual.remove(&id);
                }
                Ok(())
            }
            (Caminho::Comp(comp, campo), Valor::Num(n)) => {
                let id = id.ok_or("a propriedade precisa de um objeto")?;
                if cena.definir_numero(id, comp, campo, n) {
                    Ok(())
                } else {
                    Err(format!(
                        "o objeto não tem o número {comp}.{campo} (ou o núcleo não deixa mudá-lo, como Transform.escala: use Sprite.escala)"
                    ))
                }
            }
            (Caminho::Estado(p), Valor::Num(n)) => {
                if escrever_estado(cena, p, n) {
                    Ok(())
                } else {
                    Err(format!(
                        "estado.{} não existe ou não é um número",
                        p.join(".")
                    ))
                }
            }
            (Caminho::Var(nome), Valor::Num(n)) => cena
                .var_definir(nome, &json!(n))
                .map(|_| ())
                .map_err(|e| format!("variável \"{nome}\": {e:?}")),
            _ => Err("tipo de valor errado para a propriedade".into()),
        }
    }

    /// Começa uma transição. Duração 0 muda na hora. Devolve o erro, se houver.
    pub fn pedir(&mut self, cena: &mut Cena, id: Option<u64>, ped: Pedido) -> Result<(), String> {
        if ped.caminho.precisa_alvo() && id.is_none_or(|i| cena.get(i).is_none()) {
            return Ok(()); // objeto que já morreu: ignora em silêncio
        }
        let de = match ped.de {
            Some(d) => d,
            None => self
                .ler(cena, id, &ped.caminho)
                .ok_or_else(|| {
                    format!(
                        "não achei o valor atual de {:?} (o objeto, a variável ou o campo numérico não existe; dê um `de`?)",
                        ped.caminho
                    )
                })?,
        };
        // A mesma propriedade do mesmo objeto: a nova troca a antiga (só depois de a nova ser válida).
        let antiga = self
            .ativas
            .iter()
            .position(|a| a.id == id && a.ped.caminho == ped.caminho);
        if ped.duracao <= 0.0 {
            self.escrever(cena, id, &ped.caminho, ped.para)?;
            if let Some(i) = antiga {
                self.ativas.remove(i);
            }
            if let Some(n) = &ped.ao_terminar {
                self.fim.push((n.clone(), id));
            }
            return Ok(());
        }
        if self.ativas.len() - usize::from(antiga.is_some()) >= MAX_ATIVAS {
            return Err(format!(
                "transições demais ao mesmo tempo (máx. {MAX_ATIVAS})"
            ));
        }
        self.escrever(cena, id, &ped.caminho, de)?;
        if let Some(i) = antiga {
            self.ativas.remove(i);
        }
        self.ativas.push(Ativa {
            id,
            ped,
            de,
            t: 0.0,
        });
        Ok(())
    }

    /// Anda `dt` segundos. Devolve os eventos `ao_terminar` e os erros.
    pub fn avancar(&mut self, cena: &mut Cena, dt: f64) -> (Vec<(String, Value)>, Vec<String>) {
        let dt = dt.clamp(0.0, 0.25);
        let mut eventos = Vec::new();
        let mut erros = Vec::new();
        for (n, id) in std::mem::take(&mut self.fim) {
            eventos.push(Self::evento(&n, id));
        }
        self.visual.retain(|i, _| cena.get(*i).is_some());
        let mut ativas = std::mem::take(&mut self.ativas);
        ativas.retain_mut(|a| {
            if a.id.is_some_and(|i| cena.get(i).is_none()) {
                if let Some(i) = a.id {
                    self.visual.remove(&i);
                }
                return false;
            }
            a.t += dt;
            let d = a.ped.duracao;
            let ciclo = if a.ped.vai_e_volta { 2.0 * d } else { d };
            let total = if a.ped.repetir == 0 {
                f64::INFINITY
            } else {
                ciclo * f64::from(a.ped.repetir)
            };
            let acabou = a.t >= total;
            let fase = if acabou { ciclo } else { a.t % ciclo };
            let k = if fase <= d {
                a.ped.curva.aplicar(fase / d)
            } else {
                a.ped.curva.aplicar(1.0 - (fase - d) / d)
            };
            let v = Valor::misturar(a.de, a.ped.para, k);
            if let Err(e) = self.escrever(cena, a.id, &a.ped.caminho, v) {
                erros.push(format!("interpolar {:?}: {e}", a.ped.caminho));
                return false;
            }
            if acabou {
                if let Some(n) = &a.ped.ao_terminar {
                    eventos.push(Self::evento(n, a.id));
                }
                return false;
            }
            true
        });
        self.ativas = ativas;
        (eventos, erros)
    }

    fn evento(nome: &str, id: Option<u64>) -> (String, Value) {
        (
            "componente".to_string(),
            json!({"nome": format!("transicao.{nome}"), "entidade": id.unwrap_or(0)}),
        )
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cena() -> (Cena, u64) {
        let mut c = Cena::nova();
        c.estado = json!({"vars": {"nivel": 0, "nome": "x"}, "camera": {"zoom": 1.0}});
        let id = c
            .create(&json!({"nome": "o", "Transform": {"x": 10, "y": 0}, "vida": {"atual": 5}}))
            .unwrap();
        (c, id)
    }

    fn pedido(v: Value) -> Pedido {
        ler(v.as_object().unwrap(), "t").unwrap()
    }

    fn rodar(t: &mut Transicoes, c: &mut Cena, seg: f64) -> Vec<(String, Value)> {
        let mut evs = Vec::new();
        let mut restante = seg;
        while restante > 1e-9 {
            let d = restante.min(0.1);
            let (e, erros) = t.avancar(c, d);
            assert!(erros.is_empty(), "{erros:?}");
            evs.extend(e);
            restante -= d;
        }
        evs
    }

    #[test]
    fn numeros_enormes_sao_recusados_e_pedido_invalido_nao_apaga_o_anterior() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        let v = json!({"prop": "nivel", "para": 1e300, "duracao": 1});
        assert!(ler(v.as_object().unwrap(), "t").is_err());
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Transform.x", "para": 50, "duracao": 1})),
        )
        .unwrap();
        // `de` inexistente não existe aqui; força erro com objeto sem o campo.
        let r = t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Transform.x", "de": 0, "para": 9, "duracao": 1})),
        );
        assert!(r.is_ok());
        assert_eq!(t.ativas.len(), 1, "a nova troca a antiga");
        // Uma troca que falha (campo inexistente) não derruba a outra transição.
        let r = t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Transform.nao_existe", "para": 9, "duracao": 1})),
        );
        assert!(r.is_err());
        assert_eq!(t.ativas.len(), 1);
    }

    #[test]
    fn aparencia_de_objeto_destruido_some_mesmo_sem_transicao_ativa() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.alfa", "para": 0, "duracao": 0.2})),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.5);
        assert!(t.aparencia(id).is_some());
        c.destroy(id);
        c.flush();
        rodar(&mut t, &mut c, 0.1);
        assert!(t.aparencia(id).is_none());
    }

    #[test]
    fn curvas_comecam_em_0_e_terminam_em_1() {
        for c in [
            Curva::Linear,
            Curva::Suave,
            Curva::Entra,
            Curva::Sai,
            Curva::EntraSai,
            Curva::Quica,
            Curva::Elastico,
        ] {
            assert!(c.aplicar(0.0).abs() < 1e-9, "{c:?}");
            assert!((c.aplicar(1.0) - 1.0).abs() < 1e-9, "{c:?}");
        }
        assert!((Curva::Linear.aplicar(0.25) - 0.25).abs() < 1e-9);
        assert!(Curva::Entra.aplicar(0.5) < 0.5 && Curva::Sai.aplicar(0.5) > 0.5);
    }

    #[test]
    fn variavel_campo_de_componente_e_estado() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(
            &mut c,
            None,
            pedido(json!({"prop": "nivel", "para": 10, "duracao": 1, "curva": "linear"})),
        )
        .unwrap();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Transform.x", "para": 110, "duracao": 1, "curva": "linear"})),
        )
        .unwrap();
        t.pedir(
            &mut c,
            None,
            pedido(
                json!({"prop": "estado.camera.zoom", "para": 2, "duracao": 1, "curva": "linear"}),
            ),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.5);
        assert!((c.var_ler("nivel").unwrap().as_f64().unwrap() - 5.0).abs() < 1e-6);
        assert!((c.numero(id, "Transform", "x").unwrap() - 60.0).abs() < 1e-6);
        assert!((c.estado["camera"]["zoom"].as_f64().unwrap() - 1.5).abs() < 1e-6);
        rodar(&mut t, &mut c, 0.6);
        assert_eq!(c.var_ler("nivel").unwrap().as_f64().unwrap(), 10.0);
        assert_eq!(c.numero(id, "Transform", "x").unwrap(), 110.0);
        assert_eq!(c.estado["camera"]["zoom"].as_f64().unwrap(), 2.0);
        assert!(t.vazio());
    }

    #[test]
    fn duracao_zero_muda_na_hora_e_avisa_ao_terminar() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "vida.atual", "para": 1, "ao_terminar": "pronto"})),
        )
        .unwrap();
        assert_eq!(c.numero(id, "vida", "atual"), Some(1.0));
        let (ev, _) = t.avancar(&mut c, 0.016);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].1["nome"], "transicao.pronto");
        assert_eq!(ev[0].1["entidade"], id);
    }

    #[test]
    fn cor_e_alfa_vao_e_voltam_sem_deixar_rastro() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(&mut c, Some(id), pedido(json!({"prop": "Sprite.cor", "para": [255, 0, 0], "duracao": 1, "curva": "linear", "vai_e_volta": true})))
            .unwrap();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.alfa", "para": 0.5, "duracao": 0.5, "curva": "linear"})),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.5);
        let a = t.aparencia(id).unwrap();
        assert!((a.cor[1] - 127.5).abs() < 1.0 && (a.cor[0] - 255.0).abs() < 1e-6);
        assert!((a.alfa - 0.5).abs() < 1e-6);
        rodar(&mut t, &mut c, 1.6);
        let a = t.aparencia(id).unwrap();
        assert!((a.cor[1] - 255.0).abs() < 1.0, "voltou ao branco: {a:?}");
        // alfa ficou em 0.5; volta a 1 e a tabela esvazia
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.alfa", "para": 1})),
        )
        .unwrap();
        rodar(&mut t, &mut c, 0.1);
        assert!(t.aparencia(id).is_none(), "tudo normal: sai da tabela");
    }

    #[test]
    fn repetir_sempre_e_substituicao() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(&mut c, Some(id), pedido(json!({"prop": "Sprite.rot", "para": 1, "duracao": 0.5, "repetir": "sempre", "vai_e_volta": true, "curva": "linear"})))
            .unwrap();
        rodar(&mut t, &mut c, 10.0);
        assert!(!t.vazio(), "repete para sempre");
        // pedir de novo a mesma propriedade troca a anterior
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.rot", "para": 0, "duracao": 0.2})),
        )
        .unwrap();
        assert_eq!(t.ativas.len(), 1);
        rodar(&mut t, &mut c, 0.5);
        assert!(t.vazio() || t.aparencia(id).is_none_or(|a| a.rot.abs() < 1e-9));
        // repetir 2 idas
        t.pedir(
            &mut c,
            None,
            pedido(
                json!({"prop": "nivel", "para": 4, "duracao": 1, "repetir": 2, "curva": "linear"}),
            ),
        )
        .unwrap();
        rodar(&mut t, &mut c, 1.5);
        assert!(
            c.var_ler("nivel").unwrap().as_f64().unwrap() < 4.0,
            "na 2ª ida"
        );
        rodar(&mut t, &mut c, 1.0);
        assert!(t.ativas.is_empty());
        assert_eq!(c.var_ler("nivel").unwrap().as_f64().unwrap(), 4.0);
    }

    #[test]
    fn objeto_morto_cancela_e_erros_de_caminho_aparecem() {
        let (mut c, id) = cena();
        let mut t = Transicoes::default();
        t.pedir(
            &mut c,
            Some(id),
            pedido(json!({"prop": "Sprite.alfa", "para": 0, "duracao": 2})),
        )
        .unwrap();
        c.destroy(id);
        c.flush();
        rodar(&mut t, &mut c, 0.3);
        assert!(t.vazio());
        // objeto que não existe: ignora; propriedade inexistente: erro claro
        t.pedir(
            &mut c,
            Some(999),
            pedido(json!({"prop": "Sprite.alfa", "para": 0})),
        )
        .unwrap();
        let (mut c, id) = cena();
        assert!(t
            .pedir(
                &mut c,
                Some(id),
                pedido(json!({"prop": "vida.nada", "para": 1}))
            )
            .is_err());
        assert!(t
            .pedir(
                &mut c,
                None,
                pedido(json!({"prop": "estado.camera.nada", "para": 1}))
            )
            .is_err());
        assert!(ler(
            json!({"prop": "Transform.escala", "para": 2})
                .as_object()
                .unwrap(),
            "t"
        )
        .unwrap_err()
        .contains("Sprite.escala"));
    }

    #[test]
    fn contrato_ruim() {
        let ruim = |v: Value| ler(v.as_object().unwrap(), "t").unwrap_err();
        assert!(ruim(json!({"para": 1})).contains("`prop`"));
        assert!(ruim(json!({"prop": "x"})).contains("`para`"));
        assert!(ruim(json!({"prop": "x", "para": 1, "curva": "pulo"})).contains("curva"));
        assert!(ruim(json!({"prop": "x", "para": 1, "duracao": -1})).contains("duracao"));
        assert!(ruim(json!({"prop": "x", "para": 1, "repetir": 2})).contains("duracao"));
        assert!(ruim(json!({"prop": "Sprite.cor", "para": 1})).contains("cor"));
        assert!(ruim(json!({"prop": "Sprite.cor", "para": [1, 2, 300]})).contains("0 a 255"));
        assert!(ruim(json!({"prop": "Sprite.brilho", "para": 1})).contains("Sprite.brilho"));
        assert!(ruim(json!({"prop": "a..b", "para": 1})).contains("vazio"));
        assert!(ruim(json!({"prop": "x", "para": 1, "voar": 1})).contains("voar"));
        assert!(ruim(json!({"prop": "x", "para": "dez"})).contains("número"));
    }
}
