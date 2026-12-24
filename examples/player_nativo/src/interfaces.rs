//! Interfaces nomeadas (`estado.interfaces`): telas que o dev abre, fecha e troca, com efeito. Sem SDL: a leitura, a
//! pilha, o relógio dos efeitos e as contas são testáveis sozinhos.
//!
//! ```json
//! "interfaces": {
//!   "loja": {"elementos": [], "aberta": false, "congela": false,
//!            "entrada": {"efeito": "fade", "duracao": 0.25}, "saida": {"efeito": "seco"}}
//! }
//! ```
//! - `elementos`: o mesmo formato de `estado.interface` (que continua igual e fica sempre na tela, por baixo).
//! - `aberta`: já começa aberta, sem efeito. `congela`: enquanto aberta, a simulação para (a interface segue clicável).
//! - `entrada` e `saida`: `efeito` (`seco`, `fade`, `deslizar_esq`, `deslizar_dir`, `deslizar_cima`,
//!   `deslizar_baixo`, `zoom`) e `duracao` (0 a 5 s); padrão `fade` de 0,25 s. A direção é para onde o conteúdo anda:
//!   na saída ele segue no mesmo sentido, para fora. O efeito corre em tempo real.
//! - Regras e scripts: `abrir_interface`, `fechar_interface`, `trocar_interface` (fecha as outras nomeadas e abre
//!   esta). A última aberta fica por cima. Eventos `interface.abriu.<nome>` e `interface.fechou.<nome>`.
use crate::render::{CmdUi, RetF};
use crate::ui::{Alvo, AreaRolagem, Elemento, JoyVars, Tipo};
use serde_json::{Map, Value};
use std::collections::HashSet;

pub const MAX_INTERFACES: usize = 32;
pub const MAX_NOME: usize = 24;
pub const DUR_MAX: f64 = 5.0;
const DUR_PADRAO: f64 = 0.25;
/// Tamanho do conteúdo no começo da entrada (e no fim da saída) do efeito `zoom`.
const ZOOM_MIN: f32 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Efeito {
    Seco,
    Fade,
    DeslizarEsq,
    DeslizarDir,
    DeslizarCima,
    DeslizarBaixo,
    Zoom,
}

const NOMES_EFEITOS: &str =
    "seco, fade, deslizar_esq, deslizar_dir, deslizar_cima, deslizar_baixo ou zoom";

fn efeito_de(nome: &str) -> Option<Efeito> {
    Some(match nome {
        "seco" => Efeito::Seco,
        "fade" => Efeito::Fade,
        "deslizar_esq" => Efeito::DeslizarEsq,
        "deslizar_dir" => Efeito::DeslizarDir,
        "deslizar_cima" => Efeito::DeslizarCima,
        "deslizar_baixo" => Efeito::DeslizarBaixo,
        "zoom" => Efeito::Zoom,
        _ => return None,
    })
}

/// Como uma interface entra ou sai.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Passagem {
    pub efeito: Efeito,
    pub duracao: f64,
}

impl Default for Passagem {
    fn default() -> Self {
        Self {
            efeito: Efeito::Fade,
            duracao: DUR_PADRAO,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Def {
    pub nome: String,
    pub elementos: Vec<Elemento>,
    pub aberta: bool,
    pub entrada: Passagem,
    pub saida: Passagem,
    pub congela: bool,
}

/// Todas as interfaces de uma cena: a fixa (`estado.interface`) e as nomeadas, em ordem alfabética.
#[derive(Debug, Default)]
pub struct Conjunto {
    pub fixa: Vec<Elemento>,
    /// A caixa de diálogo, quando há nomeadas: desenhada e clicada por cima de todas (senão uma loja a esconderia).
    pub topo: Vec<Elemento>,
    pub nomeadas: Vec<Def>,
}

impl Conjunto {
    /// As listas de elementos, uma por interface (para carregar imagens e fontes).
    pub fn listas(&self) -> impl Iterator<Item = &[Elemento]> {
        std::iter::once(self.fixa.as_slice())
            .chain(self.nomeadas.iter().map(|d| d.elementos.as_slice()))
            .chain(std::iter::once(self.topo.as_slice()))
    }
}

fn nome_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= MAX_NOME
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Nomes declarados em `estado.interfaces` (para validar regras).
pub fn nomes(estado: &Value) -> Vec<String> {
    estado
        .get("interfaces")
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

fn chaves(m: &Map<String, Value>, permitidas: &[&str], onde: &str) -> Result<(), String> {
    match m.keys().find(|k| !permitidas.contains(&k.as_str())) {
        Some(k) => Err(format!("{onde}: chave desconhecida \"{k}\"")),
        None => Ok(()),
    }
}

fn efeito_e_duracao(
    m: &Map<String, Value>,
    onde: &str,
) -> Result<(Option<Efeito>, Option<f64>), String> {
    let efeito = match m.get("efeito") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .and_then(efeito_de)
                .ok_or_else(|| format!("{onde}: `efeito` é {NOMES_EFEITOS}"))?,
        ),
    };
    let duracao = match m.get("duracao") {
        None => None,
        Some(v) => Some(
            v.as_f64()
                .filter(|d| (0.0..=DUR_MAX).contains(d))
                .ok_or_else(|| {
                    format!("{onde}: `duracao` precisa ser um número de 0 a {DUR_MAX}")
                })?,
        ),
    };
    Ok((efeito, duracao))
}

fn passagem(v: Option<&Value>, onde: &str) -> Result<Passagem, String> {
    let Some(v) = v else {
        return Ok(Passagem::default());
    };
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto (efeito, duracao)"))?;
    chaves(m, &["efeito", "duracao"], onde)?;
    let (e, d) = efeito_e_duracao(m, onde)?;
    Ok(Passagem {
        efeito: e.unwrap_or(Efeito::Fade),
        duracao: d.unwrap_or(DUR_PADRAO),
    })
}

fn booleano(m: &Map<String, Value>, k: &str, onde: &str) -> Result<bool, String> {
    match m.get(k) {
        None => Ok(false),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{onde}: `{k}` é true ou false")),
    }
}

/// Lê `estado.interface` e `estado.interfaces`. Ids e limite de elementos valem para a soma de todas.
pub fn ler(estado: &Value) -> Result<Conjunto, String> {
    let mut ids = HashSet::new();
    let mut total = 0;
    let mut fixa = crate::ui::ler_fixa(estado, &mut ids, &mut total)?;
    let mut nomeadas = Vec::new();
    if let Some(v) = estado.get("interfaces") {
        let m = v
            .as_object()
            .ok_or("estado.interfaces: precisa ser um objeto {nome: {elementos: [...]}}")?;
        if m.len() > MAX_INTERFACES {
            return Err(format!(
                "estado.interfaces: no máximo {MAX_INTERFACES} interfaces por cena"
            ));
        }
        let mut lista: Vec<(&String, &Value)> = m.iter().collect();
        lista.sort_by(|a, b| a.0.cmp(b.0));
        for (nome, v) in lista {
            let onde = format!("estado.interfaces.{nome}");
            if !nome_valido(nome) {
                return Err(format!(
                    "{onde}: o nome usa de 1 a {MAX_NOME} letras minúsculas, números ou _"
                ));
            }
            let d = v
                .as_object()
                .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
            chaves(
                d,
                &["elementos", "aberta", "entrada", "saida", "congela"],
                &onde,
            )?;
            let elementos = d
                .get("elementos")
                .and_then(Value::as_array)
                .ok_or_else(|| format!("{onde}: `elementos` precisa ser uma lista"))?;
            nomeadas.push(Def {
                nome: nome.clone(),
                elementos: crate::ui::ler_lista(
                    elementos,
                    &format!("{onde}.elementos"),
                    estado,
                    &mut ids,
                    &mut total,
                )?,
                aberta: booleano(d, "aberta", &onde)?,
                entrada: passagem(d.get("entrada"), &format!("{onde}.entrada"))?,
                saida: passagem(d.get("saida"), &format!("{onde}.saida"))?,
                congela: booleano(d, "congela", &onde)?,
            });
        }
    }
    let mut topo = Vec::new();
    if !nomeadas.is_empty() {
        let do_dialogo = |e: &Elemento| e.id.as_ref().is_some_and(|i| i.starts_with("dialogo_"));
        (topo, fixa) = fixa.into_iter().partition(do_dialogo);
    }
    Ok(Conjunto {
        fixa,
        topo,
        nomeadas,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    Abrir,
    Fechar,
    Trocar,
}

/// Pedido de uma regra ou script; `efeito` e `duracao` valem só nesta vez.
#[derive(Debug, Clone, PartialEq)]
pub struct Pedido {
    pub acao: Acao,
    pub nome: String,
    pub efeito: Option<Efeito>,
    pub duracao: Option<f64>,
}

impl Pedido {
    /// Pedido de um script (efeito pelo nome).
    pub fn de_script(
        acao: Acao,
        nome: &str,
        efeito: Option<&str>,
        duracao: Option<f64>,
    ) -> Result<Pedido, String> {
        let mut m = Map::new();
        if let Some(e) = efeito {
            m.insert("efeito".into(), e.into());
        }
        if let Some(d) = duracao {
            if !d.is_finite() {
                return Err("interface: `duracao` precisa ser um número".into());
            }
            m.insert("duracao".into(), d.into());
        }
        let (efeito, duracao) = efeito_e_duracao(&m, "interface")?;
        Ok(Pedido {
            acao,
            nome: nome.to_string(),
            efeito,
            duracao,
        })
    }
}

/// Lê o corpo de `abrir_interface`, `fechar_interface` e `trocar_interface` numa regra.
pub fn ler_acao(acao: Acao, corpo: &Value, onde: &str, estado: &Value) -> Result<Pedido, String> {
    let m = corpo
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto (nome, efeito, duracao)"))?;
    chaves(m, &["nome", "efeito", "duracao"], onde)?;
    let nome = m
        .get("nome")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{onde}: falta `nome` (a interface)"))?;
    if !nomes(estado).iter().any(|n| n == nome) {
        return Err(format!(
            "{onde}: não existe a interface \"{nome}\" em estado.interfaces"
        ));
    }
    let (efeito, duracao) = efeito_e_duracao(m, onde)?;
    Ok(Pedido {
        acao,
        nome: nome.to_string(),
        efeito,
        duracao,
    })
}

/// Deslocamento, tamanho (em torno do centro da tela) e opacidade de uma interface num quadro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transformacao {
    pub dx: f32,
    pub dy: f32,
    pub escala: f32,
    pub alfa: f32,
}

impl Transformacao {
    pub const NENHUMA: Transformacao = Transformacao {
        dx: 0.0,
        dy: 0.0,
        escala: 1.0,
        alfa: 1.0,
    };

    /// Aparência num ponto do efeito: `p` vai de 0 a 1; `saindo` = saída; `area` = tela lógica.
    pub fn de(efeito: Efeito, p: f64, saindo: bool, area: (f32, f32)) -> Transformacao {
        let p = p.clamp(0.0, 1.0) as f32;
        // Curva suave (começa e termina devagar).
        let s = p * p * (3.0 - 2.0 * p);
        // `presenca`: 1 = no lugar e inteira. `lado`: distância do lugar, no sentido em que o conteúdo anda.
        let (presenca, lado) = if saindo { (1.0 - s, s) } else { (s, s - 1.0) };
        let mut t = Self::NENHUMA;
        match efeito {
            Efeito::Seco => {}
            Efeito::Fade => t.alfa = presenca,
            Efeito::DeslizarEsq => t.dx = -lado * area.0,
            Efeito::DeslizarDir => t.dx = lado * area.0,
            Efeito::DeslizarCima => t.dy = -lado * area.1,
            Efeito::DeslizarBaixo => t.dy = lado * area.1,
            Efeito::Zoom => {
                t.alfa = presenca;
                t.escala = ZOOM_MIN + (1.0 - ZOOM_MIN) * presenca;
            }
        }
        t
    }

    pub fn retangulo(&self, r: RetF, area: (f32, f32)) -> RetF {
        let (cx, cy) = (area.0 / 2.0, area.1 / 2.0);
        RetF {
            x: cx + (r.x - cx) * self.escala + self.dx,
            y: cy + (r.y - cy) * self.escala + self.dy,
            w: r.w * self.escala,
            h: r.h * self.escala,
        }
    }

    /// Aplica nos comandos de desenho (já com as letras prontas).
    pub fn desenho(&self, cmds: &mut [CmdUi], area: (f32, f32)) {
        if *self == Self::NENHUMA {
            return;
        }
        let a = |x: u8| (f32::from(x) * self.alfa).round().clamp(0.0, 255.0) as u8;
        for c in cmds {
            match c {
                CmdUi::Ret(_, alfa, r) | CmdUi::Sprite(_, alfa, r) => {
                    *alfa = a(*alfa);
                    *r = self.retangulo(*r, area);
                }
                CmdUi::Imagem(_, _, alfa, _, r) => {
                    *alfa = a(*alfa);
                    *r = self.retangulo(*r, area);
                }
                CmdUi::Recorte(Some(r)) => *r = self.retangulo(*r, area),
                CmdUi::Recorte(None) => {}
            }
        }
    }

    /// Aplica nas áreas de clique e rolagem, para o toque cair onde o desenho está. `camada` = ordem na pilha.
    pub fn toque(
        &self,
        alvos: &mut [Alvo],
        areas: &mut [AreaRolagem],
        camada: usize,
        area: (f32, f32),
    ) {
        for a in alvos {
            a.camada = camada;
            if *self != Self::NENHUMA {
                a.area = self.retangulo(a.area, area);
                if let Some((_, _, _, _, trilho)) = &mut a.slider {
                    *trilho = self.retangulo(*trilho, area);
                }
            }
        }
        if *self != Self::NENHUMA {
            for a in areas {
                a.area = self.retangulo(a.area, area);
            }
        }
    }
}

/// Uma interface na tela (aberta ou saindo).
#[derive(Debug)]
struct Camada {
    def: usize,
    saindo: bool,
    t: f64,
    passagem: Passagem,
}

/// Uma camada a desenhar.
pub struct Vista<'a> {
    pub elementos: &'a [Elemento],
    pub transformacao: Transformacao,
    /// Saindo não recebe clique nem toque.
    pub clicavel: bool,
}

/// Controles de interfaces que fecharam: quem chama zera as variáveis deles.
#[derive(Debug, Default, PartialEq)]
pub struct Soltos {
    pub botoes: Vec<String>,
    pub joysticks: Vec<JoyVars>,
}

fn controles_de(elementos: &[Elemento], s: &mut Soltos) {
    for e in elementos {
        if let Some(n) = &e.entrada {
            if !crate::ui::NOMES_PROPRIOS.contains(&n.as_str()) && !s.botoes.contains(n) {
                s.botoes.push(n.clone());
            }
        }
        if let Tipo::Joystick(j) = &e.tipo {
            if !j.config.vars.vazio() {
                s.joysticks.push(j.config.vars.clone());
            }
        }
        controles_de(&e.filhos, s);
    }
}

/// A pilha das interfaces nomeadas de uma cena.
#[derive(Debug, Default)]
pub struct Gerente {
    defs: Vec<Def>,
    pilha: Vec<Camada>,
    soltos: Soltos,
}

impl Gerente {
    pub fn novo(defs: Vec<Def>) -> Self {
        let pilha = defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.aberta)
            .map(|(i, d)| Camada {
                def: i,
                saindo: false,
                t: d.entrada.duracao,
                passagem: d.entrada,
            })
            .collect();
        Gerente {
            defs,
            pilha,
            soltos: Soltos::default(),
        }
    }

    /// Troca os elementos (mudança em jogo) sem mexer em quem está aberto. As interfaces são as mesmas, na mesma ordem.
    pub fn atualizar(&mut self, defs: Vec<Def>) {
        if defs.len() == self.defs.len() {
            self.defs = defs;
        }
    }

    /// A cena não tem interfaces nomeadas.
    pub fn vazio(&self) -> bool {
        self.defs.is_empty()
    }

    fn passagem(base: Passagem, p: &Pedido) -> Passagem {
        let efeito = p.efeito.unwrap_or(base.efeito);
        let duracao = if efeito == Efeito::Seco {
            0.0
        } else {
            p.duracao.unwrap_or(base.duracao)
        };
        Passagem { efeito, duracao }
    }

    fn abrir(&mut self, def: usize, p: &Pedido, eventos: &mut Vec<String>) {
        if self.pilha.iter().any(|c| c.def == def && !c.saindo) {
            return;
        }
        // Reabrir durante a saída: a camada volta por cima, entrando de novo.
        self.pilha.retain(|c| c.def != def);
        self.pilha.push(Camada {
            def,
            saindo: false,
            t: 0.0,
            passagem: Self::passagem(self.defs[def].entrada, p),
        });
        eventos.push(format!("interface.abriu.{}", self.defs[def].nome));
    }

    fn fechar(&mut self, def: usize, p: &Pedido, eventos: &mut Vec<String>) {
        let Some(c) = self.pilha.iter_mut().find(|c| c.def == def && !c.saindo) else {
            return;
        };
        let d = &self.defs[def];
        c.saindo = true;
        c.t = 0.0;
        c.passagem = Self::passagem(d.saida, p);
        controles_de(&d.elementos, &mut self.soltos);
        eventos.push(format!("interface.fechou.{}", d.nome));
        self.limpar_saidas();
    }

    fn limpar_saidas(&mut self) {
        self.pilha.retain(|c| !c.saindo || c.t < c.passagem.duracao);
    }

    /// Atende um pedido. Devolve os eventos (`interface.abriu.<nome>`...); abrir o que já está aberto não faz nada.
    pub fn pedir(&mut self, p: &Pedido) -> Result<Vec<String>, String> {
        let alvo = self
            .defs
            .iter()
            .position(|d| d.nome == p.nome)
            .ok_or_else(|| {
                format!(
                    "interface: não existe a interface \"{}\" em estado.interfaces",
                    p.nome
                )
            })?;
        let mut eventos = Vec::new();
        match p.acao {
            Acao::Abrir => self.abrir(alvo, p, &mut eventos),
            Acao::Fechar => self.fechar(alvo, p, &mut eventos),
            Acao::Trocar => {
                let outras: Vec<usize> = self
                    .pilha
                    .iter()
                    .filter(|c| !c.saindo && c.def != alvo)
                    .map(|c| c.def)
                    .collect();
                for d in outras {
                    self.fechar(d, p, &mut eventos);
                }
                self.abrir(alvo, p, &mut eventos);
            }
        }
        Ok(eventos)
    }

    /// Passa o tempo real; quem terminou de sair some.
    pub fn avancar(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.25);
        for c in &mut self.pilha {
            c.t = (c.t + dt).min(c.passagem.duracao);
        }
        self.limpar_saidas();
    }

    pub fn aberta(&self, nome: &str) -> bool {
        self.pilha
            .iter()
            .any(|c| !c.saindo && self.defs[c.def].nome == nome)
    }

    pub fn abertas(&self) -> HashSet<String> {
        self.pilha
            .iter()
            .filter(|c| !c.saindo)
            .map(|c| self.defs[c.def].nome.clone())
            .collect()
    }

    /// Há uma interface aberta que para a simulação.
    pub fn congela(&self) -> bool {
        self.pilha
            .iter()
            .any(|c| !c.saindo && self.defs[c.def].congela)
    }

    /// Camadas na ordem de desenho (a última fica por cima).
    pub fn vistas(&self, area: (f32, f32)) -> impl Iterator<Item = Vista<'_>> {
        self.pilha.iter().map(move |c| {
            let d = c.passagem.duracao;
            let p = if d > 0.0 { c.t / d } else { 1.0 };
            Vista {
                elementos: &self.defs[c.def].elementos,
                transformacao: if !c.saindo && p >= 1.0 {
                    Transformacao::NENHUMA
                } else {
                    Transformacao::de(c.passagem.efeito, p, c.saindo, area)
                },
                clicavel: !c.saindo,
            }
        })
    }

    pub fn tomar_soltos(&mut self) -> Soltos {
        std::mem::take(&mut self.soltos)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::ui::{Contexto, Interacao, Ponteiro};
    use serde_json::json;
    use std::collections::HashMap;

    const AREA: (f32, f32) = (800.0, 450.0);

    fn botao(id: &str) -> Value {
        json!({"id": id, "tipo": "botao", "x": 10, "y": 10, "w": 100, "h": 50})
    }

    fn estado() -> Value {
        json!({"vars": {"mx": 0.0},
        "interface": [botao("fixo")],
        "interfaces": {
            "loja": {"elementos": [botao("sair")]},
            "mapa": {"elementos": [botao("voltar")], "congela": true,
                     "entrada": {"efeito": "deslizar_esq", "duracao": 1.0},
                     "saida": {"efeito": "zoom", "duracao": 0.5}},
            "hud": {"elementos": [
                {"id": "pular", "tipo": "botao", "x": 300, "w": 50, "h": 50, "entrada": "pular"},
                {"id": "joy", "tipo": "joystick", "x": 400, "w": 80, "h": 80, "vars": {"x": "mx"}}
            ], "aberta": true}
        }})
    }

    fn gerente(e: &Value) -> Gerente {
        Gerente::novo(ler(e).unwrap().nomeadas)
    }

    fn p(acao: Acao, nome: &str) -> Pedido {
        Pedido {
            acao,
            nome: nome.to_string(),
            efeito: None,
            duracao: None,
        }
    }

    /// Monta fixa + nomeadas como o player faz e devolve o ponteiro pronto para clicar.
    fn ponteiro(e: &Value, g: &Gerente) -> Ponteiro {
        let c = ler(e).unwrap();
        let fontes = HashMap::new();
        let ctx = Contexto {
            estado: e,
            fontes: &fontes,
        };
        let montar = |els: &[Elemento]| {
            crate::ui::montar(
                els,
                &ctx,
                AREA,
                &Interacao::default(),
                &HashMap::new(),
                &HashMap::new(),
            )
        };
        let mut ponteiro = Ponteiro::default();
        ponteiro.alvos = montar(&c.fixa).alvos;
        for (i, v) in g.vistas(AREA).enumerate() {
            let mut m = montar(v.elementos);
            v.transformacao
                .toque(&mut m.alvos, &mut m.areas, i + 1, AREA);
            if v.clicavel {
                ponteiro.alvos.extend(m.alvos);
            }
        }
        ponteiro
    }

    fn clicar(e: &Value, g: &Gerente) -> Option<String> {
        let mut pt = ponteiro(e, g);
        pt.apertar((30.0, 30.0));
        pt.soltar((30.0, 30.0))
            .into_iter()
            .find(|(_, t)| *t == "clicou")
            .map(|(i, _)| i)
    }

    #[test]
    fn jogo_sem_interfaces_nao_muda_nada() {
        let e = json!({"interface": [botao("fixo")]});
        let c = ler(&e).unwrap();
        assert_eq!(c.fixa, crate::ui::ler(&e).unwrap());
        assert!(c.nomeadas.is_empty());
        let g = Gerente::novo(c.nomeadas);
        assert!(g.vazio() && !g.congela() && g.abertas().is_empty());
        assert_eq!(g.vistas(AREA).count(), 0);
        assert!(ler(&json!({})).unwrap().fixa.is_empty());
    }

    #[test]
    fn indices_sao_unicos_na_cena_inteira() {
        let c = ler(&estado()).unwrap();
        fn juntar(els: &[Elemento], v: &mut Vec<usize>) {
            for e in els {
                v.push(e.indice);
                juntar(&e.filhos, v);
            }
        }
        let mut v = Vec::new();
        c.listas().for_each(|l| juntar(l, &mut v));
        let unicos: HashSet<usize> = v.iter().copied().collect();
        assert_eq!(unicos.len(), v.len());
    }

    #[test]
    fn erros_de_contrato_citam_o_caminho() {
        let erro = |i: Value| ler(&json!({"interfaces": i})).unwrap_err();
        let com = |d: Value| erro(json!({"loja": d}));
        assert!(erro(json!([])).contains("estado.interfaces"));
        assert!(erro(json!({"Loja": {"elementos": []}})).contains("estado.interfaces.Loja"));
        let longo = "a".repeat(25);
        assert!(erro(json!({longo: {"elementos": []}})).contains("1 a 24"));
        assert!(com(json!({})).contains("estado.interfaces.loja: `elementos`"));
        assert!(com(json!({"elementos": [], "abre": 1})).contains("\"abre\""));
        assert!(com(json!({"elementos": [], "aberta": 1})).contains("aberta"));
        assert!(com(json!({"elementos": [], "congela": "sim"})).contains("congela"));
        assert!(
            com(json!({"elementos": [], "entrada": {"efeito": "girar"}}))
                .contains("estado.interfaces.loja.entrada: `efeito`")
        );
        assert!(com(json!({"elementos": [], "saida": {"duracao": 6}}))
            .contains("estado.interfaces.loja.saida"));
        assert!(com(json!({"elementos": [], "saida": {"cor": 1}})).contains("\"cor\""));
        assert!(com(json!({"elementos": [{"tipo": "nada"}]}))
            .contains("estado.interfaces.loja.elementos[0]"));
        // Ids únicos entre a fixa e as nomeadas.
        let e =
            json!({"interface": [botao("x")], "interfaces": {"a": {"elementos": [botao("x")]}}});
        assert!(ler(&e).unwrap_err().contains("repetido"));
        // Limite de interfaces e de elementos (somando todas).
        let muitas: Map<String, Value> = (0..33)
            .map(|i| (format!("i{i}"), json!({"elementos": []})))
            .collect();
        assert!(erro(Value::Object(muitas)).contains("no máximo 32"));
        let painel = json!({"tipo": "painel", "w": 1, "h": 1});
        let metade = vec![painel; crate::ui::MAX_ELEMENTOS / 2 + 1];
        let e = json!({"interface": metade, "interfaces": {"a": {"elementos": metade}}});
        assert!(ler(&e).unwrap_err().contains("no máximo"));
    }

    #[test]
    fn abrir_fechar_e_trocar_geram_eventos_e_mantem_a_ordem() {
        let e = estado();
        let mut g = gerente(&e);
        assert!(g.aberta("hud") && !g.aberta("loja"));
        assert_eq!(
            g.pedir(&p(Acao::Abrir, "loja")).unwrap(),
            vec!["interface.abriu.loja"]
        );
        assert!(g.pedir(&p(Acao::Abrir, "loja")).unwrap().is_empty());
        assert_eq!(
            g.pedir(&p(Acao::Trocar, "mapa")).unwrap(),
            vec![
                "interface.fechou.hud",
                "interface.fechou.loja",
                "interface.abriu.mapa"
            ]
        );
        assert_eq!(g.abertas(), HashSet::from(["mapa".to_string()]));
        assert!(g.pedir(&p(Acao::Fechar, "loja")).unwrap().is_empty());
        assert!(g
            .pedir(&p(Acao::Abrir, "nada"))
            .unwrap_err()
            .contains("nada"));
    }

    #[test]
    fn clique_vai_para_a_de_cima_e_saindo_nao_clica() {
        let e = estado();
        let mut g = gerente(&e);
        assert_eq!(clicar(&e, &g).as_deref(), Some("fixo"));
        g.pedir(&p(Acao::Abrir, "loja")).unwrap();
        g.pedir(&p(Acao::Abrir, "mapa")).unwrap();
        g.avancar(0.25);
        g.avancar(0.25);
        g.avancar(0.25);
        g.avancar(0.25);
        assert_eq!(clicar(&e, &g).as_deref(), Some("voltar"));
        g.pedir(&p(Acao::Fechar, "mapa")).unwrap();
        // O mapa ainda está na tela (saindo), mas o clique passa para a loja.
        assert_eq!(g.vistas(AREA).count(), 3);
        assert_eq!(clicar(&e, &g).as_deref(), Some("sair"));
        g.pedir(&p(Acao::Fechar, "loja")).unwrap();
        assert_eq!(clicar(&e, &g).as_deref(), Some("fixo"));
        // Reabrir por último põe por cima.
        g.pedir(&p(Acao::Abrir, "mapa")).unwrap();
        g.pedir(&p(Acao::Abrir, "loja")).unwrap();
        g.avancar(0.25);
        assert_eq!(clicar(&e, &g).as_deref(), Some("sair"));
    }

    #[test]
    fn congela_so_enquanto_aberta_e_a_saida_dura_o_pedido() {
        let e = estado();
        let mut g = gerente(&e);
        assert!(!g.congela());
        g.pedir(&p(Acao::Abrir, "mapa")).unwrap();
        assert!(g.congela());
        g.pedir(&p(Acao::Fechar, "mapa")).unwrap();
        assert!(!g.congela());
        assert_eq!(g.vistas(AREA).count(), 2);
        g.avancar(0.25);
        g.avancar(0.25);
        assert_eq!(g.vistas(AREA).count(), 1);
        // `seco` e duração 0 somem na hora; a troca de efeito vale só naquela vez.
        g.pedir(&p(Acao::Abrir, "mapa")).unwrap();
        g.pedir(&Pedido {
            efeito: Some(Efeito::Seco),
            ..p(Acao::Fechar, "mapa")
        })
        .unwrap();
        assert_eq!(g.vistas(AREA).count(), 1);
        g.pedir(&p(Acao::Abrir, "mapa")).unwrap();
        g.pedir(&p(Acao::Fechar, "mapa")).unwrap();
        assert_eq!(g.vistas(AREA).count(), 2);
    }

    #[test]
    fn efeitos_no_comeco_no_meio_e_no_fim() {
        let t = |e, p, saindo| Transformacao::de(e, p, saindo, AREA);
        let n = Transformacao::NENHUMA;
        for saindo in [false, true] {
            for p in [0.0, 0.5, 1.0] {
                assert_eq!(t(Efeito::Seco, p, saindo), n);
            }
        }
        assert_eq!(t(Efeito::Fade, 0.0, false).alfa, 0.0);
        assert_eq!(t(Efeito::Fade, 0.5, false).alfa, 0.5);
        assert_eq!(t(Efeito::Fade, 1.0, false), n);
        assert_eq!(t(Efeito::Fade, 0.0, true), n);
        assert_eq!(t(Efeito::Fade, 1.0, true).alfa, 0.0);
        // (efeito, deslocamento no começo da entrada, deslocamento no fim da saída)
        for (e, ini, fim) in [
            (Efeito::DeslizarEsq, (800.0, 0.0), (-800.0, 0.0)),
            (Efeito::DeslizarDir, (-800.0, 0.0), (800.0, 0.0)),
            (Efeito::DeslizarCima, (0.0, 450.0), (0.0, -450.0)),
            (Efeito::DeslizarBaixo, (0.0, -450.0), (0.0, 450.0)),
        ] {
            let xy = |v: Transformacao| (v.dx, v.dy);
            assert_eq!(xy(t(e, 0.0, false)), ini);
            assert_eq!(xy(t(e, 0.5, false)), (ini.0 / 2.0, ini.1 / 2.0));
            assert_eq!(xy(t(e, 1.0, false)), (0.0, 0.0));
            assert_eq!(xy(t(e, 0.0, true)), (0.0, 0.0));
            assert_eq!(xy(t(e, 0.5, true)), (fim.0 / 2.0, fim.1 / 2.0));
            assert_eq!(xy(t(e, 1.0, true)), fim);
        }
        let z = |p, s| {
            let v = t(Efeito::Zoom, p, s);
            ((v.escala * 100.0).round(), v.alfa)
        };
        assert_eq!(z(0.0, false), (60.0, 0.0));
        assert_eq!(z(0.5, false), (80.0, 0.5));
        assert_eq!(z(1.0, false), (100.0, 1.0));
        assert_eq!(z(1.0, true), (60.0, 0.0));
    }

    #[test]
    fn transformacao_move_o_desenho_e_o_toque() {
        let t = Transformacao {
            dx: 100.0,
            dy: 0.0,
            escala: 1.0,
            alfa: 0.5,
        };
        let r = RetF {
            x: 10.0,
            y: 10.0,
            w: 20.0,
            h: 20.0,
        };
        let cor = crate::render::Cor(1, 2, 3);
        let mut c = [CmdUi::Ret(cor, 200, r), CmdUi::Recorte(Some(r))];
        t.desenho(&mut c, AREA);
        let movido = RetF { x: 110.0, ..r };
        assert_eq!(
            c,
            [CmdUi::Ret(cor, 100, movido), CmdUi::Recorte(Some(movido))]
        );
        // No meio da entrada deslizando, o botão é clicado onde está desenhado.
        let e = estado();
        let mut g = gerente(&e);
        g.pedir(&p(Acao::Abrir, "mapa")).unwrap();
        g.avancar(0.25);
        g.avancar(0.25);
        let pt = ponteiro(&e, &g);
        let voltar = pt.alvos.iter().find(|a| a.id == "voltar").unwrap();
        assert_eq!(voltar.area.x, 410.0);
    }

    #[test]
    fn fechar_solta_os_botoes_e_joysticks_da_interface() {
        let e = estado();
        let mut g = gerente(&e);
        assert_eq!(g.tomar_soltos(), Soltos::default());
        g.pedir(&p(Acao::Fechar, "hud")).unwrap();
        let s = g.tomar_soltos();
        assert_eq!(s.botoes, vec!["pular"]);
        assert_eq!(s.joysticks.len(), 1);
        assert_eq!(s.joysticks[0].x.as_deref(), Some("mx"));
    }

    #[test]
    fn a_caixa_de_dialogo_vai_para_o_topo_so_quando_ha_nomeadas() {
        let fixa = json!([{"id": "dialogo_caixa", "tipo": "painel", "w": 10, "h": 10},
                          {"id": "vida", "tipo": "painel", "w": 10, "h": 10}]);
        let c = ler(&json!({"interface": fixa})).unwrap();
        assert_eq!((c.fixa.len(), c.topo.len()), (2, 0));
        let c =
            ler(&json!({"interface": fixa, "interfaces": {"loja": {"elementos": []}}})).unwrap();
        assert_eq!((c.fixa.len(), c.topo.len()), (1, 1));
        assert_eq!(c.topo[0].id.as_deref(), Some("dialogo_caixa"));
    }
}
