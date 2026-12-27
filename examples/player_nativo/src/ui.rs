//! Interface do jogo (`estado.interface`): painéis, textos e barras em árvore, com estilo (cor, gradiente, borda, cantos
//! arredondados, sombra, opacidade) e recorte dos filhos. Sem SDL: a leitura, o layout e a lista de comandos de
//! desenho são testáveis sozinhos.
//!
//! ```json
//! "interface": [
//!   {"id": "loja", "tipo": "painel", "ancora": "centro", "x": 0, "y": 0, "w": 420, "h": 260,
//!    "estilo": {"cor": [40,52,110], "cor2": [18,24,60], "gradiente": "vertical", "raio": 14,
//!               "borda": {"largura": 2, "cor": [255,214,64]},
//!               "sombra": {"x": 0, "y": 6, "cor": [0,0,0], "alfa": 0.5}},
//!    "recorta": true,
//!    "filhos": [
//!      {"tipo": "texto", "texto": "Loja  (moedas: {pontos})", "ancora": "topo", "y": 12,
//!       "fonte": "fontes/X.ttf", "tamanho": 26, "cor": [255,255,255]},
//!      {"tipo": "barra", "valor": "vida", "max": 100, "ancora": "base", "y": -14, "w": 360, "h": 16,
//!       "estilo": {"cor": [20,20,30], "raio": 8}, "preenchimento": {"cor": [255,90,90], "cor2": [200,30,30]}}
//!    ]}
//! ]
//! ```
//! - Posição: `ancora` (`topo_esq` padrão, `topo`, `topo_dir`, `esq`, `centro`, `dir`, `base_esq`, `base`,
//!   `base_dir`) liga o mesmo ponto do elemento ao ponto do PAI (a tela, para elementos da raiz); `x` e `y` são o
//!   deslocamento em pixels a partir dali. `w` e `h` em pixels; painel e barra precisam deles, texto abraça o conteúdo
//!   (largura e altura da linha) se faltarem.
//! - `visivel` (padrão true), `se` (condições de `estado.vars`, como no HUD) e `opacidade` (0 a 1, vale também para
//!   os filhos) controlam o que aparece. `recorta: true` corta tudo o que os filhos desenharem fora da caixa.
//! - `estilo` (painel, barra): `cor`, `cor2` (gradiente de `cor` até `cor2`, `gradiente` vertical ou horizontal),
//!   `raio` (cantos, até 256), `borda` (`largura`, `cor`) e `sombra` (`x`, `y`, `cor`, `alfa`).
//! - `texto`: `{variavel}` vira o valor de `estado.vars`; `fonte` (TTF em `assets/`) com `tamanho`, ou a fonte de
//!   pixels com `escala` (1 a 8); `alinhar` (`esq`, `centro`, `dir`) dentro da caixa (vale quando há `w`); `cor`.
//! - `barra`: `valor` (variável ou número), `max` (variável ou número), `direcao` do enchimento (`direita` padrão,
//!   `esquerda`, `cima`, `baixo`) e `preenchimento` (mesmas chaves de `estilo`; sem `raio` usa o do estilo).
//! - Limites: 1024 elementos (somando as interfaces nomeadas de `interfaces`) e 6 níveis de filhos.
use crate::forma::{self, Direcao, Gradiente};
use crate::hud_jogo::{self, Parte};
use crate::regras::{self, Condicao};
use crate::render::{Cor, RetF};
use crate::texto_ttf::{Fonte, TextoTtf};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const MAX_ELEMENTOS: usize = 1024;
pub const MAX_NIVEIS: usize = 6;

#[derive(Debug, Clone, PartialEq)]
pub struct Sombra {
    pub x: f32,
    pub y: f32,
    pub cor: Cor,
    pub alfa: f32,
    /// Quantos pixels a borda leva a desaparecer (0 = borda dura).
    pub suave: f32,
}

/// Imagem PNG de fundo (de `assets/`). Com `fatias` [esq, topo, dir, base] (pixels da imagem) vira 9-slice: os cantos
/// não esticam, só o meio e as bordas; é assim que um botão pequeno serve para qualquer tamanho.
#[derive(Debug, Clone, PartialEq)]
pub struct ImagemUi {
    pub arquivo: String,
    pub fatias: Option<[f32; 4]>,
    /// Cor que multiplica a imagem (branco = igual): uma imagem branca fica exatamente desta cor.
    pub cor: Cor,
    pub alfa: f32,
    /// Tamanho do maior canto na tela, em pixels lógicos (`None` = o da imagem, 1:1).
    pub canto: Option<f32>,
    /// Só a silhueta, toda de `cor` (sombra de uma imagem). Não vem do JSON.
    pub silhueta: bool,
}

impl ImagemUi {
    /// Quanto os cantos do 9-slice crescem ou encolhem na tela.
    pub fn escala_do_canto(&self) -> f32 {
        let maior = self
            .fatias
            .map_or(0.0, |f| f.into_iter().fold(0.0, f32::max));
        match self.canto {
            Some(c) if maior > 0.0 => c / maior,
            _ => 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Estilo {
    pub imagem: Option<ImagemUi>,
    pub cor: Option<Cor>,
    pub cor2: Option<Cor>,
    pub direcao: Option<Direcao>,
    pub raio: Option<f32>,
    pub borda: Option<(f32, Cor)>,
    pub sombra: Option<Sombra>,
    /// Opacidade só do preenchimento (0 a 1): a borda, o texto e os filhos seguem inteiros (efeito vidro).
    pub alfa: Option<f32>,
    /// Imagem com `ligado: false`: não se desenha, mas é carregada para poder ligar em jogo.
    pub guardada: Option<String>,
    /// Contorno que segue a forma (num `texto`, as letras).
    pub contorno: Option<crate::contorno::Contorno>,
    pub brilho: Option<crate::brilho::Brilho>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alinhar {
    Esq,
    Centro,
    Dir,
}

/// Como um texto ocupa a caixa dele.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoTexto {
    /// A caixa abraça o texto (ou o texto passa da caixa, se ela tem tamanho).
    #[default]
    Auto,
    /// Uma linha só; o que não cabe em `w` termina em reticências.
    Uma,
    /// Desce para a linha de baixo ao chegar em `w`. Sem `h`, a caixa cresce com as linhas.
    Quebrar,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextoUi {
    pub modo: ModoTexto,
    /// 1000 aparece como 1K (só no desenho).
    pub abreviar: bool,
    partes: Vec<Parte>,
    pub fonte: Option<String>,
    pub tamanho: f32,
    pub escala: i32,
    pub cor: Cor,
    pub alinhar: Alinhar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enche {
    Direita,
    Esquerda,
    Cima,
    Baixo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Numero {
    Fixo(f64),
    Var(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarraUi {
    pub valor: Numero,
    pub max: Numero,
    pub enche: Enche,
    pub preenchimento: Estilo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tipo {
    Painel,
    Texto(TextoUi),
    Barra(BarraUi),
    /// Interruptor ligado/desligado por uma variável booleana (a regra `alternar` muda a variável).
    Alternar(AlternarUi),
    /// Controle deslizante que escreve numa variável numérica enquanto se arrasta.
    Slider(SliderUi),
    /// Analógico de toque/mouse: arrastar dentro da caixa move o botão e gera um eixo (x, y).
    Joystick(JoystickUi),
}

/// A peça que se mexe num joystick, deslizante ou interruptor.
#[derive(Debug, Clone, PartialEq)]
pub struct BolaUi {
    /// Imagem no lugar do círculo desenhado (`bola`).
    pub imagem: Option<ImagemUi>,
    /// Vezes o tamanho normal (`bola_tamanho`, padrão 1).
    pub tamanho: f32,
}

impl BolaUi {
    fn ler(m: &serde_json::Map<String, Value>, onde: &str) -> Result<Self, String> {
        Ok(BolaUi {
            imagem: m
                .get("bola")
                .map(|b| imagem_de(b, &format!("{onde}.bola")))
                .transpose()?,
            tamanho: match m.get("bola_tamanho") {
                None => 1.0,
                Some(v) => num(v, onde, "bola_tamanho", 0.2, 3.0)?,
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct JoystickUi {
    pub cor_botao: Cor,
    pub bola: BolaUi,
    pub config: JoyConfig,
}

/// Variáveis que um joystick escreve (todas opcionais) e se ele também move o personagem.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JoyVars {
    pub x: Option<String>,
    pub y: Option<String>,
    pub ativo: Option<String>,
    pub angulo: Option<String>,
    pub forca: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JoyConfig {
    pub vars: JoyVars,
    /// Soma no movimento do personagem (padrão: sim, salvo se o joystick tiver `vars`).
    pub mover: bool,
    /// Fração do raio abaixo da qual vale como parado.
    pub zona: f32,
}

impl JoyVars {
    pub fn vazio(&self) -> bool {
        self.x.is_none()
            && self.y.is_none()
            && self.ativo.is_none()
            && self.angulo.is_none()
            && self.forca.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlternarUi {
    pub variavel: String,
    pub ligado: Estilo,
    pub cor_botao: Cor,
    pub bola: BolaUi,
    /// Segundos para deslizar entre desligado e ligado (0 = na hora).
    pub duracao: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SliderUi {
    pub variavel: String,
    pub min: f64,
    pub max: f64,
    pub passo: f64,
    pub preenchimento: Estilo,
    pub cor_botao: Cor,
    pub bola: BolaUi,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Elemento {
    pub id: Option<String>,
    pub tipo: Tipo,
    pub x: f32,
    pub y: f32,
    pub ancora: (f32, f32),
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub visivel: bool,
    se: Vec<Condicao>,
    pub opacidade: f32,
    pub recorta: bool,
    pub estilo: Estilo,
    pub filhos: Vec<Elemento>,
    /// Posição do elemento na árvore (ordem de leitura), usada para ligar o mouse ao elemento.
    pub indice: usize,
    /// Reage ao mouse e ao toque (eventos `entrou`, `saiu` e `clicou`).
    pub clicavel: bool,
    pub hover: Option<Variante>,
    pub pressionado: Option<Variante>,
    /// Altura do conteúdo, se o elemento rola (mouse, roda e arrastar): os filhos andam dentro da caixa, cortados por ela.
    pub conteudo: Option<f32>,
    /// `conteudo: "auto"`: a altura do conteúdo vem da soma dos filhos (precisa de `layout: "coluna"`).
    pub conteudo_auto: bool,
    /// Layout automático dos filhos (`layout: "coluna"` ou `"linha"`).
    pub layout: Option<Layout>,
    /// Controle de jogo: enquanto apertado vale como `esquerda`, `direita`, `cima`, `baixo`, `acao` ou um nome livre
    /// (vira a variável `botao_<nome>`).
    pub entrada: Option<String>,
    /// Controle que some quando o jogador usa teclado/mouse (os do dev ficam por padrão; só os padrão do motor somem).
    pub some_com_teclado: bool,
    /// `so_em`: aparece só no `celular` (`Some(true)`) ou só no `pc` (`Some(false)`).
    pub so_em: Option<bool>,
    /// Segurar, repetir, esperar e atrasar o toque.
    pub toque: Option<Toque>,
}

/// Tempos de um elemento clicável, em segundos (0 = não usa).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Toque {
    /// Apertado este tempo, sai o evento `segurou` (e ao soltar não há `clicou`).
    pub segurar: f32,
    /// `clicou` sai ao apertar e de novo a cada intervalo, enquanto estiver apertado.
    pub repetir: f32,
    /// Depois de valer, fica este tempo sem responder.
    pub espera: f32,
    /// O evento sai este tempo depois do toque.
    pub atraso: f32,
    /// Variável que vai de 0 a 1 enquanto segura; com `espera`, de 0 a 1 até poder outra vez.
    pub progresso: Option<String>,
}

/// Filhos em fila: `coluna` (de cima para baixo) ou `linha` (da esquerda para a direita), com `espaco` entre eles e
/// `margem` nas pontas. No eixo da fila a posição é automática (`x`/`y` e âncora desse eixo não valem); no outro eixo
/// a âncora e o `x`/`y` valem como sempre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub coluna: bool,
    pub espaco: f32,
    pub margem: f32,
}

/// Mudanças de aparência enquanto o mouse está em cima (`hover`) ou apertando (`pressionado`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Variante {
    pub estilo: Estilo,
    pub opacidade: Option<f32>,
}

/// Um comando de desenho, na ordem em que deve ser executado.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Retângulo com cor e opacidade (0 a 255).
    Ret(Cor, u8, RetF),
    /// Texto com fonte TTF.
    Texto(TextoTtf, u8),
    /// Liga (`Some`) ou desliga (`None`) o recorte: nada é desenhado fora do retângulo.
    Recorte(Option<RetF>),
    /// Imagem (opacidade 0 a 255, destino); com `fatias`, é 9-slice.
    Imagem(ImagemUi, u8, RetF),
    /// Contorno de uma imagem ou, sem ela, de um retângulo com cantos deste raio; opacidade e a forma.
    Contorno(crate::contorno::Contorno, Option<ImagemUi>, f32, u8, RetF),
}

const CHAVES: &[&str] = &[
    "id",
    "vars",
    "mover",
    "zona_morta",
    "bola",
    "bola_tamanho",
    "tipo",
    "arquivo",
    "fatias",
    "canto",
    "x",
    "y",
    "ancora",
    "w",
    "h",
    "visivel",
    "se",
    "opacidade",
    "recorta",
    "estilo",
    "filhos",
    "entrada",
    "some_com_teclado",
    "so_em",
    "segurar",
    "repetir",
    "espera",
    "atraso",
    "progresso",
    "duracao",
    "forma",
    "cor_texto",
    "variavel",
    "min",
    "passo",
    "ligado",
    "cor_botao",
    "rolagem",
    "conteudo",
    "layout",
    "espaco",
    "margem",
    "clicavel",
    "hover",
    "pressionado",
    "texto",
    "fonte",
    "tamanho",
    "escala",
    "cor",
    "alinhar",
    "modo",
    "abreviar",
    "valor",
    "max",
    "direcao",
    "preenchimento",
];

fn num(v: &Value, onde: &str, k: &str, min: f64, max: f64) -> Result<f32, String> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= min && *n <= max)
        .map(|n| n as f32)
        .ok_or_else(|| format!("{onde}: `{k}` precisa ser um número de {min} a {max}"))
}

fn cor_de(v: &Value, onde: &str, k: &str) -> Result<Cor, String> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{onde}: `{k}` é [r, g, b]"))?;
    let c = |i: usize| {
        a[i].as_u64()
            .filter(|n| *n <= 255)
            .map(|n| n as u8)
            .ok_or_else(|| format!("{onde}: `{k}` usa inteiros de 0 a 255"))
    };
    Ok(Cor(c(0)?, c(1)?, c(2)?))
}

/// `{"arquivo": "ui/botao.png", "fatias": [8, 8, 8, 8]}` (`fatias` também aceita um número só para os 4 lados).
fn imagem_de(v: &Value, onde: &str) -> Result<ImagemUi, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto (arquivo, fatias)"))?;
    for k in m.keys() {
        if !["arquivo", "fatias", "cor", "alfa", "canto", "ligado"].contains(&k.as_str()) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let arquivo = m
        .get("arquivo")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{onde}: falta `arquivo` (ex.: \"ui/botao.png\")"))?;
    runtime_core::sprite::validar_caminho(arquivo).map_err(|e| format!("{onde}: arquivo: {e}"))?;
    if !arquivo.to_ascii_lowercase().ends_with(".png") {
        return Err(format!("{onde}: `arquivo` precisa ser um .png"));
    }
    let fatias = match m.get("fatias") {
        None => None,
        Some(Value::Array(a)) if a.len() == 4 => {
            let mut f = [0.0f32; 4];
            for (i, x) in a.iter().enumerate() {
                f[i] = num(x, onde, "fatias", 0.0, 2048.0)?;
            }
            Some(f)
        }
        Some(x) if x.is_number() => Some([num(x, onde, "fatias", 0.0, 2048.0)?; 4]),
        Some(_) => {
            return Err(format!(
                "{onde}: `fatias` é [esquerda, topo, direita, base] ou um número só"
            ))
        }
    };
    let opcional = |k: &str, max: f64| m.get(k).map(|v| num(v, onde, k, 0.0, max)).transpose();
    Ok(ImagemUi {
        arquivo: arquivo.to_string(),
        fatias,
        cor: m
            .get("cor")
            .map(|c| cor_de(c, onde, "cor"))
            .transpose()?
            .unwrap_or(Cor(255, 255, 255)),
        alfa: opcional("alfa", 1.0)?.unwrap_or(1.0),
        canto: opcional("canto", 1024.0)?,
        silhueta: false,
    })
}

/// Arquivos de imagem usados pela interface (para o pacote carregar). Sem repetição, em ordem.
pub fn imagens_usadas(elementos: &[Elemento]) -> Vec<String> {
    fn rec(els: &[Elemento], v: &mut Vec<String>) {
        for e in els {
            let estilos = [Some(&e.estilo)]
                .into_iter()
                .chain([e.hover.as_ref(), e.pressionado.as_ref()].map(|x| x.map(|v| &v.estilo)));
            let (bola, parte) = match &e.tipo {
                Tipo::Joystick(j) => (j.bola.imagem.as_ref(), None),
                Tipo::Alternar(a) => (a.bola.imagem.as_ref(), Some(&a.ligado)),
                Tipo::Slider(s) => (s.bola.imagem.as_ref(), Some(&s.preenchimento)),
                Tipo::Barra(b) => (None, Some(&b.preenchimento)),
                _ => (None, None),
            };
            for x in estilos.chain([parte]).flatten() {
                for i in x.imagem.iter().map(|i| &i.arquivo).chain(&x.guardada) {
                    if !v.contains(i) {
                        v.push(i.clone());
                    }
                }
            }
            if let Some(i) = bola.filter(|i| !v.contains(&i.arquivo)) {
                v.push(i.arquivo.clone());
            }
            rec(&e.filhos, v);
        }
    }
    let mut v = Vec::new();
    rec(elementos, &mut v);
    v
}

/// Divide o destino em até 9 pedaços (origem em pixels da imagem, destino em pixels lógicos). Margens maiores que o
/// destino encolhem juntas, para os cantos nunca se sobreporem.
pub fn fatiar(
    destino: RetF,
    tam: (u32, u32),
    fatias: [f32; 4],
) -> Vec<((i32, i32, u32, u32), RetF)> {
    fatiar_em(destino, tam, fatias, 1.0)
}

/// Como `fatiar`, com os cantos ampliados ou reduzidos por `escala` na tela.
pub fn fatiar_em(
    destino: RetF,
    tam: (u32, u32),
    fatias: [f32; 4],
    escala: f32,
) -> Vec<((i32, i32, u32, u32), RetF)> {
    let (iw, ih) = (tam.0 as f32, tam.1 as f32);
    let [mut l, mut t, mut r, mut b] = fatias.map(|f| f.max(0.0));
    if l + r > iw {
        let k = iw / (l + r);
        l *= k;
        r *= k;
    }
    if t + b > ih {
        let k = ih / (t + b);
        t *= k;
        b *= k;
    }
    // Margens na tela: proporção 1:1 com a imagem (ou a pedida), mas nunca passam do destino.
    let (mut dl, mut dr, mut dt, mut db) = (l * escala, r * escala, t * escala, b * escala);
    if dl + dr > destino.w {
        let k = destino.w / (dl + dr).max(0.0001);
        dl *= k;
        dr *= k;
    }
    if dt + db > destino.h {
        let k = destino.h / (dt + db).max(0.0001);
        dt *= k;
        db *= k;
    }
    let cx = [0.0, l, iw - r, iw];
    let cy = [0.0, t, ih - b, ih];
    let dx = [
        destino.x,
        destino.x + dl,
        destino.x + destino.w - dr,
        destino.x + destino.w,
    ];
    let dy = [
        destino.y,
        destino.y + dt,
        destino.y + destino.h - db,
        destino.y + destino.h,
    ];
    let mut v = Vec::with_capacity(9);
    for j in 0..3 {
        for i in 0..3 {
            let (sw, sh) = (cx[i + 1] - cx[i], cy[j + 1] - cy[j]);
            let (w, h) = (dx[i + 1] - dx[i], dy[j + 1] - dy[j]);
            if sw < 0.5 || sh < 0.5 || w <= 0.0 || h <= 0.0 {
                continue;
            }
            v.push((
                (
                    cx[i].round() as i32,
                    cy[j].round() as i32,
                    sw.round().max(1.0) as u32,
                    sh.round().max(1.0) as u32,
                ),
                RetF {
                    x: dx[i],
                    y: dy[j],
                    w,
                    h,
                },
            ));
        }
    }
    v
}

fn estilo_de(v: &Value, onde: &str) -> Result<Estilo, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    for k in m.keys() {
        if ![
            "cor",
            "cor2",
            "gradiente",
            "raio",
            "borda",
            "sombra",
            "contorno",
            "brilho",
            "imagem",
            "alfa",
        ]
        .contains(&k.as_str())
        {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    // `ligado: false` guarda a parte na cena sem a desenhar.
    let ligada = |k: &str| -> Result<bool, String> {
        match m.get(k).and_then(|p| p.get("ligado")) {
            None => Ok(true),
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("{onde}.{k}: `ligado` é true ou false")),
        }
    };
    let mut e = Estilo::default();
    if let Some(i) = m.get("imagem") {
        e.imagem = Some(imagem_de(i, &format!("{onde}.imagem"))?);
    }
    if let Some(c) = m.get("cor") {
        e.cor = Some(cor_de(c, onde, "cor")?);
    }
    if let Some(c) = m.get("cor2") {
        if e.cor.is_none() {
            return Err(format!(
                "{onde}: `cor2` precisa de `cor` (o gradiente vai de uma à outra)"
            ));
        }
        e.cor2 = Some(cor_de(c, onde, "cor2")?);
    }
    e.direcao = match m.get("gradiente").map(Value::as_str) {
        None => None,
        Some(Some("vertical")) => Some(Direcao::Vertical),
        Some(Some("horizontal")) => Some(Direcao::Horizontal),
        _ => {
            return Err(format!(
                "{onde}: `gradiente` é \"vertical\" ou \"horizontal\""
            ))
        }
    };
    if let Some(r) = m.get("raio") {
        e.raio = Some(num(r, onde, "raio", 0.0, f64::from(forma::RAIO_MAX))?);
    }
    if let Some(a) = m.get("alfa") {
        e.alfa = Some(num(a, onde, "alfa", 0.0, 1.0)?);
    }
    if let Some(b) = m.get("borda") {
        let bm = b
            .as_object()
            .ok_or_else(|| format!("{onde}.borda: precisa ser um objeto (largura, cor)"))?;
        for k in bm.keys() {
            if k != "largura" && k != "cor" && k != "ligado" {
                return Err(format!("{onde}.borda: chave desconhecida \"{k}\""));
            }
        }
        let l = num(
            bm.get("largura").unwrap_or(&Value::from(1)),
            &format!("{onde}.borda"),
            "largura",
            1.0,
            32.0,
        )?;
        let c = bm
            .get("cor")
            .map(|c| cor_de(c, &format!("{onde}.borda"), "cor"))
            .transpose()?
            .unwrap_or(Cor(255, 255, 255));
        e.borda = Some((l, c));
    }
    if let Some(s) = m.get("sombra") {
        let sm = s
            .as_object()
            .ok_or_else(|| format!("{onde}.sombra: precisa ser um objeto"))?;
        let o = format!("{onde}.sombra");
        for k in sm.keys() {
            if !["x", "y", "cor", "alfa", "suave", "ligado"].contains(&k.as_str()) {
                return Err(format!("{o}: chave desconhecida \"{k}\""));
            }
        }
        let get = |k: &str, min: f64, max: f64, pad: f64| -> Result<f32, String> {
            sm.get(k)
                .map_or(Ok(pad as f32), |v| num(v, &o, k, min, max))
        };
        e.sombra = Some(Sombra {
            x: get("x", -200.0, 200.0, 0.0)?,
            y: get("y", -200.0, 200.0, 4.0)?,
            alfa: get("alfa", 0.0, 1.0, 0.5)?,
            suave: get("suave", 0.0, 64.0, 0.0)?,
            cor: sm
                .get("cor")
                .map(|c| cor_de(c, &o, "cor"))
                .transpose()?
                .unwrap_or(Cor(0, 0, 0)),
        });
    }
    if let Some(b) = m.get("brilho") {
        e.brilho = Some(crate::brilho::ler(b, &format!("{onde}.brilho"), false)?)
            .filter(crate::brilho::Brilho::aparece);
    }
    if let Some(c) = m.get("contorno") {
        e.contorno = Some(crate::contorno::ler(c, &format!("{onde}.contorno"))?)
            .filter(|c| c.ligado && c.grossura >= 0.25);
    }
    if !ligada("imagem")? {
        e.guardada = e.imagem.take().map(|i| i.arquivo);
    }
    if !ligada("borda")? {
        e.borda = None;
    }
    if !ligada("sombra")? {
        e.sombra = None;
    }
    Ok(e)
}

fn ancora_de(v: Option<&Value>, onde: &str) -> Result<(f32, f32), String> {
    let Some(v) = v else { return Ok((0.0, 0.0)) };
    Ok(match v.as_str() {
        Some("topo_esq") => (0.0, 0.0),
        Some("topo") => (0.5, 0.0),
        Some("topo_dir") => (1.0, 0.0),
        Some("esq") => (0.0, 0.5),
        Some("centro") => (0.5, 0.5),
        Some("dir") => (1.0, 0.5),
        Some("base_esq") => (0.0, 1.0),
        Some("base") => (0.5, 1.0),
        Some("base_dir") => (1.0, 1.0),
        _ => {
            return Err(format!(
                "{onde}: `ancora` é topo_esq, topo, topo_dir, esq, centro, dir, base_esq, base ou base_dir"
            ))
        }
    })
}

fn numero_ou_var(v: Option<&Value>, onde: &str, k: &str, vars: &Value) -> Result<Numero, String> {
    match v {
        Some(Value::String(n)) => match vars.get(n) {
            Some(Value::Number(_)) => Ok(Numero::Var(n.clone())),
            Some(_) => Err(format!(
                "{onde}: variável \"{n}\" de `{k}` precisa ser numérica"
            )),
            None => Err(format!(
                "{onde}: variável \"{n}\" de `{k}` não existe em estado.vars"
            )),
        },
        Some(x) => num(x, onde, k, -1.0e12, 1.0e12).map(|n| Numero::Fixo(f64::from(n))),
        None => Err(format!(
            "{onde}: `{k}` é obrigatório (número ou nome de variável)"
        )),
    }
}

/// Troca `{chave}` pelo valor de cada chave do item (texto cru, número sem `.0` à toa).
fn substituir(v: &Value, item: &serde_json::Map<String, Value>) -> Value {
    match v {
        Value::String(t) => {
            let mut r = t.clone();
            for (k, x) in item {
                let txt = match x {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => match n.as_f64() {
                        Some(f) if f.fract() == 0.0 && f.abs() < 1.0e15 => format!("{}", f as i64),
                        _ => n.to_string(),
                    },
                    Value::Bool(b) => b.to_string(),
                    _ => continue,
                };
                r = r.replace(&format!("{{{k}}}"), &txt);
            }
            Value::String(r)
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| substituir(x, item)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), substituir(x, item)))
                .collect(),
        ),
        outro => outro.clone(),
    }
}

/// `{"tipo":"lista"}` é um atalho: vira um painel que rola, com um filho por item de `itens`, copiado de `modelo`
/// (`{chave}` do item entra nos textos e ids), em `colunas` colunas.
fn expandir_lista(v: &Value, onde: &str) -> Result<Value, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    let proprias = [
        "itens", "modelo", "colunas", "item_w", "item_h", "espaco", "margem",
    ];
    let itens = m
        .get("itens")
        .and_then(Value::as_array)
        .filter(|l| l.len() <= 64)
        .ok_or_else(|| format!("{onde}: lista precisa de `itens` (até 64 objetos)"))?;
    let modelo = m
        .get("modelo")
        .filter(|x| x.is_object())
        .ok_or_else(|| format!("{onde}: lista precisa de `modelo` (um elemento)"))?;
    let n = |k: &str, min: f64, max: f64, pad: Option<f64>| -> Result<f64, String> {
        match (m.get(k), pad) {
            (Some(x), _) => num(x, onde, k, min, max).map(f64::from),
            (None, Some(p)) => Ok(p),
            (None, None) => Err(format!("{onde}: lista precisa de `{k}`")),
        }
    };
    let colunas = n("colunas", 1.0, 8.0, Some(1.0))?.floor() as usize;
    let (iw, ih) = (
        n("item_w", 1.0, 10000.0, None)?,
        n("item_h", 1.0, 10000.0, None)?,
    );
    let (esp, mar) = (
        n("espaco", 0.0, 200.0, Some(8.0))?,
        n("margem", 0.0, 200.0, Some(8.0))?,
    );
    let mut filhos = Vec::new();
    for (i, it) in itens.iter().enumerate() {
        let obj = it
            .as_object()
            .ok_or_else(|| format!("{onde}.itens[{i}]: precisa ser um objeto"))?;
        let Value::Object(mut f) = substituir(modelo, obj) else {
            unreachable!()
        };
        let (c, l) = (i % colunas, i / colunas);
        f.insert("x".into(), (mar + c as f64 * (iw + esp)).into());
        f.insert("y".into(), (mar + l as f64 * (ih + esp)).into());
        f.insert("w".into(), iw.into());
        f.insert("h".into(), ih.into());
        filhos.push(Value::Object(f));
    }
    let linhas = itens.len().div_ceil(colunas).max(1) as f64;
    let conteudo = 2.0 * mar + linhas * ih + (linhas - 1.0) * esp;
    let mut p: serde_json::Map<String, Value> = m
        .iter()
        .filter(|(k, _)| !proprias.contains(&k.as_str()))
        .map(|(k, x)| (k.clone(), x.clone()))
        .collect();
    p.insert("tipo".into(), "painel".into());
    p.insert("recorta".into(), true.into());
    p.entry("rolagem").or_insert(true.into());
    if p["rolagem"] == Value::Bool(true) {
        p.insert("conteudo".into(), conteudo.into());
    }
    p.insert("filhos".into(), Value::Array(filhos));
    Ok(Value::Object(p))
}

/// `{"tipo":"botao"}` é um atalho: painel clicável com a aparência padrão (cinza transparente, retângulo ou
/// `forma: "circulo"`), que o dev troca por `estilo`, `hover` e `pressionado`. `texto` e `icone` (PNG, com
/// `icone_tamanho` opcional) viram filhos.
fn expandir_botao(v: &Value, onde: &str) -> Result<Value, String> {
    use serde_json::json;
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    let circulo = match m.get("forma").and_then(Value::as_str) {
        None | Some("retangulo") => false,
        Some("circulo") => true,
        Some(_) => {
            return Err(format!(
                "{onde}: `forma` do botão é \"retangulo\" ou \"circulo\""
            ))
        }
    };
    let w = m.get("w").and_then(Value::as_f64);
    let h = m.get("h").and_then(Value::as_f64);
    let raio = match (circulo, w, h) {
        (true, Some(w), Some(h)) => w.min(h) / 2.0,
        _ => 10.0,
    };
    let mut p: serde_json::Map<String, Value> = m
        .iter()
        .filter(|(k, _)| {
            ![
                "forma",
                "texto",
                "fonte",
                "tamanho",
                "cor_texto",
                "icone",
                "icone_tamanho",
            ]
            .contains(&k.as_str())
        })
        .map(|(k, x)| (k.clone(), x.clone()))
        .collect();
    p.insert("tipo".into(), "painel".into());
    p.entry("clicavel").or_insert(true.into());
    if !p.contains_key("estilo") {
        p.insert(
            "estilo".into(),
            json!({"cor": [150,150,160], "raio": raio, "borda": {"largura": 2, "cor": [230,230,240]}}),
        );
        p.entry("opacidade").or_insert(0.45.into());
        p.entry("hover").or_insert(json!({"opacidade": 0.65}));
        p.entry("pressionado").or_insert(json!({"opacidade": 0.85}));
    } else if let Some(est) = p.get_mut("estilo").and_then(Value::as_object_mut) {
        if circulo {
            est.entry("raio").or_insert(raio.into());
        }
    }
    if let Some(t) = m.get("texto") {
        let mut f = json!({"tipo": "texto", "texto": t, "ancora": "centro",
            "cor": m.get("cor_texto").cloned().unwrap_or(json!([255,255,255]))});
        for k in ["fonte", "tamanho"] {
            if let Some(x) = m.get(k) {
                f[k] = x.clone();
            }
        }
        let filhos = p.entry("filhos").or_insert(json!([]));
        if let Some(a) = filhos.as_array_mut() {
            a.insert(0, f);
        }
    }
    if let Some(ic) = m.get("icone") {
        let arquivo = ic
            .as_str()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| format!("{onde}: `icone` é o caminho de um PNG em assets/"))?;
        let tam = match m.get("icone_tamanho") {
            Some(t) => t
                .as_f64()
                .filter(|t| t.is_finite() && *t >= 1.0 && *t <= 10000.0)
                .ok_or_else(|| format!("{onde}: `icone_tamanho` é um número de 1 a 10000"))?,
            None => match (w, h) {
                (Some(w), Some(h)) => (w.min(h) * 0.6).max(8.0),
                _ => 24.0,
            },
        };
        // Sem texto o ícone fica no centro; com texto, encostado na esquerda (o texto segue centralizado).
        let mut f = json!({"tipo": "imagem", "arquivo": arquivo, "w": tam, "h": tam,
            "ancora": if m.contains_key("texto") { "esq" } else { "centro" }});
        if m.contains_key("texto") {
            f["x"] = json!(10);
        }
        let filhos = p.entry("filhos").or_insert(json!([]));
        if let Some(a) = filhos.as_array_mut() {
            a.insert(0, f);
        }
    }
    Ok(Value::Object(p))
}

/// `{"tipo":"imagem","arquivo":"ui/x.png","fatias":[..]}` é um painel com a imagem de fundo.
fn expandir_imagem(v: &Value, onde: &str) -> Result<Value, String> {
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    let mut p = m.clone();
    p.insert("tipo".into(), "painel".into());
    let arquivo = p
        .remove("arquivo")
        .ok_or_else(|| format!("{onde}: imagem precisa de `arquivo`"))?;
    let mut im = serde_json::json!({"arquivo": arquivo});
    for k in ["fatias", "cor", "canto"] {
        if let Some(v) = p.remove(k) {
            im[k] = v;
        }
    }
    let mut est = p
        .remove("estilo")
        .and_then(|e| e.as_object().cloned())
        .unwrap_or_default();
    est.insert("imagem".into(), im);
    p.insert("estilo".into(), Value::Object(est));
    Ok(Value::Object(p))
}

fn elemento(
    v: &Value,
    onde: &str,
    nivel: usize,
    estado: &Value,
    ids: &mut HashSet<String>,
    total: &mut usize,
) -> Result<Elemento, String> {
    let expandido;
    let v = match v.get("tipo").and_then(Value::as_str) {
        Some("lista") => {
            expandido = expandir_lista(v, onde)?;
            &expandido
        }
        Some("botao") => {
            expandido = expandir_botao(v, onde)?;
            &expandido
        }
        Some("imagem") => {
            expandido = expandir_imagem(v, onde)?;
            &expandido
        }
        _ => v,
    };
    let indice = *total;
    *total += 1;
    if *total > MAX_ELEMENTOS {
        return Err(format!(
            "estado.interface e estado.interfaces: no máximo {MAX_ELEMENTOS} elementos"
        ));
    }
    let m = v
        .as_object()
        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
    for k in m.keys() {
        if !CHAVES.contains(&k.as_str()) {
            return Err(format!("{onde}: chave desconhecida \"{k}\""));
        }
    }
    let id = match m.get("id") {
        None => None,
        Some(i) => {
            let i = i
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("{onde}: `id` precisa ser texto não vazio"))?;
            if !ids.insert(i.to_string()) {
                return Err(format!("{onde}: id \"{i}\" repetido"));
            }
            Some(i.to_string())
        }
    };
    let onde = match &id {
        Some(i) => format!("{onde} (\"{i}\")"),
        None => onde.to_string(),
    };
    let vars = estado.get("vars").cloned().unwrap_or(Value::Null);
    let tipo_nome = m
        .get("tipo")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{onde}: `tipo` é obrigatório (painel, texto ou barra)"))?;
    let g = |k: &str, min: f64, max: f64, pad: f64| -> Result<f32, String> {
        m.get(k)
            .map_or(Ok(pad as f32), |v| num(v, &onde, k, min, max))
    };
    let dim = |k: &str| -> Result<Option<f32>, String> {
        m.get(k).map(|v| num(v, &onde, k, 1.0, 10000.0)).transpose()
    };
    let (w, h) = (dim("w")?, dim("h")?);
    let tipo = match tipo_nome {
        "painel" => Tipo::Painel,
        "texto" => {
            let texto = m
                .get("texto")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{onde}: texto precisa de `texto`"))?;
            let partes = hud_jogo::analisar_texto(texto).map_err(|e| format!("{onde}: {e}"))?;
            for p in &partes {
                if let Parte::Var(n) = p {
                    if vars.get(n).is_none() {
                        return Err(format!(
                            "{onde}: variável \"{n}\" não existe em estado.vars"
                        ));
                    }
                }
            }
            let fonte = match m.get("fonte") {
                None => None,
                Some(f) => {
                    let f = f
                        .as_str()
                        .ok_or_else(|| format!("{onde}: `fonte` é o caminho de um .ttf/.otf"))?;
                    runtime_core::sprite::validar_caminho(f)
                        .map_err(|e| format!("{onde}: fonte: {e}"))?;
                    let min = f.to_ascii_lowercase();
                    if !(min.ends_with(".ttf") || min.ends_with(".otf")) {
                        return Err(format!("{onde}: `fonte` precisa terminar em .ttf ou .otf"));
                    }
                    Some(f.to_string())
                }
            };
            let escala = match m.get("escala") {
                None => 1,
                Some(v) => v
                    .as_i64()
                    .filter(|n| (1..=8).contains(n))
                    .ok_or_else(|| format!("{onde}: `escala` é um inteiro de 1 a 8"))?
                    as i32,
            };
            let alinhar = match m.get("alinhar").map(Value::as_str) {
                None | Some(Some("esq")) => Alinhar::Esq,
                Some(Some("centro")) => Alinhar::Centro,
                Some(Some("dir")) => Alinhar::Dir,
                _ => return Err(format!("{onde}: `alinhar` é esq, centro ou dir")),
            };
            let modo = match m.get("modo").map(Value::as_str) {
                None | Some(Some("auto")) => ModoTexto::Auto,
                Some(Some("uma")) => ModoTexto::Uma,
                Some(Some("quebrar")) => ModoTexto::Quebrar,
                _ => return Err(format!("{onde}: `modo` do texto é auto, uma ou quebrar")),
            };
            if modo != ModoTexto::Auto && w.is_none() {
                return Err(format!("{onde}: texto com `modo` uma ou quebrar precisa de `w`"));
            }
            let abreviar = match m.get("abreviar") {
                None => false,
                Some(v) => v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: `abreviar` é true ou false"))?,
            };
            Tipo::Texto(TextoUi {
                modo,
                abreviar,
                partes,
                fonte,
                tamanho: g("tamanho", 6.0, 200.0, 20.0)?,
                escala,
                cor: m
                    .get("cor")
                    .map(|c| cor_de(c, &onde, "cor"))
                    .transpose()?
                    .unwrap_or(Cor(255, 255, 255)),
                alinhar,
            })
        }
        "barra" => {
            if w.is_none() || h.is_none() {
                return Err(format!("{onde}: barra precisa de `w` e `h`"));
            }
            let enche = match m.get("direcao").map(Value::as_str) {
                None | Some(Some("direita")) => Enche::Direita,
                Some(Some("esquerda")) => Enche::Esquerda,
                Some(Some("cima")) => Enche::Cima,
                Some(Some("baixo")) => Enche::Baixo,
                _ => {
                    return Err(format!(
                        "{onde}: `direcao` é direita, esquerda, cima ou baixo"
                    ))
                }
            };
            let pre = match m.get("preenchimento") {
                None => Estilo {
                    cor: Some(Cor(80, 200, 120)),
                    ..Estilo::default()
                },
                Some(p) => estilo_de(p, &format!("{onde}.preenchimento"))?,
            };
            Tipo::Barra(BarraUi {
                valor: numero_ou_var(m.get("valor"), &onde, "valor", &vars)?,
                max: numero_ou_var(m.get("max"), &onde, "max", &vars)?,
                enche,
                preenchimento: pre,
            })
        }
        "joystick" => {
            if w.is_none() || h.is_none() || id.is_none() {
                return Err(format!("{onde}: joystick precisa de `id`, `w` e `h`"));
            }
            let mut vars = JoyVars::default();
            if let Some(v) = m.get("vars") {
                let o = v.as_object().ok_or_else(|| {
                    format!("{onde}: `vars` do joystick é um objeto {{\"x\":..., \"y\":..., \"ativo\":..., \"angulo\":..., \"forca\":...}}")
                })?;
                for (k, v) in o {
                    let nome = v
                        .as_str()
                        .filter(|n| !n.is_empty())
                        .ok_or_else(|| format!("{onde}: vars.{k} precisa do nome de uma variável"))?
                        .to_string();
                    match k.as_str() {
                        "x" => vars.x = Some(nome),
                        "y" => vars.y = Some(nome),
                        "ativo" => vars.ativo = Some(nome),
                        "angulo" => vars.angulo = Some(nome),
                        "forca" => vars.forca = Some(nome),
                        _ => {
                            return Err(format!(
                                "{onde}: vars.{k} desconhecido (x, y, ativo, angulo ou forca)"
                            ))
                        }
                    }
                }
            }
            let mover = match m.get("mover") {
                None => vars.vazio(),
                Some(v) => v
                    .as_bool()
                    .ok_or_else(|| format!("{onde}: `mover` do joystick é true ou false"))?,
            };
            let zona = match m.get("zona_morta") {
                None => ZONA_MORTA_UI,
                Some(v) => v
                    .as_f64()
                    .filter(|z| (0.0..1.0).contains(z))
                    .ok_or_else(|| format!("{onde}: `zona_morta` vai de 0 a 0.99"))?
                    as f32,
            };
            Tipo::Joystick(JoystickUi {
                cor_botao: m
                    .get("cor_botao")
                    .map(|c| cor_de(c, &onde, "cor_botao"))
                    .transpose()?
                    .unwrap_or(Cor(255, 255, 255)),
                bola: BolaUi::ler(m, &onde)?,
                config: JoyConfig { vars, mover, zona },
            })
        }
        "alternar" | "slider" => {
            if w.is_none() || h.is_none() {
                return Err(format!("{onde}: {tipo_nome} precisa de `w` e `h`"));
            }
            if id.is_none() {
                return Err(format!("{onde}: {tipo_nome} precisa de `id`"));
            }
            let var = m
                .get("variavel")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{onde}: {tipo_nome} precisa de `variavel`"))?;
            let cor_botao = m
                .get("cor_botao")
                .map(|c| cor_de(c, &onde, "cor_botao"))
                .transpose()?
                .unwrap_or(Cor(255, 255, 255));
            if tipo_nome == "alternar" {
                if !matches!(vars.get(var), Some(Value::Bool(_))) {
                    return Err(format!(
                        "{onde}: `variavel` \"{var}\" precisa ser booleana em estado.vars"
                    ));
                }
                let ligado = match m.get("ligado") {
                    None => Estilo {
                        cor: Some(Cor(80, 200, 120)),
                        ..Estilo::default()
                    },
                    Some(l) => estilo_de(l, &format!("{onde}.ligado"))?,
                };
                Tipo::Alternar(AlternarUi {
                    variavel: var.to_string(),
                    ligado,
                    cor_botao,
                    bola: BolaUi::ler(m, &onde)?,
                    duracao: g("duracao", 0.0, 5.0, 0.0)?,
                })
            } else {
                if !matches!(vars.get(var), Some(Value::Number(_))) {
                    return Err(format!(
                        "{onde}: `variavel` \"{var}\" precisa ser numérica em estado.vars"
                    ));
                }
                let n = |k: &str, pad: f64| -> Result<f64, String> {
                    m.get(k)
                        .map_or(Ok(pad as f32), |v| num(v, &onde, k, -1.0e9, 1.0e9))
                        .map(f64::from)
                };
                let (min, max, passo) = (n("min", 0.0)?, n("max", 1.0)?, n("passo", 0.0)?);
                if max <= min || passo < 0.0 {
                    return Err(format!(
                        "{onde}: slider precisa de `max` maior que `min` e `passo` >= 0"
                    ));
                }
                let pre = match m.get("preenchimento") {
                    None => Estilo {
                        cor: Some(Cor(80, 200, 120)),
                        ..Estilo::default()
                    },
                    Some(p) => estilo_de(p, &format!("{onde}.preenchimento"))?,
                };
                Tipo::Slider(SliderUi {
                    variavel: var.to_string(),
                    min,
                    max,
                    passo,
                    preenchimento: pre,
                    cor_botao,
                    bola: BolaUi::ler(m, &onde)?,
                })
            }
        }
        outro => {
            return Err(format!(
                "{onde}: tipo \"{outro}\" desconhecido (painel, botao, imagem, texto, barra, alternar, slider, joystick ou lista)"
            ))
        }
    };
    if matches!(tipo, Tipo::Painel) && (w.is_none() || h.is_none()) {
        return Err(format!("{onde}: painel precisa de `w` e `h`"));
    }
    let estilo = match m.get("estilo") {
        None => Estilo::default(),
        Some(s) => estilo_de(s, &format!("{onde}.estilo"))?,
    };
    let variante = |k: &str| -> Result<Option<Variante>, String> {
        let Some(v) = m.get(k) else { return Ok(None) };
        let o = format!("{onde}.{k}");
        let mut obj = v
            .as_object()
            .cloned()
            .ok_or_else(|| format!("{o}: precisa ser um objeto"))?;
        // `imagem` sem `arquivo` muda só o que diz (a cor, por exemplo): o resto é o da imagem do `estilo`.
        if let Some(Value::Object(im)) = obj.get_mut("imagem") {
            if !im.contains_key("arquivo") {
                if let Some(base) = m
                    .get("estilo")
                    .and_then(|e| e.get("imagem"))
                    .and_then(Value::as_object)
                {
                    for (k, v) in base {
                        im.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
        let opacidade = obj
            .remove("opacidade")
            .map(|x| num(&x, &o, "opacidade", 0.0, 1.0))
            .transpose()?;
        Ok(Some(Variante {
            estilo: estilo_de(&Value::Object(obj), &o)?,
            opacidade,
        }))
    };
    let (hover, pressionado) = (variante("hover")?, variante("pressionado")?);
    let entrada = match m.get("entrada") {
        None => None,
        Some(v) => {
            let n = v
                .as_str()
                .filter(|n| {
                    !n.is_empty()
                        && n.len() <= 24
                        && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                })
                .ok_or_else(|| {
                    format!("{onde}: `entrada` é um nome com letras minúsculas, números e _ (ex.: \"esquerda\", \"acao\", \"pular\")")
                })?;
            Some(n.to_string())
        }
    };
    let some_com_teclado = match m.get("some_com_teclado") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{onde}: `some_com_teclado` é true ou false"))?,
    };
    let so_em = match m.get("so_em").map(Value::as_str) {
        None => None,
        Some(Some("celular")) => Some(true),
        Some(Some("pc")) => Some(false),
        _ => return Err(format!("{onde}: `so_em` é \"celular\" ou \"pc\"")),
    };
    let toque = {
        let t = Toque {
            segurar: g("segurar", 0.0, 60.0, 0.0)?,
            repetir: g("repetir", 0.0, 60.0, 0.0)?,
            espera: g("espera", 0.0, 3600.0, 0.0)?,
            atraso: g("atraso", 0.0, 60.0, 0.0)?,
            progresso: match m.get("progresso") {
                None => None,
                Some(v) => {
                    let n = v.as_str().unwrap_or_default();
                    if !matches!(vars.get(n), Some(Value::Number(_))) {
                        return Err(format!(
                            "{onde}: `progresso` é o nome de uma variável numérica de estado.vars"
                        ));
                    }
                    Some(n.to_string())
                }
            },
        };
        if t.segurar > 0.0 && t.repetir > 0.0 {
            return Err(format!("{onde}: use `segurar` ou `repetir`, não os dois"));
        }
        (t != Toque::default()).then_some(t)
    };
    if toque.is_some() && (entrada.is_some() || !matches!(tipo, Tipo::Painel)) {
        return Err(format!(
            "{onde}: `segurar`, `repetir`, `espera`, `atraso` e `progresso` valem em botões, painéis e imagens que geram eventos (sem `entrada`)"
        ));
    }
    let clicavel = match m.get("clicavel") {
        None => {
            hover.is_some()
                || pressionado.is_some()
                || entrada.is_some()
                || toque.is_some()
                || matches!(
                    tipo,
                    Tipo::Alternar(_) | Tipo::Slider(_) | Tipo::Joystick(_)
                )
        }
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{onde}: `clicavel` é true ou false"))?,
    };
    if clicavel && id.is_none() {
        return Err(format!(
            "{onde}: elemento clicável precisa de `id` (é o nome usado nas regras)"
        ));
    }
    let rola = match m.get("rolagem") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("{onde}: `rolagem` é true ou false"))?,
    };
    let layout = match m.get("layout") {
        None => {
            if m.contains_key("espaco") || m.contains_key("margem") {
                return Err(format!("{onde}: `espaco` e `margem` só valem com `layout`"));
            }
            None
        }
        Some(l) => {
            let coluna = match l.as_str() {
                Some("coluna") => true,
                Some("linha") => false,
                _ => return Err(format!("{onde}: `layout` é \"coluna\" ou \"linha\"")),
            };
            Some(Layout {
                coluna,
                espaco: g("espaco", 0.0, 1000.0, 8.0)?,
                margem: g("margem", 0.0, 1000.0, 0.0)?,
            })
        }
    };
    let mut conteudo_auto = false;
    let conteudo = if rola {
        if m.get("recorta").and_then(Value::as_bool) != Some(true) {
            return Err(format!("{onde}: `rolagem` precisa de `recorta: true`"));
        }
        if m.get("conteudo").and_then(Value::as_str) == Some("auto") {
            if !layout.is_some_and(|l| l.coluna) {
                return Err(format!(
                    "{onde}: `conteudo: \"auto\"` precisa de `layout: \"coluna\"`"
                ));
            }
            conteudo_auto = true;
            Some(1.0)
        } else {
            Some(
                m.get("conteudo")
                    .map(|v| num(v, &onde, "conteudo", 1.0, 100000.0))
                    .transpose()?
                    .ok_or_else(|| {
                        format!(
                            "{onde}: `rolagem` precisa de `conteudo` (altura total em pixels, ou \"auto\")"
                        )
                    })?,
            )
        }
    } else {
        if m.contains_key("conteudo") {
            return Err(format!("{onde}: `conteudo` só vale com `rolagem: true`"));
        }
        None
    };
    let filhos = match m.get("filhos") {
        None => Vec::new(),
        Some(f) => {
            if nivel + 1 >= MAX_NIVEIS {
                return Err(format!("{onde}: no máximo {MAX_NIVEIS} níveis de filhos"));
            }
            let l = f
                .as_array()
                .ok_or_else(|| format!("{onde}: `filhos` precisa ser uma lista"))?;
            let mut v = Vec::with_capacity(l.len());
            for (i, c) in l.iter().enumerate() {
                v.push(elemento(
                    c,
                    &format!("{onde}.filhos[{i}]"),
                    nivel + 1,
                    estado,
                    ids,
                    total,
                )?);
            }
            v
        }
    };
    Ok(Elemento {
        id,
        tipo,
        x: g("x", -10000.0, 10000.0, 0.0)?,
        y: g("y", -10000.0, 10000.0, 0.0)?,
        ancora: ancora_de(m.get("ancora"), &onde)?,
        w,
        h,
        visivel: match m.get("visivel") {
            None => true,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("{onde}: `visivel` é true ou false"))?,
        },
        se: regras::ler_condicoes(m.get("se"), &onde, &vars)?,
        opacidade: g("opacidade", 0.0, 1.0, 1.0)?,
        recorta: match m.get("recorta") {
            None => false,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| format!("{onde}: `recorta` é true ou false"))?,
        },
        estilo,
        filhos,
        indice,
        clicavel,
        hover,
        pressionado,
        conteudo,
        conteudo_auto,
        layout,
        entrada,
        some_com_teclado,
        so_em,
        toque,
    })
}

/// Lê `estado.interface`. Ausente = sem interface.
pub fn ler(estado: &Value) -> Result<Vec<Elemento>, String> {
    ler_fixa(estado, &mut HashSet::new(), &mut 0)
}

/// `estado.interface` com os ids e a contagem de elementos compartilhados com as interfaces nomeadas.
pub(crate) fn ler_fixa(
    estado: &Value,
    ids: &mut HashSet<String>,
    total: &mut usize,
) -> Result<Vec<Elemento>, String> {
    let Some(v) = estado.get("interface") else {
        return Ok(Vec::new());
    };
    let lista = v
        .as_array()
        .ok_or_else(|| "estado.interface: precisa ser uma lista de elementos".to_string())?;
    ler_lista(lista, "interface", estado, ids, total)
}

/// Uma lista de elementos; `onde` é o caminho citado nos erros.
pub(crate) fn ler_lista(
    lista: &[Value],
    onde: &str,
    estado: &Value,
    ids: &mut HashSet<String>,
    total: &mut usize,
) -> Result<Vec<Elemento>, String> {
    lista
        .iter()
        .enumerate()
        .map(|(i, e)| elemento(e, &format!("{onde}[{i}]"), 0, estado, ids, total))
        .collect()
}

/// Ids de todos os elementos (qualquer nível).
pub fn ids(elementos: &[Elemento]) -> Vec<String> {
    fn rec(e: &[Elemento], v: &mut Vec<String>) {
        for x in e {
            if let Some(i) = &x.id {
                v.push(i.clone());
            }
            rec(&x.filhos, v);
        }
    }
    let mut v = Vec::new();
    rec(elementos, &mut v);
    v
}

/// Fontes TTF que a interface usa (para o pacote carregar), sem repetição.
pub fn fontes_usadas(elementos: &[Elemento]) -> Vec<String> {
    fn rec(e: &[Elemento], v: &mut Vec<String>) {
        for x in e {
            if let Tipo::Texto(TextoUi { fonte: Some(f), .. }) = &x.tipo {
                if !v.contains(f) {
                    v.push(f.clone());
                }
            }
            rec(&x.filhos, v);
        }
    }
    let mut v = Vec::new();
    rec(elementos, &mut v);
    v
}

fn interseccao(a: RetF, b: RetF) -> Option<RetF> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    (x1 > x0 && y1 > y0).then_some(RetF {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

/// Tema "vidro", o visual padrão das interfaces prontas (diálogo, mochila, quests):
/// preto translúcido, cantos arredondados e borda branca fina. O texto e a borda não ficam transparentes.
pub fn estilo_vidro(raio: u32) -> Value {
    serde_json::json!({"cor": [0, 0, 0], "alfa": 0.6, "raio": raio,
           "borda": {"largura": 1, "cor": [255, 255, 255]}})
}

fn alfa8(a: f32) -> u8 {
    (a.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn pecas_para_cmds(pecas: Vec<forma::Peca>, origem: (f32, f32), opac: f32, saida: &mut Vec<Cmd>) {
    let a = alfa8(opac);
    if a == 0 {
        return;
    }
    for p in pecas {
        saida.push(Cmd::Ret(
            p.cor,
            a,
            RetF {
                x: origem.0 + p.x,
                y: origem.1 + p.y,
                w: p.w,
                h: p.h,
            },
        ));
    }
}

fn gradiente_de(e: &Estilo) -> Option<Gradiente> {
    match (e.cor, e.cor2) {
        (Some(a), Some(b)) => Some(Gradiente {
            de: a,
            ate: b,
            direcao: e.direcao.unwrap_or(Direcao::Vertical),
        }),
        _ => None,
    }
}

/// Sombra suave: a mesma forma várias vezes, da maior para a menor. Devolve quanto cada camada cresce para fora (pixels
/// inteiros, para os pedaços do 9-slice encostarem) e a opacidade dela; empilhadas, vão de nada a `alfa` numa curva suave.
fn camadas_da_sombra(suave: f32, alfa: f32) -> Vec<(f32, f32)> {
    let s = suave.round() as i32;
    if s < 1 {
        return vec![(0.0, alfa)];
    }
    let n = (2 * s).clamp(2, 20);
    let mut feito = 0.0f32;
    let mut saida = Vec::new();
    for i in 0..=n {
        let u = (i + 1) as f32 / (n + 1) as f32;
        let alvo = alfa.clamp(0.0, 0.995) * u * u * (3.0 - 2.0 * u);
        // O que falta para o alvo, já arredondado para os 256 níveis que a tela tem.
        let a = f32::from(alfa8(1.0 - (1.0 - alvo) / (1.0 - feito))) / 255.0;
        if a > 0.0 {
            feito = 1.0 - (1.0 - feito) * (1.0 - a);
            saida.push(((s as f32 * (1.0 - 2.0 * i as f32 / n as f32)).round(), a));
        }
    }
    saida
}

fn desenhar_sombra(e: &Estilo, r: RetF, opac: f32, saida: &mut Vec<Cmd>) {
    let raio = e.raio.unwrap_or(0.0);
    if let Some(s) = &e.sombra {
        for (d, alfa) in camadas_da_sombra(s.suave, opac * s.alfa) {
            let onde = RetF {
                x: r.x + s.x - d,
                y: r.y + s.y - d,
                w: r.w + 2.0 * d,
                h: r.h + 2.0 * d,
            };
            if onde.w < 1.0 || onde.h < 1.0 {
                continue;
            }
            // Com imagem, a sombra é a silhueta dela; sem, é a forma do estilo.
            if let Some(im) = &e.imagem {
                let maior = im.fatias.map_or(0.0, |f| f.into_iter().fold(0.0, f32::max));
                let sombra = ImagemUi {
                    cor: s.cor,
                    silhueta: true,
                    canto: (maior > 0.0).then(|| (im.canto.unwrap_or(maior) + d).max(1.0).round()),
                    ..im.clone()
                };
                saida.push(Cmd::Imagem(sombra, alfa8(alfa), onde));
            } else {
                let p = forma::preencher(onde.w, onde.h, (raio + d).max(0.0), s.cor, None);
                pecas_para_cmds(p, (onde.x, onde.y), alfa, saida);
            }
        }
    }
}

/// Desenha a forma de um estilo (sombra, preenchimento e borda) dentro de `r`.
fn desenhar_forma(e: &Estilo, r: RetF, opac: f32, saida: &mut Vec<Cmd>) {
    let raio = e.raio.unwrap_or(0.0);
    desenhar_sombra(e, r, opac, saida);
    if let Some(im) = &e.imagem {
        saida.push(Cmd::Imagem(im.clone(), alfa8(opac * im.alfa), r));
        return;
    }
    if let Some(c) = e.cor {
        let (largura_borda, cor_borda) = e.borda.unwrap_or((0.0, c));
        let fundo = opac * e.alfa.unwrap_or(1.0);
        if largura_borda > 0.0 {
            // Borda e miolo não se sobrepõem: a opacidade vale igual nos dois.
            let bw = largura_borda.round().max(1.0);
            let miolo = forma::preencher(
                r.w - 2.0 * bw,
                r.h - 2.0 * bw,
                (raio - bw).max(0.0),
                c,
                gradiente_de(e),
            );
            pecas_para_cmds(miolo, (r.x + bw, r.y + bw), fundo, saida);
            pecas_para_cmds(
                forma::anel(r.w, r.h, raio, bw, cor_borda),
                (r.x, r.y),
                opac,
                saida,
            );
        } else {
            pecas_para_cmds(
                forma::preencher(r.w, r.h, raio, c, gradiente_de(e)),
                (r.x, r.y),
                fundo,
                saida,
            );
        }
    } else if let Some((l, cb)) = e.borda {
        pecas_para_cmds(forma::anel(r.w, r.h, raio, l, cb), (r.x, r.y), opac, saida);
    }
    // Cantos lisos: os pixels da borda entram com a opacidade proporcional ao quanto são cobertos.
    let (cor_fora, grad_fora, opac_fora) = match (e.borda, e.cor) {
        (Some((_, cb)), _) => (Some(cb), None, opac),
        (None, Some(c)) => (Some(c), gradiente_de(e), opac * e.alfa.unwrap_or(1.0)),
        (None, None) => (None, None, 0.0),
    };
    if let Some(c) = cor_fora {
        for (p, cobertura) in forma::franja(r.w, r.h, raio, c, grad_fora) {
            pecas_para_cmds(vec![p], (r.x, r.y), opac_fora * cobertura, saida);
        }
    }
}

/// Tudo o que o desenho precisa saber do jogo.
pub struct Contexto<'a> {
    pub estado: &'a Value,
    pub fontes: &'a HashMap<String, Arc<Fonte>>,
}

fn valor(n: &Numero, estado: &Value) -> f64 {
    match n {
        Numero::Fixo(x) => *x,
        Numero::Var(v) => estado
            .get("vars")
            .and_then(|vs| vs.get(v))
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
    }
}

fn altura_da_linha(t: &TextoUi) -> f32 {
    if t.fonte.is_some() {
        t.tamanho * 1.3
    } else {
        (crate::fonte::ALTURA_LINHA * t.escala) as f32
    }
}

/// Texto que não cabe em `max`: tira letras do fim até caber com reticências.
fn encurtar(texto: &str, max: f32, medir: &dyn Fn(&str) -> f32, fim: &str, sempre: bool) -> String {
    if !sempre && medir(texto) <= max {
        return texto.to_string();
    }
    let mut livre = max - medir(fim);
    let mut r = String::new();
    for c in texto.chars() {
        livre -= medir(c.encode_utf8(&mut [0; 4]));
        if livre < 0.0 {
            break;
        }
        r.push(c);
    }
    r.truncate(r.trim_end().len());
    r + fim
}

/// Linhas de até `max` de largura, só entre palavras (palavra maior do que a linha é cortada). `\n` também desce.
fn quebrar_linhas(texto: &str, max: f32, medir: &dyn Fn(&str) -> f32) -> Vec<String> {
    let espaco = medir(" ");
    let mut linhas = Vec::new();
    for paragrafo in texto.split('\n') {
        let (mut linha, mut usado) = (String::new(), 0.0);
        for palavra in paragrafo.split_whitespace() {
            let w = medir(palavra);
            if !linha.is_empty() && usado + espaco + w > max {
                linhas.push(std::mem::take(&mut linha));
                usado = 0.0;
            }
            if !linha.is_empty() {
                linha.push(' ');
                usado += espaco;
            }
            if w <= max {
                linha.push_str(palavra);
                usado += w;
                continue;
            }
            for c in palavra.chars() {
                let l = medir(c.encode_utf8(&mut [0; 4]));
                if !linha.is_empty() && usado + l > max {
                    linhas.push(std::mem::take(&mut linha));
                    usado = 0.0;
                }
                linha.push(c);
                usado += l;
            }
        }
        linhas.push(linha);
    }
    linhas
}

impl TextoUi {
    /// Com as variáveis trocadas pelos valores e, se pedido, os números abreviados.
    fn pronto(&self, estado: &Value) -> String {
        let t = hud_jogo::expandir(&self.partes, estado);
        if self.abreviar {
            hud_jogo::abreviar_texto(&t)
        } else {
            t
        }
    }
}

/// O texto já partido como vai para a tela. `altura` limita as linhas (a última que cabe ganha reticências).
fn linhas_do_texto(t: &TextoUi, largura: f32, altura: Option<f32>, ctx: &Contexto) -> Vec<String> {
    let texto = t.pronto(ctx.estado);
    let fonte = match &t.fonte {
        None => None,
        Some(n) => match ctx.fontes.get(n) {
            Some(f) => Some(f),
            None => return vec![texto],
        },
    };
    let medir = |s: &str| match fonte {
        Some(f) => f.avanco(s, t.tamanho),
        None => crate::fonte::largura(s, t.escala) as f32,
    };
    let fim = if fonte.is_some_and(|f| f.tem('…')) {
        "…"
    } else {
        "..."
    };
    // Um fio de folga: a soma das letras arredonda.
    let max = largura + 0.5;
    match t.modo {
        ModoTexto::Auto => vec![texto],
        ModoTexto::Uma => vec![encurtar(&texto.replace('\n', " "), max, &medir, fim, false)],
        ModoTexto::Quebrar => {
            let mut l = quebrar_linhas(&texto, max, &medir);
            if let Some(h) = altura {
                let cabem = ((h / altura_da_linha(t) + 0.01) as usize).max(1);
                if l.len() > cabem {
                    l.truncate(cabem);
                    let u = l.pop().unwrap_or_default();
                    l.push(encurtar(&u, max, &medir, fim, true));
                }
            }
            l
        }
    }
}

fn desenhar_texto(
    t: &TextoUi,
    h: Option<f32>,
    caixa: RetF,
    opac: f32,
    ctx: &Contexto,
    saida: &mut Vec<Cmd>,
) {
    let linhas = linhas_do_texto(t, caixa.w, h, ctx);
    if t.modo != ModoTexto::Quebrar {
        return linhas
            .into_iter()
            .for_each(|l| desenhar_linha(t, l, caixa, opac, ctx, saida));
    }
    let alt = altura_da_linha(t);
    for (i, l) in linhas.into_iter().enumerate() {
        let r = RetF {
            y: caixa.y + alt * i as f32,
            h: alt,
            ..caixa
        };
        desenhar_linha(t, l, r, opac, ctx, saida);
    }
}

fn desenhar_linha(
    t: &TextoUi,
    texto: String,
    caixa: RetF,
    opac: f32,
    ctx: &Contexto,
    saida: &mut Vec<Cmd>,
) {
    if texto.is_empty() {
        return;
    }
    let a = alfa8(opac);
    if a == 0 {
        return;
    }
    if let Some(nome) = &t.fonte {
        let Some(f) = ctx.fontes.get(nome) else {
            return;
        };
        let Some((x0, x1, _, _)) = crate::menu::caixa_ttf(f, &texto, t.tamanho) else {
            return;
        };
        let (_, _, h_topo, h_base) =
            crate::menu::caixa_ttf(f, "H", t.tamanho).unwrap_or((0.0, 0.0, 0.0, t.tamanho));
        let largura = x1 - x0;
        let x = match t.alinhar {
            Alinhar::Esq => caixa.x,
            Alinhar::Centro => caixa.x + (caixa.w - largura) / 2.0,
            Alinhar::Dir => caixa.x + caixa.w - largura,
        } - x0;
        let y = caixa.y + caixa.h / 2.0 - (h_topo + h_base) / 2.0;
        saida.push(Cmd::Texto(
            TextoTtf {
                fonte: nome.clone(),
                texto,
                x,
                y,
                tamanho: t.tamanho,
                cor: t.cor,
                traco: None,
            },
            a,
        ));
    } else {
        let mut tmp = Vec::new();
        crate::fonte::retangulos(&texto, 0, 0, t.escala, &mut tmp);
        let largura = crate::fonte::largura(&texto, t.escala) as f32;
        let altura = (crate::fonte::ALTURA_CELULA * t.escala) as f32;
        let x = match t.alinhar {
            Alinhar::Esq => caixa.x,
            Alinhar::Centro => caixa.x + (caixa.w - largura) / 2.0,
            Alinhar::Dir => caixa.x + caixa.w - largura,
        };
        let y = caixa.y + (caixa.h - altura) / 2.0;
        for (rx, ry, rw, rh) in tmp {
            saida.push(Cmd::Ret(
                t.cor,
                a,
                RetF {
                    x: x + rx as f32,
                    y: y + ry as f32,
                    w: rw as f32,
                    h: rh as f32,
                },
            ));
        }
    }
}

/// O contorno das letras já montadas em `letras`.
fn contornar_letras(letras: &[Cmd], c: crate::contorno::Contorno, saida: &mut Vec<Cmd>) {
    let cor = Cor(
        c.cor[0].round() as u8,
        c.cor[1].round() as u8,
        c.cor[2].round() as u8,
    );
    let g = c.grossura as f32;
    for l in letras {
        match l {
            Cmd::Texto(t, a) => saida.push(Cmd::Texto(
                TextoTtf {
                    cor,
                    traco: Some((g, c.lado)),
                    ..t.clone()
                },
                *a,
            )),
            // Fonte de pixels: cada quadradinho cresce para fora (e não tem halo).
            Cmd::Ret(_, a, r) if c.lado != crate::contorno::Lado::Brilho => saida.push(Cmd::Ret(
                cor,
                *a,
                RetF {
                    x: r.x - g,
                    y: r.y - g,
                    w: r.w + 2.0 * g,
                    h: r.h + 2.0 * g,
                },
            )),
            _ => {}
        }
    }
}

fn desenhar_barra(
    b: &BarraUi,
    e: &Elemento,
    caixa: RetF,
    opac: f32,
    ctx: &Contexto,
    saida: &mut Vec<Cmd>,
) {
    let max = valor(&b.max, ctx.estado);
    let v = valor(&b.valor, ctx.estado);
    let frac = if max > 0.0 && max.is_finite() && v.is_finite() {
        (v / max).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    if frac <= 0.0 {
        return;
    }
    let raio = b.preenchimento.raio.or(e.estilo.raio).unwrap_or(0.0);
    let (largura, altura, dx, dy) = match b.enche {
        Enche::Direita => (caixa.w * frac, caixa.h, 0.0, 0.0),
        Enche::Esquerda => (caixa.w * frac, caixa.h, caixa.w * (1.0 - frac), 0.0),
        Enche::Baixo => (caixa.w, caixa.h * frac, 0.0, 0.0),
        Enche::Cima => (caixa.w, caixa.h * frac, 0.0, caixa.h * (1.0 - frac)),
    };
    let est = Estilo {
        raio: Some(raio),
        sombra: None,
        ..b.preenchimento.clone()
    };
    desenhar_forma(
        &est,
        RetF {
            x: caixa.x + dx,
            y: caixa.y + dy,
            w: largura,
            h: altura,
        },
        opac,
        saida,
    );
}

fn largura_texto(t: &TextoUi, ctx: &Contexto) -> Option<f32> {
    let texto = t.pronto(ctx.estado);
    match &t.fonte {
        Some(nome) => {
            let (x0, x1, _, _) = crate::menu::caixa_ttf(ctx.fontes.get(nome)?, &texto, t.tamanho)?;
            Some((x1 - x0).max(1.0))
        }
        None => Some(crate::fonte::largura(&texto, t.escala).max(1) as f32),
    }
}

struct Passo<'a> {
    ctx: &'a Contexto<'a>,
    inter: &'a Interacao,
    rolagem: &'a HashMap<usize, f32>,
    knobs: &'a HashMap<usize, (f32, f32)>,
    alvos: Vec<Alvo>,
    areas: Vec<AreaRolagem>,
}

/// Um elemento que rola na tela neste quadro: área visível e quanto ainda dá para rolar.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaRolagem {
    pub indice: usize,
    pub area: RetF,
    pub max: f32,
}

fn sobrepor(base: &Estilo, o: &Estilo) -> Estilo {
    Estilo {
        cor: o.cor.or(base.cor),
        cor2: o.cor2.or(base.cor2),
        direcao: o.direcao.or(base.direcao),
        raio: o.raio.or(base.raio),
        imagem: o.imagem.clone().or_else(|| base.imagem.clone()),
        borda: o.borda.or(base.borda),
        sombra: o.sombra.clone().or_else(|| base.sombra.clone()),
        alfa: o.alfa.or(base.alfa),
        guardada: None,
        contorno: o.contorno.or(base.contorno),
        brilho: o.brilho.or(base.brilho),
    }
}

/// Largura e altura de um elemento dentro de `pai` (sem `w`/`h`: o texto abraça o conteúdo, o resto enche o pai).
fn dimensoes(e: &Elemento, pai: RetF, ctx: &Contexto) -> (f32, f32) {
    if let Tipo::Texto(
        t @ TextoUi {
            modo: ModoTexto::Quebrar,
            ..
        },
    ) = &e.tipo
    {
        let w = e.w.unwrap_or(pai.w);
        let h = e.h.unwrap_or_else(|| {
            altura_da_linha(t) * linhas_do_texto(t, w, None, ctx).len().max(1) as f32
        });
        return (w, h);
    }
    let (altura_padrao, w_padrao) = match &e.tipo {
        // Texto sem `w`: a caixa abraça o texto, para a âncora posicionar o texto de verdade.
        Tipo::Texto(t) => (
            if t.fonte.is_some() {
                t.tamanho * 1.3
            } else {
                (crate::fonte::ALTURA_LINHA * t.escala) as f32
            },
            largura_texto(t, ctx).unwrap_or(pai.w),
        ),
        _ => (pai.h, pai.w),
    };
    (e.w.unwrap_or(w_padrao), e.h.unwrap_or(altura_padrao))
}

fn aparece(e: &Elemento, passo: &Passo) -> bool {
    e.visivel
        && !(passo.inter.teclado && e.some_com_teclado)
        && e.so_em.is_none_or(|c| c == passo.inter.celular)
        && regras::avaliar(&e.se, passo.ctx.estado)
}

/// Tamanho total (no eixo da fila) dos filhos que aparecem, com margens e espaços.
fn medir_layout(filhos: &[Elemento], l: Layout, pai: RetF, passo: &Passo) -> f32 {
    let mut total = 2.0 * l.margem;
    let mut n = 0;
    for e in filhos.iter().filter(|e| aparece(e, passo)) {
        let (w, h) = dimensoes(e, pai, passo.ctx);
        total += if l.coluna { h } else { w };
        n += 1;
    }
    total + l.espaco * (n.max(1) - 1) as f32
}

fn percorrer(
    elementos: &[Elemento],
    pai: RetF,
    opac_pai: f32,
    recorte: Option<RetF>,
    layout: Option<Layout>,
    passo: &mut Passo,
    saida: &mut Vec<Cmd>,
) {
    let ctx = passo.ctx;
    let invertido = ctx.estado.get("controles_lado").and_then(Value::as_str) == Some("invertido");
    let mut cursor = layout.map_or(0.0, |l| l.margem);
    let visiveis: Vec<&Elemento> = elementos.iter().filter(|e| aparece(e, passo)).collect();
    for e in visiveis {
        let (w, h) = dimensoes(e, pai, ctx);
        // `estado.controles_lado: "invertido"` (canhoto): controles de jogo trocam de lado da tela.
        let (ax, ex) = if invertido && (e.entrada.is_some() || matches!(e.tipo, Tipo::Joystick(_)))
        {
            (1.0 - e.ancora.0, -e.x)
        } else {
            (e.ancora.0, e.x)
        };
        let mut caixa = RetF {
            x: pai.x + ax * (pai.w - w) + ex,
            y: pai.y + e.ancora.1 * (pai.h - h) + e.y,
            w,
            h,
        };
        if let Some(l) = layout {
            // Eixo da fila: posição automática; o outro eixo segue a âncora.
            if l.coluna {
                caixa.y = pai.y + cursor;
                cursor += h + l.espaco;
            } else {
                caixa.x = pai.x + cursor;
                cursor += w + l.espaco;
            }
        }
        // Hover e clique trocam estilo e opacidade só deste elemento (os filhos seguem o estilo deles).
        let sobre = passo.inter.sobre == Some(e.indice);
        let variante = if sobre && passo.inter.pressionado == Some(e.indice) {
            e.pressionado.as_ref().or(e.hover.as_ref())
        } else if sobre {
            e.hover.as_ref()
        } else {
            None
        };
        let estilo = match variante {
            Some(v) => sobrepor(&e.estilo, &v.estilo),
            None => e.estilo.clone(),
        };
        let mut opac = opac_pai * variante.and_then(|v| v.opacidade).unwrap_or(e.opacidade);
        // À espera de poder ser tocado outra vez (`espera`): meio apagado, com os filhos.
        if e.toque.is_some() && passo.knobs.contains_key(&e.indice) {
            opac *= 0.5;
        }
        if e.clicavel {
            let area = match recorte {
                Some(r) => interseccao(r, caixa),
                None => Some(caixa),
            };
            if let Some(area) = area {
                passo.alvos.push(Alvo {
                    camada: 0,
                    indice: e.indice,
                    id: e.id.clone().unwrap_or_default(),
                    area,
                    entrada: match &e.tipo {
                        Tipo::Joystick(_) => Some("@joystick".to_string()),
                        _ => e.entrada.clone(),
                    },
                    joy: match &e.tipo {
                        Tipo::Joystick(j) => Some(j.config.clone()),
                        _ => None,
                    },
                    toque: e.toque.clone(),
                    slider: match &e.tipo {
                        Tipo::Slider(sl) => {
                            Some((sl.variavel.clone(), sl.min, sl.max, sl.passo, caixa))
                        }
                        _ => None,
                    },
                });
            }
        }
        // Por fora vai atrás do desenho; os outros dois, por cima.
        let traco = (estilo.contorno).filter(|_| !matches!(e.tipo, Tipo::Texto(_)));
        let atras = |c: &crate::contorno::Contorno| c.lado == crate::contorno::Lado::Externo;
        let contornar = |c: crate::contorno::Contorno, opac: f32, saida: &mut Vec<Cmd>| {
            let (mut r, mut raio) = (caixa, estilo.raio.unwrap_or(0.0));
            if matches!(e.tipo, Tipo::Joystick(_)) {
                let d = caixa.w.min(caixa.h);
                r = RetF {
                    x: caixa.x + (caixa.w - d) / 2.0,
                    y: caixa.y + (caixa.h - d) / 2.0,
                    w: d,
                    h: d,
                };
                raio = d / 2.0;
            }
            saida.push(Cmd::Contorno(
                c,
                estilo.imagem.clone(),
                raio,
                alfa8(opac),
                r,
            ));
        };
        // O halo fica atrás de tudo o que é do elemento.
        if let Some(b) = estilo.brilho.filter(|_| !matches!(e.tipo, Tipo::Texto(_))) {
            contornar(b.traco(), opac * b.forca as f32, saida);
        }
        if let Some(c) = traco.filter(atras) {
            // A sombra primeiro: o contorno faz parte do desenho e fica por cima dela.
            desenhar_sombra(&estilo, caixa, opac, saida);
            contornar(c, opac, saida);
            let sem_sombra = Estilo {
                sombra: None,
                ..estilo.clone()
            };
            desenhar_forma(&sem_sombra, caixa, opac, saida);
        } else {
            desenhar_forma(&estilo, caixa, opac, saida);
        }
        if let Some(c) = traco.filter(|c| !atras(c)) {
            contornar(c, opac, saida);
        }
        match &e.tipo {
            Tipo::Painel => {}
            Tipo::Texto(t) => {
                let mut letras = Vec::new();
                desenhar_texto(t, e.h, caixa, opac, ctx, &mut letras);
                if let Some(b) = estilo.brilho {
                    let mut halo = Vec::new();
                    contornar_letras(&letras, b.traco(), &mut halo);
                    for h in &mut halo {
                        if let Cmd::Texto(_, a) = h {
                            *a = (f64::from(*a) * b.forca).round() as u8;
                        }
                    }
                    saida.append(&mut halo);
                }
                match estilo.contorno {
                    None => saida.append(&mut letras),
                    Some(c) if atras(&c) => {
                        contornar_letras(&letras, c, saida);
                        saida.append(&mut letras);
                    }
                    Some(c) => {
                        let mut tracos = Vec::new();
                        contornar_letras(&letras, c, &mut tracos);
                        // A fonte de pixels só tem contorno por fora: vai atrás das letras em qualquer lado.
                        if t.fonte.is_none() {
                            std::mem::swap(&mut tracos, &mut letras);
                        }
                        saida.append(&mut letras);
                        saida.append(&mut tracos);
                    }
                }
            }
            Tipo::Barra(b) => desenhar_barra(b, e, caixa, opac, ctx, saida),
            Tipo::Alternar(a) => {
                let ligado = ctx
                    .estado
                    .get("vars")
                    .and_then(|v| v.get(&a.variavel))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                // No meio da transição o trilho ligado aparece aos poucos por cima do desligado.
                let k = match passo.knobs.get(&e.indice) {
                    Some(&(t, _)) if a.duracao > 0.0 => t * t * (3.0 - 2.0 * t),
                    _ => f32::from(u8::from(ligado)),
                };
                if k > 0.0 {
                    // O trilho ligado repete a forma do estilo com as cores de `ligado`.
                    let est = Estilo {
                        sombra: if k < 1.0 { None } else { estilo.sombra.clone() },
                        ..sobrepor(&estilo, &a.ligado)
                    };
                    desenhar_forma(&est, caixa, opac * k, saida);
                }
                let d = (caixa.h - 4.0).max(1.0);
                let x = caixa.x + 2.0 + (caixa.w - d - 4.0) * k;
                let (meio, d) = ((x + d / 2.0, caixa.y + 2.0 + d / 2.0), d * a.bola.tamanho);
                let botao = Estilo {
                    cor: Some(a.cor_botao),
                    raio: Some(d / 2.0),
                    imagem: a.bola.imagem.clone(),
                    ..Estilo::default()
                };
                desenhar_forma(
                    &botao,
                    RetF {
                        x: meio.0 - d / 2.0,
                        y: meio.1 - d / 2.0,
                        w: d,
                        h: d,
                    },
                    opac,
                    saida,
                );
            }
            Tipo::Joystick(j) => {
                // Aparência padrão: base cinza transparente e bolinha branca; `estilo` troca a base.
                let d = caixa.w.min(caixa.h);
                let centro = (caixa.x + caixa.w / 2.0, caixa.y + caixa.h / 2.0);
                let base_r = RetF {
                    x: centro.0 - d / 2.0,
                    y: centro.1 - d / 2.0,
                    w: d,
                    h: d,
                };
                if e.estilo.cor.is_none() && e.estilo.borda.is_none() && e.estilo.imagem.is_none() {
                    let base = Estilo {
                        cor: Some(Cor(150, 150, 160)),
                        raio: Some(d / 2.0),
                        borda: Some((2.0, Cor(230, 230, 240))),
                        ..Estilo::default()
                    };
                    desenhar_forma(&base, base_r, opac * 0.4, saida);
                }
                let (kx, ky) = passo.knobs.get(&e.indice).copied().unwrap_or((0.0, 0.0));
                let kd = d * 0.45 * j.bola.tamanho;
                // O curso é o de sempre: mudar o desenho não muda o controle.
                let alcance = d * 0.275;
                let botao = Estilo {
                    cor: Some(j.cor_botao),
                    raio: Some(kd / 2.0),
                    imagem: j.bola.imagem.clone(),
                    ..Estilo::default()
                };
                desenhar_forma(
                    &botao,
                    RetF {
                        x: centro.0 + kx * alcance - kd / 2.0,
                        y: centro.1 + ky * alcance - kd / 2.0,
                        w: kd,
                        h: kd,
                    },
                    if j.bola.imagem.is_some() {
                        opac
                    } else {
                        opac * 0.85
                    },
                    saida,
                );
            }
            Tipo::Slider(sl) => {
                let v = ctx
                    .estado
                    .get("vars")
                    .and_then(|vs| vs.get(&sl.variavel))
                    .and_then(Value::as_f64)
                    .unwrap_or(sl.min);
                let frac = ((v - sl.min) / (sl.max - sl.min)).clamp(0.0, 1.0) as f32;
                if frac > 0.0 {
                    let pre = Estilo {
                        raio: sl.preenchimento.raio.or(estilo.raio),
                        sombra: None,
                        ..sl.preenchimento.clone()
                    };
                    desenhar_forma(
                        &pre,
                        RetF {
                            x: caixa.x,
                            y: caixa.y,
                            w: (caixa.w * frac).max(1.0),
                            h: caixa.h,
                        },
                        opac,
                        saida,
                    );
                }
                let d = (caixa.h + 8.0) * sl.bola.tamanho;
                let botao = Estilo {
                    cor: Some(sl.cor_botao),
                    raio: Some(d / 2.0),
                    borda: sl.bola.imagem.is_none().then_some((2.0, Cor(40, 40, 60))),
                    imagem: sl.bola.imagem.clone(),
                    ..Estilo::default()
                };
                desenhar_forma(
                    &botao,
                    RetF {
                        x: caixa.x + caixa.w * frac - d / 2.0,
                        y: caixa.y + caixa.h / 2.0 - d / 2.0,
                        w: d,
                        h: d,
                    },
                    opac,
                    saida,
                );
            }
        }
        if e.filhos.is_empty() {
            continue;
        }
        if e.recorta {
            let novo = match recorte {
                Some(r) => interseccao(r, caixa),
                None => Some(caixa),
            };
            let Some(novo) = novo else { continue };
            // Rolagem: os filhos andam para cima dentro da caixa (que continua a cortá-los).
            let mut origem = caixa;
            if let Some(ch) = e.conteudo {
                let ch = match (e.conteudo_auto, e.layout) {
                    (true, Some(l)) => medir_layout(&e.filhos, l, caixa, passo),
                    _ => ch,
                };
                let max = (ch - caixa.h).max(0.0);
                let off = passo
                    .rolagem
                    .get(&e.indice)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(0.0, max);
                origem.y -= off;
                passo.areas.push(AreaRolagem {
                    indice: e.indice,
                    area: novo,
                    max,
                });
            }
            saida.push(Cmd::Recorte(Some(novo)));
            percorrer(&e.filhos, origem, opac, Some(novo), e.layout, passo, saida);
            saida.push(Cmd::Recorte(recorte));
        } else {
            percorrer(&e.filhos, caixa, opac, recorte, e.layout, passo, saida);
        }
    }
}

/// Anda `dt` segundos a passagem de cada interruptor com `duracao` (0 = desligado, 1 = ligado) em `passos`, por índice.
/// Quem aparece pela primeira vez já começa no lugar.
pub fn avancar_interruptores(
    elementos: &[Elemento],
    estado: &Value,
    dt: f32,
    passos: &mut HashMap<usize, (f32, f32)>,
) {
    for e in elementos {
        if let Tipo::Alternar(a) = &e.tipo {
            if a.duracao > 0.0 {
                let ligado = estado
                    .get("vars")
                    .and_then(|v| v.get(&a.variavel))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let alvo = f32::from(u8::from(ligado));
                let k = &mut passos.entry(e.indice).or_insert((alvo, 0.0)).0;
                let anda = dt / a.duracao;
                *k += (alvo - *k).clamp(-anda, anda);
            }
        }
        avancar_interruptores(&e.filhos, estado, dt, passos);
    }
}

/// Um elemento clicável na tela neste quadro (já recortado pelos pais).
#[derive(Debug, Clone, PartialEq)]
pub struct Alvo {
    /// Ordem da interface na pilha: 0 = `estado.interface`, depois as nomeadas abertas.
    pub camada: usize,
    pub indice: usize,
    pub id: String,
    pub area: RetF,
    /// Se for um slider: variável, faixa e o trilho inteiro (sem recorte) onde o valor é medido.
    pub slider: Option<(String, f64, f64, f64, RetF)>,
    /// Controle de jogo: `Some(nome)` = botão de entrada; joystick = `"@joystick"`.
    pub entrada: Option<String>,
    /// Só joystick: o que ele escreve e se move o personagem.
    pub joy: Option<JoyConfig>,
    pub toque: Option<Toque>,
}

/// Quem está sob o ponteiro e quem está sendo apertado (para os estilos `hover` e `pressionado`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Interacao {
    pub sobre: Option<usize>,
    pub pressionado: Option<usize>,
    /// Teclado/mouse em uso: some quem tem `some_com_teclado`.
    pub teclado: bool,
    /// Aparelho de toque (celular): decide quem tem `so_em`.
    pub celular: bool,
}

pub struct Montagem {
    pub cmds: Vec<Cmd>,
    pub alvos: Vec<Alvo>,
    pub areas: Vec<AreaRolagem>,
}

/// Monta os comandos de desenho da interface para a tela de `area` pixels lógicos.
pub fn montar(
    elementos: &[Elemento],
    ctx: &Contexto,
    area: (f32, f32),
    inter: &Interacao,
    rolagem: &HashMap<usize, f32>,
    knobs: &HashMap<usize, (f32, f32)>,
) -> Montagem {
    let mut cmds = Vec::new();
    let tela = RetF {
        x: 0.0,
        y: 0.0,
        w: area.0,
        h: area.1,
    };
    let mut passo = Passo {
        ctx,
        inter,
        rolagem,
        knobs,
        alvos: Vec::new(),
        areas: Vec::new(),
    };
    percorrer(elementos, tela, 1.0, None, None, &mut passo, &mut cmds);
    Montagem {
        cmds,
        alvos: passo.alvos,
        areas: passo.areas,
    }
}

/// Estado do ponteiro sobre a interface: devolve os eventos `entrou`, `saiu` e `clicou` de cada elemento.
#[derive(Debug, Default)]
pub struct Ponteiro {
    pub alvos: Vec<Alvo>,
    pub areas: Vec<AreaRolagem>,
    /// Quanto cada elemento que rola já foi rolado (pixels), pelo índice do elemento.
    pub rolagem: HashMap<usize, f32>,
    pub inter: Interacao,
    id_sobre: Option<String>,
    id_apertado: Option<String>,
    ultimo: (f32, f32),
    arrasto: Option<Arrasto>,
    /// Slider em arrasto (índice do alvo na lista `alvos`, pelo id).
    slider_ativo: Option<String>,
    /// Valores novos para escrever em variáveis (sliders): o jogo esvazia isto a cada quadro.
    pub ajustes: Vec<(String, f64)>,
    /// Há quanto tempo o apertado está apertado, e se já valeu (`segurou` ou `repetir`).
    apertado_ha: (f32, bool),
    /// Elementos à espera: id -> segundos que faltam.
    esperas: HashMap<String, f32>,
    /// Eventos atrasados: id, tipo e segundos que faltam.
    atrasados: Vec<(String, &'static str, f32)>,
}

#[derive(Debug, Clone, Copy)]
struct Arrasto {
    indice: usize,
    partiu: (f32, f32),
    ativo: bool,
}

/// Quanto o ponteiro precisa andar apertado para virar arrastar (e deixar de ser clique).
const LIMIAR_ARRASTO: f32 = 8.0;

pub type EventoUi = (String, &'static str);

impl Ponteiro {
    fn achar(&self, p: (f32, f32)) -> Option<&Alvo> {
        // O último desenhado fica por cima.
        self.alvos.iter().rev().find(|a| {
            p.0 >= a.area.x
                && p.0 < a.area.x + a.area.w
                && p.1 >= a.area.y
                && p.1 < a.area.y + a.area.h
        })
    }

    fn area_em(&self, p: (f32, f32)) -> Option<&AreaRolagem> {
        self.areas.iter().rev().find(|a| {
            p.0 >= a.area.x
                && p.0 < a.area.x + a.area.w
                && p.1 >= a.area.y
                && p.1 < a.area.y + a.area.h
        })
    }

    fn rolar_indice(&mut self, indice: usize, dy: f32) {
        let Some(max) = self
            .areas
            .iter()
            .find(|a| a.indice == indice)
            .map(|a| a.max)
        else {
            return;
        };
        let e = self.rolagem.entry(indice).or_insert(0.0);
        *e = (*e + dy).clamp(0.0, max);
    }

    /// Roda do mouse: `dy` positivo rola o conteúdo para cima (mostra o que está embaixo).
    pub fn roda(&mut self, dy: f32) {
        if let Some(i) = self.area_em(self.ultimo).map(|a| a.indice) {
            self.rolar_indice(i, dy);
        }
    }

    fn ajustar_slider(&mut self, id: &str, p: (f32, f32)) {
        let Some((var, min, max, passo, trilho)) = self
            .alvos
            .iter()
            .find(|a| a.id == id)
            .and_then(|a| a.slider.clone())
        else {
            return;
        };
        let frac = f64::from(((p.0 - trilho.x) / trilho.w).clamp(0.0, 1.0));
        let mut v = min + frac * (max - min);
        if passo > 0.0 {
            v = (min + ((v - min) / passo).round() * passo).clamp(min, max);
        }
        self.ajustes.push((var, v));
    }

    fn toque_de(&self, id: &str) -> Option<&Toque> {
        self.alvos
            .iter()
            .find(|a| a.id == id)
            .and_then(|a| a.toque.as_ref())
    }

    /// O elemento valeu: respeita a espera e o atraso dele.
    fn valer(&mut self, id: String, tipo: &'static str, ev: &mut Vec<EventoUi>) {
        if self.esperas.contains_key(&id) {
            return;
        }
        let (espera, atraso) = self
            .toque_de(&id)
            .map_or((0.0, 0.0), |t| (t.espera, t.atraso));
        if espera > 0.0 {
            self.esperas.insert(id.clone(), espera);
        }
        if atraso > 0.0 {
            self.atrasados.push((id, tipo, atraso));
        } else {
            ev.push((id, tipo));
        }
    }

    /// Tempo real que passou: segurar, repetir, esperas e atrasos.
    pub fn passo(&mut self, dt: f32) -> Vec<EventoUi> {
        let mut ev = Vec::new();
        self.atrasados.retain_mut(|(id, tipo, falta)| {
            *falta -= dt;
            if *falta <= 0.0 {
                ev.push((std::mem::take(id), *tipo));
            }
            *falta > 0.0
        });
        let com_progresso: Vec<(String, String, f32)> = self
            .alvos
            .iter()
            .filter_map(|a| {
                let t = a.toque.as_ref()?;
                Some((a.id.clone(), t.progresso.clone()?, t.espera))
            })
            .collect();
        self.esperas.retain(|_, falta| {
            *falta -= dt;
            *falta > 0.0
        });
        let mut segurando = None;
        // Sair de cima do elemento sem soltar interrompe: conta outra vez se voltar.
        if let Some(id) = self.id_apertado.clone() {
            let em_cima = self.id_sobre.as_ref() == Some(&id);
            if let Some(t) = self.toque_de(&id).cloned() {
                let (ha, valeu) = self.apertado_ha;
                if !em_cima {
                    self.apertado_ha.0 = 0.0;
                } else if !self.esperas.contains_key(&id) || ha > 0.0 {
                    self.apertado_ha.0 = ha + dt;
                    if t.segurar > 0.0 && !valeu {
                        segurando = Some((id.clone(), (self.apertado_ha.0 / t.segurar).min(1.0)));
                        if self.apertado_ha.0 >= t.segurar {
                            self.apertado_ha.1 = true;
                            self.valer(id, "segurou", &mut ev);
                        }
                    } else if t.repetir > 0.0 && self.apertado_ha.0 >= t.repetir {
                        self.apertado_ha.0 -= t.repetir;
                        self.valer(id, "clicou", &mut ev);
                    }
                }
            }
        }
        for (id, var, espera) in com_progresso {
            let v = match (&segurando, self.esperas.get(&id)) {
                (Some((s, k)), _) if *s == id => *k,
                (_, Some(falta)) if espera > 0.0 => 1.0 - falta / espera,
                _ if espera > 0.0 => 1.0,
                _ => 0.0,
            };
            self.ajustes.push((var, f64::from(v)));
        }
        ev
    }

    /// Quem está à espera agora, pelo índice (para desenhar meio apagado).
    pub fn esperando(&self) -> impl Iterator<Item = usize> + '_ {
        self.alvos
            .iter()
            .filter(|a| self.esperas.contains_key(&a.id))
            .map(|a| a.indice)
    }

    /// Cena nova: nada fica à espera nem atrasado.
    pub fn cena_nova(&mut self) {
        self.limpar();
        self.esperas.clear();
        self.atrasados.clear();
    }

    /// Mouse (ou dedo) passou por `p`.
    pub fn mover(&mut self, p: (f32, f32)) -> Vec<EventoUi> {
        let anterior = self.ultimo;
        self.ultimo = p;
        if let Some(id) = self.slider_ativo.clone() {
            self.ajustar_slider(&id, p);
        }
        if let Some(a) = &mut self.arrasto {
            let (indice, partiu) = (a.indice, a.partiu);
            if !a.ativo && (p.0 - partiu.0).hypot(p.1 - partiu.1) > LIMIAR_ARRASTO {
                a.ativo = true;
                // Virou arrastar: o aperto não é mais um clique.
                self.id_apertado = None;
                self.inter.pressionado = None;
            }
            if self.arrasto.is_some_and(|a| a.ativo) {
                self.rolar_indice(indice, anterior.1 - p.1);
            }
        }
        let novo = self.achar(p).map(|a| (a.indice, a.id.clone()));
        let mut ev = Vec::new();
        if novo.as_ref().map(|n| &n.1) != self.id_sobre.as_ref() {
            if let Some(antigo) = self.id_sobre.take() {
                ev.push((antigo, "saiu"));
            }
            if let Some((_, id)) = &novo {
                ev.push((id.clone(), "entrou"));
            }
        }
        self.id_sobre = novo.as_ref().map(|n| n.1.clone());
        self.inter.sobre = novo.map(|n| n.0);
        ev
    }

    /// Botão apertado em `p`.
    pub fn apertar(&mut self, p: (f32, f32)) -> Vec<EventoUi> {
        let mut ev = self.mover(p);
        self.inter.pressionado = self.inter.sobre;
        self.id_apertado = self.id_sobre.clone();
        self.apertado_ha = (0.0, false);
        if let Some(id) = self.id_apertado.clone() {
            ev.push((id.clone(), "apertou"));
            if self.toque_de(&id).is_some_and(|t| t.repetir > 0.0) {
                self.apertado_ha.1 = true;
                self.valer(id, "clicou", &mut ev);
            }
        }
        // Slider sob o ponteiro: começa a arrastar o valor (e não rola a lista que o contém).
        if let Some(id) = self
            .achar(p)
            .filter(|a| a.slider.is_some())
            .map(|a| a.id.clone())
        {
            self.ajustar_slider(&id, p);
            self.slider_ativo = Some(id);
            self.arrasto = None;
            return ev;
        }
        self.arrasto = self.area_em(p).map(|a| Arrasto {
            indice: a.indice,
            partiu: p,
            ativo: false,
        });
        ev
    }

    /// Botão solto em `p`: é clique se soltou sobre o mesmo elemento em que apertou.
    pub fn soltar(&mut self, p: (f32, f32)) -> Vec<EventoUi> {
        let mut ev = self.mover(p);
        let apertado = self.id_apertado.take();
        self.arrasto = None;
        self.slider_ativo = None;
        self.inter.pressionado = None;
        let ja_valeu = std::mem::take(&mut self.apertado_ha).1;
        if let Some(a) = apertado {
            ev.push((a.clone(), "soltou"));
            if self.id_sobre.as_ref() == Some(&a) && !ja_valeu {
                self.valer(a, "clicou", &mut ev);
            }
        }
        ev
    }

    /// Nada fica em cima nem apertado (dedo levantado, menu aberto, troca de cena).
    pub fn limpar(&mut self) -> Vec<EventoUi> {
        let ev = self
            .id_sobre
            .take()
            .map(|i| (i, "saiu"))
            .into_iter()
            .collect();
        self.id_apertado = None;
        self.arrasto = None;
        self.slider_ativo = None;
        self.inter = Interacao::default();
        self.alvos.clear();
        self.areas.clear();
        ev
    }

    /// O dedo saiu da tela: só o `sobre` some (o clique já foi decidido no `soltar`).
    pub fn limpar_sobre(&mut self) -> Vec<EventoUi> {
        self.inter.sobre = None;
        self.id_sobre
            .take()
            .map(|i| (i, "saiu"))
            .into_iter()
            .collect()
    }

    /// Há algum elemento clicável sob o ponteiro (cursor de mãozinha).
    pub fn sobre_algo(&self) -> bool {
        self.id_sobre.is_some()
    }
}

/// Controles de jogo feitos na interface (`entrada` e `joystick`): vários dedos ao mesmo tempo, cada um preso ao
/// elemento em que encostou até levantar.
#[derive(Debug, Default)]
pub struct EntradasUi {
    alvos: Vec<Alvo>,
    /// Clicáveis (não controles) de interfaces nomeadas: tapam os controles das camadas de baixo.
    tampas: Vec<(usize, RetF)>,
    dedos: Vec<(i64, usize)>,
    /// Botões livres tocados e já soltos antes de um passo do jogo ler o estado (toque rápido): valem por um passo.
    tocados: Vec<String>,
    /// Posição do botão de cada joystick, de -1 a 1 (para desenhar e para virar o eixo).
    pub knobs: HashMap<usize, (f32, f32)>,
}

/// O que um joystick escreve nas variáveis neste passo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JoyLeitura {
    pub x: f32,
    pub y: f32,
    pub ativo: bool,
    pub angulo: Option<f64>,
    pub forca: f32,
}

/// Nomes de `entrada` que o motor trata sozinho (não viram `botao_<nome>`).
pub(crate) const NOMES_PROPRIOS: [&str; 6] =
    ["esquerda", "direita", "cima", "baixo", "acao", "@joystick"];

/// Abaixo disto (fração do raio) o joystick não move o personagem.
const ZONA_MORTA_UI: f32 = 0.2;

impl EntradasUi {
    pub fn tem_alvos(&self) -> bool {
        !self.alvos.is_empty()
    }

    /// Atualiza a lista de controles do quadro. Dedo preso a um controle que sumiu é solto.
    pub fn definir_alvos(&mut self, alvos: &[Alvo]) {
        self.alvos = alvos
            .iter()
            .filter(|a| a.entrada.is_some())
            .cloned()
            .collect();
        self.tampas = alvos
            .iter()
            .filter(|a| a.entrada.is_none() && a.camada > 0)
            .map(|a| (a.camada, a.area))
            .collect();
        let existem: Vec<usize> = self.alvos.iter().map(|a| a.indice).collect();
        self.dedos.retain(|(_, i)| existem.contains(i));
        self.knobs.retain(|i, _| existem.contains(i));
    }

    fn alvo_em(&self, p: (f32, f32)) -> Option<&Alvo> {
        let dentro = |r: &RetF| p.0 >= r.x && p.0 < r.x + r.w && p.1 >= r.y && p.1 < r.y + r.h;
        self.alvos
            .iter()
            .rev()
            .find(|a| dentro(&a.area))
            .filter(|a| !self.tampas.iter().any(|(c, r)| *c > a.camada && dentro(r)))
    }

    fn mexer_joystick(&mut self, indice: usize, p: (f32, f32)) {
        let Some(a) = self.alvos.iter().find(|a| a.indice == indice) else {
            return;
        };
        let (cx, cy) = (a.area.x + a.area.w / 2.0, a.area.y + a.area.h / 2.0);
        let r = a.area.w.min(a.area.h) / 2.0;
        let (mut dx, mut dy) = ((p.0 - cx) / r, (p.1 - cy) / r);
        let m = dx.hypot(dy);
        if m > 1.0 {
            dx /= m;
            dy /= m;
        }
        self.knobs.insert(indice, (dx, dy));
    }

    /// Dedo (ou botão do mouse, com id -1) encostou em `p`. `true` = pegou um controle (o evento é consumido).
    pub fn baixo(&mut self, id: i64, p: (f32, f32)) -> bool {
        if self.dedos.iter().any(|(d, _)| *d == id) {
            return true;
        }
        let Some((indice, joy)) = self
            .alvo_em(p)
            .map(|a| (a.indice, a.entrada.as_deref() == Some("@joystick")))
        else {
            return false;
        };
        self.dedos.push((id, indice));
        if joy {
            self.mexer_joystick(indice, p);
        } else if let Some(n) = self
            .alvos
            .iter()
            .find(|a| a.indice == indice)
            .and_then(|a| a.entrada.as_deref())
            .filter(|n| !NOMES_PROPRIOS.contains(n))
        {
            // O dedo pode subir antes do próximo passo (aparelho lento): o toque não pode se perder.
            if !self.tocados.iter().any(|x| x == n) {
                self.tocados.push(n.to_string());
            }
        }
        true
    }

    pub fn mover(&mut self, id: i64, p: (f32, f32)) -> bool {
        let Some(&(_, indice)) = self.dedos.iter().find(|(d, _)| *d == id) else {
            return false;
        };
        if self.knobs.contains_key(&indice)
            || self
                .alvos
                .iter()
                .any(|a| a.indice == indice && a.entrada.as_deref() == Some("@joystick"))
        {
            self.mexer_joystick(indice, p);
        }
        true
    }

    pub fn cima(&mut self, id: i64) -> bool {
        let Some(pos) = self.dedos.iter().position(|(d, _)| *d == id) else {
            return false;
        };
        let (_, indice) = self.dedos.remove(pos);
        if !self.dedos.iter().any(|(_, i)| *i == indice) {
            self.knobs.remove(&indice);
        }
        true
    }

    /// Chamado depois de cada passo do jogo ler `estado()`: o toque rápido já valeu um passo.
    pub fn passo_lido(&mut self) {
        self.tocados.clear();
    }

    /// Posições para desenhar no modo celular: joystick que anda e não está com um dedo acompanha o teclado.
    pub fn knobs_com_teclado(&self, eixo: (f32, f32)) -> HashMap<usize, (f32, f32)> {
        let mut k = self.knobs.clone();
        for a in &self.alvos {
            let anda =
                a.entrada.as_deref() == Some("@joystick") && a.joy.as_ref().is_none_or(|j| j.mover);
            if anda && !self.dedos.iter().any(|(_, i)| *i == a.indice) {
                k.insert(a.indice, eixo);
            }
        }
        k
    }

    pub fn solta_tudo(&mut self) {
        self.tocados.clear();
        self.dedos.clear();
        self.knobs.clear();
    }

    /// (esquerda, direita, cima, baixo), ação, eixo dos joysticks e nomes livres apertados agora.
    #[allow(clippy::type_complexity)]
    pub fn estado(&self) -> ([bool; 4], bool, (f32, f32), Vec<String>) {
        let (mut dirs, mut acao, mut botoes) = ([false; 4], false, Vec::new());
        let (mut ex, mut ey) = (0.0f32, 0.0f32);
        for (_, indice) in &self.dedos {
            let Some(a) = self.alvos.iter().find(|a| a.indice == *indice) else {
                continue;
            };
            match a.entrada.as_deref() {
                Some("esquerda") => dirs[0] = true,
                Some("direita") => dirs[1] = true,
                Some("cima") => dirs[2] = true,
                Some("baixo") => dirs[3] = true,
                Some("acao") => acao = true,
                Some("@joystick") => {
                    let (kx, ky) = self.knobs.get(indice).copied().unwrap_or((0.0, 0.0));
                    let zona = a.joy.as_ref().map_or(ZONA_MORTA_UI, |j| j.zona);
                    if a.joy.as_ref().is_none_or(|j| j.mover) && kx.hypot(ky) >= zona {
                        ex += kx;
                        ey += ky;
                    }
                }
                Some(n) if !botoes.iter().any(|b| b == n) => botoes.push(n.to_string()),
                Some(_) => {}
                None => {}
            }
        }
        for n in &self.tocados {
            if !botoes.iter().any(|b| b == n) {
                botoes.push(n.clone());
            }
        }
        let m = ex.hypot(ey);
        if m > 1.0 {
            ex /= m;
            ey /= m;
        }
        (dirs, acao, (ex, ey), botoes)
    }

    /// Leitura de cada joystick que tem `vars`: o que escrever agora. Fora da zona morta, `x`/`y` vão de -1 a 1
    /// (y para baixo, como a tela), `angulo` em graus (0 = direita, 90 = baixo) e `forca` de 0 a 1.
    /// Solto, `ativo` fica falso e `x`, `y` e `forca` voltam a 0 (o `angulo` guarda a última direção).
    pub fn joysticks_vars(&self) -> Vec<(JoyVars, JoyLeitura)> {
        let mut v = Vec::new();
        for a in &self.alvos {
            let Some(j) = a.joy.as_ref().filter(|j| !j.vars.vazio()) else {
                continue;
            };
            let segurado = self.dedos.iter().any(|(_, i)| *i == a.indice);
            let (kx, ky) = self.knobs.get(&a.indice).copied().unwrap_or((0.0, 0.0));
            let forca = kx.hypot(ky);
            let ativo = segurado && forca >= j.zona;
            let l = if ativo {
                JoyLeitura {
                    x: kx,
                    y: ky,
                    ativo,
                    angulo: Some(f64::from(ky.atan2(kx).to_degrees())),
                    forca,
                }
            } else {
                JoyLeitura {
                    x: 0.0,
                    y: 0.0,
                    ativo: false,
                    angulo: None,
                    forca: 0.0,
                }
            };
            v.push((j.vars.clone(), l));
        }
        v
    }

    /// Todos os joysticks da tela, para a mira.
    pub fn puxados(&self) -> Vec<crate::mira::Puxado> {
        self.alvos
            .iter()
            .filter_map(|a| {
                let j = a.joy.as_ref()?;
                let (kx, ky) = self.knobs.get(&a.indice).copied().unwrap_or((0.0, 0.0));
                let puxado = self.dedos.iter().any(|(_, i)| *i == a.indice)
                    && kx.hypot(ky) >= j.zona.max(0.05);
                Some(crate::mira::Puxado {
                    id: a.id.clone(),
                    move_jogador: j.mover,
                    angulo: puxado.then(|| f64::from(ky.atan2(kx))),
                })
            })
            .collect()
    }

    /// Nomes livres de botão que existem na tela (para zerar `botao_<nome>` quando soltos).
    pub fn nomes_livres(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for a in &self.alvos {
            if let Some(n) = a.entrada.as_deref() {
                if !NOMES_PROPRIOS.contains(&n) && !v.iter().any(|x| x == n) {
                    v.push(n.to_string());
                }
            }
        }
        v
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn estado(interface: Value) -> Value {
        json!({"vars": {"pontos": 7, "vida": 40, "vida_max": 80, "nome": "ana"}, "interface": interface})
    }

    fn montar_json(interface: Value) -> Vec<Cmd> {
        let e = estado(interface);
        let els = ler(&e).unwrap();
        let fontes = HashMap::new();
        montar(
            &els,
            &Contexto {
                estado: &e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &Interacao::default(),
            &HashMap::new(),
            &HashMap::new(),
        )
        .cmds
    }

    fn rets(c: &[Cmd]) -> Vec<(Cor, u8, RetF)> {
        c.iter()
            .filter_map(|c| match c {
                Cmd::Ret(cor, a, r) => Some((*cor, *a, *r)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn sem_interface_nada() {
        assert!(ler(&json!({})).unwrap().is_empty());
    }

    #[test]
    fn painel_liso_vira_um_retangulo_na_ancora_certa() {
        let c = montar_json(json!([
            {"tipo":"painel","ancora":"centro","w":200,"h":100,"estilo":{"cor":[10,20,30]}}]));
        assert_eq!(
            rets(&c),
            vec![(
                Cor(10, 20, 30),
                255,
                RetF {
                    x: 300.0,
                    y: 175.0,
                    w: 200.0,
                    h: 100.0
                }
            )]
        );
        let c = montar_json(json!([
            {"tipo":"painel","ancora":"base_dir","x":-10,"y":-10,"w":50,"h":20,"estilo":{"cor":[1,1,1]}}]));
        assert_eq!(
            rets(&c)[0].2,
            RetF {
                x: 740.0,
                y: 420.0,
                w: 50.0,
                h: 20.0
            }
        );
    }

    #[test]
    fn filhos_se_ancoram_no_pai() {
        let c = montar_json(json!([
            {"tipo":"painel","x":100,"y":50,"w":200,"h":100,"estilo":{"cor":[1,1,1]},
             "filhos":[{"tipo":"painel","ancora":"base","y":-5,"w":40,"h":10,"estilo":{"cor":[2,2,2]}}]}]));
        let r = rets(&c);
        assert_eq!(
            r[1].2,
            RetF {
                x: 180.0,
                y: 135.0,
                w: 40.0,
                h: 10.0
            }
        );
    }

    #[test]
    fn opacidade_do_pai_vale_para_os_filhos() {
        let c = montar_json(json!([
            {"tipo":"painel","w":10,"h":10,"opacidade":0.5,"estilo":{"cor":[1,1,1]},
             "filhos":[{"tipo":"painel","w":10,"h":10,"opacidade":0.5,"estilo":{"cor":[2,2,2]}}]}]));
        let r = rets(&c);
        assert_eq!(r[0].1, 128);
        assert_eq!(r[1].1, 64);
    }

    #[test]
    fn alfa_do_estilo_so_afeta_o_preenchimento_e_nao_a_borda() {
        let c = montar_json(json!([
            {"tipo":"painel","w":40,"h":20,"estilo":{"cor":[0,0,0],"alfa":0.5,"raio":6,
              "borda":{"largura":1,"cor":[255,255,255]}}}]));
        // sem os pixels de borda suave, que têm opacidade parcial de propósito
        let r: Vec<_> = rets(&c)
            .into_iter()
            .filter(|x| x.2.w > 1.0 || x.2.h > 1.0)
            .collect();
        assert!(r.iter().filter(|x| x.0 == Cor(0, 0, 0)).all(|x| x.1 == 128));
        assert!(r
            .iter()
            .filter(|x| x.0 == Cor(255, 255, 255))
            .all(|x| x.1 == 255));
        assert!(r.iter().any(|x| x.0 == Cor(255, 255, 255)));
        let e = ler(&estado(
            json!([{"tipo":"painel","w":1,"h":1,"estilo":{"cor":[0,0,0],"alfa":2}}]),
        ))
        .unwrap_err();
        assert!(e.contains("alfa"), "{e}");
    }

    #[test]
    fn invisivel_e_condicao_escondem_o_elemento_e_os_filhos() {
        let c = montar_json(json!([
            {"tipo":"painel","w":10,"h":10,"visivel":false,"estilo":{"cor":[1,1,1]},
             "filhos":[{"tipo":"painel","w":5,"h":5,"estilo":{"cor":[2,2,2]}}]},
            {"tipo":"painel","w":10,"h":10,"se":[{"variavel":"pontos","op":">","valor":100}],"estilo":{"cor":[3,3,3]}},
            {"tipo":"painel","w":10,"h":10,"se":[{"variavel":"pontos","op":"==","valor":7}],"estilo":{"cor":[4,4,4]}}]));
        let r = rets(&c);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0, Cor(4, 4, 4));
    }

    #[test]
    fn gradiente_borda_e_sombra_geram_camadas_na_ordem() {
        let c = montar_json(json!([
            {"tipo":"painel","w":100,"h":40,"estilo":{"cor":[0,0,0],"cor2":[255,255,255],"raio":8,
              "borda":{"largura":2,"cor":[255,0,0]},"sombra":{"x":0,"y":4,"alfa":0.5}}}]));
        let r: Vec<_> = rets(&c)
            .into_iter()
            .filter(|x| x.2.w > 1.0 || x.2.h > 1.0)
            .collect();
        // Primeiro a sombra (preta, meio transparente), depois o miolo em gradiente, por último a borda.
        assert_eq!(r[0].0, Cor(0, 0, 0));
        assert_eq!(r[0].1, 128);
        assert!(r[0].2.y >= 4.0);
        let borda_ini = r.iter().position(|x| x.0 == Cor(255, 0, 0)).unwrap();
        assert!(borda_ini > 1);
        let miolo: Vec<_> = r[1..borda_ini].iter().map(|x| x.0 .0).collect();
        assert!(miolo.windows(2).all(|w| w[1] >= w[0]), "gradiente cresce");
        assert!(miolo.len() > 4);
        assert!(r[borda_ini..].iter().all(|x| x.0 == Cor(255, 0, 0)));
    }

    #[test]
    fn barra_enche_pela_fracao_em_cada_direcao() {
        let barra = |dir: &str| {
            montar_json(json!([
                {"tipo":"barra","valor":"vida","max":"vida_max","direcao":dir,"w":100,"h":20,
                 "preenchimento":{"cor":[9,9,9]}}]))
        };
        assert_eq!(
            rets(&barra("direita"))[0].2,
            RetF {
                x: 0.0,
                y: 0.0,
                w: 50.0,
                h: 20.0
            }
        );
        assert_eq!(
            rets(&barra("esquerda"))[0].2,
            RetF {
                x: 50.0,
                y: 0.0,
                w: 50.0,
                h: 20.0
            }
        );
        assert_eq!(
            rets(&barra("baixo"))[0].2,
            RetF {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 10.0
            }
        );
        assert_eq!(
            rets(&barra("cima"))[0].2,
            RetF {
                x: 0.0,
                y: 10.0,
                w: 100.0,
                h: 10.0
            }
        );
        // Vazia ou com max inválido: nada de enchimento.
        let vazia = montar_json(json!([
            {"tipo":"barra","valor":0,"max":10,"w":100,"h":20}]));
        assert!(rets(&vazia).is_empty());
        let max0 = montar_json(json!([{"tipo":"barra","valor":5,"max":0,"w":100,"h":20}]));
        assert!(rets(&max0).is_empty());
        // Mais que o máximo trava em 100%.
        let cheia = montar_json(json!([{"tipo":"barra","valor":500,"max":10,"w":100,"h":20}]));
        assert_eq!(rets(&cheia)[0].2.w, 100.0);
    }

    #[test]
    fn texto_de_pixels_expande_variaveis_e_alinha() {
        let c = montar_json(json!([
            {"tipo":"painel","w":400,"h":50,"filhos":[
              {"tipo":"texto","texto":"Oi {nome} {pontos}","w":400,"alinhar":"centro","cor":[5,6,7]}]}]));
        let r = rets(&c);
        assert!(!r.is_empty() && r.iter().all(|x| x.0 == Cor(5, 6, 7)));
        let (min_x, max_x) = r.iter().fold((f32::MAX, f32::MIN), |a, x| {
            (a.0.min(x.2.x), a.1.max(x.2.x + x.2.w))
        });
        let meio = (min_x + max_x) / 2.0;
        assert!((meio - 200.0).abs() < 8.0, "centrado: {meio}");
        // Mais variáveis, mais largura.
        let esq = montar_json(json!([
            {"tipo":"texto","texto":"abc","w":800,"alinhar":"esq"}]));
        assert!(rets(&esq).iter().all(|x| x.2.x < 30.0));
        let dir = montar_json(json!([
            {"tipo":"texto","texto":"abc","w":800,"alinhar":"dir"}]));
        assert!(rets(&dir).iter().all(|x| x.2.x > 700.0));
    }

    #[test]
    fn texto_sem_largura_abraca_o_texto_e_a_ancora_funciona() {
        let c = montar_json(json!([
            {"tipo":"painel","w":400,"h":50,"filhos":[
              {"tipo":"texto","texto":"abc","ancora":"dir","x":-10}]}]));
        let r = rets(&c);
        let max_x = r.iter().map(|x| x.2.x + x.2.w).fold(0.0, f32::max);
        assert!((max_x - 390.0).abs() < 8.0, "{max_x}");
    }

    #[test]
    fn recorte_liga_e_desliga_e_nao_sai_do_pai() {
        let c = montar_json(json!([
            {"tipo":"painel","x":100,"y":100,"w":200,"h":100,"recorta":true,"filhos":[
              {"tipo":"painel","x":150,"w":200,"h":50,"estilo":{"cor":[1,1,1]}}]}]));
        assert_eq!(
            c[0],
            Cmd::Recorte(Some(RetF {
                x: 100.0,
                y: 100.0,
                w: 200.0,
                h: 100.0
            }))
        );
        assert!(matches!(c[1], Cmd::Ret(..)));
        assert_eq!(c[2], Cmd::Recorte(None));
        // Recortes aninhados se interseccionam e o fim volta ao recorte do pai.
        let c = montar_json(json!([
            {"tipo":"painel","w":100,"h":100,"recorta":true,"filhos":[
              {"tipo":"painel","x":60,"y":60,"w":100,"h":100,"recorta":true,"filhos":[
                {"tipo":"painel","w":10,"h":10,"estilo":{"cor":[1,1,1]}}]}]}]));
        assert_eq!(
            c[1],
            Cmd::Recorte(Some(RetF {
                x: 60.0,
                y: 60.0,
                w: 40.0,
                h: 40.0
            }))
        );
        assert_eq!(
            c[3],
            Cmd::Recorte(Some(RetF {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 100.0
            }))
        );
        assert_eq!(c[4], Cmd::Recorte(None));
        // Filho recortável totalmente fora do pai não desenha nada.
        let c = montar_json(json!([
            {"tipo":"painel","w":100,"h":100,"recorta":true,"filhos":[
              {"tipo":"painel","x":500,"y":500,"w":50,"h":50,"recorta":true,"filhos":[
                {"tipo":"painel","w":10,"h":10,"estilo":{"cor":[1,1,1]}}]}]}]));
        assert_eq!(c.len(), 2, "só o recorte do pai: {c:?}");
    }

    #[test]
    fn contrato_ruim_e_recusado_com_mensagem() {
        let ruim = |i: Value| ler(&estado(i)).unwrap_err();
        assert!(ruim(json!({})).contains("lista"));
        assert!(ruim(json!([1])).contains("objeto"));
        assert!(ruim(json!([{"tipo":"tabela","w":1,"h":1}])).contains("tabela"));
        assert!(ruim(json!([{"w":1,"h":1}])).contains("tipo"));
        assert!(ruim(json!([{"tipo":"painel"}])).contains("`w` e `h`"));
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"cor":[1,2,3],"raio":2}])).contains("raio")
        );
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"ancora":"meio"}])).contains("ancora"));
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"opacidade":2}])).contains("opacidade"));
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"estilo":{"cor2":[1,2,3]}}])).contains("cor2")
        );
        assert!(ruim(
            json!([{"tipo":"painel","w":1,"h":1,"estilo":{"cor":[1,2,3],"gradiente":"x"}}])
        )
        .contains("gradiente"));
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"estilo":{"raio":257}}])).contains("raio")
        );
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"estilo":{"borda":{"largura":0}}}]))
                .contains("largura")
        );
        assert!(ruim(json!([{"tipo":"texto","texto":"{nada}"}])).contains("nada"));
        assert!(ruim(json!([{"tipo":"texto"}])).contains("texto"));
        assert!(ruim(json!([{"tipo":"texto","texto":"a","fonte":"x.png"}])).contains(".ttf"));
        assert!(ruim(json!([{"tipo":"texto","texto":"a","alinhar":"meio"}])).contains("alinhar"));
        assert!(ruim(json!([{"tipo":"barra","valor":"vida","max":10}])).contains("`w` e `h`"));
        assert!(
            ruim(json!([{"tipo":"barra","valor":"nada","max":10,"w":1,"h":1}])).contains("nada")
        );
        assert!(
            ruim(json!([{"tipo":"barra","valor":"nome","max":10,"w":1,"h":1}]))
                .contains("numérica")
        );
        assert!(ruim(json!([{"tipo":"barra","max":10,"w":1,"h":1}])).contains("valor"));
        assert!(ruim(
            json!([{"id":"a","tipo":"painel","w":1,"h":1},{"id":"a","tipo":"painel","w":1,"h":1}])
        )
        .contains("repetido"));
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"filhos":1}])).contains("lista"));
    }

    #[test]
    fn limites_de_elementos_e_de_niveis() {
        let muitos: Vec<Value> = (0..=MAX_ELEMENTOS)
            .map(|_| json!({"tipo":"painel","w":1,"h":1}))
            .collect();
        assert!(ler(&estado(json!(muitos))).unwrap_err().contains("1024"));
        let mut e = json!({"tipo":"painel","w":1,"h":1});
        for _ in 0..MAX_NIVEIS {
            e = json!({"tipo":"painel","w":1,"h":1,"filhos":[e]});
        }
        assert!(ler(&estado(json!([e]))).unwrap_err().contains("níveis"));
        let mut ok = json!({"tipo":"painel","w":1,"h":1});
        for _ in 0..MAX_NIVEIS - 1 {
            ok = json!({"tipo":"painel","w":1,"h":1,"filhos":[ok]});
        }
        assert!(ler(&estado(json!([ok]))).is_ok());
    }

    #[test]
    fn fontes_usadas_sem_repeticao() {
        let e = estado(json!([
            {"tipo":"texto","texto":"a","fonte":"fontes/a.ttf"},
            {"tipo":"painel","w":1,"h":1,"filhos":[
              {"tipo":"texto","texto":"b","fonte":"fontes/b.ttf"},
              {"tipo":"texto","texto":"c","fonte":"fontes/a.ttf"},
              {"tipo":"texto","texto":"d"}]}]));
        assert_eq!(
            fontes_usadas(&ler(&e).unwrap()),
            vec!["fontes/a.ttf", "fontes/b.ttf"]
        );
    }

    #[test]
    fn estado_muda_o_desenho_sem_reler_o_json() {
        let mut e = estado(
            json!([{"tipo":"barra","valor":"vida","max":100,"w":100,"h":10,
            "preenchimento":{"cor":[1,2,3]}}]),
        );
        let els = ler(&e).unwrap();
        let fontes = HashMap::new();
        let a = montar(
            &els,
            &Contexto {
                estado: &e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &Interacao::default(),
            &HashMap::new(),
            &HashMap::new(),
        )
        .cmds;
        e["vars"]["vida"] = json!(100);
        let b = montar(
            &els,
            &Contexto {
                estado: &e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &Interacao::default(),
            &HashMap::new(),
            &HashMap::new(),
        )
        .cmds;
        assert_eq!(rets(&a)[0].2.w, 40.0);
        assert_eq!(rets(&b)[0].2.w, 100.0);
    }

    fn montar_com(e: &Value, inter: Interacao) -> Montagem {
        let els = ler(e).unwrap();
        let fontes = HashMap::new();
        montar(
            &els,
            &Contexto {
                estado: e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &inter,
            &HashMap::new(),
            &HashMap::new(),
        )
    }

    fn botoes() -> Value {
        estado(json!([
            {"id":"a","tipo":"painel","x":10,"y":10,"w":100,"h":40,"clicavel":true,
             "estilo":{"cor":[10,10,10]},
             "hover":{"cor":[20,20,20],"opacidade":0.5},
             "pressionado":{"cor":[30,30,30]}},
            {"id":"b","tipo":"painel","x":200,"y":10,"w":100,"h":40,"clicavel":true,
             "estilo":{"cor":[1,1,1]}},
            {"id":"lista","tipo":"painel","x":0,"y":100,"w":100,"h":50,"recorta":true,"filhos":[
              {"id":"item","tipo":"painel","y":40,"w":100,"h":50,"clicavel":true,"estilo":{"cor":[5,5,5]}}]}]))
    }

    #[test]
    fn hover_e_pressionado_trocam_estilo_so_do_elemento() {
        let e = botoes();
        let normal = montar_com(&e, Interacao::default());
        assert_eq!(rets(&normal.cmds)[0].0, Cor(10, 10, 10));
        assert_eq!(normal.alvos.len(), 3);
        let h = montar_com(
            &e,
            Interacao {
                sobre: Some(0),
                pressionado: None,
                ..Interacao::default()
            },
        );
        assert_eq!(
            (rets(&h.cmds)[0].0, rets(&h.cmds)[0].1),
            (Cor(20, 20, 20), 128)
        );
        assert_eq!(rets(&h.cmds)[1].0, Cor(1, 1, 1));
        let p = montar_com(
            &e,
            Interacao {
                sobre: Some(0),
                pressionado: Some(0),
                ..Interacao::default()
            },
        );
        assert_eq!(rets(&p.cmds)[0].0, Cor(30, 30, 30));
        // Apertou mas o ponteiro saiu: volta ao normal.
        let fora = montar_com(
            &e,
            Interacao {
                sobre: None,
                pressionado: Some(0),
                ..Interacao::default()
            },
        );
        assert_eq!(rets(&fora.cmds)[0].0, Cor(10, 10, 10));
    }

    #[test]
    fn ponteiro_gera_entrou_saiu_e_clicou() {
        let e = botoes();
        let mut p = Ponteiro {
            alvos: montar_com(&e, Interacao::default()).alvos,
            ..Ponteiro::default()
        };
        assert!(p.mover((500.0, 400.0)).is_empty());
        assert_eq!(p.mover((20.0, 20.0)), vec![("a".to_string(), "entrou")]);
        assert!(p.sobre_algo());
        assert!(p.mover((30.0, 20.0)).is_empty());
        assert_eq!(
            p.mover((210.0, 20.0)),
            vec![("a".to_string(), "saiu"), ("b".to_string(), "entrou")]
        );
        // Clique completo.
        assert_eq!(p.apertar((20.0, 20.0)).len(), 3);
        assert_eq!(p.inter.pressionado, Some(0));
        assert_eq!(
            p.soltar((20.0, 20.0)),
            [("a".to_string(), "soltou"), ("a".to_string(), "clicou")]
        );
        assert_eq!(p.inter.pressionado, None);
        // Apertou em um, soltou em outro: não é clique.
        p.apertar((20.0, 20.0));
        let ev = p.soltar((210.0, 20.0));
        assert!(ev.iter().all(|x| x.1 != "clicou"), "{ev:?}");
        // Soltar fora de tudo.
        p.apertar((20.0, 20.0));
        assert!(p.soltar((600.0, 400.0)).iter().all(|x| x.1 != "clicou"));
        assert!(!p.sobre_algo());
        // Limpar manda `saiu` se estava sobre algo.
        p.mover((20.0, 20.0));
        assert_eq!(p.limpar(), vec![("a".to_string(), "saiu")]);
    }

    /// Ponteiro sobre um botão com estes tempos, e os eventos que interessam (sem entrou, saiu, apertou e soltou).
    fn com_toque(toque: Value) -> (Ponteiro, Value) {
        let mut b = json!({"id": "b", "tipo": "botao", "w": 100, "h": 40});
        b.as_object_mut()
            .unwrap()
            .extend(toque.as_object().unwrap().clone());
        let e = json!({"vars": {"k": 0}, "interface": [b]});
        let p = Ponteiro {
            alvos: montar_com(&e, Interacao::default()).alvos,
            ..Ponteiro::default()
        };
        (p, e)
    }

    fn valeu(ev: Vec<EventoUi>) -> Vec<&'static str> {
        ev.into_iter()
            .map(|e| e.1)
            .filter(|t| ["clicou", "segurou"].contains(t))
            .collect()
    }

    const NO_B: (f32, f32) = (20.0, 20.0);

    #[test]
    fn segurar_vale_uma_vez_e_soltar_cedo_e_clique() {
        let (mut p, _) = com_toque(json!({"segurar": 3, "progresso": "k"}));
        p.apertar(NO_B);
        assert!(valeu(p.passo(1.5)).is_empty());
        assert_eq!(p.ajustes.pop(), Some(("k".to_string(), 0.5)));
        assert_eq!(valeu(p.passo(1.6)), ["segurou"]);
        assert!(valeu(p.passo(9.0)).is_empty());
        assert!(valeu(p.soltar(NO_B)).is_empty(), "já valeu: não é clique");
        p.apertar(NO_B);
        p.passo(0.2);
        assert_eq!(valeu(p.soltar(NO_B)), ["clicou"]);
        // Escorregar para fora recomeça a conta.
        p.apertar(NO_B);
        p.passo(2.0);
        p.mover((500.0, 400.0));
        p.passo(5.0);
        p.mover(NO_B);
        assert!(valeu(p.passo(2.0)).is_empty());
        assert_eq!(valeu(p.passo(1.1)), ["segurou"]);
    }

    #[test]
    fn repetir_espera_e_atraso() {
        let (mut p, _) = com_toque(json!({"repetir": 0.5}));
        assert_eq!(valeu(p.apertar(NO_B)), ["clicou"]);
        assert_eq!(valeu(p.passo(0.6)), ["clicou"]);
        assert!(valeu(p.soltar(NO_B)).is_empty());

        let (mut p, e) = com_toque(json!({"espera": 2, "progresso": "k"}));
        p.apertar(NO_B);
        assert_eq!(valeu(p.soltar(NO_B)), ["clicou"]);
        p.passo(0.5);
        assert_eq!(p.ajustes.pop(), Some(("k".to_string(), 0.25)));
        assert_eq!(p.esperando().count(), 1);
        p.apertar(NO_B);
        assert!(valeu(p.soltar(NO_B)).is_empty(), "ainda à espera");
        p.passo(1.6);
        p.apertar(NO_B);
        assert_eq!(valeu(p.soltar(NO_B)), ["clicou"]);
        p.cena_nova();
        assert_eq!(p.esperando().count(), 0);
        assert!(ler(&e).is_ok());

        let (mut p, _) = com_toque(json!({"atraso": 1}));
        p.apertar(NO_B);
        assert!(valeu(p.soltar(NO_B)).is_empty());
        assert!(valeu(p.passo(0.5)).is_empty());
        assert_eq!(valeu(p.passo(0.6)), ["clicou"]);
    }

    #[test]
    fn tempos_do_toque_com_contrato_ruim() {
        for ruim in [
            json!({"segurar": 1, "repetir": 1}),
            json!({"segurar": -1}),
            json!({"progresso": "nada"}),
            json!({"espera": 1, "entrada": "acao"}),
        ] {
            let mut b = json!({"id": "b", "tipo": "botao", "w": 9, "h": 9});
            b.as_object_mut()
                .unwrap()
                .extend(ruim.as_object().unwrap().clone());
            assert!(
                ler(&json!({"vars": {"k": 0}, "interface": [b]})).is_err(),
                "{ruim}"
            );
        }
    }

    #[test]
    fn contorno_vai_atras_por_fora_e_por_cima_por_dentro() {
        let ordem = |lado: &str, tipo: Value| {
            let mut el = json!({"w": 50, "h": 30, "estilo": {"cor": [9, 9, 9], "contorno": {"grossura": 3, "lado": lado}}});
            el.as_object_mut()
                .unwrap()
                .extend(tipo.as_object().unwrap().clone());
            let m = montar_com(&estado(json!([el])), Interacao::default());
            m.cmds
                .iter()
                .position(|c| matches!(c, Cmd::Contorno(..)))
                .map(|i| i == 0)
        };
        let painel = json!({"tipo": "painel"});
        assert_eq!(ordem("externo", painel.clone()), Some(true));
        assert_eq!(ordem("interno", painel), Some(false));
        // Num texto não há contorno da caixa: são as letras que o têm.
        assert_eq!(
            ordem("externo", json!({"tipo": "texto", "texto": "oi"})),
            None
        );
    }

    #[test]
    fn parte_recortada_nao_recebe_clique() {
        let e = botoes();
        let mut p = Ponteiro {
            alvos: montar_com(&e, Interacao::default()).alvos,
            ..Ponteiro::default()
        };
        // O item começa em y=140 dentro da lista (100..150): só 140..150 é visível.
        assert!(p.mover((20.0, 160.0)).is_empty());
        assert_eq!(p.mover((20.0, 145.0)), vec![("item".to_string(), "entrou")]);
    }

    #[test]
    fn clicavel_exige_id_e_chaves_validas() {
        let ruim = |i: Value| ler(&estado(i)).unwrap_err();
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"clicavel":true}])).contains("id"));
        assert!(ruim(
            json!([{"id":"x","tipo":"painel","w":1,"h":1,"hover":{"cor":[1,1,1],"x":1}}])
        )
        .contains("hover"));
        assert!(ruim(json!([{"id":"x","tipo":"painel","w":1,"h":1,"hover":5}])).contains("objeto"));
        assert!(
            ruim(json!([{"id":"x","tipo":"painel","w":1,"h":1,"hover":{"opacidade":3}}]))
                .contains("opacidade")
        );
        // `hover` sozinho já torna o elemento clicável.
        let ok = ler(&estado(
            json!([{"id":"x","tipo":"painel","w":1,"h":1,"hover":{"cor":[1,1,1]}}]),
        ))
        .unwrap();
        assert!(ok[0].clicavel);
    }

    fn loja() -> Value {
        estado(json!([
            {"id":"lj","tipo":"lista","x":100,"y":50,"w":220,"h":100,"colunas":1,"item_w":200,"item_h":40,
             "espaco":10,"margem":10,
             "estilo":{"cor":[1,1,1]},
             "itens":[{"id":"a","nome":"Vida","preco":5},{"id":"b","nome":"Pulo","preco":12},
                      {"id":"c","nome":"Escudo","preco":30}],
             "modelo":{"id":"item_{id}","tipo":"painel","estilo":{"cor":[9,9,9]},
               "hover":{"cor":[19,19,19]},
               "filhos":[{"tipo":"texto","texto":"{nome} - {preco} (tenho {pontos})"}]}}]))
    }

    #[test]
    fn lista_vira_painel_que_rola_com_um_filho_por_item() {
        let e = loja();
        let els = ler(&e).unwrap();
        assert_eq!(els.len(), 1);
        assert_eq!(els[0].filhos.len(), 3);
        // 10 + 3*40 + 2*10 + 10 = 160 de conteúdo.
        assert_eq!(els[0].conteudo, Some(160.0));
        assert!(els[0].recorta);
        let ids: Vec<_> = els[0]
            .filhos
            .iter()
            .map(|f| f.id.clone().unwrap())
            .collect();
        assert_eq!(ids, ["item_a", "item_b", "item_c"]);
        assert!(els[0].filhos.iter().all(|f| f.clicavel));
        // Texto do modelo recebeu os dados e ainda enxerga variáveis do jogo.
        let m = montar_com(&e, Interacao::default());
        assert!(!rets(&m.cmds).is_empty());
        // Grade de 2 colunas.
        let g = ler(&estado(
            json!([{"tipo":"lista","w":300,"h":200,"colunas":2,"item_w":100,"item_h":50,
            "itens":[{"a":1},{"a":2},{"a":3}],"modelo":{"tipo":"painel"}}]),
        ))
        .unwrap();
        let f = &g[0].filhos;
        assert_eq!((f[1].x, f[1].y, f[2].x, f[2].y), (116.0, 8.0, 8.0, 66.0));
    }

    fn pos(m: &Montagem, id: &str) -> (f32, f32) {
        let a = m.alvos.iter().find(|a| a.id == id).unwrap();
        (a.area.x, a.area.y)
    }

    #[test]
    fn layout_coluna_e_linha_posicionam_sozinhos() {
        let filho = |id: &str, extra: Value| {
            let mut f = json!({"id": id, "tipo":"botao", "w": 50, "h": 40});
            for (k, v) in extra.as_object().unwrap() {
                f[k] = v.clone();
            }
            f
        };
        // Coluna: y automático (margem 5, espaço 10); x pela âncora (padrão: esquerda).
        let col = estado(json!([{"tipo":"painel","x":10,"y":20,"w":200,"h":300,
            "layout":"coluna","espaco":10,"margem":5,
            "filhos":[filho("a", json!({})), filho("b", json!({"visivel": false})),
                      filho("c", json!({"ancora":"topo"})), filho("d", json!({"x": 7}))]}]));
        let m = montar_com(&col, Interacao::default());
        assert_eq!(pos(&m, "a"), (10.0, 25.0));
        // `b` invisível não ocupa lugar; `c` centraliza no eixo de cruzamento (10 + (200-50)/2).
        assert_eq!(pos(&m, "c"), (85.0, 75.0));
        assert_eq!(pos(&m, "d"), (17.0, 125.0));
        // Linha: x automático; y pela âncora.
        let lin = estado(json!([{"tipo":"painel","x":10,"y":20,"w":300,"h":100,
            "layout":"linha","espaco":4,
            "filhos":[filho("a", json!({})), filho("b", json!({"ancora":"esq"}))]}]));
        let m = montar_com(&lin, Interacao::default());
        assert_eq!(pos(&m, "a"), (10.0, 20.0));
        assert_eq!(pos(&m, "b"), (64.0, 50.0)); // 10 + 50 + 4; y centrado: 20 + (100-40)/2
    }

    #[test]
    fn conteudo_auto_mede_os_filhos_e_define_o_quanto_rola() {
        let e = estado(
            json!([{"tipo":"painel","x":0,"y":0,"w":200,"h":100,"recorta":true,
            "rolagem":true,"conteudo":"auto","layout":"coluna","espaco":10,"margem":5,
            "filhos":[{"id":"a","tipo":"botao","w":50,"h":40},{"id":"b","tipo":"botao","w":50,"h":40},
                      {"id":"c","tipo":"botao","w":50,"h":40}]}]),
        );
        let m = montar_com(&e, Interacao::default());
        // 5 + 40 + 10 + 40 + 10 + 40 + 5 = 150 de conteúdo numa caixa de 100.
        assert_eq!(m.areas.len(), 1);
        assert_eq!(m.areas[0].max, 50.0);
        // Contrato: auto exige layout em coluna; layout e espaco/margem têm valores válidos.
        let ruim = |v: Value| ler(&estado(json!([v]))).unwrap_err();
        let e = ruim(
            json!({"tipo":"painel","w":9,"h":9,"recorta":true,"rolagem":true,"conteudo":"auto"}),
        );
        assert!(e.contains("layout"), "{e}");
        let e = ruim(
            json!({"tipo":"painel","w":9,"h":9,"recorta":true,"rolagem":true,
            "conteudo":"auto","layout":"linha"}),
        );
        assert!(e.contains("coluna"), "{e}");
        assert!(ruim(json!({"tipo":"painel","w":9,"h":9,"layout":"grade"})).contains("layout"));
        assert!(ruim(json!({"tipo":"painel","w":9,"h":9,"espaco":3})).contains("layout"));
        assert!(
            ruim(json!({"tipo":"painel","w":9,"h":9,"layout":"coluna","espaco":-1}))
                .contains("espaco")
        );
    }

    #[test]
    fn rolagem_move_os_filhos_e_limita_nos_extremos() {
        let e = loja();
        let els = ler(&e).unwrap();
        let fontes = HashMap::new();
        let ctx = Contexto {
            estado: &e,
            fontes: &fontes,
        };
        let m0 = montar(
            &els,
            &ctx,
            (800.0, 450.0),
            &Interacao::default(),
            &HashMap::new(),
            &HashMap::new(),
        );
        assert_eq!(m0.areas.len(), 1);
        assert_eq!(m0.areas[0].max, 60.0);
        let mut rol = HashMap::new();
        rol.insert(0usize, 25.0);
        let m1 = montar(
            &els,
            &ctx,
            (800.0, 450.0),
            &Interacao::default(),
            &rol,
            &HashMap::new(),
        );
        let a0 = m0.alvos.iter().find(|a| a.id == "item_a").unwrap();
        let a1 = m1.alvos.iter().find(|a| a.id == "item_a").unwrap();
        assert!(((a0.area.y - a1.area.y) - 25.0).abs() < 0.01 || a1.area.h < a0.area.h);
        // Passou do limite: trava em `max`.
        rol.insert(0usize, 9999.0);
        let m2 = montar(
            &els,
            &ctx,
            (800.0, 450.0),
            &Interacao::default(),
            &rol,
            &HashMap::new(),
        );
        assert!(
            m2.alvos.iter().all(|a| a.id != "item_a"),
            "o primeiro saiu por cima"
        );
        assert!(m2.alvos.iter().any(|a| a.id == "item_c"));
    }

    #[test]
    fn roda_e_arrastar_rolam_e_arrastar_cancela_o_clique() {
        let e = loja();
        let m = montar_com(&e, Interacao::default());
        let mut p = Ponteiro {
            alvos: m.alvos,
            areas: m.areas,
            ..Ponteiro::default()
        };
        p.mover((150.0, 100.0));
        p.roda(30.0);
        assert_eq!(p.rolagem[&0], 30.0);
        p.roda(500.0);
        assert_eq!(p.rolagem[&0], 60.0);
        p.roda(-500.0);
        assert_eq!(p.rolagem[&0], 0.0);
        // Roda fora da lista não rola nada.
        p.mover((700.0, 400.0));
        p.roda(30.0);
        assert_eq!(p.rolagem[&0], 0.0);
        // Arrastar para cima rola para baixo e o soltar NÃO é clique.
        p.apertar((150.0, 120.0));
        let ev = p.mover((150.0, 100.0));
        assert!(ev.iter().all(|x| x.1 != "clicou"));
        assert_eq!(p.rolagem[&0], 20.0);
        let fim = p.soltar((150.0, 100.0));
        assert!(fim.iter().all(|x| x.1 != "clicou"), "{fim:?}");
        // Movimento pequeno continua sendo clique.
        p.apertar((150.0, 120.0));
        p.mover((152.0, 121.0));
        let fim = p.soltar((152.0, 121.0));
        assert!(fim.iter().any(|x| x.1 == "clicou"), "{fim:?}");
    }

    #[test]
    fn rolagem_e_lista_com_contrato_ruim() {
        let ruim = |i: Value| ler(&estado(i)).unwrap_err();
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"rolagem":true,"conteudo":9}]))
                .contains("recorta")
        );
        assert!(
            ruim(json!([{"tipo":"painel","w":1,"h":1,"rolagem":true,"recorta":true}]))
                .contains("conteudo")
        );
        assert!(ruim(json!([{"tipo":"painel","w":1,"h":1,"conteudo":9}])).contains("rolagem"));
        assert!(
            ruim(json!([{"tipo":"lista","w":1,"h":1,"item_w":1,"item_h":1,"modelo":{}}]))
                .contains("itens")
        );
        assert!(
            ruim(json!([{"tipo":"lista","w":1,"h":1,"item_w":1,"item_h":1,"itens":[]}]))
                .contains("modelo")
        );
        assert!(
            ruim(json!([{"tipo":"lista","w":1,"h":1,"item_h":1,"itens":[],"modelo":{}}]))
                .contains("item_w")
        );
        assert!(ruim(json!([{"tipo":"lista","w":1,"h":1,"item_w":1,"item_h":1,"itens":[1],"modelo":{"tipo":"painel"}}])).contains("objeto"));
    }

    fn controles() -> Value {
        json!({"vars": {"som": false, "vol": 0.5, "nome": "x"}, "interface": [
            {"id":"t","tipo":"alternar","variavel":"som","x":10,"y":10,"w":60,"h":30,
             "estilo":{"cor":[50,50,50],"raio":15},"ligado":{"cor":[0,200,0]},"cor_botao":[250,250,250]},
            {"id":"s","tipo":"slider","variavel":"vol","min":0,"max":10,"passo":2,"x":100,"y":20,"w":200,"h":10,
             "estilo":{"cor":[30,30,30],"raio":5},"preenchimento":{"cor":[200,0,0]}}]})
    }

    #[test]
    fn alternar_muda_a_cor_do_trilho_e_a_posicao_do_botao() {
        let mut e = controles();
        let corpos = |e: &Value| {
            let els = ler(e).unwrap();
            let fontes = HashMap::new();
            let m = montar(
                &els,
                &Contexto {
                    estado: e,
                    fontes: &fontes,
                },
                (800.0, 450.0),
                &Interacao::default(),
                &HashMap::new(),
                &HashMap::new(),
            );
            rets(&m.cmds)
        };
        let off = corpos(&e);
        assert!(off.iter().all(|r| r.0 != Cor(0, 200, 0)));
        let x_off = off
            .iter()
            .filter(|r| r.0 == Cor(250, 250, 250))
            .map(|r| r.2.x)
            .fold(f32::MAX, f32::min);
        e["vars"]["som"] = json!(true);
        let on = corpos(&e);
        assert!(on.iter().any(|r| r.0 == Cor(0, 200, 0)));
        let x_on = on
            .iter()
            .filter(|r| r.0 == Cor(250, 250, 250))
            .map(|r| r.2.x)
            .fold(f32::MAX, f32::min);
        assert!(x_on > x_off + 20.0, "{x_off} -> {x_on}");
    }

    #[test]
    fn slider_escreve_a_variavel_com_passo_e_limites() {
        let e = controles();
        let m = montar_com(&e, Interacao::default());
        let mut p = Ponteiro {
            alvos: m.alvos,
            areas: m.areas,
            ..Ponteiro::default()
        };
        // x = 100..300 => 0..10, passo 2. Meio (200) = 5 -> arredonda para 4 ou 6 (4 e 6 ficam a 1 de 5).
        p.apertar((200.0, 25.0));
        assert_eq!(p.ajustes.len(), 1);
        assert!((p.ajustes[0].1 - 6.0).abs() < 1e-9 || (p.ajustes[0].1 - 4.0).abs() < 1e-9);
        p.ajustes.clear();
        p.mover((10000.0, 25.0));
        assert_eq!(p.ajustes, vec![("vol".to_string(), 10.0)]);
        p.ajustes.clear();
        p.mover((-50.0, 25.0));
        assert_eq!(p.ajustes, vec![("vol".to_string(), 0.0)]);
        p.ajustes.clear();
        // Soltou: mover não escreve mais.
        p.soltar((150.0, 25.0));
        p.ajustes.clear();
        p.mover((250.0, 25.0));
        assert!(p.ajustes.is_empty());
    }

    #[test]
    fn controles_com_contrato_ruim() {
        let ruim = |i: Value| {
            ler(&json!({"vars": {"b": true, "n": 1, "t": "x"}, "interface": i})).unwrap_err()
        };
        assert!(ruim(json!([{"tipo":"alternar","variavel":"b","w":1,"h":1}])).contains("id"));
        assert!(
            ruim(json!([{"id":"a","tipo":"alternar","variavel":"n","w":1,"h":1}]))
                .contains("booleana")
        );
        assert!(ruim(json!([{"id":"a","tipo":"alternar","variavel":"b"}])).contains("`w` e `h`"));
        assert!(
            ruim(json!([{"id":"a","tipo":"slider","variavel":"b","w":1,"h":1}]))
                .contains("numérica")
        );
        assert!(ruim(
            json!([{"id":"a","tipo":"slider","variavel":"n","min":5,"max":1,"w":1,"h":1}])
        )
        .contains("maior"));
        assert!(ruim(json!([{"id":"a","tipo":"slider","w":1,"h":1}])).contains("variavel"));
    }

    fn montar_ctl(i: Value) -> Montagem {
        let e = estado(i);
        let els = ler(&e).unwrap();
        let fontes = HashMap::new();
        montar(
            &els,
            &Contexto {
                estado: &e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &Interacao::default(),
            &HashMap::new(),
            &HashMap::new(),
        )
    }

    #[test]
    fn botao_padrao_e_transparente_cinza_e_circulo_usa_o_menor_lado() {
        let m = montar_ctl(json!([
            {"id":"b","tipo":"botao","x":10,"y":10,"w":100,"h":100,"forma":"circulo","entrada":"acao"}]));
        let r = rets(&m.cmds);
        assert!(r.iter().any(|x| x.0 == Cor(150, 150, 160) && x.1 == 115));
        assert!(r
            .iter()
            .all(|x| x.2.x >= 10.0 - 0.01 && x.2.x + x.2.w <= 110.0 + 0.01));
        assert_eq!(m.alvos[0].entrada.as_deref(), Some("acao"));
        // Sem texto, nenhum texto; com texto vira filho.
        let els = ler(&estado(
            json!([{"id":"b","tipo":"botao","w":50,"h":20,"texto":"Tap"}]),
        ))
        .unwrap();
        assert_eq!(els[0].filhos.len(), 1);
        let els = ler(&estado(json!([{"id":"b","tipo":"botao","w":50,"h":20}]))).unwrap();
        assert!(els[0].filhos.is_empty());
    }

    #[test]
    fn botao_com_icone_vira_filho_imagem_e_a_imagem_e_carregada() {
        let st = |b: Value| ler(&estado(json!([b])));
        // Só ícone: um filho centralizado, tamanho 60% do menor lado.
        let els =
            st(json!({"id":"b","tipo":"botao","w":100,"h":50,"icone":"ui/pausa.png"})).unwrap();
        assert_eq!(els[0].filhos.len(), 1);
        assert_eq!(imagens_usadas(&els), vec!["ui/pausa.png".to_string()]);
        // Ícone e texto: dois filhos; `icone_tamanho` manda.
        let els = st(
            json!({"id":"b","tipo":"botao","w":100,"h":50,"texto":"Loja",
            "icone":"ui/loja.png","icone_tamanho":20}),
        )
        .unwrap();
        assert_eq!(els[0].filhos.len(), 2);
        // O botão continua clicável (ícone não rouba o clique).
        assert!(els[0].clicavel);
        // Erros claros.
        let e = st(json!({"id":"b","tipo":"botao","w":10,"h":10,"icone":3})).unwrap_err();
        assert!(e.contains("icone"), "{e}");
        let e =
            st(json!({"id":"b","tipo":"botao","w":10,"h":10,"icone":"a.png","icone_tamanho":0}))
                .unwrap_err();
        assert!(e.contains("icone_tamanho"), "{e}");
        // Imagem solta também clica (como um ImageButton).
        let els = st(
            json!({"id":"i","tipo":"imagem","arquivo":"ui/x.png","w":32,"h":32,
            "clicavel":true,"hover":{"opacidade":0.7}}),
        )
        .unwrap();
        assert!(els[0].clicavel);
    }

    #[test]
    fn dois_dedos_ao_mesmo_tempo_andam_e_pulam() {
        let m = montar_ctl(json!([
            {"id":"e","tipo":"botao","x":0,"y":300,"w":100,"h":100,"entrada":"esquerda"},
            {"id":"d","tipo":"botao","x":120,"y":300,"w":100,"h":100,"entrada":"direita"},
            {"id":"p","tipo":"botao","x":600,"y":300,"w":100,"h":100,"entrada":"acao"},
            {"id":"t","tipo":"botao","x":600,"y":100,"w":100,"h":100,"entrada":"tiro"}]));
        let mut c = EntradasUi::default();
        c.definir_alvos(&m.alvos);
        assert!(!c.baixo(1, (400.0, 50.0)), "fora de tudo");
        assert!(c.baixo(1, (50.0, 350.0)));
        assert!(c.baixo(2, (650.0, 350.0)));
        assert!(c.baixo(3, (650.0, 150.0)));
        let (dirs, acao, _, botoes) = c.estado();
        assert_eq!(
            (dirs, acao, botoes),
            ([true, false, false, false], true, vec!["tiro".to_string()])
        );
        assert!(c.cima(2));
        assert!(!c.estado().1);
        assert!(c.estado().0[0], "o dedo 1 continua na esquerda");
        assert_eq!(c.nomes_livres(), vec!["tiro".to_string()]);
        c.solta_tudo();
        assert_eq!(c.estado().0, [false; 4]);
    }

    #[test]
    fn toque_rapido_vale_por_um_passo_mesmo_se_o_dedo_subir_antes() {
        let m = montar_ctl(json!([
            {"id":"t","tipo":"botao","x":600,"y":100,"w":100,"h":100,"entrada":"atacar"},
            {"id":"p","tipo":"botao","x":600,"y":300,"w":100,"h":100,"entrada":"acao"}]));
        let mut c = EntradasUi::default();
        c.definir_alvos(&m.alvos);
        // Desce e sobe entre dois passos (aparelho lento): o passo seguinte ainda enxerga o toque, uma vez só.
        assert!(c.baixo(1, (650.0, 150.0)));
        assert!(c.cima(1));
        assert_eq!(c.estado().3, vec!["atacar".to_string()]);
        c.passo_lido();
        assert!(c.estado().3.is_empty(), "só vale um passo");
        // Nomes próprios do motor não entram na lista de livres.
        assert!(c.baixo(2, (650.0, 350.0)));
        assert!(c.cima(2));
        assert!(c.estado().3.is_empty());
        // Segurar continua valendo depois do primeiro passo.
        assert!(c.baixo(3, (650.0, 150.0)));
        c.passo_lido();
        assert_eq!(c.estado().3, vec!["atacar".to_string()]);
    }

    #[test]
    fn joystick_gera_eixo_com_zona_morta_e_limite() {
        let m = montar_ctl(json!([{"id":"j","tipo":"joystick","x":50,"y":250,"w":200,"h":200}]));
        let mut c = EntradasUi::default();
        c.definir_alvos(&m.alvos);
        // Centro em (150, 350), raio 100.
        assert!(c.baixo(7, (160.0, 350.0)));
        assert_eq!(c.estado().2, (0.0, 0.0), "dentro da zona morta");
        c.mover(7, (250.0, 350.0));
        let (ex, ey) = c.estado().2;
        assert!((ex - 1.0).abs() < 1e-4 && ey.abs() < 1e-4);
        c.mover(7, (150.0 + 1000.0, 350.0 - 1000.0));
        let (ex, ey) = c.estado().2;
        assert!(
            (ex.hypot(ey) - 1.0).abs() < 1e-4 && ey < 0.0,
            "preso ao círculo: {ex} {ey}"
        );
        assert!(c.knobs.contains_key(&0));
        c.cima(7);
        assert_eq!(c.estado().2, (0.0, 0.0));
        assert!(c.knobs.is_empty());
    }

    #[test]
    fn joystick_com_vars_escreve_variaveis_e_nao_move_o_personagem() {
        let m = montar_ctl(json!([
            {"id":"mira","tipo":"joystick","x":500,"y":250,"w":200,"h":200,
             "vars":{"x":"mira_x","y":"mira_y","ativo":"mirando","angulo":"mira_ang","forca":"mira_forca"}},
            {"id":"mov","tipo":"joystick","x":50,"y":250,"w":200,"h":200}]));
        let mut c = EntradasUi::default();
        c.definir_alvos(&m.alvos);
        // Solto: nada ativo.
        let v = c.joysticks_vars();
        assert_eq!(v.len(), 1, "só quem tem vars");
        assert!(!v[0].1.ativo && v[0].1.angulo.is_none());
        // Centro da mira (600, 350), raio 100: puxa para baixo.
        assert!(c.baixo(3, (600.0, 350.0)));
        c.mover(3, (600.0, 450.0));
        let (vars, l) = c.joysticks_vars().remove(0);
        assert_eq!(vars.x.as_deref(), Some("mira_x"));
        assert!(l.ativo && l.y > 0.99 && l.x.abs() < 1e-4);
        assert!((l.angulo.unwrap() - 90.0).abs() < 1e-3);
        assert_eq!(c.estado().2, (0.0, 0.0), "joystick com vars não anda");
        // O joystick comum continua movendo.
        assert!(c.baixo(4, (245.0, 350.0)));
        assert!(c.estado().2 .0 > 0.9);
        c.cima(3);
        let l = c.joysticks_vars().remove(0).1;
        assert!(!l.ativo && l.x == 0.0 && l.forca == 0.0);
    }

    #[test]
    fn joystick_vars_mover_e_zona_morta_configuraveis() {
        let m = montar_ctl(json!([
            {"id":"j","tipo":"joystick","x":0,"y":0,"w":200,"h":200,
             "vars":{"x":"jx"},"mover":true,"zona_morta":0.5}]));
        let mut c = EntradasUi::default();
        c.definir_alvos(&m.alvos);
        c.baixo(1, (100.0, 100.0));
        c.mover(1, (140.0, 100.0));
        assert!(!c.joysticks_vars()[0].1.ativo, "40% < zona de 50%");
        assert_eq!(c.estado().2, (0.0, 0.0));
        c.mover(1, (170.0, 100.0));
        assert!(c.joysticks_vars()[0].1.ativo);
        assert!(c.estado().2 .0 > 0.6, "mover:true soma no movimento");
        let ruim = |i: Value| ler(&estado(i)).unwrap_err();
        assert!(
            ruim(json!([{"id":"j","tipo":"joystick","w":1,"h":1,"vars":{"z":"a"}}]))
                .contains("vars.z")
        );
        assert!(
            ruim(json!([{"id":"j","tipo":"joystick","w":1,"h":1,"vars":{"x":""}}]))
                .contains("vars.x")
        );
        assert!(
            ruim(json!([{"id":"j","tipo":"joystick","w":1,"h":1,"zona_morta":2}]))
                .contains("zona_morta")
        );
    }

    #[test]
    fn entrada_e_joystick_com_contrato_ruim() {
        let ruim = |i: Value| ler(&estado(i)).unwrap_err();
        assert!(
            ruim(json!([{"id":"a","tipo":"botao","w":1,"h":1,"entrada":"Pular"}]))
                .contains("entrada")
        );
        assert!(
            ruim(json!([{"id":"a","tipo":"botao","w":1,"h":1,"forma":"estrela"}]))
                .contains("forma")
        );
        assert!(ruim(json!([{"tipo":"joystick","w":1,"h":1}])).contains("id"));
        assert!(ruim(json!([{"tipo":"botao","w":1,"h":1,"entrada":"acao"}])).contains("id"));
    }

    #[test]
    fn some_com_teclado_e_controles_invertidos() {
        let i = json!([
            {"id":"a","tipo":"botao","x":10,"y":0,"w":50,"h":50,"entrada":"esquerda","some_com_teclado":true},
            {"id":"b","tipo":"botao","x":10,"y":100,"w":50,"h":50,"entrada":"direita"}]);
        let e = estado(i.clone());
        let els = ler(&e).unwrap();
        let fontes = HashMap::new();
        let ctx = Contexto {
            estado: &e,
            fontes: &fontes,
        };
        let tela = (800.0, 450.0);
        let normal = montar(
            &els,
            &ctx,
            tela,
            &Interacao::default(),
            &HashMap::new(),
            &HashMap::new(),
        );
        assert_eq!(normal.alvos.len(), 2);
        let com_teclado = Interacao {
            teclado: true,
            ..Interacao::default()
        };
        let m = montar(
            &els,
            &ctx,
            tela,
            &com_teclado,
            &HashMap::new(),
            &HashMap::new(),
        );
        assert_eq!(m.alvos.len(), 1, "só o botão do dev sem a opção fica");
        assert_eq!(m.alvos[0].entrada.as_deref(), Some("direita"));
        let mut e2 = estado(i);
        e2["controles_lado"] = json!("invertido");
        let ctx2 = Contexto {
            estado: &e2,
            fontes: &fontes,
        };
        let inv = montar(
            &els,
            &ctx2,
            tela,
            &Interacao::default(),
            &HashMap::new(),
            &HashMap::new(),
        );
        assert_eq!(normal.alvos[0].area.x, 10.0);
        assert_eq!(inv.alvos[0].area.x, 800.0 - 10.0 - 50.0);
        assert!(ler(&estado(
            json!([{"id":"a","tipo":"botao","w":1,"h":1,"some_com_teclado":"sim"}])
        ))
        .is_err());
    }

    #[test]
    fn nove_fatias_cobrem_o_destino_sem_buraco_nem_sobreposicao() {
        let d = RetF {
            x: 100.0,
            y: 50.0,
            w: 200.0,
            h: 80.0,
        };
        let v = fatiar(d, (24, 24), [8.0, 8.0, 8.0, 8.0]);
        assert_eq!(v.len(), 9);
        let area: f32 = v.iter().map(|(_, r)| r.w * r.h).sum();
        assert!((area - 200.0 * 80.0).abs() < 0.01);
        // Canto superior esquerdo: 8x8 da imagem, 8x8 na tela, sem esticar.
        assert_eq!(v[0].0, (0, 0, 8, 8));
        assert_eq!((v[0].1.w, v[0].1.h), (8.0, 8.0));
        // Centro estica.
        assert_eq!(v[4].0, (8, 8, 8, 8));
        assert_eq!((v[4].1.w, v[4].1.h), (184.0, 64.0));
        // Destino menor que as margens: os cantos encolhem juntos e a área continua certa.
        let p = RetF {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        };
        let v = fatiar(p, (24, 24), [8.0, 8.0, 8.0, 8.0]);
        let area: f32 = v.iter().map(|(_, r)| r.w * r.h).sum();
        assert!((area - 100.0).abs() < 0.01, "{area}");
        // Fatias maiores que a imagem não saem dela.
        let v = fatiar(d, (10, 10), [20.0, 20.0, 20.0, 20.0]);
        assert!(v.iter().all(|((x, y, w, h), _)| *x >= 0
            && *y >= 0
            && x + *w as i32 <= 10
            && y + *h as i32 <= 10));
    }

    #[test]
    fn imagem_no_estilo_e_no_atalho_vira_comando_e_pede_o_arquivo() {
        let m = montar_ctl(json!([
            {"id":"p","tipo":"painel","w":100,"h":40,"estilo":{"imagem":{"arquivo":"ui/b.png","fatias":6}}},
            {"id":"i","tipo":"imagem","arquivo":"ui/i.png","x":0,"y":60,"w":30,"h":30}]));
        let n = m
            .cmds
            .iter()
            .filter(|c| matches!(c, Cmd::Imagem(..)))
            .count();
        assert_eq!(n, 2);
        assert!(m.cmds.iter().any(
            |c| matches!(c, Cmd::Imagem(i, _, _) if i.arquivo == "ui/b.png" && i.fatias == Some([6.0; 4]))
        ));
        let els = ler(&estado(json!([
            {"id":"p","tipo":"painel","w":1,"h":1,"estilo":{"imagem":{"arquivo":"ui/b.png"}},
             "hover":{"imagem":{"arquivo":"ui/h.png"}},
             "filhos":[{"id":"f","tipo":"imagem","arquivo":"ui/b.png","w":1,"h":1}]}])))
        .unwrap();
        assert_eq!(
            imagens_usadas(&els),
            vec!["ui/b.png".to_string(), "ui/h.png".to_string()]
        );
        let ruim = |i: Value| ler(&estado(i)).unwrap_err();
        assert!(ruim(json!([{"id":"a","tipo":"imagem","w":1,"h":1}])).contains("arquivo"));
        assert!(
            ruim(json!([{"id":"a","tipo":"imagem","arquivo":"x.jpg","w":1,"h":1}]))
                .contains(".png")
        );
        assert!(
            ruim(json!([{"id":"a","tipo":"imagem","arquivo":"../x.png","w":1,"h":1}]))
                .contains("arquivo")
        );
        assert!(ruim(
            json!([{"id":"a","tipo":"imagem","arquivo":"a.png","fatias":[1,2],"w":1,"h":1}])
        )
        .contains("fatias"));
    }

    #[test]
    fn hover_so_com_a_cor_da_imagem_herda_o_resto() {
        let l = |v: Value| ler(&json!({"interface": [v]}));
        let e = l(json!({"id": "b", "tipo": "botao", "w": 9, "h": 9,
            "estilo": {"imagem": {"arquivo": "motor/arredondado.png", "fatias": 24, "canto": 12, "cor": [1, 2, 3]}},
            "hover": {"imagem": {"cor": [9, 9, 9]}}}))
        .unwrap();
        let (base, h) = (
            e[0].estilo.imagem.clone().unwrap(),
            e[0].hover.as_ref().unwrap().estilo.imagem.clone().unwrap(),
        );
        assert_eq!(
            h,
            ImagemUi {
                cor: Cor(9, 9, 9),
                ..base
            }
        );
        let e2 = l(json!({"id": "c", "tipo": "botao", "w": 9, "h": 9,
            "estilo": {"cor": [1, 1, 1], "imagem": {"arquivo": "ui/x.png", "ligado": false}}}))
        .unwrap();
        assert!(e2[0].estilo.imagem.is_none());
        assert_eq!(
            imagens_usadas(&e2),
            ["ui/x.png"],
            "carregada para poder ligar"
        );
        // Sem imagem no estilo não há o que herdar.
        assert!(l(json!({"id": "b", "tipo": "botao", "w": 9, "h": 9, "hover": {"imagem": {"cor": [9, 9, 9]}}})).is_err());
    }

    #[test]
    fn bola_com_imagem_e_tamanho_nos_tres_controles() {
        let bola = json!({"arquivo": "motor/bola.png"});
        let cena = |t: &Value| {
            json!({"vars": {"n": 5, "b": true}, "interface": [
                {"id": "j", "tipo": "joystick", "w": 100, "h": 100, "bola": bola, "bola_tamanho": t},
                {"id": "s", "tipo": "slider", "variavel": "n", "max": 10, "w": 100, "h": 12, "bola": bola, "bola_tamanho": t,
                 "preenchimento": {"imagem": {"arquivo": "cheio.png"}}},
                {"id": "a", "tipo": "alternar", "variavel": "b", "w": 60, "h": 30, "bola": bola, "bola_tamanho": t}]})
        };
        let e = ler(&cena(&json!(2))).unwrap();
        assert_eq!(imagens_usadas(&e), ["motor/bola.png", "cheio.png"]);
        for x in &e {
            let b = match &x.tipo {
                Tipo::Joystick(j) => &j.bola,
                Tipo::Slider(s) => &s.bola,
                Tipo::Alternar(a) => &a.bola,
                _ => unreachable!(),
            };
            assert_eq!((b.tamanho, b.imagem.is_some()), (2.0, true));
        }
        assert!(ler(&cena(&json!(9))).unwrap_err().contains("bola_tamanho"));
    }

    #[test]
    fn imagem_com_cor_e_canto_e_bola_do_joystick() {
        let e = ler(&json!({"interface": [
            {"id": "b", "tipo": "botao", "w": 100, "h": 40, "estilo": {"imagem":
                {"arquivo": "motor/arredondado.png", "fatias": 24, "canto": 12, "cor": [1, 2, 3], "alfa": 0.5}}},
            {"id": "j", "tipo": "joystick", "w": 100, "h": 100, "estilo": {"imagem": {"arquivo": "motor/circulo.png"}},
             "bola": {"arquivo": "motor/bola.png"}},
            {"tipo": "imagem", "arquivo": "x.png", "cor": [9, 8, 7], "w": 5, "h": 5}]}))
        .unwrap();
        assert_eq!(
            imagens_usadas(&e),
            [
                "motor/arredondado.png",
                "motor/circulo.png",
                "motor/bola.png",
                "x.png"
            ]
        );
        let im = e[0].estilo.imagem.as_ref().unwrap();
        assert_eq!(
            (im.cor, im.alfa, im.escala_do_canto()),
            (Cor(1, 2, 3), 0.5, 0.5)
        );
        assert_eq!(e[2].estilo.imagem.as_ref().unwrap().cor, Cor(9, 8, 7));
        let r = RetF {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 40.0,
        };
        let p = fatiar_em(r, (64, 64), [24.0; 4], 0.5);
        assert_eq!((p[0].1.w, p[0].1.h), (12.0, 12.0));
        assert_eq!(p.len(), 9);
        // Com imagem na base, o joystick não desenha o círculo padrão por cima.
        let est = json!({});
        let fontes = HashMap::new();
        let ctx = Contexto {
            estado: &est,
            fontes: &fontes,
        };
        let m = montar(
            &e[1..2],
            &ctx,
            (800.0, 450.0),
            &Interacao::default(),
            &HashMap::new(),
            &HashMap::new(),
        );
        assert_eq!(m.cmds.len(), 2, "{:?}", m.cmds);
    }

    #[test]
    fn sombra_de_imagem_e_a_silhueta_dela() {
        let e = estado(json!([{"tipo": "painel", "w": 50, "h": 50, "estilo": {
            "imagem": {"arquivo": "motor/circulo.png", "cor": [9, 9, 9]},
            "sombra": {"x": 2, "y": 4, "cor": [1, 2, 3], "alfa": 0.4}}}]));
        let m = montar_com(&e, Interacao::default());
        assert_eq!(m.cmds.len(), 2, "sem retângulo atrás");
        let Cmd::Imagem(s, a, r) = &m.cmds[0] else {
            panic!()
        };
        assert!(s.silhueta && s.cor == Cor(1, 2, 3));
        assert_eq!((*a, r.x, r.y, r.w), (102, 2.0, 4.0, 50.0));
        assert!(matches!(&m.cmds[1], Cmd::Imagem(i, 255, _) if !i.silhueta));
    }

    #[test]
    fn sombra_suave_soma_a_opacidade_pedida() {
        assert_eq!(camadas_da_sombra(0.0, 0.4), [(0.0, 0.4)]);
        let c = camadas_da_sombra(8.0, 0.5);
        assert!(
            c[0].0 >= 7.0 && c[0].1 < 0.03,
            "começa quase invisível: {c:?}"
        );
        assert_eq!(c.last().unwrap().0, -8.0);
        assert!(c.windows(2).all(|p| p[0].0 > p[1].0));
        let soma = 1.0 - c.iter().fold(1.0, |f, (_, a)| f * (1.0 - a));
        assert!((soma - 0.5).abs() < 0.01, "{soma}");
        let e = estado(json!([{"tipo": "painel", "w": 10, "h": 10, "estilo": {
            "imagem": {"arquivo": "motor/arredondado.png", "fatias": 24, "canto": 6},
            "sombra": {"suave": 8}}}]));
        // As camadas maiores do que a própria forma somem quando não cabem.
        let m = montar_com(&e, Interacao::default());
        assert!(m.cmds.len() > 6 && m.cmds.len() < 17, "{}", m.cmds.len());
        assert!(ler(&estado(
            json!([{"tipo": "painel", "w": 5, "h": 5, "estilo": {"sombra": {"suave": 99}}}])
        ))
        .is_err());
    }

    #[test]
    fn texto_quebra_encurta_e_a_caixa_cresce() {
        let medir = |s: &str| s.chars().count() as f32;
        assert_eq!(
            quebrar_linhas("um dois tres quatro", 9.0, &medir),
            ["um dois", "tres", "quatro"]
        );
        assert_eq!(
            quebrar_linhas("abcdefghij kl", 4.0, &medir),
            ["abcd", "efgh", "ij", "kl"]
        );
        assert_eq!(quebrar_linhas("a\n\nb", 4.0, &medir), ["a", "", "b"]);
        assert_eq!(encurtar("abcdef", 5.0, &medir, "...", false), "ab...");
        assert_eq!(encurtar("abc", 5.0, &medir, "...", false), "abc");
        // Fonte de pixels: 7 de largura por letra, 14 por linha.
        let texto = |h: Value| {
            let mut t =
                json!({"tipo": "texto", "texto": "um dois tres", "modo": "quebrar", "w": 50});
            if h.is_number() {
                t["h"] = h;
            }
            let e = estado(
                json!([{"tipo": "painel", "w": 200, "h": 300, "layout": "coluna", "espaco": 0,
                "filhos": [t, {"tipo": "painel", "w": 5, "h": 5, "estilo": {"cor": [7, 7, 7]}}]}]),
            );
            let m = montar_com(&e, Interacao::default());
            m.cmds
                .iter()
                .find_map(|c| match c {
                    Cmd::Ret(Cor(7, 7, 7), _, r) => Some(r.y),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(texto(Value::Null), 28.0, "duas linhas empurram o de baixo");
        assert_eq!(texto(json!(14)), 14.0);
        let sem_w = json!([{"tipo": "texto", "texto": "a", "modo": "uma"}]);
        assert!(ler(&estado(sem_w)).unwrap_err().contains("`w`"));
    }

    #[test]
    fn so_em_celular_ou_pc() {
        let e = estado(json!([
            {"tipo": "painel", "w": 5, "h": 5, "so_em": "celular", "estilo": {"cor": [1, 1, 1]}},
            {"tipo": "painel", "w": 5, "h": 5, "so_em": "pc", "estilo": {"cor": [2, 2, 2]}},
            {"tipo": "painel", "w": 5, "h": 5, "estilo": {"cor": [3, 3, 3]}}]));
        let cores = |celular| -> Vec<u8> {
            let m = montar_com(
                &e,
                Interacao {
                    celular,
                    ..Interacao::default()
                },
            );
            m.cmds
                .iter()
                .filter_map(|c| match c {
                    Cmd::Ret(c, ..) => Some(c.0),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(cores(true), [1, 3]);
        assert_eq!(cores(false), [2, 3]);
        assert!(ler(&estado(
            json!([{"tipo": "painel", "w": 5, "h": 5, "so_em": "tv"}])
        ))
        .is_err());
    }

    #[test]
    fn interruptor_desliza_ate_o_outro_lado() {
        let mut e = json!({"vars": {"som": false}, "interface": [{"id": "i", "tipo": "alternar", "variavel": "som",
            "w": 64, "h": 32, "duracao": 0.2, "estilo": {"cor": [1, 1, 1]}}]});
        let els = ler(&e).unwrap();
        let mut p = HashMap::new();
        avancar_interruptores(&els, &e, 0.1, &mut p);
        assert_eq!(p[&els[0].indice].0, 0.0, "começa no lugar");
        e["vars"]["som"] = json!(true);
        avancar_interruptores(&els, &e, 0.1, &mut p);
        assert!((p[&els[0].indice].0 - 0.5).abs() < 1e-5);
        let fontes = HashMap::new();
        let m = montar(
            &els,
            &Contexto {
                estado: &e,
                fontes: &fontes,
            },
            (800.0, 450.0),
            &Interacao::default(),
            &HashMap::new(),
            &p,
        );
        let bola: Vec<f32> = m
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Ret(Cor(255, 255, 255), 255, r) => Some(r.x),
                _ => None,
            })
            .collect();
        let esq = bola.iter().copied().fold(f32::MAX, f32::min);
        assert!((17.0..=20.0).contains(&esq), "no meio do caminho: {esq}");
        avancar_interruptores(&els, &e, 9.0, &mut p);
        assert_eq!(p[&els[0].indice].0, 1.0);
    }
}
