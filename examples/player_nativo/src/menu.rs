//! Menus do jogo (`estado.menus`): tela de início, menu de pausa e configurações, com botões de verdade.
//! Sem SDL: a leitura, a navegação (teclado, mouse e toque), o layout e o desenho em retângulos são testáveis sozinhos.
//!
//! Contrato v1 (tudo em pixels lógicos da tela, 800x450 na base):
//! ```json
//! "menus": {
//!   "estilo": { "fundo":[0,0,0], "opacidade_fundo":0.65, "botao":[40,50,90], "texto":[255,255,255],
//!               "destaque":[255,200,60], "opacidade":0.92, "largura_botao":340, "altura_botao":52, "espaco":14,
//!               "tamanho_texto":26, "tamanho_titulo":44, "fonte":"fontes/X.ttf" },
//!   "inicio": "principal", "pausa": "pausa",
//!   "botao_pausa": { "x":0.95, "y":0.10, "raio":0.07, "opacidade":0.55 },
//!   "telas": { "principal": { "titulo":"Meu jogo", "botoes":[ {"texto":"Jogar","acao":"jogar"} ] } }
//! }
//! ```
//! Ações: `jogar` (ou `continuar`), `reiniciar` (recomeça a cena atual), `novo_jogo` (apaga o save e volta à primeira
//! cena), `carregar` (volta ao progresso salvo; sem save, começa um jogo novo), `sair`, `voltar`, `tela_cheia`, `resolucao`, `volume`, `menu:<tela>`.
//! `{valor}` no texto de `tela_cheia`, `resolucao` e `volume` vira o estado atual. `volume` troca o volume geral a cada
//! toque (100%, 75%, 50%, 25%, 0%, de novo 100%). `tela_cheia` e `resolucao` somem no celular; `volume` não.
use crate::fonte;
use crate::hud_jogo::TextoPronto;
use crate::input::{anel, disco};
use crate::render::{Cor, RetF};
use crate::texto_ttf::{Fonte, TextoTtf};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

pub const MAX_TELAS: usize = 16;
pub const MAX_BOTOES: usize = 8;
pub const MAX_TEXTO: usize = 40;
/// Folga mínima entre o texto e a borda do botão (cada lado), em pixels lógicos.
const FOLGA_TEXTO: f32 = 8.0;
/// Espaço mínimo entre o botão do menu e a borda da tela, quando a tela é mais estreita que o botão.
const MARGEM_LATERAL: f32 = 20.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Acao {
    Jogar,
    Reiniciar,
    NovoJogo,
    Carregar,
    Sair,
    Voltar,
    TelaCheia,
    Resolucao,
    Volume,
    /// Índice em `Menus::telas`.
    Abrir(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Botao {
    pub texto: String,
    pub acao: Acao,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tela {
    pub nome: String,
    pub titulo: Option<String>,
    pub botoes: Vec<Botao>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Estilo {
    pub fundo: Cor,
    pub opacidade_fundo: f32,
    pub botao: Cor,
    pub texto: Cor,
    pub destaque: Cor,
    pub opacidade: f32,
    pub largura_botao: f32,
    pub altura_botao: f32,
    pub espaco: f32,
    pub tamanho_texto: f32,
    pub tamanho_titulo: f32,
    pub fonte: Option<String>,
    /// Quanto o botão escolhido cresce (0,06 = 6%). 0 = não cresce.
    pub escala_selecionado: f32,
    /// Quanto o botão apertado encolhe (0,06 = 6%).
    pub escala_clique: f32,
    pub entrada: Entrada,
    /// Duração da animação de entrada de cada botão, em segundos.
    pub duracao_entrada: f32,
    /// Sons (nomes de `estado.sons`) ao mudar a seleção e ao ativar um botão.
    pub som_mover: Option<String>,
    pub som_clique: Option<String>,
}

/// Como a tela do menu aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entrada {
    Nenhuma,
    /// Os botões surgem um depois do outro.
    Fade,
    /// Os botões sobem de baixo, um depois do outro, enquanto surgem.
    Deslizar,
}

impl Default for Estilo {
    fn default() -> Self {
        Self {
            fundo: Cor(8, 10, 24),
            opacidade_fundo: 0.7,
            botao: Cor(36, 46, 92),
            texto: Cor(255, 255, 255),
            destaque: Cor(255, 200, 60),
            opacidade: 0.92,
            largura_botao: 340.0,
            altura_botao: 52.0,
            espaco: 14.0,
            tamanho_texto: 26.0,
            tamanho_titulo: 44.0,
            fonte: None,
            escala_selecionado: 0.0,
            escala_clique: 0.0,
            entrada: Entrada::Nenhuma,
            duracao_entrada: 0.25,
            som_mover: None,
            som_clique: None,
        }
    }
}

/// Botão redondo de pausa na tela (toque). Posição em fração da tela; `raio` em fração da ALTURA.
#[derive(Debug, Clone, PartialEq)]
pub struct BotaoPausa {
    pub x: f32,
    pub y: f32,
    pub raio: f32,
    pub opacidade: f32,
}

impl Default for BotaoPausa {
    fn default() -> Self {
        Self {
            x: 0.95,
            y: 0.10,
            raio: 0.07,
            opacidade: 0.55,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Menus {
    pub estilo: Estilo,
    pub telas: Vec<Tela>,
    pub inicio: Option<usize>,
    pub pausa: Option<usize>,
    pub botao_pausa: Option<BotaoPausa>,
    /// Menor largura da tela lógica: o menu precisa caber nela.
    largura_logica: f32,
}

fn nome_valido(n: &str) -> bool {
    !n.is_empty()
        && n.chars().count() <= 24
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn conferir_chaves(o: &Map<String, Value>, validas: &[&str], ctx: &str) -> Result<(), String> {
    for k in o.keys() {
        if !validas.contains(&k.as_str()) {
            return Err(format!(
                "{ctx}: campo desconhecido \"{k}\" (válidos: {})",
                validas.join(", ")
            ));
        }
    }
    Ok(())
}

fn numero(
    o: &Map<String, Value>,
    k: &str,
    min: f64,
    max: f64,
    padrao: f32,
    ctx: &str,
) -> Result<f32, String> {
    match o.get(k) {
        None => Ok(padrao),
        Some(v) => match v.as_f64() {
            Some(n) if n.is_finite() && (min..=max).contains(&n) => Ok(n as f32),
            _ => Err(format!("{ctx}: {k} precisa ser um número de {min} a {max}")),
        },
    }
}

fn cor(o: &Map<String, Value>, k: &str, padrao: Cor, ctx: &str) -> Result<Cor, String> {
    let Some(v) = o.get(k) else {
        return Ok(padrao);
    };
    let a: Option<Vec<u8>> = v.as_array().and_then(|a| {
        a.iter()
            .map(|n| n.as_u64().and_then(|n| u8::try_from(n).ok()))
            .collect()
    });
    match a.as_deref() {
        Some([r, g, b]) => Ok(Cor(*r, *g, *b)),
        _ => Err(format!("{ctx}: {k} precisa ser [r, g, b] com 0 a 255")),
    }
}

fn estilo_de(v: &Value) -> Result<Estilo, String> {
    let ctx = "estado.menus.estilo";
    let o = v
        .as_object()
        .ok_or(format!("{ctx} precisa ser um objeto"))?;
    conferir_chaves(
        o,
        &[
            "fundo",
            "opacidade_fundo",
            "botao",
            "texto",
            "destaque",
            "opacidade",
            "largura_botao",
            "altura_botao",
            "espaco",
            "tamanho_texto",
            "tamanho_titulo",
            "fonte",
            "escala_selecionado",
            "escala_clique",
            "entrada",
            "duracao_entrada",
            "som_mover",
            "som_clique",
        ],
        ctx,
    )?;
    let p = Estilo::default();
    let fonte = match o.get("fonte") {
        None => None,
        Some(f) => Some(
            f.as_str()
                .filter(|s| !s.is_empty())
                .ok_or(format!("{ctx}: fonte precisa ser o caminho de um arquivo"))?
                .to_string(),
        ),
    };
    Ok(Estilo {
        fundo: cor(o, "fundo", p.fundo, ctx)?,
        opacidade_fundo: numero(o, "opacidade_fundo", 0.0, 1.0, p.opacidade_fundo, ctx)?,
        botao: cor(o, "botao", p.botao, ctx)?,
        texto: cor(o, "texto", p.texto, ctx)?,
        destaque: cor(o, "destaque", p.destaque, ctx)?,
        opacidade: numero(o, "opacidade", 0.0, 1.0, p.opacidade, ctx)?,
        largura_botao: numero(o, "largura_botao", 60.0, 760.0, p.largura_botao, ctx)?,
        altura_botao: numero(o, "altura_botao", 24.0, 200.0, p.altura_botao, ctx)?,
        espaco: numero(o, "espaco", 0.0, 80.0, p.espaco, ctx)?,
        tamanho_texto: numero(o, "tamanho_texto", 8.0, 120.0, p.tamanho_texto, ctx)?,
        tamanho_titulo: numero(o, "tamanho_titulo", 8.0, 120.0, p.tamanho_titulo, ctx)?,
        fonte,
        escala_selecionado: numero(o, "escala_selecionado", 0.0, 0.3, p.escala_selecionado, ctx)?,
        escala_clique: numero(o, "escala_clique", 0.0, 0.3, p.escala_clique, ctx)?,
        entrada: match o.get("entrada").map(Value::as_str) {
            None | Some(Some("nenhuma")) => Entrada::Nenhuma,
            Some(Some("fade")) => Entrada::Fade,
            Some(Some("deslizar")) => Entrada::Deslizar,
            _ => {
                return Err(format!(
                    "{ctx}: entrada precisa ser \"nenhuma\", \"fade\" ou \"deslizar\""
                ))
            }
        },
        duracao_entrada: numero(o, "duracao_entrada", 0.05, 2.0, p.duracao_entrada, ctx)?,
        som_mover: nome_som(o, "som_mover", ctx)?,
        som_clique: nome_som(o, "som_clique", ctx)?,
    })
}

fn nome_som(o: &Map<String, Value>, k: &str, ctx: &str) -> Result<Option<String>, String> {
    match o.get(k) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| Some(s.to_string()))
            .ok_or(format!(
                "{ctx}: {k} precisa ser o nome de um som de estado.sons"
            )),
    }
}

fn botao_pausa_de(v: &Value) -> Result<Option<BotaoPausa>, String> {
    let ctx = "estado.menus.botao_pausa";
    match v {
        Value::Bool(true) => Ok(Some(BotaoPausa::default())),
        Value::Bool(false) => Ok(None),
        Value::Object(o) => {
            conferir_chaves(o, &["x", "y", "raio", "opacidade"], ctx)?;
            let p = BotaoPausa::default();
            Ok(Some(BotaoPausa {
                x: numero(o, "x", 0.0, 1.0, p.x, ctx)?,
                y: numero(o, "y", 0.0, 1.0, p.y, ctx)?,
                raio: numero(o, "raio", 0.02, 0.5, p.raio, ctx)?,
                opacidade: numero(o, "opacidade", 0.0, 1.0, p.opacidade, ctx)?,
            }))
        }
        _ => Err(format!("{ctx} precisa ser true, false ou um objeto")),
    }
}

/// Ações que só fazem sentido no computador.
fn so_de_pc(a: &Acao) -> bool {
    matches!(a, Acao::TelaCheia | Acao::Resolucao)
}

/// Lê e valida `estado.menus`. Ausente = sem menus. `altura_logica` é a menor altura da tela lógica (450 na base):
/// cada tela de menu precisa caber nela. Qualquer erro é explícito.
pub fn ler(estado: &Value, altura_logica: f32) -> Result<Option<Menus>, String> {
    let largura = crate::tela::Orientacao::Horizontal.base().0 as f32;
    ler_na_tela(estado, (largura, altura_logica))
}

/// Como `ler`, para a tela base `(largura, altura)`: botão mais largo que a tela encolhe até caber.
pub fn ler_na_tela(estado: &Value, tela: (f32, f32)) -> Result<Option<Menus>, String> {
    let (largura_logica, altura_logica) = tela;
    let Some(v) = estado.get("menus") else {
        return Ok(None);
    };
    let ctx = "estado.menus";
    let o = v
        .as_object()
        .ok_or(format!("{ctx} precisa ser um objeto"))?;
    conferir_chaves(
        o,
        &["estilo", "inicio", "pausa", "botao_pausa", "telas"],
        ctx,
    )?;
    let mut estilo = match o.get("estilo") {
        None => Estilo::default(),
        Some(e) => estilo_de(e)?,
    };
    estilo.largura_botao = estilo
        .largura_botao
        .min(largura_logica - 2.0 * MARGEM_LATERAL);
    let telas_json = o
        .get("telas")
        .and_then(Value::as_object)
        .filter(|t| !t.is_empty())
        .ok_or(format!(
            "{ctx}.telas é obrigatório (objeto com pelo menos uma tela)"
        ))?;
    if telas_json.len() > MAX_TELAS {
        return Err(format!("{ctx}.telas: no máximo {MAX_TELAS} telas"));
    }
    let nomes: Vec<&String> = telas_json.keys().collect();
    for n in &nomes {
        if !nome_valido(n) {
            return Err(format!(
                "{ctx}.telas: nome \"{n}\" inválido (1 a 24 letras, dígitos, _ ou -)"
            ));
        }
    }
    let indice = |nome: &str| nomes.iter().position(|n| n.as_str() == nome);
    let mut telas = Vec::with_capacity(nomes.len());
    for (nome, t) in telas_json {
        let c = format!("{ctx}.telas.{nome}");
        let to = t.as_object().ok_or(format!("{c} precisa ser um objeto"))?;
        conferir_chaves(to, &["titulo", "botoes"], &c)?;
        let titulo = match to.get("titulo") {
            None => None,
            Some(t) => Some(
                t.as_str()
                    .filter(|s| !s.is_empty() && s.chars().count() <= MAX_TEXTO)
                    .ok_or(format!(
                        "{c}: titulo precisa ser um texto de 1 a {MAX_TEXTO} caracteres"
                    ))?
                    .to_string(),
            ),
        };
        let lista = to
            .get("botoes")
            .and_then(Value::as_array)
            .filter(|b| !b.is_empty() && b.len() <= MAX_BOTOES)
            .ok_or(format!(
                "{c}: botoes é obrigatório (lista de 1 a {MAX_BOTOES} botões)"
            ))?;
        let mut botoes = Vec::with_capacity(lista.len());
        for (i, b) in lista.iter().enumerate() {
            let cb = format!("{c}.botoes[{i}]");
            let bo = b.as_object().ok_or(format!("{cb} precisa ser um objeto"))?;
            conferir_chaves(bo, &["texto", "acao"], &cb)?;
            let texto = bo
                .get("texto")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && s.chars().count() <= MAX_TEXTO)
                .ok_or(format!(
                    "{cb}: texto precisa ser um texto de 1 a {MAX_TEXTO} caracteres"
                ))?
                .to_string();
            let acao_txt = bo
                .get("acao")
                .and_then(Value::as_str)
                .ok_or(format!("{cb}: acao é obrigatória"))?;
            let acao = match acao_txt {
                "jogar" | "continuar" => Acao::Jogar,
                "reiniciar" => Acao::Reiniciar,
                "novo_jogo" => Acao::NovoJogo,
                "carregar" => Acao::Carregar,
                "sair" => Acao::Sair,
                "voltar" => Acao::Voltar,
                "tela_cheia" => Acao::TelaCheia,
                "resolucao" => Acao::Resolucao,
                "volume" => Acao::Volume,
                outra => match outra.strip_prefix("menu:") {
                    Some(alvo) => Acao::Abrir(
                        indice(alvo).ok_or(format!("{cb}: a tela \"{alvo}\" não existe"))?,
                    ),
                    None => {
                        return Err(format!(
                            "{cb}: acao \"{outra}\" desconhecida (jogar, continuar, reiniciar, sair, voltar, tela_cheia, resolucao, volume, menu:<tela>)"
                        ))
                    }
                },
            };
            if texto.contains("{valor}") && !(so_de_pc(&acao) || acao == Acao::Volume) {
                return Err(format!(
                    "{cb}: {{valor}} só vale em botões de tela_cheia, resolucao e volume"
                ));
            }
            botoes.push(Botao { texto, acao });
        }
        telas.push(Tela {
            nome: nome.clone(),
            titulo,
            botoes,
        });
    }
    let alvo = |k: &str| -> Result<Option<usize>, String> {
        match o.get(k) {
            None => Ok(None),
            Some(n) => {
                let n = n
                    .as_str()
                    .ok_or(format!("{ctx}.{k} precisa ser o nome de uma tela"))?;
                indice(n)
                    .map(Some)
                    .ok_or(format!("{ctx}.{k}: a tela \"{n}\" não existe"))
            }
        }
    };
    let inicio = alvo("inicio")?;
    let pausa = alvo("pausa")?;
    if let Some(i) = inicio {
        if !alcanca_saida(&telas, i) {
            return Err(format!(
                "{ctx}.inicio: a tela \"{}\" não leva a nenhum botão que comece o jogo (jogar), reinicie ou saia; o jogador ficaria preso",
                telas[i].nome
            ));
        }
    }
    let botao_pausa = match o.get("botao_pausa") {
        None => pausa.map(|_| BotaoPausa::default()),
        Some(b) => {
            let r = botao_pausa_de(b)?;
            if r.is_some() && pausa.is_none() {
                return Err(format!(
                    "{ctx}.botao_pausa só vale se `pausa` apontar uma tela"
                ));
            }
            r
        }
    };
    for t in &telas {
        let h = altura_total(t, &estilo);
        if h > altura_logica - 16.0 {
            return Err(format!(
                "{ctx}.telas.{}: o menu tem {h:.0} px de altura e a tela só tem {altura_logica:.0} (menos 16 de margem); use menos botões ou um estilo menor",
                t.nome
            ));
        }
    }
    Ok(Some(Menus {
        estilo,
        telas,
        inicio,
        pausa,
        botao_pausa,
        largura_logica,
    }))
}

/// A partir da tela `inicio`, existe um caminho (por `menu:<tela>`) até um botão que sai da tela de início?
fn alcanca_saida(telas: &[Tela], inicio: usize) -> bool {
    let mut vistas = vec![false; telas.len()];
    let mut fila = vec![inicio];
    while let Some(i) = fila.pop() {
        if std::mem::replace(&mut vistas[i], true) {
            continue;
        }
        for b in &telas[i].botoes {
            match b.acao {
                Acao::Jogar | Acao::Reiniciar | Acao::NovoJogo | Acao::Carregar | Acao::Sair => {
                    return true
                }
                Acao::Abrir(j) => fila.push(j),
                _ => {}
            }
        }
    }
    false
}

/// Altura que a tela de menu ocupa: título (se houver) e botões empilhados.
pub fn altura_total(t: &Tela, e: &Estilo) -> f32 {
    let n = t.botoes.len() as f32;
    let titulo = if t.titulo.is_some() {
        e.tamanho_titulo + 2.0 * e.espaco
    } else {
        0.0
    };
    titulo + n * e.altura_botao + (n - 1.0).max(0.0) * e.espaco
}

/// Escala da fonte de pixels que mais se aproxima de `tamanho` px (a célula tem 12 px de altura).
fn escala_pixel(tamanho: f32) -> i32 {
    ((tamanho / fonte::ALTURA_CELULA as f32).round() as i32).clamp(1, 8)
}

/// A fonte de pixels só tem ASCII; sem isto, "Configurações" apareceria com `?`.
fn sem_acentos(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'ç' => 'c',
            'Ç' => 'C',
            'ñ' => 'n',
            'Ñ' => 'N',
            outro => outro,
        })
        .collect()
}

impl Menus {
    /// No celular, tela cheia e resolução não existem: some o botão, e some também a tela que ficou só com "voltar"
    /// (e os botões que levavam a ela).
    pub fn para_plataforma(mut self, android: bool) -> Self {
        if !android {
            return self;
        }
        for t in &mut self.telas {
            t.botoes.retain(|b| !so_de_pc(&b.acao));
        }
        loop {
            let vazias: Vec<usize> = self
                .telas
                .iter()
                .enumerate()
                .filter(|(_, t)| t.botoes.iter().all(|b| b.acao == Acao::Voltar))
                .map(|(i, _)| i)
                .collect();
            let mut mudou = false;
            for t in &mut self.telas {
                let antes = t.botoes.len();
                t.botoes
                    .retain(|b| !matches!(b.acao, Acao::Abrir(i) if vazias.contains(&i)));
                mudou |= t.botoes.len() != antes;
            }
            if !mudou {
                if self.inicio.is_some_and(|i| vazias.contains(&i)) {
                    self.inicio = None;
                }
                if self.pausa.is_some_and(|i| vazias.contains(&i)) {
                    self.pausa = None;
                    self.botao_pausa = None;
                }
                break;
            }
        }
        self
    }

    /// Tamanho com que o título é desenhado: na tela vertical ele diminui (até a metade) para caber na largura.
    fn tamanho_do_titulo(&self, titulo: &str, ttf: Option<&Fonte>) -> f32 {
        let cheio = self.estilo.tamanho_titulo;
        if self.largura_logica >= crate::tela::Orientacao::Horizontal.base().0 as f32 {
            return cheio;
        }
        let max = self.largura_logica - 2.0 * FOLGA_TEXTO;
        (0..=10)
            .map(|i| cheio * (1.0 - 0.05 * i as f32))
            .find(|t| largura_texto(titulo, *t, ttf) <= max)
            .unwrap_or(cheio * 0.5)
    }

    /// Confere, com as fontes já carregadas, que a fonte do estilo existe e que cada texto cabe no botão.
    pub fn conferir(&self, fontes: &HashMap<String, Arc<Fonte>>) -> Result<(), String> {
        let e = &self.estilo;
        let fonte_ttf = match &e.fonte {
            None => None,
            Some(nome) => Some(fontes.get(nome).ok_or(format!(
                "estado.menus.estilo: a fonte \"{nome}\" não foi carregada do pacote"
            ))?),
        };
        let max_larg = e.largura_botao - 2.0 * FOLGA_TEXTO;
        let ttf = fonte_ttf.map(|f| &**f);
        for tela in &self.telas {
            if let Some(titulo) = &tela.titulo {
                let l = largura_texto(titulo, self.tamanho_do_titulo(titulo, ttf), ttf);
                if l > self.largura_logica - 2.0 * FOLGA_TEXTO {
                    return Err(format!(
                        "estado.menus.telas.{}: o título passa da largura da tela ({l:.0} px)",
                        tela.nome
                    ));
                }
            }
            for (i, b) in tela.botoes.iter().enumerate() {
                // Confere cada valor que `{valor}` pode assumir (o maior tamanho de janela aceito é 7680x4320).
                let valores: &[&str] = match b.acao {
                    Acao::TelaCheia => &["ligada", "desligada"],
                    Acao::Resolucao => &["7680x4320"],
                    Acao::Volume => &["100%"],
                    _ => &[""],
                };
                for valor in valores {
                    let texto = b.texto.replace("{valor}", valor);
                    let l = largura_texto(&texto, e.tamanho_texto, ttf);
                    if l > max_larg {
                        return Err(format!(
                            "estado.menus.telas.{}.botoes[{i}]: o texto \"{texto}\" tem {l:.0} px e o botão só deixa {max_larg:.0}; aumente largura_botao ou diminua tamanho_texto",
                            tela.nome
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Caixa (x mínimo, x máximo, topo, base) do texto TTF, em pixels do tamanho pedido.
pub(crate) fn caixa_ttf(f: &Fonte, texto: &str, px: f32) -> Option<(f32, f32, f32, f32)> {
    let g = f.posicionar(texto, px);
    let primeiro = g.first()?;
    let mut c = (
        primeiro.x,
        primeiro.x + primeiro.w as f32,
        primeiro.y,
        primeiro.y + primeiro.h as f32,
    );
    for g in &g {
        c.0 = c.0.min(g.x);
        c.1 = c.1.max(g.x + g.w as f32);
        c.2 = c.2.min(g.y);
        c.3 = c.3.max(g.y + g.h as f32);
    }
    Some(c)
}

fn largura_texto(texto: &str, tamanho: f32, ttf: Option<&Fonte>) -> f32 {
    match ttf {
        Some(f) => caixa_ttf(f, texto, tamanho).map_or(0.0, |c| c.1 - c.0),
        None => fonte::largura(&sem_acentos(texto), escala_pixel(tamanho)) as f32,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeclaMenu {
    Cima,
    Baixo,
    Confirmar,
    Voltar,
}

/// O que o laço do jogo precisa fazer depois de um comando de menu. Abrir, fechar e voltar o menu resolve sozinho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Efeito {
    Nada,
    Reiniciar,
    NovoJogo,
    Carregar,
    Sair,
    TelaCheia,
    Resolucao,
    Volume,
}

/// Valores que entram no `{valor}` dos botões de configuração.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Valores {
    pub tela_cheia: bool,
    pub resolucao: Option<(u32, u32)>,
    /// Volume geral em porcentagem (0 a 100).
    pub volume: u8,
}

impl Valores {
    fn texto(&self, a: &Acao) -> String {
        match a {
            Acao::TelaCheia => if self.tela_cheia {
                "ligada"
            } else {
                "desligada"
            }
            .to_string(),
            Acao::Resolucao => self
                .resolucao
                .map_or_else(|| "-".to_string(), |(w, h)| format!("{w}x{h}")),
            Acao::Volume => format!("{}%", self.volume),
            _ => String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Desenho {
    /// Retângulos translúcidos e texto de pixels, na ordem de desenho.
    pub textos: Vec<TextoPronto>,
    /// Texto com fonte TTF (vai depois dos retângulos).
    pub ttf: Vec<TextoTtf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origem {
    Inicio,
    Pausa,
}

struct Disposicao {
    titulo_centro: (f32, f32),
    botoes: Vec<RetF>,
}

fn disposicao(t: &Tela, e: &Estilo, area: (f32, f32)) -> Disposicao {
    let total = altura_total(t, e);
    let topo = (area.1 - total) / 2.0;
    let titulo_h = if t.titulo.is_some() {
        e.tamanho_titulo + 2.0 * e.espaco
    } else {
        0.0
    };
    let x = (area.0 - e.largura_botao) / 2.0;
    Disposicao {
        titulo_centro: (area.0 / 2.0, topo + e.tamanho_titulo / 2.0),
        botoes: (0..t.botoes.len())
            .map(|i| RetF {
                x,
                y: topo + titulo_h + i as f32 * (e.altura_botao + e.espaco),
                w: e.largura_botao,
                h: e.altura_botao,
            })
            .collect(),
    }
}

fn dentro(r: &RetF, p: (f32, f32)) -> bool {
    p.0 >= r.x && p.0 <= r.x + r.w && p.1 >= r.y && p.1 <= r.y + r.h
}

fn camada(rects: Vec<RetF>, c: Cor, alfa: f32) -> TextoPronto {
    TextoPronto {
        cor: c,
        alfa: (alfa.clamp(0.0, 1.0) * 255.0).round() as u8,
        rects,
    }
}

fn misturar(a: Cor, b: Cor, t: f32) -> Cor {
    let m = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Cor(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Estado de navegação dos menus: qual tela está aberta, o botão escolhido e o botão sob o dedo.
pub struct Controlador {
    menus: Menus,
    pilha: Vec<usize>,
    sel: usize,
    pressionado: Option<usize>,
    origem: Origem,
    /// Animação: tempo desde que a tela atual abriu, quanto cada botão está "escolhido" e "apertado" (0 a 1).
    t: f32,
    escolha: [f32; MAX_BOTOES],
    aperto: [f32; MAX_BOTOES],
    tela_anim: Option<usize>,
    sel_anim: usize,
    sons: Vec<SomMenu>,
}

/// Som que o menu pede ao jogo (o nome vem do estilo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SomMenu {
    Mover,
    Clicar,
}

impl Controlador {
    pub fn novo(menus: Menus) -> Self {
        Self {
            menus,
            pilha: Vec::new(),
            sel: 0,
            pressionado: None,
            origem: Origem::Inicio,
            t: 0.0,
            escolha: [0.0; MAX_BOTOES],
            aperto: [0.0; MAX_BOTOES],
            tela_anim: None,
            sel_anim: 0,
            sons: Vec::new(),
        }
    }

    /// Passa o tempo das animações (hover, clique, entrada) e junta os sons de "mudou a seleção".
    pub fn animar(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let atual = self.pilha.last().copied();
        if atual != self.tela_anim {
            self.tela_anim = atual;
            self.t = 0.0;
            self.escolha = [0.0; MAX_BOTOES];
            self.aperto = [0.0; MAX_BOTOES];
            self.sel_anim = self.sel;
        }
        if atual.is_none() {
            return;
        }
        self.t += dt;
        if self.sel != self.sel_anim {
            self.sel_anim = self.sel;
            self.sons.push(SomMenu::Mover);
        }
        let passo = dt / 0.12;
        for i in 0..MAX_BOTOES {
            let alvo = |ligado: bool| if ligado { 1.0 } else { 0.0 };
            let a = alvo(self.sel == i);
            self.escolha[i] += (a - self.escolha[i]).clamp(-passo, passo);
            let p = alvo(self.pressionado == Some(i));
            self.aperto[i] += (p - self.aperto[i]).clamp(-passo, passo);
        }
    }

    /// Sons pedidos desde a última chamada.
    pub fn tomar_sons(&mut self) -> Vec<SomMenu> {
        std::mem::take(&mut self.sons)
    }

    pub fn menus(&self) -> &Menus {
        &self.menus
    }

    pub fn aberto(&self) -> bool {
        !self.pilha.is_empty()
    }

    /// O menu aberto agora é o de pausa (e não o início nem outro).
    pub fn pausa_aberta(&self) -> bool {
        self.aberto() && matches!(self.origem, Origem::Pausa)
    }

    pub fn tem_pausa(&self) -> bool {
        self.menus.pausa.is_some()
    }

    fn abrir(&mut self, tela: usize, origem: Origem) {
        self.pilha.clear();
        self.pilha.push(tela);
        self.sel = 0;
        self.pressionado = None;
        self.origem = origem;
    }

    /// Abre a tela de início (se o jogo tem uma). Devolve se abriu.
    pub fn abrir_inicio(&mut self) -> bool {
        match self.menus.inicio {
            Some(t) => {
                self.abrir(t, Origem::Inicio);
                true
            }
            None => false,
        }
    }

    /// Abre o menu de pausa (se o jogo tem um). Devolve se abriu.
    pub fn abrir_pausa(&mut self) -> bool {
        match self.menus.pausa {
            Some(t) => {
                self.abrir(t, Origem::Pausa);
                true
            }
            None => false,
        }
    }

    pub fn fechar(&mut self) {
        self.pilha.clear();
        self.pressionado = None;
    }

    fn tela(&self) -> Option<&Tela> {
        self.pilha.last().map(|&i| &self.menus.telas[i])
    }

    fn voltar(&mut self) -> Efeito {
        if self.pilha.len() > 1 {
            self.pilha.pop();
            self.sel = 0;
        } else if self.origem == Origem::Pausa {
            self.fechar();
        }
        self.pressionado = None;
        Efeito::Nada
    }

    fn ativar(&mut self, i: usize) -> Efeito {
        let Some(b) = self.tela().and_then(|t| t.botoes.get(i)) else {
            return Efeito::Nada;
        };
        let acao = b.acao.clone();
        self.sons.push(SomMenu::Clicar);
        match acao {
            Acao::Jogar => {
                self.fechar();
                Efeito::Nada
            }
            Acao::Reiniciar => {
                self.fechar();
                Efeito::Reiniciar
            }
            Acao::NovoJogo => {
                self.fechar();
                Efeito::NovoJogo
            }
            Acao::Carregar => {
                self.fechar();
                Efeito::Carregar
            }
            Acao::Sair => Efeito::Sair,
            Acao::Voltar => self.voltar(),
            Acao::TelaCheia => Efeito::TelaCheia,
            Acao::Resolucao => Efeito::Resolucao,
            Acao::Volume => Efeito::Volume,
            Acao::Abrir(j) => {
                self.pilha.push(j);
                self.sel = 0;
                self.pressionado = None;
                Efeito::Nada
            }
        }
    }

    pub fn tecla(&mut self, t: TeclaMenu) -> Efeito {
        let Some(n) = self.tela().map(|t| t.botoes.len()).filter(|&n| n > 0) else {
            return Efeito::Nada;
        };
        match t {
            TeclaMenu::Cima => self.sel = (self.sel + n - 1) % n,
            TeclaMenu::Baixo => self.sel = (self.sel + 1) % n,
            TeclaMenu::Confirmar => return self.ativar(self.sel),
            TeclaMenu::Voltar => return self.voltar(),
        }
        Efeito::Nada
    }

    fn acertou(&self, p: (f32, f32), area: (f32, f32)) -> Option<usize> {
        let t = self.tela()?;
        disposicao(t, &self.menus.estilo, area)
            .botoes
            .iter()
            .position(|r| dentro(r, p))
    }

    /// Mouse passando por cima: o botão sob o ponteiro vira o escolhido.
    pub fn apontar(&mut self, p: (f32, f32), area: (f32, f32)) {
        if let Some(i) = self.acertou(p, area) {
            self.sel = i;
        }
    }

    /// Dedo ou botão do mouse desceu. Só marca; a ação acontece ao soltar sobre o mesmo botão.
    pub fn apertar(&mut self, p: (f32, f32), area: (f32, f32)) {
        self.pressionado = self.acertou(p, area);
        if let Some(i) = self.pressionado {
            self.sel = i;
        }
    }

    pub fn soltar(&mut self, p: (f32, f32), area: (f32, f32)) -> Efeito {
        let antes = self.pressionado.take();
        match (antes, self.acertou(p, area)) {
            (Some(a), Some(b)) if a == b => self.ativar(b),
            _ => Efeito::Nada,
        }
    }

    /// Desenha a tela de menu aberta. Fica vazio se não houver menu aberto.
    pub fn desenhar(
        &self,
        tela: (f64, f64),
        v: &Valores,
        fontes: &HashMap<String, Arc<Fonte>>,
    ) -> Desenho {
        let mut saida = Desenho {
            textos: Vec::new(),
            ttf: Vec::new(),
        };
        let Some(t) = self.tela() else {
            return saida;
        };
        let e = &self.menus.estilo;
        let area = (tela.0 as f32, tela.1 as f32);
        let d = disposicao(t, e, area);
        saida.textos.push(camada(
            vec![RetF {
                x: 0.0,
                y: 0.0,
                w: area.0,
                h: area.1,
            }],
            e.fundo,
            e.opacidade_fundo,
        ));
        let ttf = e.fonte.as_ref().and_then(|n| fontes.get(n).map(|f| (n, f)));
        // Animações: cada botão entra um pouco depois do anterior; o escolhido cresce e o apertado encolhe.
        let suave = |x: f32| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        let dur = e.duracao_entrada.max(0.05);
        let entrada = |atraso: f32| match e.entrada {
            Entrada::Nenhuma => 1.0,
            _ => suave((self.t - atraso) / dur),
        };
        if let Some(titulo) = &t.titulo {
            self.texto(
                &mut saida,
                titulo,
                d.titulo_centro,
                self.menus.tamanho_do_titulo(titulo, ttf.map(|(_, f)| &**f)),
                misturar(e.fundo, e.texto, entrada(0.0)),
                ttf,
            );
        }
        for (i, (b, r)) in t.botoes.iter().zip(&d.botoes).enumerate() {
            let ki = entrada(0.06 * (i as f32 + 1.0));
            let esc = 1.0 + e.escala_selecionado * suave(self.escolha[i.min(MAX_BOTOES - 1)])
                - e.escala_clique * suave(self.aperto[i.min(MAX_BOTOES - 1)]);
            let desl = if e.entrada == Entrada::Deslizar {
                (1.0 - ki) * 28.0
            } else {
                0.0
            };
            let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0 + desl);
            let r = &RetF {
                x: cx - r.w * esc / 2.0,
                y: cy - r.h * esc / 2.0,
                w: r.w * esc,
                h: r.h * esc,
            };
            let escolhido = i == self.sel;
            let mut fundo = e.botao;
            if escolhido {
                fundo = misturar(fundo, Cor(255, 255, 255), 0.16);
            }
            if self.pressionado == Some(i) {
                fundo = misturar(fundo, Cor(0, 0, 0), 0.35);
            }
            saida.textos.push(camada(vec![*r], fundo, e.opacidade * ki));
            if escolhido {
                let g = 3.0;
                saida.textos.push(camada(
                    vec![
                        RetF {
                            x: r.x,
                            y: r.y,
                            w: r.w,
                            h: g,
                        },
                        RetF {
                            x: r.x,
                            y: r.y + r.h - g,
                            w: r.w,
                            h: g,
                        },
                        RetF {
                            x: r.x,
                            y: r.y + g,
                            w: g,
                            h: r.h - 2.0 * g,
                        },
                        RetF {
                            x: r.x + r.w - g,
                            y: r.y + g,
                            w: g,
                            h: r.h - 2.0 * g,
                        },
                    ],
                    e.destaque,
                    ki,
                ));
            }
            let texto = b.texto.replace("{valor}", &v.texto(&b.acao));
            self.texto(
                &mut saida,
                &texto,
                (r.x + r.w / 2.0, r.y + r.h / 2.0),
                e.tamanho_texto * esc,
                misturar(fundo, e.texto, ki),
                ttf,
            );
        }
        saida
    }

    /// Texto centrado em `centro`: TTF se o estilo tem fonte, senão a fonte de pixels.
    fn texto(
        &self,
        saida: &mut Desenho,
        texto: &str,
        centro: (f32, f32),
        tamanho: f32,
        c: Cor,
        ttf: Option<(&String, &Arc<Fonte>)>,
    ) {
        match ttf {
            Some((nome, f)) => {
                // Horizontal: centra a caixa do texto. Vertical: centra a altura das maiúsculas ("H"), igual para
                // todos os botões (centrar a caixa do próprio texto faria "Jogar" e "Sair" ficarem em alturas diferentes).
                let Some(cx) = caixa_ttf(f, texto, tamanho) else {
                    return;
                };
                let (_, _, h_topo, h_base) =
                    caixa_ttf(f, "H", tamanho).unwrap_or((0.0, 0.0, 0.0, tamanho));
                saida.ttf.push(TextoTtf {
                    traco: None,
                    fonte: nome.clone(),
                    texto: texto.to_string(),
                    x: centro.0 - (cx.0 + cx.1) / 2.0,
                    y: centro.1 - (h_topo + h_base) / 2.0,
                    tamanho,
                    cor: c,
                });
            }
            None => {
                let esc = escala_pixel(tamanho);
                let t = sem_acentos(texto);
                let w = fonte::largura(&t, esc) as f32;
                let h = (fonte::ALTURA_CELULA * esc) as f32;
                let mut tmp = Vec::new();
                fonte::retangulos(
                    &t,
                    (centro.0 - w / 2.0).round() as i32,
                    (centro.1 - h / 2.0).round() as i32,
                    esc,
                    &mut tmp,
                );
                saida.textos.push(camada(
                    tmp.iter()
                        .map(|&(x, y, w, h)| RetF {
                            x: x as f32,
                            y: y as f32,
                            w: w as f32,
                            h: h as f32,
                        })
                        .collect(),
                    c,
                    1.0,
                ));
            }
        }
    }
}

/// O botão de pausa acertado por um ponto (frações 0..1 da tela lógica). `aspecto` = largura / altura.
pub fn acertou_pausa(b: &BotaoPausa, p: (f32, f32), aspecto: f32) -> bool {
    let dx = (p.0 - b.x) * aspecto;
    let dy = p.1 - b.y;
    // Zona de toque um pouco maior que o desenho, como nos botões de ação.
    dx.hypot(dy) <= b.raio * aspecto.min(1.0) * 1.3
}

/// Desenho do botão de pausa (disco, aro e duas barras).
pub fn desenhar_botao_pausa(b: &BotaoPausa, tela: (f64, f64), c: Cor) -> Vec<TextoPronto> {
    let (cx, cy) = (b.x * tela.0 as f32, b.y * tela.1 as f32);
    let r = b.raio * tela.0.min(tela.1) as f32;
    let barra = |dx: f32| RetF {
        x: cx + dx - r * 0.09,
        y: cy - r * 0.4,
        w: r * 0.18,
        h: r * 0.8,
    };
    vec![
        camada(disco(cx, cy, r), Cor(30, 36, 60), b.opacidade * 0.7),
        camada(anel(cx, cy, r, 3.0), c, (b.opacidade * 1.4).min(1.0)),
        camada(
            vec![barra(-r * 0.22), barra(r * 0.22)],
            c,
            (b.opacidade * 1.4).min(1.0),
        ),
    ]
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn exemplo() -> Value {
        json!({"menus": {
        "inicio": "principal",
        "pausa": "pausa",
        "telas": {
            "principal": {"titulo": "Meu jogo", "botoes": [
                {"texto": "Jogar", "acao": "jogar"},
                {"texto": "Configurações", "acao": "menu:config"},
                {"texto": "Sair", "acao": "sair"}]},
            "pausa": {"titulo": "Pausado", "botoes": [
                {"texto": "Continuar", "acao": "continuar"},
                {"texto": "Reiniciar", "acao": "reiniciar"},
                {"texto": "Configurações", "acao": "menu:config"}]},
            "config": {"titulo": "Configurações", "botoes": [
                {"texto": "Tela cheia: {valor}", "acao": "tela_cheia"},
                {"texto": "Resolução: {valor}", "acao": "resolucao"},
                {"texto": "Voltar", "acao": "voltar"}]}
        }}})
    }

    fn menus() -> Menus {
        ler(&exemplo(), 450.0).unwrap().unwrap()
    }

    fn sem_fontes() -> HashMap<String, Arc<Fonte>> {
        HashMap::new()
    }

    const AREA: (f32, f32) = (800.0, 450.0);

    fn centro(c: &Controlador, i: usize, area: (f32, f32)) -> (f32, f32) {
        let r = disposicao(c.tela().unwrap(), &c.menus.estilo, area).botoes[i];
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    #[test]
    fn sem_menus_e_none() {
        assert!(ler(&json!({}), 450.0).unwrap().is_none());
    }

    #[test]
    fn le_o_exemplo_completo() {
        let m = menus();
        assert_eq!(m.telas.len(), 3);
        let nome = |i: Option<usize>| i.map(|i| m.telas[i].nome.clone());
        assert_eq!(nome(m.inicio).as_deref(), Some("principal"));
        assert_eq!(nome(m.pausa).as_deref(), Some("pausa"));
        // Com `pausa` e sem `botao_pausa`, o botão de pausa aparece com o padrão.
        assert_eq!(m.botao_pausa, Some(BotaoPausa::default()));
        let principal = m.telas.iter().find(|t| t.nome == "principal").unwrap();
        assert!(matches!(principal.botoes[1].acao, Acao::Abrir(_)));
    }

    #[test]
    fn rejeita_dados_invalidos() {
        let com = |f: &dyn Fn(&mut Value)| {
            let mut v = exemplo();
            f(&mut v["menus"]);
            ler(&v, 450.0).unwrap_err()
        };
        assert!(com(&|m| m["campo_novo"] = json!(1)).contains("campo desconhecido"));
        assert!(com(&|m| m["telas"] = json!({})).contains("telas é obrigatório"));
        assert!(com(&|m| m["inicio"] = json!("nada")).contains("não existe"));
        assert!(
            com(&|m| m["telas"]["config"]["botoes"][2]["acao"] = json!("menu:sumiu"))
                .contains("não existe")
        );
        assert!(
            com(&|m| m["telas"]["config"]["botoes"][2]["acao"] = json!("pular"))
                .contains("desconhecida")
        );
        assert!(com(&|m| m["telas"]["config"]["botoes"][2]["texto"] = json!("")).contains("texto"));
        assert!(com(&|m| m["telas"]["config"]["botoes"] = json!([])).contains("botoes"));
        assert!(
            com(&|m| m["telas"]["config"]["botoes"][2]["cor"] = json!(1))
                .contains("campo desconhecido")
        );
        assert!(com(&|m| m["estilo"] = json!({"opacidade": 2})).contains("opacidade"));
        assert!(com(&|m| m["estilo"] = json!({"botao": [1, 2]})).contains("botao"));
        assert!(com(&|m| m["estilo"] = json!({"botao": [1, 2, 300]})).contains("botao"));
        assert!(com(&|m| m["estilo"] = json!({"largura_botao": "larga"})).contains("largura_botao"));
        assert!(com(
            &|m| m["telas"]["nome ruim"] = json!({"botoes": [{"texto":"a","acao":"sair"}]})
        )
        .contains("inválido"));
        // {valor} fora de tela_cheia e resolucao.
        assert!(
            com(&|m| m["telas"]["config"]["botoes"][2]["texto"] = json!("Voltar {valor}"))
                .contains("{valor}")
        );
        // botao_pausa sem tela de pausa.
        assert!(com(&|m| {
            m.as_object_mut().unwrap().remove("pausa");
            m["botao_pausa"] = json!({"x": 0.5});
        })
        .contains("botao_pausa"));
        assert!(com(&|m| m["botao_pausa"] = json!("sim")).contains("botao_pausa"));
        assert!(com(&|m| m["botao_pausa"] = json!({"raio": 0.9})).contains("raio"));
    }

    #[test]
    fn tela_de_inicio_precisa_ter_saida() {
        let sem_saida = json!({"menus": {"inicio": "a", "telas": {
            "a": {"botoes": [{"texto": "Config", "acao": "menu:b"}, {"texto": "Voltar", "acao": "voltar"}]},
            "b": {"botoes": [{"texto": "Tela: {valor}", "acao": "tela_cheia"}, {"texto": "Voltar", "acao": "voltar"}]}}}});
        let e = ler(&sem_saida, 450.0).unwrap_err();
        assert!(e.contains("preso"), "{e}");
        // A saída pode estar numa tela mais adiante.
        let com_saida = json!({"menus": {"inicio": "a", "telas": {
            "a": {"botoes": [{"texto": "Mais", "acao": "menu:b"}]},
            "b": {"botoes": [{"texto": "Jogar", "acao": "jogar"}]}}}});
        assert!(ler(&com_saida, 450.0).is_ok());
        // Ciclos entre telas não travam a busca.
        let ciclo = json!({"menus": {"inicio": "a", "telas": {
            "a": {"botoes": [{"texto": "B", "acao": "menu:b"}]},
            "b": {"botoes": [{"texto": "A", "acao": "menu:a"}]}}}});
        assert!(ler(&ciclo, 450.0).is_err());
    }

    #[test]
    fn botao_pausa_pode_ser_desligado() {
        let mut v = exemplo();
        v["menus"]["botao_pausa"] = json!(false);
        assert!(ler(&v, 450.0).unwrap().unwrap().botao_pausa.is_none());
        v["menus"]["botao_pausa"] = json!({"x": 0.1, "y": 0.9, "raio": 0.05, "opacidade": 0.3});
        let b = ler(&v, 450.0).unwrap().unwrap().botao_pausa.unwrap();
        assert_eq!((b.x, b.y, b.raio, b.opacidade), (0.1, 0.9, 0.05, 0.3));
    }

    #[test]
    fn rejeita_menu_alto_demais_para_a_tela() {
        let botoes: Vec<Value> = (0..8)
            .map(|i| json!({"texto": format!("b{i}"), "acao": "sair"}))
            .collect();
        let v = json!({"menus": {"telas": {"t": {"titulo": "x", "botoes": botoes}}}});
        // 8 botões de 52 + 7 espaços de 14 + título (44 + 28) = 586 px: não cabe em 450.
        let e = ler(&v, 450.0).unwrap_err();
        assert!(e.contains("altura"), "{e}");
        // Cabe com botões menores.
        let mut v2 = v.clone();
        v2["menus"]["estilo"] = json!({"altura_botao": 30, "espaco": 6, "tamanho_titulo": 30});
        assert!(ler(&v2, 450.0).is_ok());
    }

    #[test]
    fn navegacao_abre_e_volta_pelas_telas() {
        let mut c = Controlador::novo(menus());
        assert!(!c.aberto());
        assert!(c.abrir_inicio());
        assert!(c.aberto());
        assert_eq!(c.tela().unwrap().nome, "principal");
        // No início, Esc na tela raiz não fecha (o jogo ainda não começou).
        c.tecla(TeclaMenu::Voltar);
        assert!(c.aberto());
        // Baixo, Confirmar: entra em Configurações.
        c.tecla(TeclaMenu::Baixo);
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::Nada);
        assert_eq!(c.tela().unwrap().nome, "config");
        // Esc volta para a tela anterior.
        c.tecla(TeclaMenu::Voltar);
        assert_eq!(c.tela().unwrap().nome, "principal");
        // Cima do primeiro vai para o último (dá a volta): Sair.
        c.tecla(TeclaMenu::Cima);
        c.tecla(TeclaMenu::Cima);
        c.tecla(TeclaMenu::Cima);
        c.tecla(TeclaMenu::Cima);
        c.tecla(TeclaMenu::Baixo);
        assert_eq!(c.sel, 0);
        c.tecla(TeclaMenu::Cima);
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::Sair);
        // Jogar fecha tudo.
        c.abrir_inicio();
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::Nada);
        assert!(!c.aberto());
    }

    #[test]
    fn pausa_fecha_com_voltar_e_reiniciar_devolve_o_efeito() {
        let mut c = Controlador::novo(menus());
        assert!(c.abrir_pausa());
        c.tecla(TeclaMenu::Voltar);
        assert!(!c.aberto(), "Esc na raiz da pausa continua o jogo");
        c.abrir_pausa();
        c.tecla(TeclaMenu::Baixo);
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::Reiniciar);
        assert!(!c.aberto());
        // Pausa -> Configurações -> Voltar volta à pausa, e Voltar de novo fecha.
        c.abrir_pausa();
        c.tecla(TeclaMenu::Cima);
        c.tecla(TeclaMenu::Confirmar);
        assert_eq!(c.tela().unwrap().nome, "config");
        c.tecla(TeclaMenu::Voltar);
        assert_eq!(c.tela().unwrap().nome, "pausa");
        c.tecla(TeclaMenu::Voltar);
        assert!(!c.aberto());
    }

    #[test]
    fn sem_pausa_ou_inicio_nada_abre() {
        let mut v = exemplo();
        v["menus"].as_object_mut().unwrap().remove("pausa");
        v["menus"].as_object_mut().unwrap().remove("inicio");
        let mut c = Controlador::novo(ler(&v, 450.0).unwrap().unwrap());
        assert!(!c.tem_pausa());
        assert!(!c.abrir_pausa());
        assert!(!c.abrir_inicio());
        assert!(!c.aberto());
    }

    #[test]
    fn config_devolve_efeitos_sem_fechar() {
        let mut c = Controlador::novo(menus());
        c.abrir_pausa();
        c.tecla(TeclaMenu::Cima);
        c.tecla(TeclaMenu::Confirmar); // config
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::TelaCheia);
        assert!(c.aberto());
        c.tecla(TeclaMenu::Baixo);
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::Resolucao);
        assert!(c.aberto());
    }

    #[test]
    fn botao_volume_devolve_efeito_mostra_valor_e_fica_no_celular() {
        let e = json!({"menus": {"inicio": "a", "telas": {
            "a": {"botoes": [{"texto": "Jogar", "acao": "jogar"},
                             {"texto": "Volume: {valor}", "acao": "volume"},
                             {"texto": "Tela: {valor}", "acao": "tela_cheia"}]}}}});
        let m = ler(&e, 450.0).unwrap().unwrap();
        let mut c = Controlador::novo(m.clone());
        c.abrir_inicio();
        c.tecla(TeclaMenu::Baixo);
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::Volume);
        assert!(c.aberto());
        let v = Valores {
            tela_cheia: false,
            resolucao: None,
            volume: 75,
        };
        assert_eq!(v.texto(&Acao::Volume), "75%");
        // No celular some só o que é de PC.
        let cel = m.para_plataforma(true);
        let botoes = &cel.telas[0].botoes;
        assert_eq!(botoes.len(), 2);
        assert!(botoes.iter().any(|b| b.acao == Acao::Volume));
        // {valor} continua proibido em botão que não tem valor.
        let ruim = json!({"menus": {"inicio": "a", "telas": {
            "a": {"botoes": [{"texto": "Jogar {valor}", "acao": "jogar"}]}}}});
        assert!(ler(&ruim, 450.0).unwrap_err().contains("volume"));
    }

    #[test]
    fn toque_so_age_ao_soltar_no_mesmo_botao() {
        let mut c = Controlador::novo(menus());
        c.abrir_inicio();
        let jogar = centro(&c, 0, AREA);
        let sair = centro(&c, 2, AREA);
        // Apertar em Sair e soltar em Jogar: não faz nada.
        c.apertar(sair, AREA);
        assert_eq!(c.soltar(jogar, AREA), Efeito::Nada);
        assert!(c.aberto());
        // Apertar e soltar em Sair: sai.
        c.apertar(sair, AREA);
        assert_eq!(c.soltar(sair, AREA), Efeito::Sair);
        // Apertar fora de qualquer botão e soltar sobre um botão: não faz nada.
        c.apertar((5.0, 5.0), AREA);
        assert_eq!(c.soltar(jogar, AREA), Efeito::Nada);
        // Apertar e soltar em Jogar: fecha.
        c.apertar(jogar, AREA);
        assert_eq!(c.soltar(jogar, AREA), Efeito::Nada);
        assert!(!c.aberto());
    }

    #[test]
    fn mouse_por_cima_escolhe_o_botao() {
        let mut c = Controlador::novo(menus());
        c.abrir_inicio();
        c.apontar(centro(&c, 2, AREA), AREA);
        assert_eq!(c.sel, 2);
        // Fora de qualquer botão não muda a escolha.
        c.apontar((1.0, 1.0), AREA);
        assert_eq!(c.sel, 2);
    }

    #[test]
    fn disposicao_centrada_dentro_da_tela_e_sem_sobreposicao() {
        let m = menus();
        for area in [(800.0, 450.0), (1000.0, 450.0), (1050.0, 450.0)] {
            for t in &m.telas {
                let d = disposicao(t, &m.estilo, area);
                let mut ultimo_fim = f32::MIN;
                for r in &d.botoes {
                    assert!(r.x >= 0.0 && r.x + r.w <= area.0, "{}: x", t.nome);
                    assert!(r.y >= 0.0 && r.y + r.h <= area.1, "{}: y", t.nome);
                    assert!((r.x + r.w / 2.0 - area.0 / 2.0).abs() < 0.01, "centrado");
                    assert!(r.y >= ultimo_fim, "{}: botões se sobrepõem", t.nome);
                    ultimo_fim = r.y + r.h;
                }
                // Sobra igual em cima e embaixo.
                let topo = if t.titulo.is_some() {
                    d.titulo_centro.1 - m.estilo.tamanho_titulo / 2.0
                } else {
                    d.botoes[0].y
                };
                let base = area.1 - ultimo_fim;
                assert!((topo - base).abs() < 0.01, "{}: {topo} x {base}", t.nome);
            }
        }
    }

    #[test]
    fn desenho_tem_fundo_botoes_e_texto_com_valor_trocado() {
        let mut c = Controlador::novo(menus());
        c.abrir_pausa();
        c.tecla(TeclaMenu::Cima);
        c.tecla(TeclaMenu::Confirmar); // config
        let v = Valores {
            tela_cheia: true,
            resolucao: Some((1280, 720)),
            volume: 100,
        };
        let d = c.desenhar((800.0, 450.0), &v, &sem_fontes());
        assert!(d.ttf.is_empty());
        // Fundo cobrindo a tela inteira, translúcido.
        let fundo = &d.textos[0];
        assert_eq!(fundo.rects[0].w, 800.0);
        assert!(fundo.alfa > 100 && fundo.alfa < 255);
        // 3 botões + 1 moldura do escolhido + título e 3 textos de pixels.
        assert_eq!(d.textos.len(), 1 + 3 + 1 + 1 + 3);
        // O texto trocado ("ligada") tem retângulos; confere pelo tamanho da caixa do texto com {valor}.
        let ultimo = d.textos.last().unwrap();
        assert!(!ultimo.rects.is_empty());
        // A moldura de destaque é opaca e do tamanho do botão escolhido.
        let moldura = d
            .textos
            .iter()
            .find(|t| t.alfa == 255 && t.cor == Cor(255, 200, 60));
        assert!(moldura.is_some());
    }

    #[test]
    fn texto_de_pixels_fica_centrado_no_botao() {
        let mut c = Controlador::novo(menus());
        c.abrir_inicio();
        let d = c.desenhar(
            (800.0, 450.0),
            &Valores {
                tela_cheia: false,
                resolucao: None,
                volume: 100,
            },
            &sem_fontes(),
        );
        let r = disposicao(c.tela().unwrap(), &c.menus.estilo, AREA).botoes[0];
        // Último texto = "Sair", o primeiro botão tem "Jogar": procura o texto cujos retângulos estão dentro do botão 0.
        let dentro_do_botao: Vec<&TextoPronto> = d
            .textos
            .iter()
            .filter(|t| {
                t.cor == Cor(255, 255, 255)
                    && !t.rects.is_empty()
                    && t.rects.iter().all(|q| q.y >= r.y && q.y + q.h <= r.y + r.h)
            })
            .collect();
        assert_eq!(dentro_do_botao.len(), 1);
        let rs = &dentro_do_botao[0].rects;
        let (x0, x1) = rs.iter().fold((f32::MAX, f32::MIN), |(a, b), q| {
            (a.min(q.x), b.max(q.x + q.w))
        });
        let centro_texto = (x0 + x1) / 2.0;
        // A célula tem uma coluna vazia de cada lado, então o centro visível pode variar uns pixels.
        assert!((centro_texto - 400.0).abs() <= 8.0, "{centro_texto}");
    }

    #[test]
    fn acentos_viram_letras_na_fonte_de_pixels() {
        assert_eq!(sem_acentos("Configurações"), "Configuracoes");
        assert_eq!(sem_acentos("Resolução: ÁÉÍÓÚ ç"), "Resolucao: AEIOU c");
        // O desenho não usa `?` (que é o que a fonte de pixels mostraria para um acento).
        let c = Controlador::novo(menus());
        let mut d = Desenho {
            textos: vec![],
            ttf: vec![],
        };
        c.texto(
            &mut d,
            "ação",
            (100.0, 100.0),
            26.0,
            Cor(255, 255, 255),
            None,
        );
        let mut so_a = Desenho {
            textos: vec![],
            ttf: vec![],
        };
        c.texto(
            &mut so_a,
            "acao",
            (100.0, 100.0),
            26.0,
            Cor(255, 255, 255),
            None,
        );
        assert_eq!(d, so_a);
    }

    #[test]
    fn conferir_pega_texto_que_nao_cabe_e_fonte_ausente() {
        let m = menus();
        assert!(m.conferir(&sem_fontes()).is_ok());
        let mut v = exemplo();
        v["menus"]["estilo"] = json!({"largura_botao": 100});
        let e = ler(&v, 450.0)
            .unwrap()
            .unwrap()
            .conferir(&sem_fontes())
            .unwrap_err();
        assert!(e.contains("não deixa") || e.contains("só deixa"), "{e}");
        let mut v = exemplo();
        v["menus"]["estilo"] = json!({"fonte": "fontes/Falta.ttf"});
        let e = ler(&v, 450.0)
            .unwrap()
            .unwrap()
            .conferir(&sem_fontes())
            .unwrap_err();
        assert!(e.contains("Falta.ttf"), "{e}");
    }

    #[test]
    fn novo_jogo_e_carregar_devolvem_o_efeito_e_fecham_o_menu() {
        let mut v = exemplo();
        v["menus"]["telas"]["principal"]["botoes"] = json!([
            {"texto": "Continuar", "acao": "carregar"},
            {"texto": "Novo jogo", "acao": "novo_jogo"}]);
        let mut c = Controlador::novo(ler(&v, 450.0).unwrap().unwrap());
        c.abrir_inicio();
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::Carregar);
        assert!(!c.aberto());
        c.abrir_inicio();
        c.tecla(TeclaMenu::Baixo);
        assert_eq!(c.tecla(TeclaMenu::Confirmar), Efeito::NovoJogo);
        assert!(!c.aberto());
    }

    fn animado(extra: Value) -> Controlador {
        let mut v = exemplo();
        v["menus"]["estilo"] = extra;
        Controlador::novo(ler(&v, 450.0).unwrap().unwrap())
    }

    /// Fundos dos botões (retângulos largos) do desenho, com a opacidade de cada um.
    fn botoes_desenhados(c: &Controlador) -> Vec<(RetF, u8)> {
        let v = Valores {
            tela_cheia: false,
            resolucao: None,
            volume: 100,
        };
        c.desenhar((800.0, 450.0), &v, &sem_fontes())
            .textos
            .iter()
            .filter(|t| t.rects.len() == 1 && t.rects[0].w > 300.0 && t.rects[0].w < 400.0)
            .map(|t| (t.rects[0], t.alfa))
            .collect()
    }

    #[test]
    fn estilo_animado_le_e_recusa_valores_ruins() {
        let c = animado(json!({
            "escala_selecionado": 0.08, "escala_clique": 0.05, "entrada": "deslizar",
            "duracao_entrada": 0.4, "som_mover": "mover", "som_clique": "clique"}));
        let e = &c.menus().estilo;
        assert_eq!((e.escala_selecionado, e.escala_clique), (0.08, 0.05));
        assert_eq!(e.entrada, Entrada::Deslizar);
        assert_eq!(e.duracao_entrada, 0.4);
        assert_eq!(e.som_mover.as_deref(), Some("mover"));
        let padrao = Estilo::default();
        assert_eq!(padrao.entrada, Entrada::Nenhuma);
        assert_eq!(padrao.escala_selecionado, 0.0);
        for ruim in [
            json!({"escala_selecionado": 0.5}),
            json!({"escala_clique": -1}),
            json!({"entrada": "voar"}),
            json!({"entrada": 3}),
            json!({"duracao_entrada": 0}),
            json!({"som_mover": 5}),
            json!({"som_clique": ""}),
        ] {
            let mut v = exemplo();
            v["menus"]["estilo"] = ruim.clone();
            assert!(ler(&v, 450.0).is_err(), "{ruim}");
        }
    }

    #[test]
    fn botao_escolhido_cresce_aos_poucos_e_o_apertado_encolhe() {
        let mut c = animado(json!({"escala_selecionado": 0.1, "escala_clique": 0.1}));
        c.abrir_inicio();
        c.animar(0.0);
        let largura = |c: &Controlador, i: usize| botoes_desenhados(c)[i].0.w;
        assert!(
            (largura(&c, 0) - 340.0).abs() < 0.01,
            "começa do tamanho normal"
        );
        c.animar(0.06);
        let meio = largura(&c, 0);
        assert!(meio > 340.0 && meio < 374.0, "{meio}");
        c.animar(0.1);
        assert!((largura(&c, 0) - 374.0).abs() < 0.01, "chega a 10% maior");
        assert!((largura(&c, 1) - 340.0).abs() < 0.01, "os outros não mudam");
        // Apertar o primeiro encolhe de volta (cresce 10% e encolhe 10% = 1,0 de novo... menos o que já tinha).
        c.apertar((400.0, 190.0), AREA);
        c.animar(0.2);
        assert!(largura(&c, 0) < 345.0, "{}", largura(&c, 0));
    }

    #[test]
    fn entrada_em_fade_e_deslizar_escalonada() {
        for modo in ["fade", "deslizar"] {
            let mut c = animado(json!({"entrada": modo, "duracao_entrada": 0.2}));
            c.abrir_inicio();
            c.animar(0.0);
            let b = botoes_desenhados(&c);
            assert!(
                b.iter().all(|(_, a)| *a == 0),
                "{modo}: tudo invisível no instante 0"
            );
            let fim = {
                let mut d = animado(json!({"entrada": modo, "duracao_entrada": 0.2}));
                d.abrir_inicio();
                d.animar(0.0);
                for _ in 0..10 {
                    d.animar(0.05);
                }
                botoes_desenhados(&d)
            };
            assert!(
                fim.iter().all(|(_, a)| *a >= 230),
                "{modo}: tudo aparece no fim: {fim:?}"
            );
            // No meio da animação o primeiro botão aparece antes do último.
            c.animar(0.1);
            let meio = botoes_desenhados(&c);
            assert!(meio[0].1 > meio[meio.len() - 1].1, "{modo}: {meio:?}");
            if modo == "deslizar" {
                assert!(meio[0].0.y > fim[0].0.y, "ainda está mais embaixo");
            }
        }
    }

    #[test]
    fn menu_sem_animacao_desenha_como_antes() {
        let mut c = Controlador::novo(menus());
        c.abrir_inicio();
        let antes = botoes_desenhados(&c);
        c.animar(0.5);
        assert_eq!(botoes_desenhados(&c), antes);
        assert!(antes.iter().all(|(r, _)| (r.w - 340.0).abs() < 0.01));
    }

    #[test]
    fn sons_de_mover_e_clicar_so_depois_que_o_menu_esta_aberto() {
        let mut c = animado(json!({"som_mover": "m", "som_clique": "c"}));
        c.abrir_inicio();
        c.animar(0.016);
        assert!(c.tomar_sons().is_empty(), "abrir não faz barulho");
        c.tecla(TeclaMenu::Baixo);
        c.animar(0.016);
        assert_eq!(c.tomar_sons(), vec![SomMenu::Mover]);
        c.animar(0.016);
        assert!(c.tomar_sons().is_empty(), "um som por mudança");
        c.tecla(TeclaMenu::Confirmar); // Configurações: abre outra tela
        assert_eq!(c.tomar_sons(), vec![SomMenu::Clicar]);
        c.animar(0.016);
        assert!(
            c.tomar_sons().is_empty(),
            "tela nova não toca o som de mover"
        );
    }

    #[test]
    fn android_tira_tela_cheia_e_resolucao_e_o_que_ficou_vazio() {
        let m = menus().para_plataforma(true);
        // "config" ficou só com "Voltar": ninguém mais leva a ela.
        let tela = |n: &str| m.telas.iter().find(|t| t.nome == n).unwrap();
        assert!(tela("config").botoes.iter().all(|b| b.acao == Acao::Voltar));
        assert_eq!(tela("principal").botoes.len(), 2);
        assert_eq!(tela("pausa").botoes.len(), 2);
        assert!(m.inicio.is_some() && m.pausa.is_some());
        // No PC nada muda.
        assert_eq!(menus().para_plataforma(false), menus());
        // Config só com ações de PC: a tela some e os botões que levavam a ela também.
        let v = json!({"menus": {"pausa": "p", "telas": {
            "p": {"botoes": [{"texto": "Continuar", "acao": "jogar"}, {"texto": "Config", "acao": "menu:c"}]},
            "c": {"botoes": [{"texto": "Tela: {valor}", "acao": "tela_cheia"}]}}}});
        let m = ler(&v, 450.0).unwrap().unwrap().para_plataforma(true);
        let p = m.telas.iter().find(|t| t.nome == "p").unwrap();
        assert_eq!(p.botoes.len(), 1);
        assert_eq!(p.botoes[0].acao, Acao::Jogar);
        // Tudo vazio: a pausa deixa de existir.
        let v = json!({"menus": {"pausa": "c", "telas": {
            "c": {"botoes": [{"texto": "Tela: {valor}", "acao": "tela_cheia"}]}}}});
        let m = ler(&v, 450.0).unwrap().unwrap().para_plataforma(true);
        assert!(m.pausa.is_none() && m.botao_pausa.is_none());
    }

    #[test]
    fn botao_de_pausa_acerta_dentro_do_raio_e_nao_fora() {
        let b = BotaoPausa::default();
        let aspecto = 800.0 / 450.0;
        assert!(acertou_pausa(&b, (b.x, b.y), aspecto));
        // 0.05 de altura ao lado: dentro (raio 0.07 x 1,3).
        assert!(acertou_pausa(&b, (b.x, b.y + 0.05), aspecto));
        assert!(!acertou_pausa(&b, (b.x, b.y + 0.2), aspecto));
        assert!(!acertou_pausa(&b, (0.5, 0.5), aspecto));
        // O raio é em fração da altura: na horizontal, a mesma distância em pixels vale menos fração.
        assert!(!acertou_pausa(&b, (b.x - 0.1, b.y), aspecto));
        let d = desenhar_botao_pausa(&b, (800.0, 450.0), Cor(255, 255, 255));
        assert_eq!(d.len(), 3);
        assert!(d.iter().all(|t| !t.rects.is_empty()));
    }

    #[test]
    fn texto_ttf_fica_centrado_e_na_mesma_linha_em_todos_os_botoes() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/jogos/pulo-das-moedas/assets/fontes/LiberationSans-Bold.ttf"
        ))
        .unwrap();
        let fonte = Arc::new(Fonte::de_bytes(&bytes).unwrap());
        let mut fontes = HashMap::new();
        fontes.insert("f.ttf".to_string(), fonte.clone());
        let mut v = exemplo();
        v["menus"]["estilo"] = json!({"fonte": "f.ttf"});
        let m = ler(&v, 450.0).unwrap().unwrap();
        m.conferir(&fontes).unwrap();
        let mut c = Controlador::novo(m);
        c.abrir_inicio();
        let d = c.desenhar(
            (800.0, 450.0),
            &Valores {
                tela_cheia: false,
                resolucao: None,
                volume: 100,
            },
            &fontes,
        );
        let botoes = disposicao(c.tela().unwrap(), &c.menus.estilo, AREA).botoes;
        // d.ttf: título, Jogar, Configurações, Sair.
        assert_eq!(d.ttf.len(), 4);
        for (t, r) in d.ttf[1..].iter().zip(&botoes) {
            let (x0, x1, _, _) = caixa_ttf(&fonte, &t.texto, t.tamanho).unwrap();
            let centro_x = t.x + (x0 + x1) / 2.0;
            assert!((centro_x - (r.x + r.w / 2.0)).abs() < 0.01, "{}", t.texto);
            // As maiúsculas ("H") ficam centradas na altura do botão, igual para todos.
            let (_, _, topo, base) = caixa_ttf(&fonte, "H", t.tamanho).unwrap();
            let centro_y = t.y + (topo + base) / 2.0;
            assert!((centro_y - (r.y + r.h / 2.0)).abs() < 0.01, "{}", t.texto);
        }
    }

    #[test]
    fn desenho_vazio_sem_menu_aberto() {
        let c = Controlador::novo(menus());
        let d = c.desenhar(
            (800.0, 450.0),
            &Valores {
                tela_cheia: false,
                resolucao: None,
                volume: 100,
            },
            &sem_fontes(),
        );
        assert!(d.textos.is_empty() && d.ttf.is_empty());
    }

    #[test]
    fn na_tela_vertical_o_botao_encolhe_e_o_titulo_e_conferido() {
        let mut v = exemplo();
        v["menus"]["estilo"] = json!({"largura_botao": 700});
        let m = ler_na_tela(&v, (450.0, 800.0)).unwrap().unwrap();
        assert_eq!(m.estilo.largura_botao, 410.0);
        assert_eq!(
            ler(&v, 450.0).unwrap().unwrap().estilo.largura_botao,
            700.0,
            "na horizontal nada muda"
        );
        let t = v["menus"]["telas"].as_object_mut().unwrap();
        for tela in t.values_mut() {
            tela["titulo"] = json!("UM TITULO COMPRIDO DEMAIS PARA CELULAR");
        }
        let m = ler_na_tela(&v, (450.0, 800.0)).unwrap().unwrap();
        assert!(m.conferir(&sem_fontes()).unwrap_err().contains("título"));
        // Um título médio só diminui.
        let t = m.tamanho_do_titulo("Pulo das Moedas Dois", None);
        assert!(t < m.estilo.tamanho_titulo && t >= m.estilo.tamanho_titulo * 0.5);
        assert!(largura_texto("Pulo das Moedas Dois", t, None) <= 450.0);
    }
}
