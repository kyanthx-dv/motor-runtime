//! Interface mínima do renderer. O laço (tempo, input, cena) só fala com isto; quem sabe de SDL2 é `render_sdl`.
//! Operações: criar a janela (construtor da implementação), redimensionar, limpar, desenhar, apresentar.
//! Sem SDL aqui: dá para testar com um renderer falso. Hoje a única implementação é SDL2; não é uma arquitetura gráfica.

use crate::fonte;
use crate::hud_jogo::TextoPronto;

/// Cor RGB de 8 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cor(pub u8, pub u8, pub u8);

/// Retângulo em coordenadas da tela lógica (pixels lógicos).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ret {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// Retângulo com posição fracionária (pixels lógicos); o SDL desenha em subpixel e o movimento lento não "pula".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Tudo o que o HUD de jogo desenha num quadro: texto de pixels (retângulos) e letras de fonte TTF (sprites).
#[derive(Clone, Copy)]
pub struct HudJogo<'a> {
    pub textos: &'a [TextoPronto],
    pub glifos: &'a [(SpriteHandle, RetF)],
    /// Camadas que cobrem a tela inteira (flash e fades), por cima de tudo, menos do HUD de diagnóstico.
    pub sobre: &'a [(Cor, u8)],
    /// Interface (`estado.interface`): comandos na ordem de desenho, por baixo das camadas `sobre`.
    pub ui: &'a [CmdUi],
}

/// Um passo do desenho da interface, já com as letras TTF resolvidas em texturas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CmdUi {
    Ret(Cor, u8, RetF),
    Sprite(SpriteHandle, u8, RetF),
    /// Imagem de interface: textura, cor que a multiplica, opacidade, pedaço da imagem (9-slice) e destino.
    Imagem(SpriteHandle, Cor, u8, Option<Recorte>, RetF),
    /// Liga (`Some`) ou desliga (`None`) o recorte, em coordenadas lógicas.
    Recorte(Option<RetF>),
}

/// Handle opaco de uma textura carregada antes do primeiro quadro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpriteHandle(pub u32);

/// Pedaço da imagem a desenhar, em pixels da textura (folha de sprites: um quadro da animação).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Recorte {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Copy)]
pub enum ItemDesenho {
    /// O mapa de luz: escurece o que já foi desenhado (multiplica).
    Escurecer(SpriteHandle, RetF),
    /// Soma a cor ao que já foi desenhado: halos de neon.
    Somar {
        cor: Cor,
        alfa: u8,
        handle: SpriteHandle,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    },
    Cor(Cor, RetF),
    /// Retângulo com opacidade (0 a 255): partículas.
    CorAlfa(Cor, u8, RetF),
    /// Igual a `Sprite`, com opacidade (0 a 255): copa de árvore esmaecida.
    SpriteAlfa {
        alfa: u8,
        handle: SpriteHandle,
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    },
    /// Sprite tingido: a cor multiplica a imagem (branco = sem mudança) e `alfa` é a opacidade (0 a 255).
    /// Usado por partículas com forma/imagem e por `tingir` (dano).
    SpriteCor {
        cor: Cor,
        alfa: u8,
        handle: SpriteHandle,
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
        /// Silhueta por cima (`Aparencia.cobrir`): textura toda branca, cor e opacidade.
        capa: Option<(SpriteHandle, Cor, u8)>,
    },
    Sprite {
        handle: SpriteHandle,
        /// `None` desenha a imagem inteira.
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    },
}

/// Que contorno criar: a forma já no tamanho em que aparece.
#[derive(Debug, Clone, Copy)]
pub struct PedidoContorno {
    /// `None` = retângulo cheio.
    pub imagem: Option<SpriteHandle>,
    pub recorte: Option<Recorte>,
    /// 9-slice: fatias em pixels da imagem e escala dos cantos.
    pub fatias: Option<([f32; 4], f32)>,
    pub w: f32,
    pub h: f32,
    pub grossura: f32,
    pub lado: crate::contorno::Lado,
}

/// Pedido de janela (a implementação decide como criá-la).
#[derive(Debug, Clone)]
pub struct ConfigJanela {
    pub titulo: String,
    /// Tamanho inicial da janela (no celular o sistema impõe o próprio) e da tela lógica, em pixels.
    pub largura: u32,
    pub altura: u32,
    /// Forçar desenho por software (também usado sem tela, p. ex. no CI).
    pub software: bool,
    /// Nome do desenhista do SDL (`opengl`, `direct3d11`...); `None` = o SDL escolhe.
    pub renderer: Option<String>,
    /// Abre sem se mostrar (ver `dentro`).
    pub escondida: bool,
}

pub trait Renderer {
    /// Texto curto para o log (qual backend e qual driver).
    fn descricao(&self) -> String;
    /// O `apresentar` já espera o vídeo (vsync)? Se não, o laço dorme um pouco para não girar a 100% de CPU.
    fn tem_vsync(&self) -> bool;
    /// A janela mudou de tamanho: reaplicar a tela lógica, mantendo a proporção.
    fn redimensionou(&mut self) -> Result<(), String>;
    /// Pinta a janela inteira (inclusive as faixas fora da tela lógica).
    fn limpar(&mut self, cor: Cor) -> Result<(), String>;
    /// Preenche retângulos (coordenadas lógicas) com uma cor.
    fn desenhar(&mut self, cor: Cor, rects: &[Ret]) -> Result<(), String>;
    /// Igual a `desenhar`, com retângulos de posição fracionária (entidades do jogo).
    fn desenhar_f(&mut self, cor: Cor, rects: &[RetF]) -> Result<(), String>;
    /// Igual a `desenhar_f`, com opacidade (0 a 255). Sem suporte a mistura, desenha opaco.
    fn desenhar_f_alfa(&mut self, cor: Cor, alfa: u8, rects: &[RetF]) -> Result<(), String> {
        let _ = alfa;
        self.desenhar_f(cor, rects)
    }
    /// Decodifica e guarda uma textura. O chamador deve fazê-lo fora do laço por quadro.
    fn carregar_sprite(&mut self, png: &[u8]) -> Result<SpriteHandle, String> {
        let _ = png;
        Err("este renderer não suporta Sprite".into())
    }
    /// O retângulo com as bordas nos pixels inteiros da janela.
    fn encostar_na_grade(&self, r: RetF) -> RetF {
        r
    }
    /// Como `carregar_sprite`, sempre com filtro suave (imagens de dentro do player: círculos e cantos).
    fn carregar_sprite_liso(&mut self, png: &[u8]) -> Result<SpriteHandle, String> {
        self.carregar_sprite(png)
    }
    /// A mesma imagem toda branca, com a transparência dela. Feita uma vez e guardada.
    fn silhueta(&mut self, handle: SpriteHandle) -> Result<SpriteHandle, String> {
        Ok(handle)
    }
    /// Textura branca do contorno e quanto ela passa da forma para cada lado (na mesma unidade de `w` e `h`). Feita uma
    /// vez por forma e guardada. `None` = não há o que desenhar.
    fn contorno(&mut self, p: PedidoContorno) -> Result<Option<(SpriteHandle, f32)>, String> {
        let _ = p;
        Ok(None)
    }
    /// O mapa de luz do quadro (RGBA): uma textura só, trocada a cada vez. `None` = este renderer não tem.
    fn mapa_de_luz(&mut self, w: u32, h: u32, rgba: &[u8]) -> Result<Option<SpriteHandle>, String> {
        let _ = (w, h, rgba);
        Ok(None)
    }
    /// Como `desenhar_sprite_cor`, multiplicando (`true`) ou somando ao que está por baixo. Sem suporte, não desenha.
    #[allow(clippy::too_many_arguments)]
    fn desenhar_misturado(
        &mut self,
        handle: SpriteHandle,
        multiplica: bool,
        cor: Cor,
        alfa: u8,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    ) -> Result<(), String> {
        let _ = (
            handle, multiplica, cor, alfa, destino, rotacao, flip_x, flip_y,
        );
        Ok(())
    }
    /// Máscara de opacidade (sem cor) que já vem pronta: letras.
    fn carregar_mascara(&mut self, w: u32, h: u32, alfa: &[u8]) -> Result<SpriteHandle, String> {
        let _ = (w, h, alfa);
        Err("este renderer não suporta máscaras".into())
    }
    /// Liga (`Some`) ou desliga (`None`) o recorte: nada é desenhado fora do retângulo (coordenadas lógicas).
    fn recortar(&mut self, area: Option<RetF>) -> Result<(), String> {
        let _ = area;
        Ok(())
    }
    /// Desenha um pedaço (ou a textura inteira) com opacidade (0 a 255). Sem suporte a mistura, desenha opaca.
    fn desenhar_imagem_alfa(
        &mut self,
        handle: SpriteHandle,
        alfa: u8,
        recorte: Option<Recorte>,
        destino: RetF,
    ) -> Result<(), String> {
        let _ = alfa;
        self.desenhar_sprite(handle, recorte, destino, 0.0, false, false)
    }
    /// Como `desenhar_sprite`, com opacidade (0 a 255). Sem suporte a mistura, desenha opaco.
    #[allow(clippy::too_many_arguments)]
    fn desenhar_sprite_com_alfa(
        &mut self,
        handle: SpriteHandle,
        alfa: u8,
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    ) -> Result<(), String> {
        let _ = alfa;
        self.desenhar_sprite(handle, recorte, destino, rotacao, flip_x, flip_y)
    }
    /// Como `desenhar_sprite_com_alfa`, multiplicando a imagem por `cor` (branco = igual). Sem suporte, ignora a cor.
    #[allow(clippy::too_many_arguments)]
    fn desenhar_sprite_cor(
        &mut self,
        handle: SpriteHandle,
        cor: Cor,
        alfa: u8,
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    ) -> Result<(), String> {
        let _ = cor;
        self.desenhar_sprite_com_alfa(handle, alfa, recorte, destino, rotacao, flip_x, flip_y)
    }
    /// Desenha uma textura inteira com opacidade (0 a 255). Sem suporte a mistura, desenha opaca.
    fn desenhar_sprite_alfa(
        &mut self,
        handle: SpriteHandle,
        alfa: u8,
        destino: RetF,
    ) -> Result<(), String> {
        let _ = alfa;
        self.desenhar_sprite(handle, None, destino, 0.0, false, false)
    }
    /// Desenha uma textura já carregada, sem acessar o pacote ou o disco.
    fn desenhar_sprite(
        &mut self,
        handle: SpriteHandle,
        recorte: Option<Recorte>,
        destino: RetF,
        rotacao: f64,
        flip_x: bool,
        flip_y: bool,
    ) -> Result<(), String> {
        let _ = (handle, recorte, destino, rotacao, flip_x, flip_y);
        Err("este renderer não suporta Sprite".into())
    }
    /// Preenche retângulos em pixels da JANELA (ignora a tela lógica): é o que deixa o HUD nítido e pequeno em
    /// qualquer tamanho de janela. Sem janela de verdade (renderer falso), cai no `desenhar`.
    fn desenhar_janela(&mut self, cor: Cor, rects: &[Ret]) -> Result<(), String> {
        self.desenhar(cor, rects)
    }
    /// Tamanho da janela em pixels (para escolher a escala do HUD).
    fn tamanho_janela(&self) -> (u32, u32) {
        (800, 450)
    }
    /// Como a tela lógica se ajusta à janela (`estado.tela.modo`). Sem janela de verdade não faz nada.
    fn definir_modo_tela(&mut self, modo: crate::tela::ModoTela) -> Result<(), String> {
        let _ = modo;
        Ok(())
    }
    /// Muda o tamanho da tela lógica (modo `expandir`: a largura acompanha a proporção da janela).
    fn definir_tela_logica(&mut self, largura: u32, altura: u32) -> Result<(), String> {
        let _ = (largura, altura);
        Ok(())
    }
    /// Liga ou desliga a tela cheia (só PC).
    fn tela_cheia(&mut self, ligada: bool) -> Result<(), String> {
        let _ = ligada;
        Ok(())
    }
    /// Muda o tamanho da janela (só PC, fora da tela cheia).
    fn definir_tamanho_janela(&mut self, largura: u32, altura: u32) -> Result<(), String> {
        let _ = (largura, altura);
        Ok(())
    }
    /// Mostra o quadro.
    fn apresentar(&mut self);
    /// Salva o último quadro desenhado em BMP (só para teste sem mão humana, com o renderer por software).
    fn capturar(&mut self, _caminho: &str) -> Result<(), String> {
        Err("captura não suportada por este renderer".to_string())
    }
}

const FAIXAS: Cor = Cor(0, 0, 0);
const FUNDO: Cor = Cor(16, 20, 24);
const LOTES: [Cor; 4] = [
    Cor(64, 196, 255),
    Cor(255, 196, 64),
    Cor(129, 199, 132),
    Cor(240, 98, 146),
];
const TEXTO_OK: Cor = Cor(168, 178, 172);
const TEXTO_AVISO: Cor = Cor(255, 138, 128);
const SOMBRA: Cor = Cor(0, 0, 0);

/// Monta e desenha um quadro (fundo, entidades em 4 cores, HUD) por cima de qualquer `Renderer`.
/// Reaproveita os vetores entre quadros (sem alocação por quadro depois do aquecimento).
#[derive(Default)]
pub struct Desenhista {
    lotes: [Vec<RetF>; 4],
    texto: Vec<(i32, i32, u32, u32)>,
    texto_ret: Vec<Ret>,
    sequencia: Vec<RetF>,
}

impl Desenhista {
    fn fundo(&self, r: &mut dyn Renderer, tela: (u32, u32)) -> Result<(), String> {
        // Faixas fora do 16:9 em preto; a área da cena em cinza-azulado.
        r.limpar(FAIXAS)?;
        r.desenhar(
            FUNDO,
            &[Ret {
                x: 0,
                y: 0,
                w: tela.0,
                h: tela.1,
            }],
        )
    }

    /// HUD discreto: texto pequeno (fonte legível), em pixels da janela, no canto, com sombra de 1 px. Sem linhas, nada.
    fn hud(&mut self, r: &mut dyn Renderer, linhas: &[String], aviso: bool) -> Result<(), String> {
        if linhas.is_empty() {
            return Ok(());
        }
        // 1x até 900 px de altura de janela, 2x a partir de 1.300 px... (telas muito grandes)
        let esc = ((r.tamanho_janela().1 as i32) / 900).max(1);
        self.texto.clear();
        for (i, l) in linhas.iter().enumerate() {
            fonte::retangulos(
                l,
                8 * esc,
                6 * esc + i as i32 * fonte::ALTURA_LINHA * esc,
                esc,
                &mut self.texto,
            );
        }
        let cor = if aviso { TEXTO_AVISO } else { TEXTO_OK };
        self.texto_ret.clear();
        self.texto_ret
            .extend(self.texto.iter().map(|&(x, y, w, h)| Ret {
                x: x + esc,
                y: y + esc,
                w,
                h,
            }));
        r.desenhar_janela(SOMBRA, &self.texto_ret)?;
        self.texto_ret.clear();
        self.texto_ret
            .extend(self.texto.iter().map(|&(x, y, w, h)| Ret { x, y, w, h }));
        r.desenhar_janela(cor, &self.texto_ret)
    }

    /// Cena de teste (carga sintética): entidades em 4 cores por índice.
    pub fn quadro<I>(
        &mut self,
        r: &mut dyn Renderer,
        posicoes: I,
        linhas: &[String],
        aviso: bool,
        tela: (u32, u32),
    ) -> Result<(), String>
    where
        I: Iterator<Item = (f64, f64)>,
    {
        self.fundo(r, tela)?;
        for l in self.lotes.iter_mut() {
            l.clear();
        }
        for (i, (x, y)) in posicoes.enumerate() {
            self.lotes[i & 3].push(RetF {
                x: x as f32 - 2.0,
                y: y as f32 - 2.0,
                w: 4.0,
                h: 4.0,
            });
        }
        for (l, c) in self.lotes.iter().zip(LOTES) {
            if !l.is_empty() {
                r.desenhar_f(c, l)?;
            }
        }
        self.hud(r, linhas, aviso)?;
        r.apresentar();
        Ok(())
    }

    /// Pacote de jogo: cada item traz a própria cor e retângulo. A ordem dos itens é a ordem de desenho
    /// (sequências seguidas da mesma cor viram uma única chamada).
    pub fn quadro_coloridos<I>(
        &mut self,
        r: &mut dyn Renderer,
        itens: I,
        linhas: &[String],
        aviso: bool,
        tela: (u32, u32),
    ) -> Result<(), String>
    where
        I: Iterator<Item = (Cor, RetF)>,
    {
        self.fundo(r, tela)?;
        self.sequencia.clear();
        let mut atual: Option<Cor> = None;
        for (cor, ret) in itens {
            if atual != Some(cor) {
                if let Some(c) = atual {
                    r.desenhar_f(c, &self.sequencia)?;
                    self.sequencia.clear();
                }
                atual = Some(cor);
            }
            self.sequencia.push(ret);
        }
        if let Some(c) = atual {
            r.desenhar_f(c, &self.sequencia)?;
        }
        self.hud(r, linhas, aviso)?;
        r.apresentar();
        Ok(())
    }

    pub fn quadro_misto<I>(
        &mut self,
        r: &mut dyn Renderer,
        itens: I,
        linhas: &[String],
        aviso: bool,
        tela: (u32, u32),
        hud_jogo: &HudJogo,
    ) -> Result<(), String>
    where
        I: Iterator<Item = ItemDesenho>,
    {
        self.fundo(r, tela)?;
        for item in itens {
            match item {
                ItemDesenho::Escurecer(h, r_) => {
                    r.desenhar_misturado(h, true, Cor(255, 255, 255), 255, r_, 0.0, false, false)?
                }
                ItemDesenho::Somar {
                    cor,
                    alfa,
                    handle,
                    destino,
                    rotacao,
                    flip_x,
                    flip_y,
                } => r.desenhar_misturado(
                    handle, false, cor, alfa, destino, rotacao, flip_x, flip_y,
                )?,
                ItemDesenho::Cor(cor, rect) => r.desenhar_f(cor, &[rect])?,
                ItemDesenho::CorAlfa(cor, alfa, rect) => r.desenhar_f_alfa(cor, alfa, &[rect])?,
                ItemDesenho::SpriteAlfa {
                    alfa,
                    handle,
                    recorte,
                    destino,
                    rotacao,
                    flip_x,
                    flip_y,
                } => r.desenhar_sprite_com_alfa(
                    handle, alfa, recorte, destino, rotacao, flip_x, flip_y,
                )?,
                ItemDesenho::SpriteCor {
                    cor,
                    alfa,
                    handle,
                    recorte,
                    destino,
                    rotacao,
                    flip_x,
                    flip_y,
                    capa,
                } => {
                    if !capa.is_some_and(|(_, _, a)| a == alfa) {
                        r.desenhar_sprite_cor(
                            handle, cor, alfa, recorte, destino, rotacao, flip_x, flip_y,
                        )?;
                    }
                    if let Some((h, c, a)) = capa {
                        r.desenhar_sprite_cor(h, c, a, recorte, destino, rotacao, flip_x, flip_y)?;
                    }
                }
                ItemDesenho::Sprite {
                    handle,
                    recorte,
                    destino,
                    rotacao,
                    flip_x,
                    flip_y,
                } => r.desenhar_sprite(handle, recorte, destino, rotacao, flip_x, flip_y)?,
            }
        }
        // HUD de jogo (coordenadas de tela, depois do mundo) e por cima o HUD de diagnóstico.
        for t in hud_jogo.textos.iter().filter(|t| !t.rects.is_empty()) {
            r.desenhar_f_alfa(t.cor, t.alfa, &t.rects)?;
        }
        // Texto com fonte TTF: uma textura por letra.
        for (h, destino) in hud_jogo.glifos {
            r.desenhar_sprite(*h, None, *destino, 0.0, false, false)?;
        }
        for c in hud_jogo.ui {
            match *c {
                CmdUi::Ret(cor, a, rect) => r.desenhar_f_alfa(cor, a, &[rect])?,
                CmdUi::Sprite(h, a, rect) => r.desenhar_sprite_alfa(h, a, rect)?,
                CmdUi::Imagem(h, cor, a, rec, rect) => {
                    // Pedaços do 9-slice encostam uns nos outros: na grade de pixels não sobra fresta entre eles.
                    let rect = if rec.is_some() {
                        r.encostar_na_grade(rect)
                    } else {
                        rect
                    };
                    r.desenhar_sprite_cor(h, cor, a, rec, rect, 0.0, false, false)?
                }
                CmdUi::Recorte(area) => r.recortar(area)?,
            }
        }
        r.recortar(None)?;
        for (cor, alfa) in hud_jogo.sobre {
            r.desenhar_f_alfa(
                *cor,
                *alfa,
                &[RetF {
                    x: 0.0,
                    y: 0.0,
                    w: tela.0 as f32,
                    h: tela.1 as f32,
                }],
            )?;
        }
        self.hud(r, linhas, aviso)?;
        r.apresentar();
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(Default)]
    struct Falso {
        chamadas: Vec<String>,
        rects: usize,
        cores: Vec<Cor>,
    }

    impl Renderer for Falso {
        fn descricao(&self) -> String {
            "falso".into()
        }
        fn tem_vsync(&self) -> bool {
            true
        }
        fn redimensionou(&mut self) -> Result<(), String> {
            self.chamadas.push("redimensionou".into());
            Ok(())
        }
        fn limpar(&mut self, _: Cor) -> Result<(), String> {
            self.chamadas.push("limpar".into());
            Ok(())
        }
        fn desenhar(&mut self, c: Cor, rects: &[Ret]) -> Result<(), String> {
            self.chamadas.push("desenhar".into());
            self.rects += rects.len();
            self.cores.push(c);
            Ok(())
        }
        fn desenhar_f(&mut self, c: Cor, rects: &[RetF]) -> Result<(), String> {
            self.chamadas.push("desenhar".into());
            self.rects += rects.len();
            self.cores.push(c);
            Ok(())
        }
        fn apresentar(&mut self) {
            self.chamadas.push("apresentar".into());
        }
    }

    fn linhas() -> Vec<String> {
        vec![
            "FPS 60  N 10".into(),
            "TEMPO 16.7 MS".into(),
            "SEM ATRASO".into(),
        ]
    }

    #[test]
    fn quadro_limpa_desenha_e_apresenta_nessa_ordem() {
        let mut f = Falso::default();
        let mut d = Desenhista::default();
        let pos = (0..10).map(|i| (i as f64 * 10.0, 20.0));
        d.quadro(&mut f, pos, &linhas(), false, (800, 450)).unwrap();
        assert_eq!(f.chamadas.first().map(String::as_str), Some("limpar"));
        assert_eq!(f.chamadas.last().map(String::as_str), Some("apresentar"));
        assert_eq!(f.chamadas.iter().filter(|c| *c == "limpar").count(), 1);
        assert_eq!(f.chamadas.iter().filter(|c| *c == "apresentar").count(), 1);
        // fundo (1) + 10 entidades + caixa do HUD (1) + pixels do texto (> 0)
        assert!(f.rects > 12, "{}", f.rects);
    }

    #[test]
    fn entidades_sao_divididas_em_4_cores() {
        let mut f = Falso::default();
        let mut d = Desenhista::default();
        d.quadro(
            &mut f,
            (0..8).map(|i| (i as f64, 5.0)),
            &linhas(),
            false,
            (800, 450),
        )
        .unwrap();
        for c in LOTES {
            assert!(f.cores.contains(&c));
        }
    }

    #[test]
    fn cena_vazia_nao_desenha_lotes_vazios() {
        let mut f = Falso::default();
        let mut d = Desenhista::default();
        d.quadro(&mut f, std::iter::empty(), &linhas(), false, (800, 450))
            .unwrap();
        assert!(!f.cores.iter().any(|c| LOTES.contains(c)));
    }

    #[test]
    fn coloridos_respeitam_a_ordem_e_agrupam_cores_seguidas() {
        let mut f = Falso::default();
        let mut d = Desenhista::default();
        let r = |x: i32| RetF {
            x: x as f32,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        };
        let (a, b) = (Cor(1, 1, 1), Cor(2, 2, 2));
        let itens = vec![(a, r(0)), (a, r(1)), (b, r(2)), (a, r(3))];
        d.quadro_coloridos(&mut f, itens.into_iter(), &linhas(), false, (800, 450))
            .unwrap();
        // fundo, [a a], [b], [a], caixa do HUD, texto
        let cores_itens: Vec<Cor> = f.cores[1..f.cores.len() - 2].to_vec();
        assert_eq!(cores_itens, vec![a, b, a]);
        assert_eq!(f.chamadas.last().map(String::as_str), Some("apresentar"));
    }

    #[test]
    fn aviso_muda_a_cor_do_texto() {
        let mut d = Desenhista::default();
        let mut a = Falso::default();
        d.quadro(&mut a, std::iter::empty(), &linhas(), false, (800, 450))
            .unwrap();
        let mut b = Falso::default();
        d.quadro(&mut b, std::iter::empty(), &linhas(), true, (800, 450))
            .unwrap();
        assert_eq!(a.cores.last(), Some(&TEXTO_OK));
        assert_eq!(b.cores.last(), Some(&TEXTO_AVISO));
    }

    #[test]
    fn erro_do_renderer_sobe_e_nao_apresenta() {
        struct Quebrado;
        impl Renderer for Quebrado {
            fn descricao(&self) -> String {
                String::new()
            }
            fn tem_vsync(&self) -> bool {
                false
            }
            fn redimensionou(&mut self) -> Result<(), String> {
                Ok(())
            }
            fn limpar(&mut self, _: Cor) -> Result<(), String> {
                Err("falhou".into())
            }
            fn desenhar(&mut self, _: Cor, _: &[Ret]) -> Result<(), String> {
                Ok(())
            }
            fn desenhar_f(&mut self, _: Cor, _: &[RetF]) -> Result<(), String> {
                Ok(())
            }
            fn apresentar(&mut self) {
                panic!("não devia apresentar");
            }
        }
        let mut d = Desenhista::default();
        let e = d.quadro(
            &mut Quebrado,
            std::iter::empty(),
            &linhas(),
            false,
            (800, 450),
        );
        assert_eq!(e, Err("falhou".to_string()));
    }
}
