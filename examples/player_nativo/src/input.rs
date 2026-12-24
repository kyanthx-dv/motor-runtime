//! Entrada do jogador (PR 1 do Jogo v1), sem SDL: teclado (setas/WASD) e toque (direcional flutuante na metade
//! esquerda da tela) viram os eixos `(x, y)` em [-1, 1] que `cena.entrada` espera. Y positivo = para baixo.
//! O `jogo.rs` só traduz eventos do SDL para estas chamadas.

/// Raio do direcional de toque, em unidades de altura de tela (toque normalizado 0..1, x corrigido pela proporção).
pub const RAIO_TOQUE: f32 = 0.12;
/// Abaixo disto (fração do raio) o toque não move.
pub const ZONA_MORTA: f32 = 0.2;
const PROPORCAO: f32 = 16.0 / 9.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direcao {
    Esquerda,
    Direita,
    Cima,
    Baixo,
}

#[derive(Debug, Clone, Copy)]
struct Dedo {
    id: i64,
    origem: (f32, f32),
    atual: (f32, f32),
    /// Raio do direcional, em unidades de altura de tela.
    raio: f32,
}

/// Tipo de um controle de toque configurado em `estado.controles`.
#[derive(Debug, Clone, PartialEq)]
pub enum TipoControle {
    /// Direcional (analógico). Fixo: a base fica em (x, y). Flutuante: a base nasce no primeiro toque dentro da `zona`
    /// `(x0, y0, x1, y1)`, em frações da tela.
    Direcional {
        flutuante: bool,
        zona: (f32, f32, f32, f32),
    },
    /// Botão redondo. `acao` vira `e.acao` nos scripts; qualquer outro nome vira a variável `botao_<nome>`.
    Botao { nome: String },
}

/// Um controle de toque. Posição em frações da tela; `raio` em fração do lado MENOR da tela (na
/// horizontal é a altura; o círculo não achata).
#[derive(Debug, Clone, PartialEq)]
pub struct Controle {
    pub tipo: TipoControle,
    pub x: f32,
    pub y: f32,
    pub raio: f32,
    pub opacidade: f32,
    pub cor: (u8, u8, u8),
}

const MAX_CONTROLES: usize = 8;

/// Lê `estado.controles`. `None` = ausente (valem os controles padrão: direcional flutuante na metade esquerda e,
/// com `botao_acao`, ação na direita). Lista vazia = sem controles na tela.
pub fn ler_controles(estado: &serde_json::Value) -> Result<Option<Vec<Controle>>, String> {
    use serde_json::Value;
    let Some(v) = estado.get("controles") else {
        return Ok(None);
    };
    let lista = v
        .as_array()
        .ok_or("estado.controles precisa ser uma lista")?;
    if lista.len() > MAX_CONTROLES {
        return Err(format!("estado.controles: no máximo {MAX_CONTROLES}"));
    }
    let mut saida = Vec::new();
    for (i, c) in lista.iter().enumerate() {
        let o = c
            .as_object()
            .ok_or(format!("estado.controles[{i}] precisa ser um objeto"))?;
        let ctx = |m: &str| format!("estado.controles[{i}]: {m}");
        let quem = |k: &str| o.get(k).and_then(Value::as_f64).filter(|n| n.is_finite());
        let fracao = |k: &str, min: f64, max: f64, padrao: Option<f64>| -> Result<f32, String> {
            match quem(k).or(padrao) {
                Some(n) if (min..=max).contains(&n) => Ok(n as f32),
                _ => Err(ctx(&format!("{k} precisa ser um número de {min} a {max}"))),
            }
        };
        let tipo_txt = o.get("tipo").and_then(Value::as_str).unwrap_or("");
        let (tipo, validos): (TipoControle, &[&str]) = match tipo_txt {
            "direcional" => {
                let flutuante = match o.get("flutuante") {
                    None => false,
                    Some(f) => f
                        .as_bool()
                        .ok_or(ctx("flutuante precisa ser true ou false"))?,
                };
                let zona = match o.get("zona") {
                    None => (0.0, 0.0, 0.5, 1.0),
                    Some(z) => {
                        let a: Vec<f64> = z
                            .as_array()
                            .map(|a| a.iter().filter_map(Value::as_f64).collect())
                            .unwrap_or_default();
                        let ok = a.len() == 4
                            && a.iter().all(|n| (0.0..=1.0).contains(n))
                            && a[0] < a[2]
                            && a[1] < a[3];
                        if !ok {
                            return Err(ctx("zona precisa ser [x0, y0, x1, y1] em frações, com x0 < x1 e y0 < y1"));
                        }
                        (a[0] as f32, a[1] as f32, a[2] as f32, a[3] as f32)
                    }
                };
                (
                    TipoControle::Direcional { flutuante, zona },
                    &[
                        "tipo",
                        "x",
                        "y",
                        "raio",
                        "opacidade",
                        "cor",
                        "flutuante",
                        "zona",
                    ],
                )
            }
            "botao" => {
                let nome = o
                    .get("nome")
                    .and_then(Value::as_str)
                    .filter(|n| {
                        (1..=24).contains(&n.len())
                            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    })
                    .ok_or(ctx("nome precisa ter 1 a 24 letras, números ou _"))?;
                (
                    TipoControle::Botao {
                        nome: nome.to_string(),
                    },
                    &["tipo", "x", "y", "raio", "opacidade", "cor", "nome"],
                )
            }
            _ => return Err(ctx("tipo precisa ser \"direcional\" ou \"botao\"")),
        };
        if let Some(k) = o.keys().find(|k| !validos.contains(&k.as_str())) {
            return Err(ctx(&format!("campo desconhecido \"{k}\"")));
        }
        let cor = match o.get("cor") {
            None => (150, 160, 200),
            Some(c) => {
                let a: Vec<u64> = c
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_u64).collect())
                    .unwrap_or_default();
                if a.len() != 3 || a.iter().any(|n| *n > 255) {
                    return Err(ctx("cor precisa ser [r, g, b] de 0 a 255"));
                }
                (a[0] as u8, a[1] as u8, a[2] as u8)
            }
        };
        saida.push(Controle {
            tipo,
            x: fracao("x", 0.0, 1.0, None)?,
            y: fracao("y", 0.0, 1.0, None)?,
            raio: fracao("raio", 0.02, 0.5, Some(0.12))?,
            opacidade: fracao("opacidade", 0.0, 1.0, Some(0.55))?,
            cor,
        });
    }
    let dirs = saida
        .iter()
        .filter(|c| matches!(c.tipo, TipoControle::Direcional { .. }))
        .count();
    if dirs > 1 {
        return Err("estado.controles: só um direcional".into());
    }
    Ok(Some(saida))
}

#[derive(Debug, Default, Clone)]
pub struct Entrada {
    teclas: [bool; 4],
    dedo: Option<Dedo>,
    /// Botão de ação: tecla Espaço ou um dedo na metade direita da tela.
    acao_tecla: bool,
    acao_dedo: Option<i64>,
    /// `estado.controles` (None = padrão antigo) e os botões apertados agora: (índice do controle, dedo).
    controles: Option<Vec<Controle>>,
    botoes: Vec<(usize, i64)>,
    /// Largura / altura da tela lógica (0 = 16:9).
    aspecto: f32,
    /// Controles feitos pelo dev na interface (`entrada` e `joystick`): direções, ação, eixo analógico e nomes
    /// de botões apertados agora. Somam com teclado e toque.
    ui_dirs: [bool; 4],
    ui_acao: bool,
    ui_eixo: (f32, f32),
    ui_botoes: Vec<String>,
    /// Controle (gamepad): direcional, analógico esquerdo (já sem zona morta) e botão de ação.
    pad_dirs: [bool; 4],
    pad_eixo: (f32, f32),
    pad_acao: bool,
}

fn indice(d: Direcao) -> usize {
    match d {
        Direcao::Esquerda => 0,
        Direcao::Direita => 1,
        Direcao::Cima => 2,
        Direcao::Baixo => 3,
    }
}

impl Entrada {
    /// Troca os controles de toque (`None` = padrão antigo). Solta o que estiver apertado.
    pub fn configurar(&mut self, controles: Option<Vec<Controle>>) {
        self.controles = controles;
        self.dedo = None;
        self.acao_dedo = None;
        self.botoes.clear();
    }

    /// Proporção da tela lógica (muda no modo `expandir`).
    pub fn definir_aspecto(&mut self, aspecto: f32) {
        if aspecto.is_finite() && aspecto > 0.1 {
            self.aspecto = aspecto;
        }
    }

    fn asp(&self) -> f32 {
        if self.aspecto > 0.0 {
            self.aspecto
        } else {
            PROPORCAO
        }
    }

    /// Quanto o lado menor da tela mede em alturas: 1 na horizontal, a proporção na vertical.
    fn menor(&self) -> f32 {
        self.asp().min(1.0)
    }

    /// Estado dos controles da interface neste quadro (vem de `ui::EntradasUi`).
    pub fn definir_ui(
        &mut self,
        dirs: [bool; 4],
        acao: bool,
        eixo: (f32, f32),
        botoes: Vec<String>,
    ) {
        self.ui_dirs = dirs;
        self.ui_acao = acao;
        self.ui_eixo = eixo;
        self.ui_botoes = botoes;
    }

    /// Botão da interface com este nome está apertado agora?
    pub fn botao_ui(&self, nome: &str) -> bool {
        self.ui_botoes.iter().any(|n| n == nome)
    }

    pub fn controles(&self) -> Option<&[Controle]> {
        self.controles.as_deref()
    }

    fn raio_do_dedo(&self) -> Option<f32> {
        self.dedo.map(|d| d.raio)
    }

    fn botao_apertado(&self, indice: usize) -> bool {
        self.botoes.iter().any(|(i, _)| *i == indice)
    }

    /// Botão configurado com este nome apertado agora?
    pub fn botao(&self, nome: &str) -> bool {
        self.controles.as_ref().is_some_and(|cs| {
            self.botoes
                .iter()
                .any(|(i, _)| matches!(&cs[*i].tipo, TipoControle::Botao { nome: n } if n == nome))
        })
    }

    /// Nomes dos botões configurados e se estão apertados (para virar variáveis do jogo).
    pub fn estado_dos_botoes(&self) -> Vec<(String, bool)> {
        let Some(cs) = &self.controles else {
            return Vec::new();
        };
        cs.iter()
            .filter_map(|c| match &c.tipo {
                TipoControle::Botao { nome } => Some((nome.clone(), self.botao(nome))),
                _ => None,
            })
            .collect()
    }

    pub fn tecla(&mut self, d: Direcao, apertada: bool) {
        self.teclas[indice(d)] = apertada;
    }

    pub fn acao_tecla(&mut self, apertada: bool) {
        self.acao_tecla = apertada;
    }

    /// Botão de ação apertado agora (teclado ou toque).
    pub fn acao(&self) -> bool {
        self.acao_tecla
            || self.acao_dedo.is_some()
            || self.botao("acao")
            || self.ui_acao
            || self.pad_acao
    }

    /// Janela perdeu o foco etc.: nada fica "preso" apertado.
    pub fn soltar_tudo(&mut self) {
        self.teclas = [false; 4];
        self.dedo = None;
        self.acao_tecla = false;
        self.acao_dedo = None;
        self.botoes.clear();
        self.ui_dirs = [false; 4];
        self.ui_acao = false;
        self.ui_eixo = (0.0, 0.0);
        self.ui_botoes.clear();
        self.pad_dirs = [false; 4];
        self.pad_eixo = (0.0, 0.0);
        self.pad_acao = false;
    }

    /// Direcional do controle apertado ou solto.
    pub fn pad_direcao(&mut self, d: Direcao, apertada: bool) {
        self.pad_dirs[indice(d)] = apertada;
    }

    /// Analógico esquerdo, de -1 a 1 (a zona morta é descontada antes de chamar).
    pub fn pad_analogico(&mut self, x: f32, y: f32) {
        self.pad_eixo = (x, y);
    }

    /// Botão de ação do controle.
    pub fn pad_acao(&mut self, apertada: bool) {
        self.pad_acao = apertada;
    }

    /// Toque começou em (x, y) normalizados 0..1. A metade esquerda comanda o direcional (um dedo por vez); a
    /// direita é o botão de ação. Devolve `true` se o toque foi usado como direcional.
    pub fn dedo_baixo(&mut self, id: i64, x: f32, y: f32) -> bool {
        if let Some(cs) = self.controles.clone() {
            return self.dedo_baixo_configurado(&cs, id, x, y);
        }
        if x >= 0.5 && self.acao_dedo.is_none() {
            self.acao_dedo = Some(id);
            return false;
        }
        if self.dedo.is_none() && x < 0.5 {
            self.dedo = Some(Dedo {
                id,
                origem: (x, y),
                atual: (x, y),
                raio: RAIO_TOQUE,
            });
            return true;
        }
        false
    }

    /// Toque com `estado.controles`: cada botão responde só ao próprio círculo (com 15% de folga); o direcional fixo, a
    /// até 1,6 raio do centro; o flutuante, dentro da `zona`. Devolve `true` se virou direcional.
    fn dedo_baixo_configurado(&mut self, cs: &[Controle], id: i64, x: f32, y: f32) -> bool {
        let asp = self.asp();
        let dist = |c: &Controle| ((x - c.x) * asp).hypot(y - c.y);
        for (i, c) in cs.iter().enumerate() {
            if matches!(c.tipo, TipoControle::Botao { .. })
                && dist(c) <= c.raio * self.menor() * 1.15
                && !self.botoes.iter().any(|(j, _)| *j == i)
            {
                self.botoes.push((i, id));
                return false;
            }
        }
        if self.dedo.is_some() {
            return false;
        }
        for c in cs {
            let TipoControle::Direcional { flutuante, zona } = &c.tipo else {
                continue;
            };
            let dentro = if *flutuante {
                x >= zona.0 && x <= zona.2 && y >= zona.1 && y <= zona.3
            } else {
                dist(c) <= c.raio * self.menor() * 1.6
            };
            if dentro {
                let origem = if *flutuante { (x, y) } else { (c.x, c.y) };
                self.dedo = Some(Dedo {
                    id,
                    origem,
                    atual: (x, y),
                    raio: c.raio,
                });
                return true;
            }
        }
        false
    }

    pub fn dedo_move(&mut self, id: i64, x: f32, y: f32) {
        if let Some(d) = self.dedo.as_mut().filter(|d| d.id == id) {
            d.atual = (x, y);
        }
    }

    pub fn dedo_cima(&mut self, id: i64) {
        if self.acao_dedo == Some(id) {
            self.acao_dedo = None;
        }
        self.botoes.retain(|(_, d)| *d != id);
        if self.dedo.is_some_and(|d| d.id == id) {
            self.dedo = None;
        }
    }

    /// Origem e posição atual do direcional de toque (normalizadas), para desenhar o botão virtual.
    pub fn direcional(&self) -> Option<((f32, f32), (f32, f32))> {
        self.dedo.map(|d| (d.origem, d.atual))
    }

    fn eixos_toque(&self) -> (f32, f32) {
        let Some(d) = self.dedo else {
            return (0.0, 0.0);
        };
        // Em unidades de altura, para o círculo não ficar achatado em telas largas.
        let raio = d.raio * self.menor();
        let dx = (d.atual.0 - d.origem.0) * self.asp() / raio;
        let dy = (d.atual.1 - d.origem.1) / raio;
        let m = dx.hypot(dy);
        if !m.is_finite() || m < ZONA_MORTA {
            return (0.0, 0.0);
        }
        let k = if m > 1.0 { 1.0 / m } else { 1.0 };
        (dx * k, dy * k)
    }

    /// Teclado e gamepad (sem toque nem interface): o que o direcional da tela deve imitar no modo celular.
    pub fn eixos_de_fora_da_interface(&self) -> (f32, f32) {
        let t = |a: bool, b: bool| (b as i32 - a as i32) as f32;
        let x = t(self.teclas[0], self.teclas[1])
            + t(self.pad_dirs[0], self.pad_dirs[1])
            + self.pad_eixo.0;
        let y = t(self.teclas[2], self.teclas[3])
            + t(self.pad_dirs[2], self.pad_dirs[3])
            + self.pad_eixo.1;
        let m = x.hypot(y);
        let k = if m > 1.0 { 1.0 / m } else { 1.0 };
        (x * k, y * k)
    }

    /// Cópia só para desenhar (modo celular): sem dedo no direcional, o botão da tela acompanha o teclado e o botão
    /// `acao` acende com a tecla de ação. Não muda o que o jogo lê.
    pub fn com_teclado_na_tela(&self) -> Entrada {
        let mut v = self.clone();
        let (ex, ey) = self.eixos_de_fora_da_interface();
        let fixo = match &self.controles {
            Some(cs) => cs
                .iter()
                .find(|c| matches!(c.tipo, TipoControle::Direcional { .. }))
                .map(|c| (c.x, c.y, c.raio)),
            None => Some((0.14, 0.74, RAIO_TOQUE)),
        };
        if let (None, Some((x, y, raio))) = (self.dedo, fixo) {
            let r = raio * self.menor();
            v.dedo = Some(Dedo {
                id: i64::MIN,
                origem: (x, y),
                atual: (x + ex * r / self.asp(), y + ey * r),
                raio,
            });
        }
        if self.acao_tecla || self.pad_acao {
            if let Some(cs) = &self.controles {
                for (i, c) in cs.iter().enumerate() {
                    if matches!(&c.tipo, TipoControle::Botao { nome } if nome == "acao") {
                        v.botoes.push((i, i64::MIN));
                    }
                }
            }
        }
        v
    }

    /// Eixos finais para `cena.entrada`: teclado e toque somam e o vetor é limitado a comprimento 1.
    pub fn eixos(&self) -> (f64, f64) {
        let t = |a: bool, b: bool| (b as i32 - a as i32) as f32;
        let (tx, ty) = (
            t(self.teclas[0], self.teclas[1]),
            t(self.teclas[2], self.teclas[3]),
        );
        let (jx, jy) = self.eixos_toque();
        let ui = |a: bool, b: bool| (b as i32 - a as i32) as f32;
        let (ux, uy) = (
            ui(self.ui_dirs[0], self.ui_dirs[1])
                + self.ui_eixo.0
                + ui(self.pad_dirs[0], self.pad_dirs[1])
                + self.pad_eixo.0,
            ui(self.ui_dirs[2], self.ui_dirs[3])
                + self.ui_eixo.1
                + ui(self.pad_dirs[2], self.pad_dirs[3])
                + self.pad_eixo.1,
        );
        let (x, y) = (tx + jx + ux, ty + jy + uy);
        let m = x.hypot(y);
        let k = if m > 1.0 { 1.0 / m } else { 1.0 };
        ((x * k) as f64, (y * k) as f64)
    }
}

/// Disco cheio feito de retângulos de 1 px (o renderer só desenha retângulos).
pub fn disco(cx: f32, cy: f32, r: f32) -> Vec<crate::render::RetF> {
    faixas(cx, cy, r, 0.0)
}

/// Anel de espessura `esp` (borda para dentro).
pub fn anel(cx: f32, cy: f32, r: f32, esp: f32) -> Vec<crate::render::RetF> {
    faixas(cx, cy, r, (r - esp).max(0.0))
}

/// O quadrado (em pixels inteiros) que envolve um círculo: canto de cima à esquerda e lado.
fn quadrado(cx: f32, cy: f32, r: f32) -> Option<(f32, f32, f32)> {
    (r.is_finite() && r >= 1.0).then(|| {
        let raio = r.round().min(crate::forma::RAIO_MAX);
        (cx.round() - raio, cy.round() - raio, raio * 2.0)
    })
}

fn faixas(cx: f32, cy: f32, r: f32, r_in: f32) -> Vec<crate::render::RetF> {
    let Some((x, y, lado)) = quadrado(cx, cy, r) else {
        return Vec::new();
    };
    let branco = crate::render::Cor(255, 255, 255);
    let pecas = if r_in > 0.0 {
        crate::forma::anel(lado, lado, lado / 2.0, r - r_in, branco)
    } else {
        crate::forma::preencher(lado, lado, lado / 2.0, branco, None)
    };
    pecas
        .into_iter()
        .map(|p| crate::render::RetF {
            x: x + p.x,
            y: y + p.y,
            w: p.w,
            h: p.h,
        })
        .collect()
}

/// Borda lisa dos círculos já desenhados: para cada camada redonda de `camadas` (disco ou aro), os pixels da borda
/// com a opacidade proporcional. Vai por cima de tudo, sem mudar as camadas originais.
pub fn suavizar(camadas: &[crate::hud_jogo::TextoPronto]) -> Vec<crate::hud_jogo::TextoPronto> {
    let mut saida = Vec::new();
    for t in camadas {
        let min =
            |f: fn(&crate::render::RetF) -> f32| t.rects.iter().map(f).fold(f32::MAX, f32::min);
        let max =
            |f: fn(&crate::render::RetF) -> f32| t.rects.iter().map(f).fold(f32::MIN, f32::max);
        let (x, y) = (min(|r| r.x), min(|r| r.y));
        let (w, h) = (max(|r| r.x + r.w) - x, max(|r| r.y + r.h) - y);
        if t.rects.is_empty() || (w - h).abs() > 0.5 {
            continue; // só círculos
        }
        // um lote por nível de cobertura
        let mut niveis: [Vec<crate::render::RetF>; 4] = Default::default();
        for (p, cobertura) in crate::forma::franja(w, h, w / 2.0, t.cor, None) {
            let nivel = ((cobertura * 4.0).ceil() as usize).clamp(1, 4) - 1;
            niveis[nivel].push(crate::render::RetF {
                x: x + p.x,
                y: y + p.y,
                w: p.w,
                h: p.h,
            });
        }
        for (i, rects) in niveis.into_iter().enumerate() {
            let alfa = (f32::from(t.alfa) * (i as f32 + 0.5) / 4.0).round() as u8;
            if !rects.is_empty() && alfa > 0 {
                saida.push(crate::hud_jogo::TextoPronto {
                    cor: t.cor,
                    alfa,
                    rects,
                });
            }
        }
    }
    saida
}

fn camada(
    rects: Vec<crate::render::RetF>,
    cor: (u8, u8, u8),
    alfa: f32,
) -> crate::hud_jogo::TextoPronto {
    crate::hud_jogo::TextoPronto {
        cor: crate::render::Cor(cor.0, cor.1, cor.2),
        alfa: (alfa.clamp(0.0, 1.0) * 255.0).round() as u8,
        rects,
    }
}

/// Opacidade padrão dos controles de toque.
const OPACIDADE: f32 = 0.55;

/// Base redonda (disco escuro, aro e botão que acompanha o dedo), com a opacidade `op` (0 a 1).
#[allow(clippy::too_many_arguments)]
fn desenhar_direcional(
    cx: f32,
    cy: f32,
    r: f32,
    dx: f32,
    dy: f32,
    cor: (u8, u8, u8),
    op: f32,
) -> Vec<crate::hud_jogo::TextoPronto> {
    vec![
        camada(disco(cx, cy, r), (30, 36, 60), op * 0.7),
        camada(anel(cx, cy, r, 3.0), cor, (op * 1.4).min(1.0)),
        camada(
            disco(cx + dx, cy + dy, r * 0.42),
            (225, 230, 248),
            (op * 1.5).min(1.0),
        ),
    ]
}

/// Botão redondo, mais claro enquanto apertado.
fn desenhar_botao(
    cx: f32,
    cy: f32,
    r: f32,
    apertado: bool,
    cor: (u8, u8, u8),
    op: f32,
) -> Vec<crate::hud_jogo::TextoPronto> {
    let (fundo, miolo, mult) = if apertado {
        ((90, 110, 180), (235, 240, 255), 1.5)
    } else {
        ((30, 36, 60), cor, 1.0)
    };
    vec![
        camada(disco(cx, cy, r), fundo, (op * 0.7 * mult).min(1.0)),
        camada(anel(cx, cy, r, 3.0), cor, (op * 1.4).min(1.0)),
        camada(disco(cx, cy, r * 0.5), miolo, (op * mult).min(1.0)),
    ]
}

/// Direcional virtual (padrão antigo: flutuante, sob o dedo); vazio sem dedo na tela.
pub fn desenho_direcional(e: &Entrada, tela: (f64, f64)) -> Vec<crate::hud_jogo::TextoPronto> {
    let Some((o, a)) = e.direcional() else {
        return Vec::new();
    };
    let (w, h) = (tela.0 as f32, tela.1 as f32);
    let r = e.raio_do_dedo().unwrap_or(RAIO_TOQUE) * w.min(h);
    let (cx, cy) = (o.0 * w, o.1 * h);
    // O botão acompanha o dedo, preso ao círculo da base.
    let (mut dx, mut dy) = ((a.0 - o.0) * w, (a.1 - o.1) * h);
    let m = dx.hypot(dy);
    if m > r {
        dx *= r / m;
        dy *= r / m;
    }
    desenhar_direcional(cx, cy, r, dx, dy, (150, 160, 200), OPACIDADE)
}

/// Botão de ação virtual do padrão antigo (canto inferior direito).
pub fn desenho_acao(e: &Entrada, tela: (f64, f64)) -> Vec<crate::hud_jogo::TextoPronto> {
    let (w, h) = (tela.0 as f32, tela.1 as f32);
    desenhar_botao(
        0.88 * w,
        0.78 * h,
        RAIO_TOQUE * w.min(h),
        e.acao(),
        (120, 130, 175),
        OPACIDADE,
    )
}

/// Todos os controles de `estado.controles`, na ordem da lista. Direcional flutuante só aparece com o dedo na tela.
pub fn desenho_controles(e: &Entrada, tela: (f64, f64)) -> Vec<crate::hud_jogo::TextoPronto> {
    let Some(cs) = e.controles() else {
        return Vec::new();
    };
    let (w, h) = (tela.0 as f32, tela.1 as f32);
    let mut v = Vec::new();
    for (i, c) in cs.iter().enumerate() {
        let r = c.raio * w.min(h);
        match &c.tipo {
            TipoControle::Botao { .. } => {
                v.extend(desenhar_botao(
                    c.x * w,
                    c.y * h,
                    r,
                    e.botao_apertado(i),
                    c.cor,
                    c.opacidade,
                ));
            }
            TipoControle::Direcional { flutuante, .. } => match e.direcional() {
                Some((o, a)) => {
                    let (mut dx, mut dy) = ((a.0 - o.0) * w, (a.1 - o.1) * h);
                    let m = dx.hypot(dy);
                    if m > r {
                        dx *= r / m;
                        dy *= r / m;
                    }
                    v.extend(desenhar_direcional(
                        o.0 * w,
                        o.1 * h,
                        r,
                        dx,
                        dy,
                        c.cor,
                        c.opacidade,
                    ));
                }
                None if !*flutuante => {
                    v.extend(desenhar_direcional(
                        c.x * w,
                        c.y * h,
                        r,
                        0.0,
                        0.0,
                        c.cor,
                        c.opacidade,
                    ));
                }
                None => {}
            },
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4
    }

    #[test]
    fn sem_entrada_e_zero() {
        assert_eq!(Entrada::default().eixos(), (0.0, 0.0));
    }

    #[test]
    fn teclas_dao_eixos_e_opostas_se_anulam() {
        let mut e = Entrada::default();
        e.tecla(Direcao::Direita, true);
        assert_eq!(e.eixos(), (1.0, 0.0));
        e.tecla(Direcao::Esquerda, true);
        assert_eq!(e.eixos(), (0.0, 0.0));
        e.tecla(Direcao::Esquerda, false);
        e.tecla(Direcao::Cima, true);
        assert!(perto(
            e.eixos(),
            (
                std::f64::consts::FRAC_1_SQRT_2,
                -std::f64::consts::FRAC_1_SQRT_2
            )
        ));
        e.tecla(Direcao::Cima, false);
        e.tecla(Direcao::Baixo, true);
        e.tecla(Direcao::Direita, false);
        assert_eq!(e.eixos(), (0.0, 1.0));
    }

    #[test]
    fn diagonal_tem_comprimento_um() {
        let mut e = Entrada::default();
        e.tecla(Direcao::Direita, true);
        e.tecla(Direcao::Baixo, true);
        let (x, y) = e.eixos();
        assert!((x.hypot(y) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn toque_so_na_metade_esquerda_e_um_dedo() {
        let mut e = Entrada::default();
        assert!(!e.dedo_baixo(1, 0.7, 0.5));
        assert!(e.dedo_baixo(2, 0.2, 0.5));
        assert!(!e.dedo_baixo(3, 0.3, 0.5));
        e.dedo_move(3, 0.9, 0.9); // dedo alheio não mexe
        assert_eq!(e.eixos(), (0.0, 0.0));
    }

    #[test]
    fn toque_move_na_direcao_com_zona_morta_e_limite() {
        let mut e = Entrada::default();
        e.dedo_baixo(1, 0.2, 0.5);
        // dentro da zona morta
        e.dedo_move(1, 0.2 + 0.01, 0.5);
        assert_eq!(e.eixos(), (0.0, 0.0));
        // longe à direita: satura em 1
        e.dedo_move(1, 0.45, 0.5);
        assert!(perto(e.eixos(), (1.0, 0.0)));
        // para cima (y negativo)
        e.dedo_move(1, 0.2, 0.0);
        assert!(perto(e.eixos(), (0.0, -1.0)));
        // meio raio à esquerda: proporcional
        e.dedo_move(1, 0.2 - RAIO_TOQUE / 2.0 / PROPORCAO, 0.5);
        assert!(perto(e.eixos(), (-0.5, 0.0)));
    }

    #[test]
    fn soltar_dedo_zera_e_libera_outro() {
        let mut e = Entrada::default();
        e.dedo_baixo(1, 0.2, 0.5);
        e.dedo_move(1, 0.4, 0.5);
        e.dedo_cima(9); // outro dedo: ignora
        assert!(e.direcional().is_some());
        e.dedo_cima(1);
        assert_eq!(e.eixos(), (0.0, 0.0));
        assert!(e.dedo_baixo(5, 0.1, 0.1));
    }

    #[test]
    fn direcional_so_desenha_com_dedo() {
        let mut e = Entrada::default();
        assert!(desenho_direcional(&e, (800.0, 450.0)).is_empty());
        e.dedo_baixo(1, 0.2, 0.5);
        e.dedo_move(1, 0.9, 0.5); // muito além do raio
        let d = desenho_direcional(&e, (800.0, 450.0));
        assert_eq!(d.len(), 3);
        // botão preso à base: o centro dele fica a no máximo um raio do centro da base (160, 225)
        let raio = RAIO_TOQUE * 450.0;
        let xs: Vec<f32> = d[2].rects.iter().map(|r| r.x).collect();
        let xf: Vec<f32> = d[2].rects.iter().map(|r| r.x + r.w).collect();
        let cx = (xs.iter().cloned().fold(f32::MAX, f32::min)
            + xf.iter().cloned().fold(f32::MIN, f32::max))
            / 2.0;
        assert!((cx - 160.0).abs() <= raio + 0.5, "cx {cx}");
    }

    #[test]
    fn soltar_tudo_limpa_teclas_e_dedo() {
        let mut e = Entrada::default();
        e.tecla(Direcao::Cima, true);
        e.dedo_baixo(1, 0.2, 0.5);
        e.soltar_tudo();
        assert_eq!(e.eixos(), (0.0, 0.0));
        assert!(e.direcional().is_none());
    }

    #[test]
    fn teclado_e_toque_somam_limitados() {
        let mut e = Entrada::default();
        e.tecla(Direcao::Direita, true);
        e.dedo_baixo(1, 0.2, 0.5);
        e.dedo_move(1, 0.45, 0.5);
        assert!(perto(e.eixos(), (1.0, 0.0)));
    }

    #[test]
    fn acao_por_tecla_e_por_toque_na_metade_direita() {
        let mut e = Entrada::default();
        assert!(!e.acao());
        e.acao_tecla(true);
        assert!(e.acao());
        e.acao_tecla(false);
        assert!(!e.acao());
        assert!(!e.dedo_baixo(7, 0.8, 0.5), "a direita não é direcional");
        assert!(e.acao());
        e.dedo_cima(8); // dedo alheio não solta
        assert!(e.acao());
        e.dedo_cima(7);
        assert!(!e.acao());
        e.dedo_baixo(9, 0.9, 0.5);
        e.soltar_tudo();
        assert!(!e.acao());
    }

    #[test]
    fn botao_de_acao_virtual_muda_de_cor_quando_apertado() {
        let mut e = Entrada::default();
        let solto = desenho_acao(&e, (800.0, 450.0));
        e.dedo_baixo(1, 0.9, 0.8);
        let apertado = desenho_acao(&e, (800.0, 450.0));
        assert_eq!(solto.len(), apertado.len());
        assert_ne!(solto[0].cor, apertado[0].cor);
    }

    #[test]
    fn disco_e_anel_ficam_dentro_do_raio_e_o_anel_tem_buraco() {
        let d = disco(100.0, 100.0, 50.0);
        assert!(d.len() >= 40);
        for r in &d {
            assert!(r.x >= 50.0 - 0.01 && r.x + r.w <= 150.0 + 0.01, "{r:?}");
            assert!(r.y >= 50.0 - 0.01 && r.y + r.h <= 150.0 + 0.01, "{r:?}");
        }
        let a = anel(100.0, 100.0, 50.0, 3.0);
        // Faixa do meio: só as duas bordas (nada cobre o centro).
        let meio: Vec<_> = a
            .iter()
            .filter(|r| r.y <= 100.0 && r.y + r.h > 100.0)
            .collect();
        assert_eq!(meio.len(), 2);
        assert!(meio.iter().all(|r| r.w <= 3.5));
        assert!(disco(0.0, 0.0, 0.0).is_empty());
        assert!(disco(0.0, 0.0, f32::NAN).is_empty());
    }

    #[test]
    fn controles_de_toque_desenham_tres_camadas() {
        let mut e = Entrada::default();
        assert!(desenho_direcional(&e, (800.0, 450.0)).is_empty());
        assert_eq!(desenho_acao(&e, (800.0, 450.0)).len(), 3);
        e.dedo_baixo(1, 0.2, 0.7);
        e.dedo_move(1, 0.3, 0.7);
        assert_eq!(desenho_direcional(&e, (800.0, 450.0)).len(), 3);
    }

    fn controles(json: serde_json::Value) -> Option<Vec<Controle>> {
        ler_controles(&json!({ "controles": json })).unwrap()
    }

    fn jogo_com_controles() -> Entrada {
        let mut e = Entrada::default();
        e.configurar(controles(json!([
            {"tipo": "direcional", "x": 0.15, "y": 0.75, "raio": 0.12},
            {"tipo": "botao", "nome": "acao", "x": 0.9, "y": 0.75, "raio": 0.1},
            {"tipo": "botao", "nome": "pular", "x": 0.75, "y": 0.85, "raio": 0.06}
        ])));
        e
    }

    #[test]
    fn controles_ausentes_valem_o_padrao_antigo() {
        assert_eq!(ler_controles(&json!({})).unwrap(), None);
        assert_eq!(
            ler_controles(&json!({"controles": []})).unwrap(),
            Some(vec![])
        );
    }

    #[test]
    fn controles_invalidos_dao_mensagem() {
        for ruim in [
            json!({"controles": 3}),
            json!([{"tipo": "joystick", "x": 0.5, "y": 0.5}]),
            json!([{"tipo": "botao", "x": 0.5, "y": 0.5}]),
            json!([{"tipo": "botao", "nome": "a b", "x": 0.5, "y": 0.5}]),
            json!([{"tipo": "botao", "nome": "a", "x": 1.5, "y": 0.5}]),
            json!([{"tipo": "botao", "nome": "a", "x": 0.5}]),
            json!([{"tipo": "botao", "nome": "a", "x": 0.5, "y": 0.5, "raio": 0.9}]),
            json!([{"tipo": "botao", "nome": "a", "x": 0.5, "y": 0.5, "zona": [0, 0, 1, 1]}]),
            json!([{"tipo": "botao", "nome": "a", "x": 0.5, "y": 0.5, "cor": [1, 2]}]),
            json!([{"tipo": "direcional", "x": 0.1, "y": 0.5, "zona": [0.6, 0, 0.5, 1]}]),
            json!([{"tipo": "direcional", "x": 0.1, "y": 0.5}, {"tipo": "direcional", "x": 0.3, "y": 0.5}]),
        ] {
            let estado = if ruim.is_array() {
                json!({"controles": ruim})
            } else {
                ruim.clone()
            };
            let e = ler_controles(&estado).unwrap_err();
            assert!(e.contains("estado.controles"), "{ruim}: {e}");
        }
    }

    #[test]
    fn botao_so_responde_ao_proprio_circulo() {
        let mut e = jogo_com_controles();
        // Metade direita da tela, longe dos botões: não aperta nada.
        assert!(!e.dedo_baixo(1, 0.6, 0.2));
        assert!(!e.acao() && !e.botao("pular"));
        // Dentro do botão de ação.
        e.dedo_baixo(2, 0.9, 0.75);
        assert!(e.acao());
        assert!(!e.botao("pular"));
        // Botão pequeno de pular.
        e.dedo_baixo(3, 0.75, 0.85);
        assert!(e.botao("pular"));
        e.dedo_cima(2);
        assert!(!e.acao() && e.botao("pular"));
        assert_eq!(
            e.estado_dos_botoes(),
            vec![("acao".to_string(), false), ("pular".to_string(), true)]
        );
    }

    #[test]
    fn direcional_fixo_usa_a_base_configurada_e_ignora_toque_longe() {
        let mut e = jogo_com_controles();
        assert!(!e.dedo_baixo(1, 0.45, 0.1), "longe da base");
        assert!(e.dedo_baixo(2, 0.16, 0.75), "perto da base");
        // A origem é a base (0.15, 0.75), não o ponto do toque: 0.01 de largura é pouco, fica na zona morta.
        assert_eq!(e.eixos(), (0.0, 0.0));
        e.dedo_move(2, 0.15 + 0.12 / PROPORCAO, 0.75);
        assert!(perto(e.eixos(), (1.0, 0.0)), "{:?}", e.eixos());
    }

    #[test]
    fn direcional_flutuante_respeita_a_zona() {
        let mut e = Entrada::default();
        e.configurar(controles(json!([
            {"tipo": "direcional", "x": 0.2, "y": 0.5, "flutuante": true, "zona": [0.0, 0.5, 0.4, 1.0]}
        ])));
        assert!(!e.dedo_baixo(1, 0.2, 0.2), "acima da zona");
        assert!(e.dedo_baixo(2, 0.2, 0.8));
        assert_eq!(e.direcional().unwrap().0, (0.2, 0.8));
    }

    #[test]
    fn controles_desenham_todos_e_botao_fica_mais_forte_apertado() {
        let mut e = jogo_com_controles();
        let solto = desenho_controles(&e, (800.0, 450.0));
        assert_eq!(solto.len(), 9, "direcional fixo + 2 botões, 3 camadas cada");
        assert!(
            solto.iter().all(|t| t.alfa < 255 && t.alfa > 0),
            "transparentes"
        );
        e.dedo_baixo(1, 0.9, 0.75);
        let apertado = desenho_controles(&e, (800.0, 450.0));
        assert!(apertado[5].alfa > solto[5].alfa);
        assert_eq!(
            desenho_controles(&Entrada::default(), (800.0, 450.0)).len(),
            0
        );
    }

    #[test]
    fn soltar_tudo_solta_botoes_configurados() {
        let mut e = jogo_com_controles();
        e.dedo_baixo(1, 0.9, 0.75);
        e.soltar_tudo();
        assert!(!e.acao());
    }

    #[test]
    fn modo_celular_o_direcional_da_tela_imita_o_teclado_sem_mudar_a_entrada() {
        let mut e = Entrada::default();
        let parado = e.com_teclado_na_tela();
        let (o, a) = parado.direcional().expect("direcional sempre visivel");
        assert_eq!(o, a);
        e.tecla(Direcao::Direita, true);
        let (o, a) = e.com_teclado_na_tela().direcional().unwrap();
        assert!(a.0 > o.0 && (a.1 - o.1).abs() < 1e-6);
        assert!(e.direcional().is_none(), "o desenho nao vira toque no jogo");
        assert_eq!(e.eixos(), (1.0, 0.0));
    }

    #[test]
    fn na_vertical_o_raio_segue_a_largura() {
        let mut e = Entrada::default();
        e.configurar(
            ler_controles(&json!({"controles": [
                {"tipo": "direcional", "x": 0.5, "y": 0.5, "raio": 0.2}]}))
            .unwrap(),
        );
        e.definir_aspecto(450.0 / 800.0);
        // Raio = 0,2 de 450 = 90 px: o dedo 90 px à direita dá força total; 90 px para baixo também.
        assert!(e.dedo_baixo(1, 0.5, 0.5));
        e.dedo_move(1, 0.5 + 45.0 / 450.0, 0.5);
        assert!((e.eixos().0 - 0.5).abs() < 1e-3, "{:?}", e.eixos());
        e.dedo_move(1, 0.5, 0.5 + 45.0 / 800.0);
        assert!((e.eixos().1 - 0.5).abs() < 1e-3, "{:?}", e.eixos());
        e.dedo_cima(1);
        assert!(!e.dedo_baixo(2, 0.5, 0.5 + 160.0 / 800.0), "longe demais");
    }
}
