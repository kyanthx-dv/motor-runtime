//! Laço do player: SDL2 (janela, input, desenho de retângulos) + `runtime-core` + `Relogio` de passo fixo.
use crate::animacao_sprite::{self, Folha};
use crate::audio::{Mixer, Som};
use crate::camera_vista::VistaCamera;
use crate::cursor::{self, Forma};
use crate::efeitos::{self, Efeitos};
use crate::hud_jogo;
use crate::input::{Direcao, Entrada};
use crate::interpolacao::Anterior;
use crate::menu::{self, Controlador, Efeito, TeclaMenu, Valores};
use crate::pacote;
use crate::particulas::{self, Sistema as Particulas};
use crate::progresso::{self, Save};
use crate::regras;
use crate::relogio::Relogio;
use crate::render::{
    ConfigJanela, Cor, Desenhista, HudJogo, ItemDesenho, Renderer, RetF, SpriteHandle,
};
use crate::render_sdl::RendererSdl;
use runtime_core::Cena;
use sdl2::audio::{AudioCallback, AudioSpecDesired};
use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Tela lógica da cena (a mesma que a ABI usa); o SDL escala para a janela.
use crate::pacote::{DT_FIXO, DT_PASSO as DT_CHAMADA, TELA};
const MAX_PASSOS: u32 = 4;
const MAX_REAL: f64 = 0.25;
const CARGAS: [u32; 3] = [1000, 5000, 10000];
const REINICIO_S: f64 = 45.0;

/// Música de fundo do jogo (`estado.musica`: nome de um som de `estado.sons`), em laço.
fn iniciar_musica(mixer: &mut Mixer, estado: &serde_json::Value, sons: &HashMap<String, Arc<Som>>) {
    if let Some(som) = estado
        .get("musica")
        .and_then(serde_json::Value::as_str)
        .and_then(|n| sons.get(n))
    {
        mixer.tocar_repetindo(som.clone());
    }
}

/// Volumes (%) pelos quais o botão `volume` do menu passa.
const NIVEIS_VOLUME: [u8; 5] = [100, 75, 50, 25, 0];

/// Ponte entre o `Mixer` (sem SDL) e o callback de áudio do SDL.
struct Voz(Mixer);

impl AudioCallback for Voz {
    type Channel = i16;
    fn callback(&mut self, saida: &mut [i16]) {
        self.0.misturar(saida);
    }
}

#[derive(Clone, Copy)]
struct SpritePronto {
    handle: SpriteHandle,
    largura: f32,
    altura: f32,
    origem_x: f32,
    origem_y: f32,
    escala: f32,
    rotacao: f64,
    flip_x: bool,
    flip_y: bool,
    espelhar_auto: bool,
    olha_esquerda: bool,
    /// `Sprite.esmaecer`: opacidade mínima quando o jogador está atrás.
    esmaecer: Option<f32>,
    /// Folha de sprites animada: `largura`/`altura` valem para UM quadro.
    folha: Option<Folha>,
}

#[derive(Debug, Clone)]
pub struct Opcoes {
    pub carga: u32,
    /// Fecha sozinho depois de N segundos (para o CI e para testes sem mão humana).
    pub auto_sair: Option<f64>,
    /// Renderer por software (também escolhido se `SDL_VIDEODRIVER=dummy`).
    pub software: bool,
    /// `--renderer NOME`: vence o `estado.tela.renderer`.
    pub renderer: Option<String>,
    /// Pacote de jogo: no computador, a pasta com `cena.json`; no Android, o nome da pasta dentro dos assets do APK.
    /// Sem pacote, roda a carga sintética de teste (1.000/5.000/10.000).
    pub pacote: Option<String>,
    /// HUD de diagnóstico. `None` = padrão do modo: ligado na carga de teste, desligado no pacote (preview limpo).
    /// A tecla H liga/desliga em qualquer modo.
    pub hud: Option<bool>,
    /// Começa com as caixas de colisão desenhadas (F3 liga e desliga).
    pub hitboxes: bool,
    /// Mostra o erro numa caixa de mensagem (jogador sem console). Android sempre mostra; no PC o `main` liga isto
    /// quando esconde o console.
    pub caixa_de_erro: bool,
    /// Teste sem mão humana: ao sair por `auto_sair`, salva o último quadro neste arquivo BMP.
    pub captura: Option<String>,
    /// Teste sem mão humana: teclas injetadas no horário (segundos desde a abertura; nome do SDL, ex. "Escape").
    pub teclas: Vec<(f64, String)>,
    /// Teste sem mão humana: cliques do mouse (segundos, x, y em pixels da janela).
    pub cliques: Vec<(f64, i32, i32)>,
    /// Pasta do save (testes). Sem isto vale a pasta de dados do usuário do sistema.
    pub pasta_save: Option<String>,
    /// Arquivo JSON onde o player grava os erros de execução (total, cena, origem, mensagem, contagem).
    pub erros: Option<String>,
    /// Arquivo com a cena que o editor regrava enquanto o jogo roda (ver `ao_vivo`).
    pub ao_vivo: Option<String>,
    /// Simula um celular no computador: janela deste tamanho e controles de toque (ver `celular`).
    pub celular: Option<(u32, u32)>,
    /// Fixa os sorteios dos scripts; sem ela, cada partida é diferente.
    pub semente: Option<u64>,
    /// Aberto pela app da Veyra (ver `na_app`).
    pub na_app: Option<crate::na_app::Dados>,
    /// Janela da app onde o jogo é desenhado (ver `dentro`).
    pub dentro: Option<isize>,
    /// Pasta por onde o jogo e a app conversam (ver `rede`).
    pub canal: Option<String>,
    /// Língua do jogo (`pt`, `en`...); sem ela, a do aparelho (ver `linguas`).
    pub lingua: Option<String>,
    /// Manda no lugar do `id_jogo` da cena.
    pub id_jogo: Option<String>,
}

impl Opcoes {
    pub fn padrao() -> Self {
        Self {
            carga: 1000,
            auto_sair: None,
            software: false,
            renderer: None,
            pacote: None,
            hud: None,
            hitboxes: false,
            celular: None,
            semente: None,
            na_app: None,
            dentro: None,
            lingua: None,
            id_jogo: None,
            caixa_de_erro: false,
            captura: None,
            teclas: Vec::new(),
            cliques: Vec::new(),
            canal: None,
            pasta_save: None,
            erros: None,
            ao_vivo: None,
        }
    }
}

struct Lcg(u64);
impl Lcg {
    fn prox(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

/// Entidades com posição aleatória e velocidade suave rumo ao centro (mesma cena da demo Flutter).
fn criar_cena(n: u32) -> Result<Cena, String> {
    let mut rnd = Lcg(7);
    let mut cena = Cena::nova();
    let (cx, cy) = (TELA.0 / 2.0, TELA.1 / 2.0);
    for _ in 0..n {
        let x = 12.0 + rnd.prox() * (TELA.0 - 24.0);
        let y = 12.0 + rnd.prox() * (TELA.1 - 24.0);
        let ent = serde_json::json!({
            "nome": "e",
            "Transform": {"x": x, "y": y},
            "Velocity": {"vx": (cx - x) * 0.02, "vy": (cy - y) * 0.02},
        });
        cena.create(&ent)
            .map_err(|e| format!("{}: {}", e.codigo.como_str(), e.detalhe))?;
    }
    Ok(cena)
}

/// Lê o texto do `cena.json`. Android: de dentro do APK (SDL lê os assets); computador: da pasta indicada.
#[cfg(target_os = "android")]
fn ler_cena(origem: &str, cena: Option<&str>) -> Result<String, String> {
    use std::io::Read;
    let caminho = format!("{origem}/{}", pacote::caminho_da_cena(cena)?);
    let mut f = sdl2::rwops::RWops::from_file(&caminho, "rb")
        .map_err(|e| format!("não foi possível abrir {caminho} dentro do APK: {e}"))?;
    let mut t = String::new();
    f.read_to_string(&mut t)
        .map_err(|e| format!("não foi possível ler {caminho} dentro do APK: {e}"))?;
    Ok(t)
}

#[cfg(target_os = "android")]
fn ler_asset(origem: &str, rel: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let caminho = format!("{origem}/assets/{rel}");
    let mut f = sdl2::rwops::RWops::from_file(&caminho, "rb")
        .map_err(|e| format!("não foi possível abrir {caminho} dentro do APK: {e}"))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)
        .map_err(|e| format!("não foi possível ler {caminho} dentro do APK: {e}"))?;
    Ok(bytes)
}

/// No modo `expandir`, a tela lógica acompanha a proporção da janela (no celular, até encher a tela); nos outros fica
/// na base da orientação (800x450 ou 450x800).
fn reajustar_logica<R: Renderer>(
    render: &mut R,
    cfg: &crate::tela::ConfigTela,
    aparelho: bool,
    viva: &mut (f64, f64),
) -> Result<(), String> {
    let base = cfg.orientacao.base();
    *viva = if cfg.modo != crate::tela::ModoTela::Expandir {
        base
    } else if aparelho {
        crate::tela::logica_sem_faixas(base, render.tamanho_janela())
    } else {
        crate::tela::logica_expandida(base, render.tamanho_janela())
    };
    render.definir_tela_logica(viva.0 as u32, viva.1 as u32)
}

/// Toque como o SDL entrega -> normalizado na tela lógica (ver `tela::toque_sdl_para_logico`).
fn toque_logico<R: Renderer>(
    render: &R,
    modo: crate::tela::ModoTela,
    viva: (f64, f64),
    x: f32,
    y: f32,
) -> (f32, f32) {
    crate::tela::toque_sdl_para_logico(
        modo,
        (viva.0 as u32, viva.1 as u32),
        render.tamanho_janela(),
        (x, y),
    )
}

/// Modo celular: botão esquerdo do mouse vira um dedo; o resto do mouse é descartado.
fn como_dedo(ev: Event, apertado: &mut bool, base: (f64, f64)) -> Option<Event> {
    let dedo = |x: i32, y: i32| crate::celular::dedo_do_mouse(x, y, base);
    let (touch_id, finger_id, dx, dy, pressure) = (0i64, 1i64, 0.0f32, 0.0f32, 1.0f32);
    match ev {
        Event::MouseButtonDown {
            timestamp,
            mouse_btn: MouseButton::Left,
            which,
            x,
            y,
            ..
        } if which != MOUSE_DO_TOQUE => {
            *apertado = true;
            let (x, y) = dedo(x, y);
            Some(Event::FingerDown {
                timestamp,
                touch_id,
                finger_id,
                x,
                y,
                dx,
                dy,
                pressure,
            })
        }
        Event::MouseMotion {
            timestamp,
            which,
            x,
            y,
            ..
        } if which != MOUSE_DO_TOQUE => {
            let (x, y) = dedo(x, y);
            apertado.then_some(Event::FingerMotion {
                timestamp,
                touch_id,
                finger_id,
                x,
                y,
                dx,
                dy,
                pressure,
            })
        }
        Event::MouseButtonUp {
            timestamp,
            mouse_btn: MouseButton::Left,
            which,
            x,
            y,
            ..
        } if which != MOUSE_DO_TOQUE => {
            *apertado = false;
            let (x, y) = dedo(x, y);
            Some(Event::FingerUp {
                timestamp,
                touch_id,
                finger_id,
                x,
                y,
                dx,
                dy,
                pressure,
            })
        }
        Event::MouseButtonDown { which, .. } | Event::MouseButtonUp { which, .. }
            if which != MOUSE_DO_TOQUE =>
        {
            None
        }
        outro => Some(outro),
    }
}

/// Identificador do "mouse" que o SDL inventa a partir do toque. Esses eventos já chegam como `Finger*`.
const MOUSE_DO_TOQUE: u32 = u32::MAX;

fn menu_aberto(menu: &Option<Controlador>) -> bool {
    menu.as_ref().is_some_and(Controlador::aberto)
}

/// Ponto normalizado na janela (toque ou mouse) -> pixels da tela lógica (onde o menu é desenhado).
fn ponto_logico<R: Renderer>(
    render: &R,
    modo: crate::tela::ModoTela,
    viva: (f64, f64),
    x: f32,
    y: f32,
) -> (f32, f32) {
    let (lx, ly) = toque_logico(render, modo, viva, x, y);
    (lx * viva.0 as f32, ly * viva.1 as f32)
}

/// Ponteiro do mouse como o SDL entrega -> pixels da tela lógica. Com a tela lógica do SDL (`caber`, `inteiro`,
/// `expandir`) o próprio SDL já devolve pixels lógicos; em `esticar` e `preencher` chega em pixels da janela.
fn mouse_logico<R: Renderer>(
    render: &R,
    modo: crate::tela::ModoTela,
    viva: (f64, f64),
    x: i32,
    y: i32,
) -> (f32, f32) {
    use crate::tela::ModoTela;
    match modo {
        ModoTela::Caber | ModoTela::Inteiro | ModoTela::Expandir => (x as f32, y as f32),
        ModoTela::Esticar | ModoTela::Preencher => {
            let (jw, jh) = render.tamanho_janela();
            ponto_logico(
                render,
                modo,
                viva,
                x as f32 / jw.max(1) as f32,
                y as f32 / jh.max(1) as f32,
            )
        }
    }
}

/// Cria os sprites (texturas) de uma cena, na ordem das entidades com Transform.
/// Grava o progresso: na cena de destino quando o jogo vai trocar (voltar a ele recomeça nela), senão na atual.
fn gravar_progresso(
    dir: &std::path::Path,
    id: &str,
    destino: Option<&str>,
    atual: Option<&str>,
    cena: &Cena,
    persistir: &[String],
) {
    let onde = destino.or(atual);
    let sv = Save {
        cena: onde.unwrap_or_default().to_string(),
        vars: progresso::capturar(cena, persistir),
    };
    if let Err(e) = progresso::gravar(dir, id, &sv) {
        eprintln!("player: não foi possível salvar: {e}");
    }
}

/// Texturas das imagens da interface, por arquivo; ficam entre cenas (carrega uma vez só).
type ImagensUi = HashMap<String, (crate::render::SpriteHandle, u32, u32)>;

/// Textura de um arquivo do jogo; as imagens de dentro do player saem sempre lisas.
fn textura(render: &mut RendererSdl, arquivo: &str, bytes: &[u8]) -> Result<SpriteHandle, String> {
    if crate::recursos::e_embutido(arquivo) {
        render.carregar_sprite_liso(bytes)
    } else {
        render.carregar_sprite(bytes)
    }
}

/// Texturas das imagens de `Aparencia` (e do quadrado), no mesmo mapa do `trocar_sprite`.
fn carregar_aparencias(
    render: &mut RendererSdl,
    bases: &HashMap<u64, crate::aparencia::Base>,
    assets: &pacote::AssetCache,
    mapa: &mut HashMap<String, SpriteHandle>,
) -> Result<(), String> {
    let mut lista = crate::aparencia::imagens(bases);
    lista.push(crate::recursos::QUADRADO.to_string());
    carregar_texturas(render, &lista, assets, mapa)
}

fn carregar_texturas(
    render: &mut RendererSdl,
    lista: &[String],
    assets: &pacote::AssetCache,
    mapa: &mut HashMap<String, SpriteHandle>,
) -> Result<(), String> {
    for arq in lista {
        if mapa.contains_key(arq) {
            continue;
        }
        let (_, bytes) = assets
            .obter(arq)
            .ok_or_else(|| format!("imagem ausente {arq}"))?;
        let h = textura(render, arq, bytes)?;
        mapa.insert(arq.clone(), h);
    }
    Ok(())
}

/// Refaz a interface depois que `mudar_ui` ou uma transição mexeu nela. Se o resultado não vale, volta ao de antes.
fn refazer_interface(
    render: &mut RendererSdl,
    cena: &mut Cena,
    antes: (Option<serde_json::Value>, Option<serde_json::Value>),
    assets: &pacote::AssetCache,
    imagens: &mut ImagensUi,
    ficam: (
        &mut Vec<crate::ui::Elemento>,
        &mut Vec<crate::ui::Elemento>,
        &mut crate::interfaces::Gerente,
    ),
) -> Result<(), String> {
    let r = crate::interfaces::ler(&cena.estado).and_then(|c| {
        for lista in c.listas() {
            carregar_imagens_ui(render, lista, assets, imagens).map_err(|e| {
                format!("{e} (ponha a imagem em estado.sprites_extra para usá-la num script)")
            })?;
        }
        Ok(c)
    });
    match r {
        Ok(c) => {
            (*ficam.0, *ficam.1) = (c.fixa, c.topo);
            ficam.2.atualizar(c.nomeadas);
            Ok(())
        }
        Err(e) => {
            for (k, v) in [("interface", antes.0), ("interfaces", antes.1)] {
                if let (Some(v), Some(m)) = (v, cena.estado.as_object_mut()) {
                    m.insert(k.into(), v);
                }
            }
            Err(e)
        }
    }
}

fn carregar_imagens_ui(
    render: &mut RendererSdl,
    interface: &[crate::ui::Elemento],
    assets: &pacote::AssetCache,
    mapa: &mut ImagensUi,
) -> Result<(), String> {
    for arq in crate::ui::imagens_usadas(interface) {
        if mapa.contains_key(&arq) {
            continue;
        }
        let (info, bytes) = assets
            .obter(&arq)
            .ok_or_else(|| format!("interface: imagem ausente {arq}"))?;
        let h =
            textura(render, &arq, bytes).map_err(|e| format!("interface: imagem {arq}: {e}"))?;
        mapa.insert(arq, (h, info.largura, info.altura));
    }
    Ok(())
}

/// Carrega as texturas dos tilesets dos mapas (uma vez por arquivo; ficam entre cenas).
fn carregar_tilesets(
    render: &mut RendererSdl,
    mapas: &[crate::tilemap::Mapa],
    assets: &pacote::AssetCache,
    tex: &mut crate::tilemap::Texturas,
) -> Result<(), String> {
    for arq in crate::tilemap::tilesets_usados(mapas) {
        if tex.contains_key(&arq) {
            continue;
        }
        let (info, bytes) = assets
            .obter(&arq)
            .ok_or_else(|| format!("Tiles: tileset ausente {arq}"))?;
        let h = render
            .carregar_sprite(bytes)
            .map_err(|e| format!("Tiles: tileset {arq}: {e}"))?;
        tex.insert(arq, (h, info.largura, info.altura));
    }
    Ok(())
}

/// Mantém `visuais`, `sprites` e `ids` na MESMA ordem de `cena.posicoes()`. Entidades criadas pelo próprio runtime
/// (colisores `_tile` dos mapas) ou clonadas por scripts entram no fim da cena em momentos diferentes; sem este
/// acerto o desenho de um objeto poderia cair em outro. Entidade desconhecida ganha um visual vazio (0 x 0).
/// Devolve se algo mudou.
fn alinhar_visuais(
    cena: &Cena,
    visuais: &mut Vec<pacote::Visual>,
    sprites: &mut Vec<Option<SpritePronto>>,
    ids: &mut Vec<u64>,
) -> bool {
    if cena.posicoes().map(|p| p.0).eq(ids.iter().copied()) {
        return false;
    }
    let indice: HashMap<u64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let (mut v, mut s, mut n) = (Vec::new(), Vec::new(), Vec::new());
    for (id, _, _) in cena.posicoes() {
        match indice.get(&id) {
            Some(&i) => {
                v.push(visuais[i]);
                s.push(sprites[i]);
            }
            None => {
                v.push(pacote::Visual {
                    w: 0,
                    h: 0,
                    cor: Cor(0, 0, 0),
                });
                s.push(None);
            }
        }
        n.push(id);
    }
    (*visuais, *sprites, *ids) = (v, s, n);
    true
}

/// `estado.acoes` já com os nomes de tecla resolvidos para `Keycode`.
struct AcaoRes {
    teclas: Vec<Keycode>,
    pad: Vec<crate::acoes::Botao>,
}

impl AcaoRes {
    fn ativa(&self, teclas: &HashSet<Keycode>, pad: &HashSet<crate::acoes::Botao>) -> bool {
        self.teclas.iter().any(|k| teclas.contains(k)) || self.pad.iter().any(|b| pad.contains(b))
    }
}

fn resolver_acao(nome: &str, a: &crate::acoes::Acao) -> Result<AcaoRes, String> {
    let teclas = a
        .teclas
        .iter()
        .map(|t| {
            Keycode::from_name(t)
                .ok_or_else(|| format!("estado.acoes.{nome}: tecla \"{t}\" desconhecida"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(AcaoRes {
        teclas,
        pad: a.pad.clone(),
    })
}

fn botao_do_sdl(b: sdl2::controller::Button) -> Option<crate::acoes::Botao> {
    use crate::acoes::Botao;
    use sdl2::controller::Button as B;
    Some(match b {
        B::A => Botao::A,
        B::B => Botao::B,
        B::X => Botao::X,
        B::Y => Botao::Y,
        B::Start => Botao::Start,
        B::Back => Botao::Voltar,
        B::LeftShoulder => Botao::Lb,
        B::RightShoulder => Botao::Rb,
        B::LeftStick => Botao::L3,
        B::RightStick => Botao::R3,
        B::DPadUp => Botao::Cima,
        B::DPadDown => Botao::Baixo,
        B::DPadLeft => Botao::Esq,
        B::DPadRight => Botao::Dir,
        _ => return None,
    })
}

/// Um botão do controle foi apertado ou solto: atualiza o conjunto, navega o menu ou liga os padrões do jogo.
fn reagir_pad(
    b: crate::acoes::Botao,
    apertado: bool,
    cfg: &crate::acoes::Config,
    entrada: &mut crate::input::Entrada,
    menu: &mut Option<Controlador>,
    efeitos: &mut Vec<Efeito>,
    pad: &mut HashSet<crate::acoes::Botao>,
) {
    use crate::acoes::Botao;
    use crate::input::Direcao;
    if apertado {
        pad.insert(b);
    } else {
        pad.remove(&b);
    }
    let dir = match b {
        Botao::Esq => Some((Direcao::Esquerda, 0)),
        Botao::Dir => Some((Direcao::Direita, 1)),
        Botao::Cima => Some((Direcao::Cima, 2)),
        Botao::Baixo => Some((Direcao::Baixo, 3)),
        _ => None,
    };
    let aberto = menu.as_ref().is_some_and(Controlador::aberto);
    if apertado && aberto {
        let tecla = match b {
            Botao::Cima => Some(TeclaMenu::Cima),
            Botao::Baixo => Some(TeclaMenu::Baixo),
            Botao::A => Some(TeclaMenu::Confirmar),
            Botao::B | Botao::Start => Some(TeclaMenu::Voltar),
            _ => None,
        };
        if let (Some(t), Some(m)) = (tecla, menu.as_mut()) {
            efeitos.push(m.tecla(t));
        }
        return;
    }
    if apertado && b == Botao::Start {
        if let Some(m) = menu.as_mut().filter(|m| m.tem_pausa()) {
            entrada.soltar_tudo();
            m.abrir_pausa();
        }
        return;
    }
    // Soltar sempre solta; apertar só vale sem menu e se o jogo não trocou esse controle por uma ação sua.
    if let Some((d, i)) = dir {
        if cfg.embutidas[i].is_none() {
            entrada.pad_direcao(d, apertado && !aberto);
        }
    } else if b == Botao::A && cfg.embutidas[4].is_none() {
        entrada.pad_acao(apertado && !aberto);
    }
}

/// Analógico: tira a zona morta (25%) e reescala para 0..1.
fn sem_zona_morta(valor: i16) -> f32 {
    let v = f32::from(valor) / 32767.0;
    if v.abs() < 0.25 {
        0.0
    } else {
        v.signum() * ((v.abs() - 0.25) / 0.75).min(1.0)
    }
}

/// Partículas viram itens de desenho: quadrado parado é um retângulo com opacidade; as outras formas e as
/// imagens são sprites tingidos (a textura das formas é gerada na primeira vez que aparece).
fn itens_particulas(
    render: &mut RendererSdl,
    desenhos: &[crate::particulas::Desenho],
    cam: &VistaCamera,
    formas_tex: &mut HashMap<crate::particulas::Forma, SpriteHandle>,
    texturas: &mut HashMap<String, SpriteHandle>,
    assets: &pacote::AssetCache,
) -> Vec<ItemDesenho> {
    use crate::particulas::Forma;
    let mut saida = Vec::with_capacity(desenhos.len());
    for d in desenhos {
        let l = d.lado as f32;
        if d.forma == Forma::Quadrado && d.angulo == 0.0 {
            saida.push(ItemDesenho::CorAlfa(
                d.cor,
                d.alfa,
                cam.retangulo(RetF {
                    x: d.x as f32 - l / 2.0,
                    y: d.y as f32 - l / 2.0,
                    w: l,
                    h: l,
                }),
            ));
            continue;
        }
        let (handle, w, h) = if d.forma == Forma::Imagem {
            let Some(caminho) = d.imagem.as_deref() else {
                continue;
            };
            let Some((info, bytes)) = assets.obter(caminho) else {
                continue;
            };
            let handle = match texturas.get(caminho) {
                Some(h) => *h,
                None => match render.carregar_sprite(bytes) {
                    Ok(h) => {
                        texturas.insert(caminho.to_string(), h);
                        h
                    }
                    Err(_) => continue,
                },
            };
            // `tamanho` é a altura; a largura segue a proporção da imagem.
            let prop = info.largura as f32 / info.altura.max(1) as f32;
            (handle, l * prop, l)
        } else {
            let handle = match formas_tex.get(&d.forma) {
                Some(h) => *h,
                None => match render.carregar_sprite(&crate::formas::png(d.forma)) {
                    Ok(h) => {
                        formas_tex.insert(d.forma, h);
                        h
                    }
                    Err(_) => continue,
                },
            };
            (handle, l, l)
        };
        saida.push(ItemDesenho::SpriteCor {
            capa: None,
            cor: d.cor,
            alfa: d.alfa,
            handle,
            recorte: None,
            destino: cam.retangulo(RetF {
                x: d.x as f32 - w / 2.0,
                y: d.y as f32 - h / 2.0,
                w,
                h,
            }),
            rotacao: d.angulo,
            flip_x: false,
            flip_y: false,
        });
    }
    saida
}

/// `trocar_sprite`: o mesmo objeto, com outra imagem (mantém origem, escala, espelho e o tamanho do quadro da folha).
fn trocar_sprite(
    render: &mut RendererSdl,
    assets: &pacote::AssetCache,
    texturas: &mut HashMap<String, SpriteHandle>,
    atual: Option<SpritePronto>,
    caminho: &str,
) -> Result<SpritePronto, String> {
    let atual = atual.ok_or("script: trocar_sprite: o objeto não tem Sprite")?;
    let (info, bytes) = assets.obter(caminho).ok_or_else(|| {
        format!("script: trocar_sprite: \"{caminho}\" não está na cena nem em estado.sprites_extra")
    })?;
    let handle = match texturas.get(caminho) {
        Some(h) => *h,
        None => {
            let h = textura(render, caminho, bytes)
                .map_err(|e| format!("script: trocar_sprite {caminho}: {e}"))?;
            texturas.insert(caminho.to_string(), h);
            h
        }
    };
    let folha = atual
        .folha
        .and_then(|f| Folha::nova(info.largura, info.altura, f.quadro_w, f.quadro_h).ok());
    let (largura, altura) = match folha {
        Some(f) => (f.quadro_w as f32, f.quadro_h as f32),
        None => (info.largura as f32, info.altura as f32),
    };
    Ok(SpritePronto {
        handle,
        largura,
        altura,
        folha,
        ..atual
    })
}

/// Desenho de um objeto que nasceu sem original (modelo, `criar` ou últimos dados).
fn desenho_do_nascido(
    render: &mut RendererSdl,
    cena: &Cena,
    id: u64,
    assets: &pacote::AssetCache,
    texturas: &mut HashMap<String, SpriteHandle>,
    trans: &mut crate::transicoes::Transicoes,
) -> Result<(pacote::Visual, Option<SpritePronto>), String> {
    let e = cena.get(id).ok_or("script: o objeto novo sumiu")?;
    let v = pacote::visual_da_entidade(id, e)?;
    let sprite = pacote::sprite_visual_de(id, e)?;
    if let Some(s) = &sprite {
        if assets.obter(&s.arquivo).is_none() {
            return Err(format!(
                "script: criar: a imagem \"{}\" não foi carregada (escreva o caminho inteiro entre aspas no script ou ponha em estado.sprites_extra)",
                s.arquivo
            ));
        }
    }
    let pronto = preparar_sprites(render, &[sprite], assets)?.pop().flatten();
    if let Some(b) = crate::aparencia::base_de(cena, id)? {
        let um = HashMap::from([(id, b.clone())]);
        carregar_aparencias(render, &um, assets, texturas)?;
        trans.definir_base(id, b);
    }
    Ok((v, pronto))
}

fn preparar_sprites(
    render: &mut RendererSdl,
    sprites: &[Option<pacote::SpriteVisual>],
    assets: &pacote::AssetCache,
) -> Result<Vec<Option<SpritePronto>>, String> {
    sprites
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let Some(s) = s else { return Ok(None) };
            let (info, bytes) = assets.obter(&s.arquivo).ok_or_else(|| {
                format!(
                    "cena.json: entidade na posição {i}: asset ausente {}",
                    s.arquivo
                )
            })?;
            let handle = textura(render, &s.arquivo, bytes)
                .map_err(|e| format!("cena.json: Sprite {}: {e}", s.arquivo))?;
            let folha = match s.quadro {
                Some((qw, qh)) => Some(
                    Folha::nova(info.largura, info.altura, qw, qh)
                        .map_err(|e| format!("cena.json: Sprite {}: {e}", s.arquivo))?,
                ),
                None => None,
            };
            let (largura, altura) = match folha {
                Some(f) => (f.quadro_w as f32, f.quadro_h as f32),
                None => (info.largura as f32, info.altura as f32),
            };
            Ok(Some(SpritePronto {
                handle,
                largura,
                altura,
                folha,
                origem_x: s.origem_x,
                origem_y: s.origem_y,
                escala: s.escala,
                rotacao: s.rotacao,
                flip_x: s.flip_x,
                flip_y: s.flip_y,
                espelhar_auto: s.espelhar_auto,
                olha_esquerda: s.olha_esquerda,
                esmaecer: s.esmaecer,
            }))
        })
        .collect()
}

/// Lê o pacote da pasta (PC) ou de dentro do APK (Android): a cena principal (`None`) ou `cenas/<nome>.json`.
/// Usado na carga, ao reiniciar a partida e ao trocar de cena.
fn carregar_pacote(origem: &str, cena: Option<&str>) -> Result<pacote::Pacote, String> {
    #[cfg(target_os = "android")]
    {
        // Um jogo da app é um arquivo que ela baixou; os outros vêm dentro do APK.
        if crate::na_app::ligado() {
            return crate::empacotar::carregar_origem_cena(origem, cena);
        }
        let mut texto = ler_cena(origem, cena)?;
        if cena.is_some() {
            texto = crate::tela::herdar_orientacao(texto, &ler_cena(origem, None)?);
        }
        pacote::abrir_texto_com_assets(&texto, |rel| ler_asset(origem, rel))
    }
    #[cfg(not(target_os = "android"))]
    {
        crate::empacotar::carregar_origem_cena(origem, cena)
    }
}

/// O que faltava no jogo e foi remendado para ele abrir.
fn anotar_avisos(registro: &mut crate::erros::Registro, cena: &str, avisos: &[String]) {
    for a in avisos {
        if registro.registrar(cena, "jogo", a) {
            eprintln!("player: aviso: cena {cena}: {a}");
        }
    }
    registro.gravar();
}

/// Troca o cursor do mouse. `None` = a seta normal do sistema.
fn trocar_cursor(
    mouse: &sdl2::mouse::MouseUtil,
    forma: Option<&Forma>,
    cache: &mut HashMap<String, sdl2::mouse::Cursor>,
    imagens: &[(String, cursor::Imagem)],
) -> Result<(), String> {
    use sdl2::mouse::{Cursor, SystemCursor};
    let (chave, ponto) = match forma {
        Some(Forma::Escondido) => {
            mouse.show_cursor(false);
            return Ok(());
        }
        Some(Forma::Sprite { arquivo, ponto }) => {
            (format!("p:{arquivo}:{}:{}", ponto.0, ponto.1), Some(*ponto))
        }
        Some(Forma::Sistema(n)) => (format!("s:{n}"), None),
        None => ("s:seta".to_string(), None),
    };
    if !cache.contains_key(&chave) {
        let novo = match (forma, ponto) {
            (Some(Forma::Sprite { arquivo, .. }), Some((hx, hy))) => {
                let (_, img) = imagens
                    .iter()
                    .find(|(a, _)| a == arquivo)
                    .ok_or_else(|| format!("cursor: imagem {arquivo} não foi carregada"))?;
                let mut dados = img.rgba.clone();
                let sup = sdl2::surface::Surface::from_data(
                    &mut dados,
                    img.largura,
                    img.altura,
                    img.largura * 4,
                    sdl2::pixels::PixelFormatEnum::ABGR8888,
                )?;
                Cursor::from_surface(sup, hx as i32, hy as i32)?
            }
            _ => {
                let nome = chave.trim_start_matches("s:");
                let s = match nome {
                    "texto" => SystemCursor::IBeam,
                    "espera" => SystemCursor::Wait,
                    "cruz" => SystemCursor::Crosshair,
                    "mao" => SystemCursor::Hand,
                    "mover" => SystemCursor::SizeAll,
                    "proibido" => SystemCursor::No,
                    "redimensionar_h" => SystemCursor::SizeWE,
                    "redimensionar_v" => SystemCursor::SizeNS,
                    "redimensionar_d1" => SystemCursor::SizeNWSE,
                    "redimensionar_d2" => SystemCursor::SizeNESW,
                    _ => SystemCursor::Arrow,
                };
                Cursor::from_system(s)?
            }
        };
        cache.insert(chave.clone(), novo);
    }
    mouse.show_cursor(true);
    cache[&chave].set();
    Ok(())
}

/// Para onde a próxima recarga leva.
enum Destino {
    /// Outra cena (`None` = a principal), levando as variáveis persistidas.
    Cena(Option<String>),
    /// Volta ao progresso salvo.
    Salvo,
    /// Apaga o save e volta à cena principal.
    Novo,
}

/// Pasta do save: a pedida em `--pasta-save` ou a pasta de dados do usuário (SDL).
fn pasta_do_save(op: &Opcoes, id: &str) -> Option<std::path::PathBuf> {
    if let Some(p) = &op.pasta_save {
        return Some(std::path::PathBuf::from(p));
    }
    sdl2::filesystem::pref_path("motor", id)
        .ok()
        .map(std::path::PathBuf::from)
}

/// Roda o player. Qualquer erro vira mensagem legível: no console (stderr) e, no Android, numa caixa de mensagem.
pub fn executar(op: Opcoes) -> Result<(), String> {
    let r = executar_interno(&op);
    if let Err(e) = &r {
        eprintln!("player: erro: {e}");
        if cfg!(target_os = "android") || op.caixa_de_erro {
            let _ = sdl2::messagebox::show_simple_message_box(
                sdl2::messagebox::MessageBoxFlag::ERROR,
                "Erro no pacote do jogo",
                e,
                None,
            );
        }
    }
    r
}

/// A primeira língua das preferências do sistema, ou vazio (= a original do jogo).
fn lingua_do_aparelho() -> String {
    // SAFETY: o SDL devolve uma lista acabada num item sem língua, que é nossa para libertar.
    unsafe {
        let l = sdl2::sys::SDL_GetPreferredLocales();
        if l.is_null() {
            return String::new();
        }
        let p = (*l).language;
        let r = if p.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
        };
        sdl2::sys::SDL_free(l.cast());
        r
    }
}

fn executar_interno(op: &Opcoes) -> Result<(), String> {
    if op.na_app.is_some() {
        crate::na_app::ligar();
    }
    if op.dentro.is_some() {
        crate::dentro::preparar();
    }
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    crate::linguas::pedir(&op.lingua.clone().unwrap_or_else(lingua_do_aparelho));
    // O pacote é lido antes da janela: a orientação do jogo decide o formato dela e trava o celular.
    let mut pacote_lido = match &op.pacote {
        Some(origem) => Some(carregar_pacote(origem, None)?),
        None => None,
    };
    let avisos_da_carga = pacote_lido
        .as_mut()
        .map(|pk| std::mem::take(&mut pk.avisos))
        .unwrap_or_default();
    // No celular (de verdade ou simulado) não há tela cheia, F10/F11 nem "Sair" no menu.
    let celular = op.celular.is_some();
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    crate::matematica::semear(op.semente.unwrap_or(agora).max(1));
    let aparelho = cfg!(target_os = "android") || celular;
    // `estado.tela`: modo de ajuste, orientação, resolução inicial e tela cheia.
    let cfg_tela = match &pacote_lido {
        Some(pk) => crate::tela::ler(&pk.cena.estado)?,
        None => Default::default(),
    };
    let cfg_tela = if aparelho {
        cfg_tela.para_celular()
    } else {
        cfg_tela
    };
    let base = cfg_tela.orientacao.base();
    // Android: o SDL sobrepõe o manifest; este hint, posto antes da janela, é o que vale. No computador não tem efeito.
    sdl2::hint::set("SDL_IOS_ORIENTATIONS", cfg_tela.orientacao.hint());
    // Janela em pé não pode passar da área útil do monitor (senão a base do jogo fica atrás da barra de tarefas).
    let monitor = video.display_usable_bounds(0).ok();
    let caber_no_monitor = |t: (u32, u32)| match &monitor {
        Some(m) if t.1 > t.0 => crate::tela::caber_na_altura(t, m.height().saturating_sub(40)),
        _ => t,
    };
    let (largura, altura) = caber_no_monitor((base.0 as u32, base.1 as u32));
    let mut render = RendererSdl::novo(
        &video,
        &ConfigJanela {
            titulo: op
                .na_app
                .as_ref()
                .map_or_else(|| "Jogo".into(), |a| a.nome.clone()),
            largura,
            altura,
            software: op.software,
            renderer: op.renderer.clone().or(cfg_tela.renderer.clone()),
            escondida: op.dentro.is_some(),
        },
    )?;
    // Dentro da app quem manda no tamanho é ela: não há tela cheia nem resoluções.
    let mut dentro = match op.dentro {
        Some(pai) => Some(crate::dentro::Dentro::novo(render.janela(), pai)?),
        None => None,
    };
    let janela_fixa = cfg!(target_os = "android") || dentro.is_some();
    println!("player: {}", render.descricao());
    let vsync = render.tem_vsync();
    let mut eventos = sdl.event_pump()?;
    // Controles (gamepad): abre os que já estão ligados; os que chegarem depois entram por evento.
    let gc_sub = sdl.game_controller().ok();
    let mut controles_abertos: Vec<sdl2::controller::GameController> = Vec::new();
    if let Some(gc) = &gc_sub {
        for i in 0..gc.num_joysticks().unwrap_or(0) {
            if gc.is_game_controller(i) {
                if let Ok(c) = gc.open(i) {
                    controles_abertos.push(c);
                }
            }
        }
    }
    let mut teclas_ap: HashSet<Keycode> = HashSet::new();
    // Apertadas desde o último passo, mesmo que já soltas.
    let mut teclas_toque: HashSet<Keycode> = HashSet::new();
    let mut pad_ap: HashSet<crate::acoes::Botao> = HashSet::new();
    let mut pad_eixo = (0.0f32, 0.0f32);

    let mut carga = op.carga;
    let modo_pacote = op.pacote.is_some();
    // Pacote: lido, validado e convertido uma única vez, aqui; o laço por quadro não toca em JSON.
    let (mut cena, mut visuais, sprites, assets, sons, fontes, fontes_script, imagens_cursor) =
        match pacote_lido {
            Some(pk) => {
                println!(
                    "player: pacote \"{}\": {} entidades, {} desenháveis",
                    op.pacote.as_deref().unwrap_or_default(),
                    pk.cena.len(),
                    pk.visuais.len()
                );
                (
                    pk.cena,
                    pk.visuais,
                    pk.sprites,
                    pk.assets,
                    pk.sons,
                    pk.fontes,
                    pk.scripts,
                    pk.cursores,
                )
            }
            None => (
                criar_cena(carga)?,
                Vec::new(),
                Vec::new(),
                pacote::AssetCache::default(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            ),
        };

    render.definir_modo_tela(cfg_tela.modo)?;
    let mut tela_viva = base;
    let mut tela_cheia = false;
    let mut resolucao = 0usize;
    reajustar_logica(&mut render, &cfg_tela, aparelho, &mut tela_viva)?;
    if let Some(t) = op.celular {
        let (w, h) = caber_no_monitor(cfg_tela.orientacao.virar(t));
        render.definir_tamanho_janela(w, h)?;
        reajustar_logica(&mut render, &cfg_tela, aparelho, &mut tela_viva)?;
    } else if !janela_fixa {
        if cfg_tela.tela_cheia {
            render.tela_cheia(true)?;
            tela_cheia = true;
        } else if let Some(&(w, h)) = cfg_tela.resolucoes.first() {
            render.definir_tamanho_janela(w, h)?;
        }
    }
    // As texturas criadas daqui em diante usam este filtro (`estado.filtro_imagem`).
    sdl2::hint::set(
        "SDL_RENDER_SCALE_QUALITY",
        crate::padroes::hint_escala(&crate::padroes::ler(&cena.estado)?),
    );
    let mut sprites_prontos = preparar_sprites(&mut render, &sprites, &assets)?;
    // Troca de sprite por script: imagens da cena atual e texturas já criadas (uma por arquivo).
    let mut assets_vivos = assets.clone();
    let mut texturas_troca: HashMap<String, SpriteHandle> = HashMap::new();
    let mut tintas = crate::tintas::Tintas::default();
    // Propriedades universais e transições (`interpolar`): cor, alfa, giro e escala do desenho, variáveis, campos.
    let mut trans = crate::transicoes::Transicoes::default();
    if modo_pacote {
        let bases = crate::aparencia::bases(&cena)?;
        carregar_aparencias(&mut render, &bases, &assets, &mut texturas_troca)?;
        trans.definir_bases(bases);
        trans.definir_imagens(assets.png.keys().cloned().collect());
    }
    let mut seq = regras::Sequencias::default();
    let mut formas_tex: HashMap<crate::particulas::Forma, SpriteHandle> = HashMap::new();
    let mut mapas = crate::tilemap::ler(&cena)?;
    let mut texturas_tiles = crate::tilemap::Texturas::new();
    carregar_tilesets(&mut render, &mapas, &assets, &mut texturas_tiles)?;
    let mut fontes: HashMap<String, Arc<crate::texto_ttf::Fonte>> = fontes.into_iter().collect();
    let mut cache_glifos = crate::texto_ttf::CacheGlifos::default();
    // Áudio: se não houver dispositivo (CI, aparelho sem som) o jogo segue mudo, sem erro.
    let sons: HashMap<String, Arc<Som>> = sons.into_iter().collect();
    let mut audio = if sons.is_empty() {
        None
    } else {
        let aberto = sdl.audio().and_then(|a| {
            let d = AudioSpecDesired {
                freq: Some(44100),
                channels: Some(1),
                samples: Some(512),
            };
            a.open_playback(None, &d, |spec| Voz(Mixer::novo(spec.freq.max(1) as u32)))
        });
        match aberto {
            Ok(d) => {
                d.resume();
                Some(d)
            }
            Err(e) => {
                eprintln!("player: sem áudio ({e}); seguindo mudo");
                None
            }
        }
    };
    if let Some(d) = &mut audio {
        iniciar_musica(&mut d.lock().0, &cena.estado, &sons);
    }
    let mut relogio = Relogio::novo(DT_FIXO, MAX_PASSOS, MAX_REAL);
    // Volume geral (botão `volume` do menu), em porcentagem.
    let mut volume: u8 = 100;
    let mut pausado = false;
    // Botão de ação virtual (`estado.botao_acao: true`): só aparece depois do primeiro toque na tela.
    let botao_acao = modo_pacote
        && cena
            .estado
            .get("botao_acao")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
    let mut toque_usado = celular;
    let mut mouse_como_dedo = false;
    // Erros de execução: nunca derrubam o jogo; o editor lê o arquivo de `--erros` (contador e origem de cada um).
    let mut registro_erros =
        crate::erros::Registro::novo(op.erros.as_ref().map(std::path::PathBuf::from));
    anotar_avisos(&mut registro_erros, "principal", &avisos_da_carga);
    // HUD de jogo: validado uma vez na carga (erro explícito, como os assets).
    let mut hud_elementos = if modo_pacote {
        hud_jogo::ler(&cena.estado)?
    } else {
        Vec::new()
    };
    let mut lanternas = crate::luz::Lanternas::default();
    let mut mira = crate::mira::Mira::default();
    if modo_pacote {
        crate::luz::conferir(&cena)?;
    }
    let mut camadas_fundo = if modo_pacote {
        let c = crate::camadas::ler(&cena.estado)?;
        let l = crate::camadas::imagens(&c);
        carregar_texturas(&mut render, &l, &assets, &mut texturas_troca)?;
        c
    } else {
        Vec::new()
    };
    // `estado.interface` (sempre na tela) e a pilha das nomeadas (`estado.interfaces`).
    let conjunto = if modo_pacote {
        crate::interfaces::ler(&cena.estado)?
    } else {
        Default::default()
    };
    // Componentes (`estado.componentes`): definições e a fila de comandos chamados (valem no começo do passo seguinte).
    let mut defs_comp = crate::componentes::ler(&cena.estado)?;
    let mut fila_comp: Vec<crate::componentes::Chamada> = Vec::new();
    let mut imagens_ui: ImagensUi = HashMap::new();
    for lista in conjunto.listas() {
        carregar_imagens_ui(&mut render, lista, &assets, &mut imagens_ui)?;
    }
    let mut interface = conjunto.fixa;
    let mut interface_topo = conjunto.topo;
    let mut telas = crate::interfaces::Gerente::novo(conjunto.nomeadas);
    // Regras de jogo: validadas na carga; etiquetas lidas uma vez. `ids_visuais` acompanha `visuais`/`sprites_prontos`
    // (uma entrada por entidade com Transform, na ordem da cena) para sobreviver às entidades destruídas.
    let mut regras_jogo = if modo_pacote {
        regras::ler(&cena.estado)?
    } else {
        Vec::new()
    };
    // Diálogos prontos (`estado.dialogos`); `eventos_dialogo` espera o próximo passo para virar regras.
    let mut dialogo = if modo_pacote {
        crate::dialogo::ler(&cena.estado)?.map(crate::dialogo::Controle::novo)
    } else {
        None
    };
    let mut quests = if modo_pacote {
        crate::quests::Quests::ler(&cena.estado)?
    } else {
        None
    };
    let mut eventos_dialogo: Vec<String> = Vec::new();
    // Como os diálogos são chamados (`Falar`): tecla, toque e ponto clicado no mundo deste quadro.
    let mut falar = crate::falar::Falar::novo();
    let mut coletaveis = crate::coletaveis::Coletaveis::novo();
    let mut falar_tecla = false;
    let mut coletar_tecla = false;
    let mut falar_toque: Option<(f32, f32)> = None;
    // Clique ou toque fora da interface, para o `quando("clicado")` dos scripts.
    let mut toque_scripts: Option<(f32, f32)> = None;
    // O dedo ou o mouse apertado agora começou fora da interface.
    let mut toque_na_tela = false;
    // Mouse/dedo para as variáveis `mouse_*` (só as que o jogo declara em `estado.vars`).
    let mut ponteiro_tela: (f32, f32) = (0.0, 0.0);
    let mut ponteiro_apertado = false;
    // Qual dedo comanda o ponteiro (os outros dedos, em joysticks por exemplo, não mexem nele).
    let mut ponteiro_dedo: Option<i64> = None;
    let mut etiquetas = regras::Etiquetas::de_cena(&cena);
    let mut scripts = crate::scripts::Scripts::novo(&fontes_script, &cena)?;
    conferir_teclas(&scripts)?;
    // Cenas e progresso (ver `progresso`): a lista, as variáveis que passam de uma cena para a outra e o save.
    // As outras cenas são lidas e conferidas já aqui, para o erro aparecer na abertura e não no meio da partida.
    let mut cenas_extra = if modo_pacote {
        progresso::ler_cenas(&cena.estado)?
    } else {
        Vec::new()
    };
    let principal = progresso::nome_da_principal(&cena.estado)?;
    let padroes = crate::padroes::ler(&cena.estado)?;
    let acoes_cfg = crate::acoes::ler(&cena.estado)?;
    let embutidas_res: Vec<Option<AcaoRes>> = crate::acoes::EMBUTIDAS
        .iter()
        .zip(&acoes_cfg.embutidas)
        .map(|(n, a)| a.as_ref().map(|a| resolver_acao(n, a)).transpose())
        .collect::<Result<_, _>>()?;
    let nomeadas_res: Vec<(String, AcaoRes)> = acoes_cfg
        .nomeadas
        .iter()
        .map(|(n, a)| resolver_acao(n, a).map(|r| (n.clone(), r)))
        .collect::<Result<_, _>>()?;
    let mut viradas = crate::espelho::Viradas::default();
    let mut esmaecedor = crate::props::Esmaecer::default();
    let mut tempo = crate::tempo::Tempo::default();
    let persistir = progresso::ler_persistir(&cena.estado)?;
    let id_jogo = progresso::ler_id(&cena.estado)?;
    let id_jogo = op.id_jogo.clone().or(id_jogo);
    let salvar_ao_trocar = progresso::ler_salvar_ao_trocar(&cena.estado)?;
    let dir_save = id_jogo.as_deref().and_then(|id| pasta_do_save(op, id));
    let local = dir_save
        .as_ref()
        .zip(id_jogo.as_ref())
        .map(|(d, id)| d.join(format!("{id}.nuvem.json")));
    let canal = op.canal.as_deref().map(std::path::Path::new);
    crate::rede::abrir(canal, local, op.na_app.is_some());
    if id_jogo.is_some() && dir_save.is_none() {
        eprintln!("player: sem pasta para salvar o progresso; o jogo segue sem save");
    }
    if let Some(origem) = &op.pacote {
        let mut destinos = regras::destinos(&regras_jogo);
        let mut quebradas: Vec<String> = Vec::new();
        for n in &cenas_extra {
            let conferida = carregar_pacote(origem, Some(n)).and_then(|pk| {
                let e = &pk.cena.estado;
                progresso::conferir_extra(e, n)?;
                cursor::cena_usa_menu(e)?;
                progresso::conferir_persistidas(e, &persistir, n, &cena.estado)?;
                let r = regras::ler(e)?;
                hud_jogo::ler(e)?;
                crate::interfaces::ler(e)?;
                crate::luz::conferir(&pk.cena)?;
                crate::camadas::ler(e)?;
                Ok((regras::destinos(&r), pk.avisos))
            });
            // Uma cena que não abre fica de fora; as outras continuam a funcionar.
            match conferida {
                Ok((novos, avisos)) => {
                    anotar_avisos(&mut registro_erros, n, &avisos);
                    for d in novos {
                        if !destinos.contains(&d) {
                            destinos.push(d);
                        }
                    }
                }
                Err(e) => {
                    let e = format!("esta cena não abre: {e}");
                    anotar_avisos(&mut registro_erros, n, &[e]);
                    quebradas.push(n.clone());
                }
            }
        }
        cenas_extra.retain(|n| !quebradas.contains(n));
        for d in destinos {
            if d != principal && !cenas_extra.contains(&d) && !quebradas.contains(&d) {
                let e = format!("regra ir_para: a cena \"{d}\" não está em estado.cenas");
                anotar_avisos(&mut registro_erros, "principal", &[e]);
            }
        }
    }
    // Cada cena já preparada (visuais e texturas) fica guardada: reiniciar e voltar a uma cena não recria texturas.
    let mut preparadas: HashMap<String, (Vec<pacote::Visual>, Vec<Option<SpritePronto>>)> =
        HashMap::new();
    preparadas.insert(String::new(), (visuais.clone(), sprites_prontos.clone()));
    // Cursor do mouse (`estado.cursor`): só no computador; um erro aqui nunca derruba o jogo.
    let cursores = if modo_pacote && !cfg!(target_os = "android") {
        // Sem `estado.cursor` ainda vale a mãozinha sobre os elementos clicáveis da interface.
        Some(cursor::ler(&cena.estado)?.unwrap_or_default())
    } else {
        None
    };
    let mao_padrao = Forma::Sistema("mao".into());
    let mut cursores_sdl: HashMap<String, sdl2::mouse::Cursor> = HashMap::new();
    let mut cursor_no_menu: Option<u8> = None;
    let mut cursor_cena_menu = cursor::cena_usa_menu(&cena.estado)?;
    // `estado.cursor.liberar`: tecla que liga/desliga o cursor livre quando o cursor de jogo é `escondido`.
    let tecla_liberar = match cursores.as_ref().and_then(|c| c.liberar.as_deref()) {
        None => None,
        Some(n) => Some(Keycode::from_name(n).ok_or_else(|| {
            format!("estado.cursor.liberar: tecla \"{n}\" desconhecida (nome do SDL, ex.: Tab)")
        })?),
    };
    let mut cursor_livre = false;
    let mut cena_atual: Option<String> = None;
    let mut ao_vivo = op
        .ao_vivo
        .as_ref()
        .map(|a| crate::ao_vivo::AoVivo::novo(a.into()));
    // Mouse e toque sobre a interface: `ui_eventos` espera o próximo passo para virar regras.
    let mut ponteiro_ui = crate::ui::Ponteiro::default();
    // Interruptores a meio da passagem (índice do elemento -> 0 desligado, 1 ligado).
    let mut interruptores: HashMap<usize, (f32, f32)> = HashMap::new();
    let mut ui_eventos: Vec<crate::ui::EventoUi> = Vec::new();
    // Controles de jogo feitos na interface (`entrada`, `joystick`) e se o último aparelho usado foi teclado/mouse
    // (aí somem só os controles padrão do motor; os do dev ficam).
    let mut controles_ui = crate::ui::EntradasUi::default();
    let mut entrada_fisica = false;
    let mut destino: Option<Destino> = None;
    // Efeitos de tela e câmera; troca de cena com transição espera o fade de saída terminar.
    let mut fx = Efeitos::default();
    let mut particulas = Particulas::default();
    let mut filtros = if modo_pacote {
        crate::filtros::ler(&cena.estado)?
    } else {
        crate::filtros::Filtros::default()
    };
    let mut cat_armas = if modo_pacote {
        crate::armas::ler(&cena.estado)?
    } else {
        crate::armas::Catalogo::default()
    };
    carregar_texturas(
        &mut render,
        &cat_armas.imagens(),
        &assets,
        &mut texturas_troca,
    )?;
    let mut armas = crate::armas::Armas::novo();
    // Giro extra do desenho por objeto (balas de sprite apontando para onde vão), em radianos.
    let mut rot_extra: HashMap<u64, f64> = HashMap::new();
    let mut emissores = if modo_pacote {
        particulas::ler(&cena.estado)?
    } else {
        Default::default()
    };
    let mut troca_pendente: Option<(Destino, f64, efeitos::Transicao)> = None;
    let mut transicao_ao_entrar: Option<efeitos::Transicao> = None;
    // Valores das variáveis persistidas na entrada da cena atual (reiniciar a cena volta a eles).
    let mut ao_entrar = progresso::capturar(&cena, &persistir);
    // Fim de partida (uma regra pediu `parar`): a simulação congela e R ou um toque reinicia.
    let mut fim = false;
    // O `quando("fim_da_cena")` desta cena já rodou?
    let mut acabou = false;
    let mut reiniciar = false;
    let mut reiniciar_mesma = false;
    let mut ids_visuais: Vec<u64> = cena.posicoes().map(|(id, _, _)| id).collect();
    let mut entrada = Entrada::default();
    entrada.configurar(crate::input::ler_controles(&cena.estado)?);
    entrada.definir_aspecto((tela_viva.0 / tela_viva.1) as f32);
    // Menus do jogo (`estado.menus`): validados na carga; a tela de início já abre antes do primeiro quadro.
    let mut menu = if modo_pacote {
        match menu::ler_na_tela(&cena.estado, (base.0 as f32, base.1 as f32))? {
            Some(m) => {
                let m = m.para_plataforma(aparelho || janela_fixa);
                m.conferir(&fontes)?;
                for (k, n) in [
                    ("som_mover", &m.estilo.som_mover),
                    ("som_clique", &m.estilo.som_clique),
                ] {
                    if let Some(n) = n {
                        if !sons.contains_key(n) {
                            return Err(format!(
                                "estado.menus.estilo.{k}: o som \"{n}\" não existe em estado.sons"
                            ));
                        }
                    }
                }
                Some(Controlador::novo(m))
            }
            None => None,
        }
    } else {
        None
    };
    if let Some(m) = &mut menu {
        m.abrir_inicio();
        // Celular: com menu de pausa, o botão Voltar do aparelho vira a tecla `AcBack` (abre a pausa ou volta no menu)
        // em vez de fechar o app.
        if aparelho && m.tem_pausa() {
            sdl2::hint::set("SDL_ANDROID_TRAP_BACK_BUTTON", "1");
        }
    }
    // Botões de compartilhar e sair da app, por cima e fora do alcance do jogo.
    let mut na_app = match &op.na_app {
        Some(d) => {
            if aparelho {
                sdl2::hint::set("SDL_ANDROID_TRAP_BACK_BUTTON", "1");
            }
            let (direita, _) =
                crate::na_app::canto(&cena, &fontes, (tela_viva.0 as f32, tela_viva.1 as f32))?;
            Some(crate::na_app::NaApp::novo(Some(d), direita)?)
        }
        // Fora da app só serve para mostrar os rankings.
        None if crate::rede::tem_rankings() => Some(crate::na_app::NaApp::novo(None, true)?),
        None => None,
    };
    let mut imagens_app: ImagensUi = HashMap::new();
    let mut fotos_vistas: HashSet<String> = HashSet::new();
    let mut glifos_app = crate::texto_ttf::CacheGlifos::default();
    if let Some(a) = &na_app {
        for arq in crate::ui::imagens_usadas(a.elementos()) {
            let (info, b) = crate::recursos::imagem(&arq).ok_or("imagem da app em falta")?;
            let h = render.carregar_sprite_liso(b)?;
            imagens_app.insert(arq, (h, info.largura, info.altura));
        }
    }
    let vigia = op.na_app.as_ref().map(|_| {
        crate::na_app::Vigia::novo(|| {
            eprintln!("player: o jogo travou e foi fechado");
            std::process::exit(3);
        })
    });
    let mut hud_ligado = op.hud.unwrap_or(!modo_pacote);
    let mut desde_reinicio = 0.0f64;
    let mut sat_antes = 0u64;
    let mut ultima_sat: Option<Instant> = None;

    let mut desenhista = Desenhista::default();
    let mut anterior = Anterior::default();

    let inicio = Instant::now();
    let mut ultimo = inicio;
    let mut quadros_janela = 0u32;
    let mut inicio_janela = inicio;
    let mut fps = 0.0f64;
    let mut max_passos_visto = 0u32;
    let mut quadro_ms = 0.0f64;
    let (mut total_quadros, mut total_passos) = (0u64, 0u64);

    // Teclas do `--teclas`: viram eventos de teclado normais quando chega a hora.
    let mut roteiro: Vec<(f64, Keycode)> = Vec::new();
    for (t, nome) in &op.teclas {
        let k = Keycode::from_name(nome)
            .ok_or_else(|| format!("--teclas: tecla \"{nome}\" desconhecida"))?;
        roteiro.push((*t, k));
    }
    roteiro.sort_by(|a, b| a.0.total_cmp(&b.0));
    roteiro.reverse();
    let mut cliques_roteiro = op.cliques.clone();
    cliques_roteiro.sort_by(|a, b| a.0.total_cmp(&b.0));
    cliques_roteiro.reverse();

    let mut mostrar_hitboxes = op.hitboxes;
    'principal: loop {
        // Se o diálogo estava aberto no começo do quadro, a tecla que o fechou não pode abri-lo de novo.
        let dialogo_estava_aberto = dialogo.as_ref().is_some_and(|d| d.aberto());
        let mut efeitos: Vec<Efeito> = Vec::new();
        if dentro.as_mut().is_some_and(|d| !d.passo()) {
            break 'principal;
        }
        if let Some(v) = &vigia {
            v.descansar();
        }
        let mut recebidos: Vec<Event> = eventos.poll_iter().collect();
        if let Some(v) = &vigia {
            v.trabalhar();
        }
        let decorrido = inicio.elapsed().as_secs_f64();
        while roteiro.last().is_some_and(|(t, _)| *t <= decorrido) {
            let (_, k) = roteiro.pop().unwrap_or((0.0, Keycode::Escape));
            recebidos.push(Event::KeyDown {
                timestamp: 0,
                window_id: 0,
                keycode: Some(k),
                scancode: None,
                keymod: sdl2::keyboard::Mod::empty(),
                repeat: false,
            });
        }
        while cliques_roteiro
            .last()
            .is_some_and(|(t, _, _)| *t <= decorrido)
        {
            let (_, x, y) = cliques_roteiro.pop().unwrap_or((0.0, 0, 0));
            let estado_mouse = sdl2::mouse::MouseState::from_sdl_state(0);
            recebidos.push(Event::MouseMotion {
                timestamp: 0,
                window_id: 0,
                which: 0,
                mousestate: estado_mouse,
                x,
                y,
                xrel: 0,
                yrel: 0,
            });
            for baixo in [true, false] {
                let (timestamp, window_id, which, mouse_btn, clicks) =
                    (0, 0, 0, MouseButton::Left, 1);
                recebidos.push(if baixo {
                    Event::MouseButtonDown {
                        timestamp,
                        window_id,
                        which,
                        mouse_btn,
                        clicks,
                        x,
                        y,
                    }
                } else {
                    Event::MouseButtonUp {
                        timestamp,
                        window_id,
                        which,
                        mouse_btn,
                        clicks,
                        x,
                        y,
                    }
                });
            }
        }
        // Cursor de jogo escondido (e não liberado): o mouse não age sobre a interface.
        // Interface que congela o jogo é como um menu: o mouse volta a agir.
        let mouse_oculto = !cursor_livre
            && !telas.congela()
            && !cursor_cena_menu
            && matches!(
                cursores.as_ref().and_then(|c| c.jogo.as_ref()),
                Some(Forma::Escondido)
            );
        if celular {
            // O mouse faz o papel do dedo: mesmo caminho dos toques num aparelho de verdade.
            let base = match cfg_tela.modo {
                crate::tela::ModoTela::Esticar | crate::tela::ModoTela::Preencher => {
                    let (w, h) = render.tamanho_janela();
                    (f64::from(w), f64::from(h))
                }
                _ => tela_viva,
            };
            recebidos = recebidos
                .into_iter()
                .filter_map(|ev| como_dedo(ev, &mut mouse_como_dedo, base))
                .collect();
        }
        for ev in recebidos {
            // Os botões da app veem tudo primeiro; o que é deles não chega ao jogo.
            if let Some(a) = na_app.as_mut().filter(|a| a.com_botoes() || a.aberto()) {
                use crate::na_app::Pedido;
                let esc_do_jogo = menu.as_ref().is_some_and(|m| m.aberto() || m.tem_pausa());
                let ponto = |x: i32, y: i32| mouse_logico(&render, cfg_tela.modo, tela_viva, x, y);
                let dedo = |x: f32, y: f32| ponto_logico(&render, cfg_tela.modo, tela_viva, x, y);
                let p = match &ev {
                    Event::KeyDown {
                        keycode: Some(k),
                        repeat,
                        ..
                    } => {
                        // Voltar do celular é sempre da app; o Esc é do jogo se ele tiver um menu de pausa.
                        let volta =
                            *k == Keycode::AcBack || (*k == Keycode::Escape && !esc_do_jogo);
                        match (volta || (a.aberto() && *k == Keycode::Escape)) && !*repeat {
                            true => a.voltar(),
                            false if a.aberto() => Pedido::Meu,
                            // Ferramentas de quem faz o jogo.
                            false
                                if matches!(*k, Keycode::F3 | Keycode::H)
                                    && !scripts.usa_tecla(&k.name()) =>
                            {
                                Pedido::Meu
                            }
                            false => Pedido::Nada,
                        }
                    }
                    Event::ControllerButtonDown { .. } | Event::MouseWheel { .. } if a.aberto() => {
                        Pedido::Meu
                    }
                    Event::MouseMotion { x, y, which, .. } if *which != MOUSE_DO_TOQUE => {
                        a.mover(ponto(*x, *y))
                    }
                    Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        x,
                        y,
                        which,
                        ..
                    } if *which != MOUSE_DO_TOQUE => a.apertar(-1, ponto(*x, *y)),
                    Event::MouseButtonUp {
                        mouse_btn: MouseButton::Left,
                        x,
                        y,
                        which,
                        ..
                    } if *which != MOUSE_DO_TOQUE => a.soltar(-1, ponto(*x, *y)),
                    Event::FingerDown {
                        finger_id, x, y, ..
                    } => a.apertar(*finger_id, dedo(*x, *y)),
                    Event::FingerMotion { x, y, .. } if a.aberto() => a.mover(dedo(*x, *y)),
                    Event::FingerUp {
                        finger_id, x, y, ..
                    } => a.soltar(*finger_id, dedo(*x, *y)),
                    _ => Pedido::Nada,
                };
                match p {
                    Pedido::Nada => {}
                    Pedido::Meu => continue,
                    Pedido::Sair => break 'principal,
                    Pedido::Compartilhar => {
                        let dados = op.na_app.as_ref();
                        if !crate::na_app::compartilhar() {
                            let texto = dados.map_or("", |d| d.convite.as_str());
                            if video.clipboard().set_clipboard_text(texto).is_ok() {
                                a.avisar();
                            }
                        }
                        continue;
                    }
                    Pedido::Abriu | Pedido::Fechou => {
                        // O que estava apertado fica solto: o jogo não vê quem o largou.
                        entrada.soltar_tudo();
                        controles_ui.solta_tudo();
                        ui_eventos.extend(ponteiro_ui.limpar());
                        teclas_ap.clear();
                        teclas_toque.clear();
                        pad_ap.clear();
                        ponteiro_dedo = None;
                        ponteiro_apertado = false;
                        continue;
                    }
                }
            }
            if let (
                Event::KeyDown {
                    keycode: Some(k),
                    repeat: false,
                    ..
                },
                Some(lib),
            ) = (&ev, tecla_liberar)
            {
                if *k == lib {
                    cursor_livre = !cursor_livre;
                    ponteiro_ui.limpar();
                    cursor_no_menu = None;
                }
            }
            match &ev {
                Event::KeyDown {
                    keycode, repeat, ..
                } => {
                    entrada_fisica = true;
                    if !*repeat
                        && matches!(keycode, Some(Keycode::E | Keycode::Space | Keycode::Return))
                    {
                        falar_tecla = true;
                        coletar_tecla = true;
                    }
                    if let Some(k) = keycode {
                        teclas_ap.insert(*k);
                        if !*repeat {
                            teclas_toque.insert(*k);
                        }
                    }
                }
                Event::KeyUp {
                    keycode: Some(k), ..
                } => {
                    teclas_ap.remove(k);
                }
                Event::ControllerButtonDown { .. } | Event::ControllerAxisMotion { .. } => {
                    entrada_fisica = true
                }
                Event::MouseMotion { which, .. } if *which != MOUSE_DO_TOQUE => {
                    entrada_fisica = true
                }
                Event::FingerDown { .. } => entrada_fisica = false,
                _ => {}
            }
            // No celular simulado o teclado não esconde os controles: ele os movimenta.
            entrada_fisica &= !celular;
            match &ev {
                Event::MouseMotion { x, y, which, .. } if *which != MOUSE_DO_TOQUE => {
                    ponteiro_tela = mouse_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                }
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    which,
                    ..
                } if *which != MOUSE_DO_TOQUE => {
                    ponteiro_tela = mouse_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                    ponteiro_apertado = true;
                }
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    which,
                    ..
                } if *which != MOUSE_DO_TOQUE => ponteiro_apertado = false,
                Event::FingerDown {
                    finger_id, x, y, ..
                } if ponteiro_dedo.is_none() => {
                    ponteiro_dedo = Some(*finger_id);
                    ponteiro_tela = ponto_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                    ponteiro_apertado = true;
                }
                Event::FingerMotion {
                    finger_id, x, y, ..
                } if ponteiro_dedo == Some(*finger_id) => {
                    ponteiro_tela = ponto_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                }
                Event::FingerUp { finger_id, .. } if ponteiro_dedo == Some(*finger_id) => {
                    ponteiro_dedo = None;
                    ponteiro_apertado = false;
                }
                _ => {}
            }
            toque_na_tela &= ponteiro_apertado;
            // Jogo sem interface: todo clique ou toque é na tela.
            if modo_pacote && !menu_aberto(&menu) && interface.is_empty() && telas.vazio() {
                let p = match &ev {
                    Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        which,
                        ..
                    } if *which != MOUSE_DO_TOQUE => Some(ponteiro_tela),
                    Event::FingerDown { x, y, .. } => {
                        Some(ponto_logico(&render, cfg_tela.modo, tela_viva, *x, *y))
                    }
                    _ => None,
                };
                if p.is_some() {
                    toque_scripts = p;
                    toque_na_tela = true;
                }
            }
            // Interface (`estado.interface`): olha o mouse e o toque antes do resto, sem tirar o evento dos outros.
            if modo_pacote && !menu_aberto(&menu) && (!interface.is_empty() || !telas.vazio()) {
                match &ev {
                    Event::MouseMotion { x, y, which, .. }
                        if *which != MOUSE_DO_TOQUE && !mouse_oculto =>
                    {
                        let p = mouse_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                        if controles_ui.mover(-1, p) {
                            continue;
                        }
                        ui_eventos.extend(ponteiro_ui.mover(p));
                    }
                    Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        x,
                        y,
                        which,
                        ..
                    } if *which != MOUSE_DO_TOQUE && !mouse_oculto => {
                        let p = mouse_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                        if controles_ui.baixo(-1, p) {
                            ponteiro_apertado = false;
                            continue;
                        }
                        falar_toque = Some(p);
                        let ev = ponteiro_ui.apertar(p);
                        if ev.is_empty() && !ponteiro_ui.sobre_algo() {
                            toque_scripts = Some(p);
                            toque_na_tela = true;
                        }
                        ui_eventos.extend(ev);
                    }
                    Event::MouseButtonUp {
                        mouse_btn: MouseButton::Left,
                        x,
                        y,
                        which,
                        ..
                    } if *which != MOUSE_DO_TOQUE && !mouse_oculto => {
                        let p = mouse_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                        if controles_ui.cima(-1) {
                            continue;
                        }
                        ui_eventos.extend(ponteiro_ui.soltar(p));
                    }
                    Event::MouseWheel { y, .. } if !mouse_oculto => {
                        ponteiro_ui.roda(-(*y as f32) * 40.0)
                    }
                    Event::FingerDown {
                        finger_id, x, y, ..
                    } => {
                        let p = ponto_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                        if controles_ui.baixo(*finger_id, p) {
                            if ponteiro_dedo == Some(*finger_id) {
                                ponteiro_dedo = None;
                                ponteiro_apertado = false;
                            }
                            continue;
                        }
                        falar_toque = Some(p);
                        let ev = ponteiro_ui.apertar(p);
                        if ev.is_empty() && !ponteiro_ui.sobre_algo() {
                            toque_scripts = Some(p);
                            toque_na_tela = true;
                        }
                        ui_eventos.extend(ev);
                    }
                    Event::FingerMotion {
                        finger_id, x, y, ..
                    } => {
                        let p = ponto_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                        if controles_ui.mover(*finger_id, p) {
                            continue;
                        }
                        ui_eventos.extend(ponteiro_ui.mover(p));
                    }
                    Event::FingerUp {
                        finger_id, x, y, ..
                    } => {
                        let p = ponto_logico(&render, cfg_tela.modo, tela_viva, *x, *y);
                        if controles_ui.cima(*finger_id) {
                            continue;
                        }
                        ui_eventos.extend(ponteiro_ui.soltar(p));
                        // Dedo levantado: nada fica "em cima" do elemento.
                        ui_eventos.extend(ponteiro_ui.limpar_sobre());
                    }
                    _ => {}
                }
            }
            match ev {
                Event::Quit { .. } => break 'principal,
                // Esc: com menus, volta (ou fecha) o menu aberto ou abre a pausa; sem eles, sai do jogo.
                Event::KeyDown {
                    keycode: Some(Keycode::Escape | Keycode::AcBack),
                    repeat: false,
                    ..
                } => match &mut menu {
                    Some(m) if m.aberto() => efeitos.push(m.tecla(TeclaMenu::Voltar)),
                    Some(m) if m.tem_pausa() => {
                        entrada.soltar_tudo();
                        m.abrir_pausa();
                    }
                    _ if padroes.esc_sai => break 'principal,
                    _ => {}
                },
                // Diálogo aberto (e sem menu por cima): o teclado conduz a conversa e não chega ao jogo.
                Event::KeyDown {
                    keycode: Some(k),
                    repeat,
                    ..
                } if dialogo.as_ref().is_some_and(|d| d.aberto()) && !menu_aberto(&menu) => {
                    if let Some(d) = &mut dialogo {
                        match k {
                            Keycode::Up | Keycode::W => d.mover(-1),
                            Keycode::Down | Keycode::S => d.mover(1),
                            Keycode::Return | Keycode::KpEnter | Keycode::Space | Keycode::E
                                if !repeat =>
                            {
                                d.confirmar()
                            }
                            Keycode::Num1 | Keycode::Kp1 if !repeat => d.escolher(1),
                            Keycode::Num2 | Keycode::Kp2 if !repeat => d.escolher(2),
                            Keycode::Num3 | Keycode::Kp3 if !repeat => d.escolher(3),
                            Keycode::Num4 | Keycode::Kp4 if !repeat => d.escolher(4),
                            Keycode::Num5 | Keycode::Kp5 if !repeat => d.escolher(5),
                            Keycode::Num6 | Keycode::Kp6 if !repeat => d.escolher(6),
                            _ => {}
                        }
                    }
                    // A tecla já foi usada na conversa: não pode virar pulo quando a caixa fechar.
                    teclas_ap.remove(&k);
                    teclas_toque.remove(&k);
                }
                // Menu aberto: o teclado navega o menu e não chega ao jogo.
                // (Segurar a tecla repete só as setas: Enter, Espaço e P repetidos acionariam o botão seguinte.)
                Event::KeyDown {
                    keycode: Some(k),
                    repeat,
                    ..
                } if menu_aberto(&menu) => {
                    teclas_toque.remove(&k);
                    let tecla = match k {
                        Keycode::Up | Keycode::W => TeclaMenu::Cima,
                        Keycode::Down | Keycode::S => TeclaMenu::Baixo,
                        Keycode::Return | Keycode::KpEnter | Keycode::Space if !repeat => {
                            TeclaMenu::Confirmar
                        }
                        Keycode::P if !repeat => TeclaMenu::Voltar,
                        _ => continue,
                    };
                    if let Some(m) = &mut menu {
                        efeitos.push(m.tecla(tecla));
                    }
                }
                Event::MouseMotion { x, y, which, .. }
                    if which != MOUSE_DO_TOQUE && menu_aberto(&menu) =>
                {
                    let p = mouse_logico(&render, cfg_tela.modo, tela_viva, x, y);
                    if let Some(m) = &mut menu {
                        m.apontar(p, (tela_viva.0 as f32, tela_viva.1 as f32));
                    }
                }
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    which,
                    ..
                } if which != MOUSE_DO_TOQUE && menu_aberto(&menu) => {
                    let p = mouse_logico(&render, cfg_tela.modo, tela_viva, x, y);
                    if let Some(m) = &mut menu {
                        m.apertar(p, (tela_viva.0 as f32, tela_viva.1 as f32));
                    }
                }
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    which,
                    ..
                } if which != MOUSE_DO_TOQUE && menu_aberto(&menu) => {
                    let p = mouse_logico(&render, cfg_tela.modo, tela_viva, x, y);
                    if let Some(m) = &mut menu {
                        efeitos.push(m.soltar(p, (tela_viva.0 as f32, tela_viva.1 as f32)));
                    }
                }
                Event::FingerDown { x, y, .. } if modo_pacote && menu_aberto(&menu) => {
                    toque_usado = true;
                    let p = ponto_logico(&render, cfg_tela.modo, tela_viva, x, y);
                    if let Some(m) = &mut menu {
                        m.apertar(p, (tela_viva.0 as f32, tela_viva.1 as f32));
                    }
                }
                Event::FingerUp { x, y, .. } if modo_pacote && menu_aberto(&menu) => {
                    let p = ponto_logico(&render, cfg_tela.modo, tela_viva, x, y);
                    if let Some(m) = &mut menu {
                        efeitos.push(m.soltar(p, (tela_viva.0 as f32, tela_viva.1 as f32)));
                    }
                }
                Event::FingerMotion { .. } if modo_pacote && menu_aberto(&menu) => {}
                // A cena é sempre 16:9 (800x450 lógicos); o SDL escala sem deformar e deixa faixas nos lados ou em cima.
                Event::Window {
                    win_event: WindowEvent::SizeChanged(..),
                    ..
                } => {
                    render.redimensionou()?;
                    reajustar_logica(&mut render, &cfg_tela, aparelho, &mut tela_viva)?;
                    entrada.definir_aspecto((tela_viva.0 / tela_viva.1) as f32);
                }
                Event::KeyDown {
                    keycode: Some(k),
                    repeat: false,
                    ..
                } => match k {
                    Keycode::Left | Keycode::A => entrada.tecla(Direcao::Esquerda, true),
                    Keycode::Right | Keycode::D => entrada.tecla(Direcao::Direita, true),
                    Keycode::Up | Keycode::W => entrada.tecla(Direcao::Cima, true),
                    Keycode::Down | Keycode::S => entrada.tecla(Direcao::Baixo, true),
                    // Uma tecla que o jogo usa é só do jogo: R não reinicia, P não pausa e H não mostra o painel.
                    Keycode::R | Keycode::P | Keycode::H
                        if !fim
                            && (scripts.usa_tecla(&k.name())
                                || nomeadas_res.iter().any(|(_, a)| a.teclas.contains(&k))) => {}
                    Keycode::R if modo_pacote => reiniciar = true,
                    // Com menu de pausa no jogo, P abre o menu (em vez da pausa simples).
                    Keycode::P if menu.as_ref().is_some_and(Controlador::tem_pausa) => {
                        entrada.soltar_tudo();
                        if let Some(m) = &mut menu {
                            m.abrir_pausa();
                        }
                    }
                    // Pacote: Espaço é o botão de ação do jogo; a pausa fica só no P.
                    Keycode::Space if modo_pacote => entrada.acao_tecla(true),
                    Keycode::Space | Keycode::P if padroes.pausa_simples => pausado = !pausado,
                    Keycode::H => hud_ligado = !hud_ligado,
                    Keycode::F3 => mostrar_hitboxes = !mostrar_hitboxes,
                    // F11: tela cheia. F10: próxima resolução da lista `estado.tela.resolucoes` (janela).
                    Keycode::F11 if !aparelho && !janela_fixa => {
                        tela_cheia = !tela_cheia;
                        render.tela_cheia(tela_cheia)?;
                    }
                    Keycode::F10 if !aparelho && !janela_fixa && !tela_cheia => {
                        if let Some((i, (w, h))) = cfg_tela.proxima(resolucao) {
                            resolucao = i;
                            render.definir_tamanho_janela(w, h)?;
                        }
                    }
                    Keycode::Num1 if !modo_pacote => {
                        carga = trocar(&mut cena, &mut relogio, 1000, &mut desde_reinicio)?
                    }
                    Keycode::Num2 if !modo_pacote => {
                        carga = trocar(&mut cena, &mut relogio, 5000, &mut desde_reinicio)?
                    }
                    Keycode::Num3 if !modo_pacote => {
                        carga = trocar(&mut cena, &mut relogio, 10000, &mut desde_reinicio)?
                    }
                    _ => {}
                },
                Event::KeyUp {
                    keycode: Some(k), ..
                } => match k {
                    Keycode::Left | Keycode::A => entrada.tecla(Direcao::Esquerda, false),
                    Keycode::Right | Keycode::D => entrada.tecla(Direcao::Direita, false),
                    Keycode::Up | Keycode::W => entrada.tecla(Direcao::Cima, false),
                    Keycode::Down | Keycode::S => entrada.tecla(Direcao::Baixo, false),
                    Keycode::Space => entrada.acao_tecla(false),
                    _ => {}
                },
                Event::ControllerDeviceAdded { which, .. } => {
                    if let Some(gc) = &gc_sub {
                        if let Ok(c) = gc.open(which) {
                            controles_abertos.push(c);
                        }
                    }
                }
                Event::ControllerDeviceRemoved { which, .. } => {
                    controles_abertos.retain(|c| c.instance_id() != which);
                    if controles_abertos.is_empty() {
                        pad_ap.clear();
                        pad_eixo = (0.0, 0.0);
                        entrada.pad_analogico(0.0, 0.0);
                        entrada.pad_acao(false);
                        for d in [
                            Direcao::Esquerda,
                            Direcao::Direita,
                            Direcao::Cima,
                            Direcao::Baixo,
                        ] {
                            entrada.pad_direcao(d, false);
                        }
                    }
                }
                Event::ControllerButtonDown { button, .. } => {
                    if let Some(b) = botao_do_sdl(button) {
                        reagir_pad(
                            b,
                            true,
                            &acoes_cfg,
                            &mut entrada,
                            &mut menu,
                            &mut efeitos,
                            &mut pad_ap,
                        );
                    }
                }
                Event::ControllerButtonUp { button, .. } => {
                    if let Some(b) = botao_do_sdl(button) {
                        reagir_pad(
                            b,
                            false,
                            &acoes_cfg,
                            &mut entrada,
                            &mut menu,
                            &mut efeitos,
                            &mut pad_ap,
                        );
                    }
                }
                Event::ControllerAxisMotion { axis, value, .. } => {
                    use sdl2::controller::Axis;
                    match axis {
                        Axis::LeftX => pad_eixo.0 = sem_zona_morta(value),
                        Axis::LeftY => pad_eixo.1 = sem_zona_morta(value),
                        Axis::TriggerLeft | Axis::TriggerRight => {
                            let b = if axis == Axis::TriggerLeft {
                                crate::acoes::Botao::Lt
                            } else {
                                crate::acoes::Botao::Rt
                            };
                            if value > 16000 {
                                pad_ap.insert(b);
                            } else {
                                pad_ap.remove(&b);
                            }
                        }
                        _ => {}
                    }
                    let livre =
                        !menu_aberto(&menu) && !dialogo.as_ref().is_some_and(|d| d.aberto());
                    let (x, y) = if livre { pad_eixo } else { (0.0, 0.0) };
                    entrada.pad_analogico(x, y);
                }
                Event::Window {
                    win_event: WindowEvent::FocusLost,
                    ..
                } => {
                    crate::rede::guardar_ja();
                    teclas_ap.clear();
                    teclas_toque.clear();
                    pad_ap.clear();
                    entrada.soltar_tudo();
                    // Saiu do app (celular) ou trocou de janela: com menu de pausa, o jogo espera por quem volta.
                    if let Some(m) = &mut menu {
                        if !m.aberto() && m.tem_pausa() {
                            m.abrir_pausa();
                        }
                    }
                }
                // Pacote: a metade esquerda da tela é o direcional virtual (cena.entrada).
                Event::FingerDown {
                    finger_id, x, y, ..
                } if modo_pacote => {
                    toque_usado = true;
                    if fim {
                        reiniciar = true;
                    } else {
                        let (x, y) = toque_logico(&render, cfg_tela.modo, tela_viva, x, y);
                        let aspecto = (tela_viva.0 / tela_viva.1) as f32;
                        let pausa_tocada = menu
                            .as_ref()
                            .and_then(|m| m.menus().botao_pausa.as_ref())
                            .is_some_and(|b| menu::acertou_pausa(b, (x, y), aspecto));
                        if pausa_tocada {
                            entrada.soltar_tudo();
                            if let Some(m) = &mut menu {
                                m.abrir_pausa();
                            }
                        } else if !controles_ui.tem_alvos() {
                            entrada.dedo_baixo(finger_id, x, y);
                        }
                    }
                }
                Event::FingerMotion {
                    finger_id, x, y, ..
                } if modo_pacote => {
                    let (x, y) = toque_logico(&render, cfg_tela.modo, tela_viva, x, y);
                    entrada.dedo_move(finger_id, x, y)
                }
                Event::FingerUp { finger_id, .. } if modo_pacote => entrada.dedo_cima(finger_id),
                // Toque (carga sintética): metade de cima troca a carga (1.000 -> 5.000 -> 10.000), metade de baixo pausa.
                Event::FingerDown { y, .. } => {
                    if y < 0.5 {
                        if modo_pacote {
                            continue;
                        }
                        let i = CARGAS.iter().position(|&c| c == carga).unwrap_or(0);
                        carga = trocar(
                            &mut cena,
                            &mut relogio,
                            CARGAS[(i + 1) % 3],
                            &mut desde_reinicio,
                        )?;
                    } else {
                        pausado = !pausado;
                    }
                }
                _ => {}
            }
        }

        for ef in efeitos {
            match ef {
                Efeito::Nada => {}
                Efeito::Sair => break 'principal,
                Efeito::Reiniciar => reiniciar = true,
                Efeito::NovoJogo => destino = Some(Destino::Novo),
                Efeito::Carregar => destino = Some(Destino::Salvo),
                Efeito::TelaCheia if !janela_fixa => {
                    tela_cheia = !tela_cheia;
                    render.tela_cheia(tela_cheia)?;
                }
                Efeito::Resolucao if !janela_fixa && !tela_cheia => {
                    if let Some((i, (w, h))) = cfg_tela.proxima(resolucao) {
                        resolucao = i;
                        render.definir_tamanho_janela(w, h)?;
                    }
                }
                Efeito::Volume => {
                    // 100% → 75% → 50% → 25% → 0% → 100%.
                    volume = NIVEIS_VOLUME
                        .iter()
                        .position(|n| *n == volume)
                        .map_or(100, |i| NIVEIS_VOLUME[(i + 1) % NIVEIS_VOLUME.len()]);
                    if let Some(d) = &mut audio {
                        d.lock().0.definir_volume(f32::from(volume) / 100.0);
                    }
                }
                Efeito::TelaCheia | Efeito::Resolucao => {}
            }
        }

        if reiniciar && destino.is_none() {
            destino = Some(Destino::Cena(cena_atual.clone()));
            // Reiniciar a mesma cena volta às variáveis de quando ela começou.
            reiniciar_mesma = true;
        }
        reiniciar = false;
        if let Some(dest) = destino.take() {
            let sai = matches!(&dest, Destino::Cena(n) if *n != cena_atual);
            if sai && !acabou && scripts.quer_fim() {
                let s = scripts.acabar(&mut cena);
                for n in &s.emitidos {
                    if let (Some(d), Some(som)) = (&mut audio, sons.get(n)) {
                        d.lock().0.tocar(som.clone());
                    }
                }
                for erro in &s.erros {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    if registro_erros.registrar(cena_nome, "script", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
                if let (true, Some(d), Some(id), Destino::Cena(n)) =
                    (salvar_ao_trocar, &dir_save, &id_jogo, &dest)
                {
                    let onde = n.as_deref().unwrap_or_default();
                    gravar_progresso(d, id, Some(onde), None, &cena, &persistir);
                }
            }
            acabou = false;
            if let Some(origem) = &op.pacote {
                let (alvo, vars) = match dest {
                    Destino::Cena(n) if reiniciar_mesma => (n, ao_entrar.clone()),
                    Destino::Cena(n) => (n, progresso::capturar(&cena, &persistir)),
                    Destino::Salvo => {
                        let salvo = match (&dir_save, &id_jogo) {
                            (Some(d), Some(id)) => progresso::ler_save(d, id, &cenas_extra),
                            _ => None,
                        };
                        match salvo {
                            Some(sv) => ((!sv.cena.is_empty()).then_some(sv.cena), sv.vars),
                            None => (None, serde_json::Map::new()),
                        }
                    }
                    Destino::Novo => {
                        if let (Some(d), Some(id)) = (&dir_save, &id_jogo) {
                            progresso::apagar(d, id);
                        }
                        (None, serde_json::Map::new())
                    }
                };
                reiniciar_mesma = false;
                fx.limpar();
                particulas.limpar();
                tintas.limpar();
                trans.limpar();
                seq.limpar();
                if let Some(e) = transicao_ao_entrar.take().and_then(|t| t.entrada()) {
                    fx.iniciar(e);
                }
                let pk = carregar_pacote(origem, alvo.as_deref())?;
                let nome = alvo.as_deref().unwrap_or("principal");
                anotar_avisos(&mut registro_erros, nome, &pk.avisos);
                let chave = alvo.clone().unwrap_or_default();
                if !preparadas.contains_key(&chave) {
                    sdl2::hint::set(
                        "SDL_RENDER_SCALE_QUALITY",
                        crate::padroes::hint_escala(&crate::padroes::ler(&pk.cena.estado)?),
                    );
                    let sp = preparar_sprites(&mut render, &pk.sprites, &pk.assets)?;
                    preparadas.insert(chave.clone(), (pk.visuais.clone(), sp));
                }
                assets_vivos = pk.assets.clone();
                let (vis, spr) = &preparadas[&chave];
                for (arq, f) in &pk.fontes {
                    fontes.insert(arq.clone(), f.clone());
                }
                cena = pk.cena;
                mapas = crate::tilemap::ler(&cena)?;
                carregar_tilesets(&mut render, &mapas, &pk.assets, &mut texturas_tiles)?;
                cursor_cena_menu = cursor::cena_usa_menu(&cena.estado)?;
                cursor_no_menu = None;
                progresso::aplicar(&mut cena, &persistir, &vars);
                ao_entrar = progresso::capturar(&cena, &persistir);
                cena_atual = alvo;
                hud_elementos = hud_jogo::ler(&cena.estado)?;
                let conjunto = crate::interfaces::ler(&cena.estado)?;
                for lista in conjunto.listas() {
                    carregar_imagens_ui(&mut render, lista, &pk.assets, &mut imagens_ui)?;
                }
                interface = conjunto.fixa;
                interface_topo = conjunto.topo;
                telas = crate::interfaces::Gerente::novo(conjunto.nomeadas);
                let bases = crate::aparencia::bases(&cena)?;
                carregar_aparencias(&mut render, &bases, &pk.assets, &mut texturas_troca)?;
                trans.definir_bases(bases);
                trans.definir_imagens(pk.assets.png.keys().cloned().collect());
                lanternas.limpar();
                camadas_fundo = crate::camadas::ler(&cena.estado)?;
                let l = crate::camadas::imagens(&camadas_fundo);
                carregar_texturas(&mut render, &l, &pk.assets, &mut texturas_troca)?;
                ui_eventos.clear();
                interruptores.clear();
                ponteiro_ui.cena_nova();
                controles_ui.solta_tudo();
                emissores = particulas::ler(&cena.estado)?;
                filtros = crate::filtros::ler(&cena.estado)?;
                cat_armas = crate::armas::ler(&cena.estado)?;
                carregar_texturas(
                    &mut render,
                    &cat_armas.imagens(),
                    &pk.assets,
                    &mut texturas_troca,
                )?;
                armas = crate::armas::Armas::novo();
                rot_extra.clear();
                regras_jogo = regras::ler(&cena.estado)?;
                dialogo = crate::dialogo::ler(&cena.estado)?.map(crate::dialogo::Controle::novo);
                quests = crate::quests::Quests::ler(&cena.estado)?;
                eventos_dialogo.clear();
                falar = crate::falar::Falar::novo();
                coletaveis = crate::coletaveis::Coletaveis::novo();
                defs_comp = crate::componentes::ler(&cena.estado)?;
                fila_comp.clear();
                scripts = crate::scripts::Scripts::novo(&pk.scripts, &cena)?;
                conferir_teclas(&scripts)?;
                toque_scripts = None;
                visuais = vis.clone();
                ids_visuais = cena.posicoes().map(|(id, _, _)| id).collect();
                sprites_prontos = spr.clone();
                etiquetas = regras::Etiquetas::de_cena(&cena);
                entrada.soltar_tudo();
                if let Some(d) = &mut audio {
                    let mut g = d.lock();
                    g.0.parar_tudo();
                    iniciar_musica(&mut g.0, &cena.estado, &sons);
                }
                relogio = Relogio::novo(DT_FIXO, MAX_PASSOS, MAX_REAL);
                esmaecedor.limpar();
                tempo.zerar();
                (fim, pausado, desde_reinicio) = (false, false, 0.0);
            }
        }

        // Cena nova (início, troca de carga, reinício): criá-la leva tempo e isso NÃO é atraso do jogo.
        if desde_reinicio == 0.0 {
            ultimo = Instant::now();
            anterior.limpar();
        }
        let agora = Instant::now();
        let real = agora.duration_since(ultimo).as_secs_f64();
        ultimo = agora;
        if let Some(a) = &mut na_app {
            a.passo(real as f32);
        }
        crate::rede::passo();
        let no_ranking = na_app.as_ref().is_some_and(|a| a.no_ranking());
        // Pausado: o tempo real continua passando, mas nada é acumulado (ao retomar não há "salto").
        if let Some(c) = &cursores {
            // 1 = menu aberto, 2 = sobre um elemento clicável da interface, 0 = jogo.
            let modo_cursor = if menu_aberto(&menu) || no_ranking {
                1
            } else if ponteiro_ui.sobre_algo() {
                2
            } else if cursor_cena_menu || cursor_livre || telas.congela() {
                1
            } else {
                0
            };
            if cursor_no_menu != Some(modo_cursor) {
                cursor_no_menu = Some(modo_cursor);
                let botao = Some(c.botao.clone().unwrap_or_else(|| mao_padrao.clone()));
                let forma = match modo_cursor {
                    1 => &c.menu,
                    2 => &botao,
                    _ => &c.jogo,
                };
                if let Err(e) = trocar_cursor(
                    &sdl.mouse(),
                    forma.as_ref(),
                    &mut cursores_sdl,
                    &imagens_cursor,
                ) {
                    eprintln!("player: não foi possível trocar o cursor: {e}");
                }
            }
        }
        fx.avancar(real);
        telas.avancar(real);
        if let Some(m) = &mut menu {
            m.animar(real as f32);
            for s in m.tomar_sons() {
                let nome = match s {
                    menu::SomMenu::Mover => m.menus().estilo.som_mover.as_ref(),
                    menu::SomMenu::Clicar => m.menus().estilo.som_clique.as_ref(),
                };
                if let (Some(d), Some(som)) = (&mut audio, nome.and_then(|n| sons.get(n))) {
                    d.lock().0.tocar(som.clone());
                }
            }
        }
        if let Some(p) = &mut troca_pendente {
            p.1 -= real;
            if p.1 <= 0.0 {
                let (dest, _, t) = troca_pendente.take().expect("pendente");
                destino = Some(dest);
                transicao_ao_entrar = Some(t);
            }
        }
        if !menu_aberto(&menu) {
            ui_eventos.extend(ponteiro_ui.passo(real as f32));
        }
        // Diálogo: a caixa usa a interface; cliques nela e o texto aparecendo andam em tempo real (o jogo pode estar parado).
        if let Some(d) = &mut dialogo {
            if d.aberto() {
                for (id, tipo) in ui_eventos.drain(..) {
                    if tipo != "clicou" {
                        continue;
                    }
                    if id == "dialogo_caixa" {
                        d.confirmar();
                    } else if let Some(n) = crate::dialogo::numero_da_opcao(&id) {
                        d.escolher(n);
                    }
                }
                d.passo(real as f32);
            }
            for (nome, v) in d.variaveis() {
                let _ = cena.var_definir(nome, &v);
            }
            eventos_dialogo.extend(d.tomar_eventos());
            let falados = d.tomar_sons();
            if let Some(a) = &mut audio {
                for n in &falados {
                    if let Some(som) = sons.get(n) {
                        a.lock().0.tocar(som.clone());
                    }
                }
            }
        }
        // Quem chama o diálogo: aproximação, tecla, toque no objeto ou botão (a dica clicável).
        if let Some(d) = &mut dialogo {
            if crate::falar::Falar::existe(&cena) {
                let botao = ui_eventos
                    .iter()
                    .any(|(id, tipo)| id == "falar_dica" && *tipo == "clicou");
                let toque = falar_toque
                    .map(|p| VistaCamera::ler(&cena.estado, 1.0, tela_viva).para_mundo(p));
                let entrada = crate::falar::Entrada {
                    tecla: falar_tecla,
                    botao,
                    toque,
                    ocupado: dialogo_estava_aberto
                        || d.aberto()
                        || menu_aberto(&menu)
                        || telas.congela(),
                };
                if let Some(nome) = falar.passo(&mut cena, entrada) {
                    if let Err(e) = d.iniciar(&nome) {
                        eprintln!("player: {e}");
                    }
                    for (nome, v) in d.variaveis() {
                        let _ = cena.var_definir(nome, &v);
                    }
                    eventos_dialogo.extend(d.tomar_eventos());
                }
            }
        }
        falar_tecla = false;
        falar_toque = None;
        // O editor mudou algo com o jogo aberto (só a cena principal, que é a que está aberta nele).
        if let Some(m) = ao_vivo
            .as_mut()
            .filter(|_| cena_atual.is_none())
            .and_then(|v| v.olhar(&mut cena, real))
        {
            let mut ruim = Vec::new();
            for id in &m.desenho {
                let Some(p) = ids_visuais.iter().position(|i| i == id) else {
                    continue;
                };
                match desenho_do_nascido(
                    &mut render,
                    &cena,
                    *id,
                    &assets_vivos,
                    &mut texturas_troca,
                    &mut trans,
                ) {
                    Ok((v, sp)) => {
                        visuais[p] = v;
                        sprites_prontos[p] = sp;
                    }
                    Err(e) => ruim.push(e),
                }
            }
            if m.estado.contains("armas") {
                match crate::armas::ler(&cena.estado) {
                    Ok(c) => {
                        // Imagem nova, que o jogo aberto não leu: a arma aparece no próximo Jogar.
                        let imagens: Vec<String> = c
                            .imagens()
                            .into_iter()
                            .filter(|i| assets_vivos.obter(i).is_some())
                            .collect();
                        ruim.extend(
                            carregar_texturas(
                                &mut render,
                                &imagens,
                                &assets_vivos,
                                &mut texturas_troca,
                            )
                            .err(),
                        );
                        cat_armas = c;
                    }
                    Err(e) => ruim.push(e),
                }
            }
            if m.estado.contains("camadas") {
                match crate::camadas::ler(&cena.estado) {
                    Ok(c) => camadas_fundo = c,
                    Err(e) => ruim.push(e),
                }
            }
            for e in ruim {
                if registro_erros.registrar("principal", "ao vivo", &e) {
                    eprintln!("player: ao vivo: {e}");
                    registro_erros.gravar();
                }
            }
        }
        let dialogo_trava = dialogo.as_ref().is_some_and(|d| d.congela());
        // Menu aberto congela o jogo, salvo o de pausa com `estado.pausa_congela: false`.
        let menu_trava = dialogo_trava
            || menu_aberto(&menu)
                && (padroes.pausa_congela || !menu.as_ref().is_some_and(Controlador::pausa_aberta));
        let parado = pausado || fim || menu_trava || troca_pendente.is_some() || no_ranking;
        // Interface com `congela`: a simulação para, mas os cliques e eventos dela ainda viram regras.
        let congelado = telas.congela();
        if congelado {
            coletar_tecla = false;
        }
        let so_interface = !parado
            && congelado
            && (!ui_eventos.is_empty()
                || !ponteiro_ui.ajustes.is_empty()
                || !eventos_dialogo.is_empty()
                || !fila_comp.is_empty()
                || seq.de_interface()
                || scripts.de_interface());
        if congelado {
            // Toque rápido num controle do jogo enquanto ele está parado não vale depois.
            controles_ui.passo_lido();
        }
        let passos = if parado || congelado {
            0
        } else {
            relogio.quadro(tempo.avancar(real)).passos
        };
        particulas.avancar(f64::from(passos) * DT_FIXO);
        tintas.avancar(f64::from(passos) * DT_FIXO);
        for _ in 0..passos.max(u32::from(so_interface)) {
            let (dirs, acao, eixo, apertados) = controles_ui.estado();
            controles_ui.passo_lido();
            for nome in controles_ui.nomes_livres() {
                let _ = cena.var_definir(
                    &format!("botao_{nome}"),
                    &serde_json::json!(apertados.contains(&nome)),
                );
            }
            let apertados_ui = apertados.clone();
            // Posição do mouse/dedo e clique, para quem declarar `mouse_x`, `mouse_y`, `mouse_tela_x`, `mouse_tela_y`
            // ou `mouse_apertado` em `estado.vars`.
            if cena.var_ler("mouse_x").is_ok() || cena.var_ler("mouse_y").is_ok() {
                let (mx, my) =
                    VistaCamera::ler(&cena.estado, 1.0, tela_viva).para_mundo(ponteiro_tela);
                let _ = cena.var_definir("mouse_x", &serde_json::json!(mx));
                let _ = cena.var_definir("mouse_y", &serde_json::json!(my));
            }
            let _ = cena.var_definir(
                "mouse_tela_x",
                &serde_json::json!(f64::from(ponteiro_tela.0)),
            );
            let _ = cena.var_definir(
                "mouse_tela_y",
                &serde_json::json!(f64::from(ponteiro_tela.1)),
            );
            let _ = cena.var_definir("mouse_apertado", &serde_json::json!(ponteiro_apertado));
            // Joysticks com `vars` (mira, câmera, o que o dev quiser) escrevem nas variáveis dele.
            for (vars, l) in controles_ui.joysticks_vars() {
                let mut por = |nome: &Option<String>, valor: serde_json::Value| {
                    if let Some(n) = nome {
                        let _ = cena.var_definir(n, &valor);
                    }
                };
                por(&vars.x, serde_json::json!(f64::from(l.x)));
                por(&vars.y, serde_json::json!(f64::from(l.y)));
                por(&vars.ativo, serde_json::json!(l.ativo));
                por(&vars.forca, serde_json::json!(f64::from(l.forca)));
                if let Some(a) = l.angulo {
                    por(&vars.angulo, serde_json::json!(a));
                }
            }
            mira.passo(
                VistaCamera::ler(&cena.estado, 1.0, tela_viva).para_mundo(ponteiro_tela),
                aparelho || toque_usado,
                controles_ui.puxados(),
            );
            entrada.definir_ui(dirs, acao, eixo, apertados);
            // `estado.acoes`: teclas e botões de controle das ações embutidas e das suas (menu aberto: nada vale).
            let livre = !menu_aberto(&menu) && !dialogo.as_ref().is_some_and(|d| d.aberto());
            // Um toque rápido, apertado e solto entre dois passos, conta na mesma por um passo.
            let teclas_agora = &teclas_ap | &teclas_toque;
            teclas_toque.clear();
            for (i, a) in embutidas_res.iter().enumerate() {
                let Some(a) = a else { continue };
                let on = livre && a.ativa(&teclas_agora, &pad_ap);
                match i {
                    0 => entrada.tecla(Direcao::Esquerda, on),
                    1 => entrada.tecla(Direcao::Direita, on),
                    2 => entrada.tecla(Direcao::Cima, on),
                    3 => entrada.tecla(Direcao::Baixo, on),
                    _ => entrada.acao_tecla(on),
                }
            }
            cena.entrada = entrada.eixos();
            // Botões extras (toque em `estado.controles` e `estado.acoes`) viram variáveis `botao_<nome>`.
            let mut botoes_vars: HashMap<String, bool> =
                entrada.estado_dos_botoes().into_iter().collect();
            for (nome, a) in &nomeadas_res {
                let on = livre && a.ativa(&teclas_agora, &pad_ap);
                *botoes_vars.entry(nome.clone()).or_insert(false) |= on;
            }
            juntar_toques_ui(&mut botoes_vars, apertados_ui, livre);
            if scripts.quer_entrada() {
                let mut e = crate::scripts::EntradaScripts::default();
                let toque = toque_scripts.take();
                if livre {
                    e.acoes = botoes_vars
                        .iter()
                        .filter(|(_, on)| **on)
                        .map(|(n, _)| n.clone())
                        .collect();
                    if entrada.acao() {
                        e.acoes.insert("acao".to_string());
                    }
                    e.teclas = teclas_agora
                        .iter()
                        .map(|k| k.name().to_lowercase())
                        .collect();
                    let vista = VistaCamera::ler(&cena.estado, 1.0, tela_viva);
                    e.tela = ponteiro_apertado && toque_na_tela;
                    e.ponteiro = vista.para_mundo(ponteiro_tela);
                    e.toque =
                        toque.map(|p| VistaCamera::ler(&cena.estado, 1.0, tela_viva).para_mundo(p));
                }
                scripts.definir_entrada(e);
            }
            for (nome, apertado) in botoes_vars {
                if nome != "acao" {
                    let _ =
                        cena.var_definir(&format!("botao_{nome}"), &serde_json::json!(apertado));
                }
            }
            // Com a interface congelando o jogo, só os eventos dela e as regras andam: nada de simulação.
            let mut evs = Vec::new();
            if !so_interface {
                // Posições de antes do passo, só para o desenho interpolar; o jogo não lê isto.
                anterior.guardar(cena.posicoes().map(|(_, x, y)| (x, y)));
                let (ev_trans, er_trans) = trans.avancar(&mut cena, DT_CHAMADA);
                for erro in &er_trans {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    if registro_erros.registrar(cena_nome, "interpolar", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
                crate::ritmo::antes(&mut cena, DT_CHAMADA);
                crate::animacao_auto::antes(&mut cena);
                crate::ia::antes(&mut cena, DT_CHAMADA);
                if !cat_armas.vazio() {
                    armas.antes(&mut cena, DT_CHAMADA);
                }
                cena.avancar(DT_CHAMADA, tela_viva).map_err(|e| e.detalhe)?;
                // Os eventos do passo são sempre consumidos (senão a fila cresce sem limite); no pacote, viram regras.
                evs = cena.eventos_pendentes();
                evs.extend(ev_trans);
                evs.extend(crate::animacao_auto::depois(&mut cena));
                if let Some(q) = &mut quests {
                    eventos_dialogo.extend(q.passo(&mut cena));
                }
            }
            for nome in eventos_dialogo.drain(..) {
                evs.push((
                    "componente".to_string(),
                    serde_json::json!({"nome": nome, "entidade": 0}),
                ));
            }
            for (var, valor) in ponteiro_ui.ajustes.drain(..) {
                // Sliders: o valor arrastado vai direto para a variável.
                let _ = cena.var_definir(&var, &serde_json::json!(valor));
            }
            for (id, tipo) in ui_eventos.drain(..) {
                evs.push((
                    "ui".to_string(),
                    serde_json::json!({"nome": id, "tipo": tipo}),
                ));
            }
            if !so_interface && crate::coletaveis::Coletaveis::existe(&cena) {
                let c = coletaveis.passo(
                    &mut cena,
                    &etiquetas,
                    crate::coletaveis::Entrada {
                        tecla: coletar_tecla,
                    },
                    DT_CHAMADA,
                );
                coletar_tecla = false;
                for erro in &c.erros {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    if registro_erros.registrar(cena_nome, "coletavel", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
                fila_comp.extend(c.chamadas.iter().cloned());
                evs.extend(c.eventos);
                if let Some(d) = &mut audio {
                    for n in &c.emitidos {
                        if let Some(som) = sons.get(n) {
                            d.lock().0.tocar(som.clone());
                        }
                    }
                }
                for (nome, x, y) in &c.particulas {
                    if let Some(e) = emissores.get(nome) {
                        particulas.emitir(e, *x, *y);
                    }
                }
                if c.destruiu {
                    let m = regras::mascara_vivos(&ids_visuais, |id| cena.get(id).is_some());
                    regras::filtrar(&mut visuais, &m);
                    regras::filtrar(&mut sprites_prontos, &m);
                    regras::filtrar(&mut ids_visuais, &m);
                    anterior.limpar();
                }
            } else {
                coletar_tecla = false;
            }
            if !so_interface && !cat_armas.vazio() {
                let a = armas.passo(&mut cena, &cat_armas, DT_CHAMADA, &evs, false);
                for erro in &a.erros {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    if registro_erros.registrar(cena_nome, "armas", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
                fila_comp.extend(a.chamadas.iter().cloned());
                evs.extend(a.eventos);
                rot_extra.extend(a.rotacoes.iter().copied());
                if a.destruiu || rot_extra.len() > 256 {
                    rot_extra.retain(|id, _| cena.get(*id).is_some());
                }
                if let Some(d) = &mut audio {
                    for n in &a.emitidos {
                        if let Some(som) = sons.get(n) {
                            d.lock().0.tocar(som.clone());
                        }
                    }
                }
                for e in &a.efeitos {
                    fx.iniciar(*e);
                }
                for p in &a.tempo {
                    tempo.aplicar(*p);
                }
                if a.destruiu {
                    let m = regras::mascara_vivos(&ids_visuais, |id| cena.get(id).is_some());
                    regras::filtrar(&mut visuais, &m);
                    regras::filtrar(&mut sprites_prontos, &m);
                    regras::filtrar(&mut ids_visuais, &m);
                }
                if !a.criados.is_empty() {
                    for (novo, origem) in &a.criados {
                        match origem {
                            crate::armas::Origem::Modelo(modelo) => {
                                match ids_visuais.iter().position(|i| i == modelo) {
                                    Some(p) => {
                                        visuais.push(visuais[p]);
                                        sprites_prontos.push(sprites_prontos[p]);
                                        trans.clonar_base(*novo, *modelo);
                                    }
                                    None => {
                                        visuais.push(crate::pacote::Visual {
                                            w: 0,
                                            h: 0,
                                            cor: crate::render::Cor(0, 0, 0),
                                        });
                                        sprites_prontos.push(None);
                                    }
                                }
                            }
                            crate::armas::Origem::Cor(v) => {
                                visuais.push(*v);
                                sprites_prontos.push(None);
                            }
                        }
                        ids_visuais.push(*novo);
                    }
                    etiquetas = regras::Etiquetas::de_cena(&cena);
                }
                if a.destruiu || !a.criados.is_empty() {
                    anterior.limpar();
                }
            }
            // Comandos `armas.*` (regras, scripts, coletáveis) vão para o sistema de armas.
            if fila_comp.iter().any(|c| c.comando.starts_with("armas.")) {
                let (para_armas, resto): (Vec<_>, Vec<_>) = std::mem::take(&mut fila_comp)
                    .into_iter()
                    .partition(|c| c.comando.starts_with("armas."));
                fila_comp = resto;
                if cat_armas.vazio() {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    let erro = "armas: comando armas.* sem nenhuma arma (estado.armas ou objeto com `Arma`)";
                    if registro_erros.registrar(cena_nome, "armas", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                } else {
                    for c in &para_armas {
                        armas.pedir(&cena, &cat_armas, c);
                    }
                }
            }
            if !fila_comp.is_empty() {
                let r = crate::componentes::executar(
                    &defs_comp,
                    &mut cena,
                    std::mem::take(&mut fila_comp),
                );
                for erro in &r.erros {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    if registro_erros.registrar(cena_nome, "componentes", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
                if let Some(d) = &mut audio {
                    for n in &r.emitidos {
                        if let Some(som) = sons.get(n) {
                            d.lock().0.tocar(som.clone());
                        }
                    }
                }
                evs.extend(r.eventos);
            }
            if !regras_jogo.is_empty() {
                // Com o jogo congelado por uma interface, só as esperas que ela começou andam (em tempo real).
                let do_jogo = so_interface.then(|| seq.tirar_do_jogo());
                let saida = regras::passo(
                    &regras_jogo,
                    &mut cena,
                    &etiquetas,
                    &evs,
                    &mut seq,
                    if so_interface {
                        real.min(0.1)
                    } else {
                        DT_CHAMADA
                    },
                )?;
                if let Some(s) = do_jogo {
                    if saida.ir_para.is_none() && !saida.parar {
                        seq.juntar(s);
                    }
                }
                for erro in &saida.erros {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    if registro_erros.registrar(cena_nome, "regras", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
                fila_comp.extend(saida.chamadas.iter().cloned());
                if let Some(d) = &mut audio {
                    for n in &saida.emitidos {
                        if let Some(som) = sons.get(n) {
                            d.lock().0.tocar(som.clone());
                        }
                    }
                }
                if saida.parar {
                    fim = true;
                    entrada.soltar_tudo();
                }
                if let (Some(n), Some(d)) = (&saida.dialogo, &mut dialogo) {
                    entrada.soltar_tudo();
                    d.iniciar(n)?;
                }
                for p in &saida.tempo {
                    tempo.aplicar(*p);
                }
                if saida.pausar {
                    entrada.soltar_tudo();
                    if let Some(m) = &mut menu {
                        m.abrir_pausa();
                    }
                }
                for p in &saida.interfaces {
                    match telas.pedir(p) {
                        Ok(ev) => eventos_dialogo.extend(ev),
                        Err(erro) => {
                            let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                            if registro_erros.registrar(cena_nome, "regras", &erro) {
                                eprintln!("player: {erro}");
                                registro_erros.gravar();
                            }
                        }
                    }
                }
                if saida.salvar || (salvar_ao_trocar && saida.ir_para.is_some()) {
                    if let (Some(d), Some(id)) = (&dir_save, &id_jogo) {
                        // `ir_para` grava a cena de destino (voltar ao jogo recomeça nela); `salvar`, a atual.
                        let onde = saida.ir_para.as_deref();
                        let onde = onde.map(|n| if n == principal { "" } else { n });
                        gravar_progresso(d, id, onde, cena_atual.as_deref(), &cena, &persistir);
                    }
                }
                for e in &saida.efeitos {
                    fx.iniciar(*e);
                }
                for (id, p) in &saida.tintas {
                    tintas.pedir(*id, *p);
                }
                for (id, p) in &saida.props {
                    medir_para(&mut trans, *id, p, &ids_visuais, &visuais, &sprites_prontos);
                    if let Err(erro) = trans.pedir(&mut cena, *id, p.clone()) {
                        let erro = format!("interpolar: {erro}");
                        let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                        if registro_erros.registrar(cena_nome, "interpolar", &erro) {
                            eprintln!("player: {erro}");
                            registro_erros.gravar();
                        }
                    }
                }
                for (nome, x, y) in &saida.particulas {
                    if let Some(e) = emissores.get(nome) {
                        particulas.emitir(e, *x, *y);
                    }
                }
                // Cena que não existe ou não abre: o aviso já saiu na carga e o jogo continua nesta.
                let ir_para = saida
                    .ir_para
                    .as_ref()
                    .filter(|n| **n == principal || cenas_extra.contains(n));
                if let Some(n) = ir_para {
                    let n = if *n == principal {
                        None
                    } else {
                        Some(n.clone())
                    };
                    match saida.transicao.and_then(|t| Some((t, t.saida()?))) {
                        // Com transição: a tela é coberta, o jogo espera, e só então a cena troca.
                        Some((t, cobrir)) => {
                            fx.iniciar(cobrir);
                            troca_pendente = Some((Destino::Cena(n), t.duracao, t));
                            entrada.soltar_tudo();
                        }
                        None => destino = Some(Destino::Cena(n)),
                    }
                }
                if !saida.destruidos.is_empty() {
                    cena.flush();
                    let m = regras::mascara_vivos(&ids_visuais, |id| cena.get(id).is_some());
                    regras::filtrar(&mut visuais, &m);
                    regras::filtrar(&mut sprites_prontos, &m);
                    regras::filtrar(&mut ids_visuais, &m);
                    anterior.limpar();
                }
            }
            // Scripts (Rhai) das entidades: depois da física e das regras do passo.
            if !scripts.vazio() {
                if !telas.vazio() {
                    scripts.definir_interfaces_abertas(telas.abertas());
                }
                if scripts.quer_save() {
                    let tem = dir_save.as_ref().zip(id_jogo.as_ref());
                    scripts.definir_tem_save(tem.is_some_and(|(d, id)| progresso::existe(d, id)));
                }
                if scripts.quer_mira() {
                    scripts.definir_mira(mira.clone());
                }
                if scripts.quer_visual() {
                    let mede = scripts.quer_tamanho();
                    let naturais = ids_visuais
                        .iter()
                        .filter(|_| mede)
                        .zip(visuais.iter().zip(&sprites_prontos))
                        .map(|(id, (v, s))| {
                            let (w, h) = natural(v, s.as_ref());
                            (*id, w, h)
                        });
                    scripts.definir_visual(trans.visuais(naturais));
                }
                let s = if so_interface {
                    scripts.passo_congelado(&mut cena, real.min(0.1), &evs)
                } else {
                    scripts.passo(&mut cena, DT_CHAMADA, &evs, entrada.acao())
                };
                fila_comp.extend(s.chamadas.iter().cloned());
                for p in &s.tempo {
                    tempo.aplicar(*p);
                }
                for erro in &s.erros {
                    // Cada mensagem aparece uma vez (um erro que se repete a 60 Hz não pode inundar o console).
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    if registro_erros.registrar(cena_nome, "script", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
                if let Some(d) = &mut audio {
                    for n in &s.emitidos {
                        if let Some(som) = sons.get(n) {
                            d.lock().0.tocar(som.clone());
                        }
                    }
                }
                if s.parar {
                    fim = true;
                    entrada.soltar_tudo();
                }
                for p in &s.interfaces {
                    match telas.pedir(p) {
                        Ok(ev) => eventos_dialogo.extend(ev),
                        Err(erro) => {
                            let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                            if registro_erros.registrar(cena_nome, "script", &erro) {
                                eprintln!("player: {erro}");
                                registro_erros.gravar();
                            }
                        }
                    }
                }
                for p in &s.jogo {
                    use crate::pedidos::Pedido;
                    let r = match p {
                        Pedido::Reiniciar => {
                            reiniciar = true;
                            Ok(())
                        }
                        Pedido::Efeito(e) => {
                            fx.iniciar(*e);
                            Ok(())
                        }
                        Pedido::Som(n, volume, repetir) => match sons.get(n) {
                            Some(som) => {
                                if let Some(d) = &mut audio {
                                    let mut m = d.lock();
                                    if *repetir {
                                        m.0.musica(som.clone(), *volume);
                                    } else {
                                        m.0.tocar_com(som.clone(), *volume);
                                    }
                                }
                                Ok(())
                            }
                            None => Err(format!("script: não existe o som \"{n}\" em estado.sons")),
                        },
                        Pedido::Ranking(n) => {
                            if let Some(a) = &mut na_app {
                                a.mostrar_ranking(n);
                                // O jogo não vê soltar o que estava apertado.
                                entrada.soltar_tudo();
                                controles_ui.solta_tudo();
                                ponteiro_ui.limpar();
                                teclas_ap.clear();
                                teclas_toque.clear();
                                pad_ap.clear();
                                ponteiro_dedo = None;
                                ponteiro_apertado = false;
                            }
                            Ok(())
                        }
                        Pedido::PararMusica => {
                            if let Some(d) = &mut audio {
                                d.lock().0.parar_musica();
                            }
                            Ok(())
                        }
                        Pedido::Particulas(n, x, y, ajuste) => {
                            match emissores.get(n).or_else(|| particulas::prontos().get(n)) {
                                Some(e) => match ajuste {
                                    None => {
                                        particulas.emitir(e, *x, *y);
                                        Ok(())
                                    }
                                    Some(m) => e.ajustado(m).map(|e| particulas.emitir(&e, *x, *y)),
                                },
                                None => Err(format!("script: particulas: não existe \"{n}\"")),
                            }
                        }
                        Pedido::Pausar => {
                            entrada.soltar_tudo();
                            if let Some(m) = &mut menu {
                                m.abrir_pausa();
                            }
                            Ok(())
                        }
                        Pedido::Dialogo(n) => match &mut dialogo {
                            Some(d) => d.iniciar(n),
                            None => Err("script: dialogo: o jogo não tem estado.dialogos".into()),
                        },
                        Pedido::Fala {
                            quem,
                            texto,
                            opcoes,
                        } => match &mut dialogo {
                            Some(d) => {
                                d.falar(quem, texto, opcoes);
                                Ok(())
                            }
                            None => Err("script: falar: a caixa de fala não foi carregada".into()),
                        },
                        Pedido::Salvar => {
                            if let (Some(d), Some(id)) = (&dir_save, &id_jogo) {
                                let atual = cena_atual.as_deref();
                                gravar_progresso(d, id, None, atual, &cena, &persistir);
                            }
                            Ok(())
                        }
                        Pedido::Carregar | Pedido::NovoJogo
                            if destino.is_some() || troca_pendente.is_some() =>
                        {
                            Ok(())
                        }
                        Pedido::Carregar => {
                            if let (Some(d), Some(id)) = (&dir_save, &id_jogo) {
                                if progresso::existe(d, id) {
                                    destino = Some(Destino::Salvo);
                                }
                            }
                            Ok(())
                        }
                        Pedido::NovoJogo => {
                            destino = Some(Destino::Novo);
                            Ok(())
                        }
                        // A primeira troca pedida vale; as outras do mesmo passo não.
                        Pedido::IrPara(..) if destino.is_some() || troca_pendente.is_some() => {
                            Ok(())
                        }
                        Pedido::IrPara(n, _) if *n != principal && !cenas_extra.contains(n) => Err(
                            format!("script: ir_para: a cena \"{n}\" não está em estado.cenas"),
                        ),
                        Pedido::IrPara(n, t) => {
                            let onde = if *n == principal { "" } else { n };
                            let grava = dir_save.as_ref().filter(|_| salvar_ao_trocar);
                            if let (Some(d), Some(id)) = (grava, &id_jogo) {
                                gravar_progresso(d, id, Some(onde), None, &cena, &persistir);
                            }
                            let alvo = Destino::Cena((*n != principal).then(|| n.clone()));
                            match t.and_then(|t| Some((t, t.saida()?))) {
                                Some((t, cobrir)) => {
                                    fx.iniciar(cobrir);
                                    troca_pendente = Some((alvo, t.duracao, t));
                                    entrada.soltar_tudo();
                                }
                                None => destino = Some(alvo),
                            }
                            Ok(())
                        }
                    };
                    if matches!(p, Pedido::Dialogo(_) | Pedido::Fala { .. }) {
                        if let Some(d) = &mut dialogo {
                            entrada.soltar_tudo();
                            for (nome, v) in d.variaveis() {
                                let _ = cena.var_definir(nome, &v);
                            }
                        }
                    }
                    if let Err(erro) = r {
                        let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                        if registro_erros.registrar(cena_nome, "script", &erro) {
                            eprintln!("player: {erro}");
                            registro_erros.gravar();
                        }
                    }
                }
                for (id, p) in &s.tintas {
                    tintas.pedir(*id, *p);
                }
                for (id, p) in &s.props {
                    medir_para(&mut trans, *id, p, &ids_visuais, &visuais, &sprites_prontos);
                    if let Err(erro) = trans.pedir(&mut cena, *id, p.clone()) {
                        let erro = format!("interpolar: {erro}");
                        let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                        if registro_erros.registrar(cena_nome, "interpolar", &erro) {
                            eprintln!("player: {erro}");
                            registro_erros.gravar();
                        }
                    }
                }
                for (id, caminho) in &s.sprites {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    let Some(p) = ids_visuais.iter().position(|i| i == id) else {
                        continue;
                    };
                    if sprites_prontos[p].is_none() && visuais[p].w > 0 {
                        // Objeto sem Sprite: o `Retangulo` passa a mostrar a imagem.
                        let r = match (texturas_troca.contains_key(caminho), assets_vivos.obter(caminho)) {
                            (true, _) => Ok(()),
                            (_, Some((_, b))) => textura(&mut render, caminho, b).map(|h| {
                                texturas_troca.insert(caminho.clone(), h);
                            }),
                            _ => Err(format!("script: trocar_sprite: \"{caminho}\" não está na cena nem em estado.sprites_extra")),
                        };
                        match r {
                            Ok(()) => trans.definir_imagem(*id, caminho),
                            Err(e) => {
                                if registro_erros.registrar(cena_nome, "script", &e) {
                                    eprintln!("player: {e}");
                                    registro_erros.gravar();
                                }
                            }
                        }
                        continue;
                    }
                    let erro = match trocar_sprite(
                        &mut render,
                        &assets_vivos,
                        &mut texturas_troca,
                        sprites_prontos[p],
                        caminho,
                    ) {
                        Ok(novo) => {
                            sprites_prontos[p] = Some(novo);
                            continue;
                        }
                        Err(e) => e,
                    };
                    if registro_erros.registrar(cena_nome, "script", &erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
                for id in &s.nascidos {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    let r = desenho_do_nascido(
                        &mut render,
                        &cena,
                        *id,
                        &assets_vivos,
                        &mut texturas_troca,
                        &mut trans,
                    );
                    match r {
                        Ok((v, sp)) => {
                            visuais.push(v);
                            sprites_prontos.push(sp);
                            ids_visuais.push(*id);
                        }
                        Err(e) => {
                            cena.destroy(*id);
                            if registro_erros.registrar(cena_nome, "script", &e) {
                                eprintln!("player: {e}");
                                registro_erros.gravar();
                            }
                        }
                    }
                }
                if !s.nascidos.is_empty() {
                    cena.flush();
                    etiquetas = regras::Etiquetas::de_cena(&cena);
                    anterior.limpar();
                }
                if !s.criados.is_empty() {
                    // Entidades novas entram no fim da cena (ids crescentes): o visual é o do modelo.
                    let mut orfao = false;
                    for (novo, modelo) in &s.criados {
                        let pos = ids_visuais.iter().position(|i| i == modelo);
                        match pos {
                            Some(p) => {
                                visuais.push(visuais[p]);
                                sprites_prontos.push(sprites_prontos[p]);
                                ids_visuais.push(*novo);
                                trans.clonar_base(*novo, *modelo);
                            }
                            None => {
                                cena.destroy(*novo);
                                orfao = true;
                            }
                        }
                    }
                    if orfao {
                        cena.flush();
                    }
                    etiquetas = regras::Etiquetas::de_cena(&cena);
                    anterior.limpar();
                }
                if s.destruiu {
                    cena.flush();
                    let m = regras::mascara_vivos(&ids_visuais, |id| cena.get(id).is_some());
                    regras::filtrar(&mut visuais, &m);
                    regras::filtrar(&mut sprites_prontos, &m);
                    regras::filtrar(&mut ids_visuais, &m);
                    anterior.limpar();
                }
            }
            if fim && !acabou && scripts.quer_fim() {
                acabou = true;
                let s = scripts.acabar(&mut cena);
                for n in &s.emitidos {
                    if let (Some(d), Some(som)) = (&mut audio, sons.get(n)) {
                        d.lock().0.tocar(som.clone());
                    }
                }
                for erro in &s.erros {
                    let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                    if registro_erros.registrar(cena_nome, "script", erro) {
                        eprintln!("player: {erro}");
                        registro_erros.gravar();
                    }
                }
            }
            // Fim de partida ou troca de cena: os passos que sobraram deste quadro não rodam.
            // O mesmo vale quando o passo abriu uma interface que congela o jogo.
            if fim
                || reiniciar
                || destino.is_some()
                || troca_pendente.is_some()
                || telas.congela()
                || dialogo.as_ref().is_some_and(|d| d.congela())
                || na_app.as_ref().is_some_and(|a| a.no_ranking())
            {
                break;
            }
        }
        if relogio.saturados != sat_antes {
            if relogio.saturados > sat_antes {
                ultima_sat = Some(agora);
            }
            sat_antes = relogio.saturados;
        }
        if congelado && !parado {
            // Interface que para o jogo: as transições dela continuam.
            let (ev, er) = trans.avancar_ui(&mut cena, real);
            eventos_dialogo.extend(ev);
            for erro in &er {
                let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                if registro_erros.registrar(cena_nome, "interpolar", erro) {
                    eprintln!("player: {erro}");
                    registro_erros.gravar();
                }
            }
        }
        if let Some(antes) = trans.tomar_ui() {
            if let Err(erro) = refazer_interface(
                &mut render,
                &mut cena,
                antes,
                &assets_vivos,
                &mut imagens_ui,
                (&mut interface, &mut interface_topo, &mut telas),
            ) {
                trans.parar_ui();
                let cena_nome = cena_atual.as_deref().unwrap_or("principal");
                if registro_erros.registrar(cena_nome, "mudar_ui", &erro) {
                    eprintln!("player: {erro}");
                    registro_erros.gravar();
                }
            }
        }
        let ult_passos = passos;
        max_passos_visto = max_passos_visto.max(passos);
        total_passos += passos as u64;
        total_quadros += 1;
        if !pausado {
            desde_reinicio += real.min(MAX_REAL);
            if desde_reinicio > REINICIO_S && !modo_pacote {
                carga = trocar(&mut cena, &mut relogio, carga, &mut desde_reinicio)?;
            }
        }

        let linhas: Vec<String> = if hud_ligado {
            vec![
                format!(
                    "fps {:.0}  n {}{}",
                    fps,
                    cena.len(),
                    if modo_pacote { "  pacote" } else { "" }
                ),
                format!(
                    "{:.1} ms  passos {} (max {}/{})",
                    quadro_ms, ult_passos, max_passos_visto, MAX_PASSOS
                ),
                if pausado {
                    "pausa".to_string()
                } else if recente(ultima_sat, agora) {
                    format!("SATURADO {}", relogio.saturados)
                } else {
                    "sem atraso".to_string()
                },
            ]
        } else {
            Vec::new()
        };
        let aviso = recente(ultima_sat, agora) && !pausado;
        // Sobra do acumulador (0 a 1): só para o desenho; a simulação segue em passo fixo.
        let alfa = relogio.fracao();
        let tela = (tela_viva.0 as u32, tela_viva.1 as u32);
        if modo_pacote {
            // A câmera vale só para o mundo (sprites e retângulos); o HUD fica em coordenadas de tela.
            let visual = fx.visual();
            let cam = VistaCamera::ler(&cena.estado, alfa, tela_viva).com_efeitos(
                visual.dx,
                visual.dy,
                visual.zoom,
            );
            let camadas = fx.camadas();
            let vinhetas_de_efeito: Vec<ItemDesenho> = {
                let mut v = Vec::new();
                for (cor, forca) in fx.vinhetas() {
                    crate::filtros::vinheta(
                        forca,
                        cor,
                        (tela_viva.0 as f32, tela_viva.1 as f32),
                        &mut v,
                    );
                }
                v
            };
            let nuvem = itens_particulas(
                &mut render,
                &particulas.desenhos(),
                &cam,
                &mut formas_tex,
                &mut texturas_troca,
                &assets_vivos,
            );
            let mut prontas = crate::camadas::desenhar(
                &camadas_fundo,
                &cam,
                (tela_viva.0 as f32, tela_viva.1 as f32),
                &cena.estado,
                total_passos as f64 * DT_FIXO,
                |n| texturas_troca.get(n).copied(),
            );
            let nas_camadas = crate::camadas::dos_objetos(&camadas_fundo, &cena);
            let hitboxes: Vec<ItemDesenho> = if mostrar_hitboxes {
                cena.posicoes()
                    .flat_map(|(id, x, y)| {
                        let corpo = cena.get(id).and_then(|e| e.componente("Body"));
                        match corpo.as_ref().and_then(crate::hitbox::ler_body) {
                            Some((caixa, cor)) => crate::hitbox::contorno(&caixa, cor, x, y, &cam),
                            None => Vec::new(),
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            };
            // `estado.ordenar_por_y`: quem está mais embaixo (y maior) desenha por cima. Padrão: ligado em cenas
            // "rpg" (visão de cima), desligado nas demais.
            let ordenar_y = match cena.estado.get("ordenar_por_y").and_then(|v| v.as_bool()) {
                Some(b) => b,
                None => {
                    crate::scripts::tipo_da_cena(&cena.estado)
                        == Some(crate::scripts::TipoCena::Rpg)
                }
            };
            if alinhar_visuais(&cena, &mut visuais, &mut sprites_prontos, &mut ids_visuais) {
                anterior.limpar();
            }
            let (tiles_atras, tiles_frente) = crate::tilemap::itens(
                &mapas,
                &cena,
                &cam,
                &texturas_tiles,
                total_passos as f64 * DT_FIXO,
            );
            let viradas_ids: HashMap<u64, bool> = cena
                .posicoes()
                .zip(sprites_prontos.iter())
                .filter_map(|((id, x, _), sp)| {
                    let s = sp.as_ref().filter(|s| s.espelhar_auto)?;
                    Some((id, viradas.atualizar(id, x, s.olha_esquerda)))
                })
                .collect();
            // Quem esmaece (copa de árvore) precisa saber onde o jogador está: só vale com ordenação por Y, que é
            // o que o faz passar por trás.
            let pos_jogador = if ordenar_y
                && sprites_prontos
                    .iter()
                    .flatten()
                    .any(|s| s.esmaecer.is_some())
            {
                crate::props::posicao_do_jogador(&cena)
            } else {
                None
            };
            let dt_esmaecer = f64::from(passos) * DT_FIXO;
            // `cobrir` desenha a silhueta: as texturas saem antes (uma vez por imagem).
            let tempo_jogo = total_passos as f64 * DT_FIXO;
            let mut capas: HashMap<u64, SpriteHandle> = HashMap::new();
            for (id, sprite) in ids_visuais.iter().zip(&sprites_prontos) {
                if !trans.aparencia(*id).is_some_and(|a| a.cobrir) {
                    continue;
                }
                let h = sprite.as_ref().map(|s| s.handle).or_else(|| {
                    let b = trans.base(*id)?.imagem.as_ref()?;
                    texturas_troca.get(b).copied()
                });
                if let Some(h) = h {
                    capas.insert(*id, render.silhueta(h)?);
                }
            }
            let desenhados: Vec<(u64, f64, ItemDesenho)> = {
                cena.posicoes()
                    .zip(visuais.iter())
                    .zip(sprites_prontos.iter())
                    .enumerate()
                    .filter_map(|(i, (((id, x, y), v), sprite))| {
                        if sprite.is_none() && v.w == 0 {
                            return None; // mapa de tiles ou colisor `_tile`: não tem desenho próprio
                        }
                        let na = nas_camadas.get(&id).copied();
                        let cam = match na.map(|c| &prontas[c]) {
                            Some(p) if !p.visivel => return None,
                            Some(p) => &p.vista,
                            None => &cam,
                        };
                        let (x, y) = anterior.posicao(i, (x, y), alfa);
                        let ap = trans.aparencia(id).copied();
                        let mut tinta = combinar_aparencia(tintas.de(id), ap.as_ref());
                        if let Some(o) = na.map(|c| camadas_fundo[c].opacidade).filter(|o| *o < 1.0)
                        {
                            let (c, a) = tinta.unwrap_or((Cor(255, 255, 255), 255));
                            tinta = Some((c, (f32::from(a) * o).round() as u8));
                        }
                        let item = if let Some(s) = sprite {
                            let (w, h) = natural(v, Some(s));
                            let (w, h) = ap.map_or((w, h), |a| a.tamanho(w, h));
                            let recorte = s.folha.map(|f| {
                                let (coluna, linha) = cena
                                    .get(id)
                                    .map_or((0.0, 0.0), animacao_sprite::quadro_atual);
                                f.recorte(coluna, linha)
                            });
                            let destino = cam.retangulo(RetF {
                                x: x as f32 - s.origem_x * w,
                                y: y as f32 - s.origem_y * h,
                                w,
                                h,
                            });
                            let flip_x = s.flip_x ^ viradas_ids.get(&id).copied().unwrap_or(false);
                            let extra_rot = ap.map_or(0.0, |a| a.rot)
                                + if rot_extra.is_empty() {
                                    0.0
                                } else {
                                    rot_extra.get(&id).copied().unwrap_or(0.0)
                                };
                            let opaco = match (s.esmaecer, pos_jogador) {
                                (Some(minimo), Some(j)) => {
                                    let ret = (
                                        x - f64::from(s.origem_x * w),
                                        y - f64::from(s.origem_y * h),
                                        f64::from(w),
                                        f64::from(h),
                                    );
                                    esmaecedor.passo(
                                        id,
                                        minimo,
                                        crate::props::atras(ret, y, j),
                                        dt_esmaecer,
                                    )
                                }
                                _ => 1.0,
                            };
                            if let Some((cor, a)) = tinta {
                                let alfa = (f32::from(a) * opaco).round() as u8;
                                let (cor, capa) =
                                    pintura(cor, alfa, ap.as_ref(), capas.get(&id), tempo_jogo);
                                ItemDesenho::SpriteCor {
                                    cor,
                                    alfa,
                                    capa,
                                    handle: s.handle,
                                    recorte,
                                    destino,
                                    rotacao: s.rotacao + extra_rot,
                                    flip_x,
                                    flip_y: s.flip_y,
                                }
                            } else if opaco < 0.999 {
                                ItemDesenho::SpriteAlfa {
                                    alfa: (opaco * 255.0).round() as u8,
                                    handle: s.handle,
                                    recorte,
                                    destino,
                                    rotacao: s.rotacao + extra_rot,
                                    flip_x,
                                    flip_y: s.flip_y,
                                }
                            } else {
                                ItemDesenho::Sprite {
                                    handle: s.handle,
                                    recorte,
                                    destino,
                                    rotacao: s.rotacao + extra_rot,
                                    flip_x,
                                    flip_y: s.flip_y,
                                }
                            }
                        } else {
                            let (rx, ry, w, h) = pacote::retangulo(x, y, v);
                            let r = cam.retangulo(RetF { x: rx, y: ry, w, h });
                            let imagem = trans
                                .base(id)
                                .and_then(|b| b.imagem.as_ref())
                                .and_then(|n| texturas_troca.get(n));
                            match (tinta, imagem) {
                                (Some((c, a)), imagem) => {
                                    let fundo = ap
                                        .as_ref()
                                        .filter(|x| !x.cobrir)
                                        .and_then(|x| x.cor_agora(tempo_jogo))
                                        .map_or(v.cor, cor_de_f64);
                                    let cor = multiplicar(fundo, c);
                                    let rot = ap.map_or(0.0, |x| x.rot);
                                    let (nw, nh) = ap.map_or((w, h), |x| x.tamanho(w, h));
                                    let r = cam.retangulo(RetF {
                                        x: rx + (w - nw) / 2.0,
                                        y: ry + (h - nh) / 2.0,
                                        w: nw,
                                        h: nh,
                                    });
                                    if imagem.is_none() && rot == 0.0 {
                                        // Quadrado reto: um retângulo cheio, com a capa já misturada na cor.
                                        let cor = match ap.as_ref().filter(|x| x.cobrir) {
                                            Some(x) => misturar_cor(
                                                cor,
                                                x.cor_agora(tempo_jogo).map_or(cor, cor_de_f64),
                                                x.forca,
                                            ),
                                            None => cor,
                                        };
                                        ItemDesenho::CorAlfa(cor, a, r)
                                    } else {
                                        let capa = ap.as_ref().and_then(|x| {
                                            let h = capas.get(&id).copied().or_else(|| {
                                                x.cobrir.then(|| {
                                                    texturas_troca
                                                        .get(crate::recursos::QUADRADO)
                                                        .copied()
                                                })?
                                            })?;
                                            let c = cor_de_f64(x.cor_agora(tempo_jogo)?);
                                            Some((h, c, (f64::from(a) * x.forca).round() as u8))
                                        });
                                        ItemDesenho::SpriteCor {
                                            cor,
                                            alfa: a,
                                            capa,
                                            handle: imagem
                                                .or_else(|| {
                                                    texturas_troca.get(crate::recursos::QUADRADO)
                                                })
                                                .copied()?,
                                            recorte: None,
                                            destino: r,
                                            rotacao: rot,
                                            flip_x: false,
                                            flip_y: false,
                                        }
                                    }
                                }
                                (None, _) => ItemDesenho::Cor(v.cor, r),
                            }
                        };
                        Some((id, y, item))
                    })
                    .collect()
            };
            // A arma na mão, logo à frente (ou atrás) de quem a usa.
            let mut maos: HashMap<u64, (bool, ItemDesenho)> = HashMap::new();
            let empunhadas = armas.na_mao(&cat_armas);
            if !empunhadas.is_empty() {
                for (i, (id, x, y)) in cena.posicoes().enumerate() {
                    let Some(m) = empunhadas.get(&id) else {
                        continue;
                    };
                    let (Some(&handle), Some((info, _))) =
                        (texturas_troca.get(&m.imagem), assets_vivos.obter(&m.imagem))
                    else {
                        continue;
                    };
                    let na = nas_camadas.get(&id).copied();
                    let vista = na.map_or(&cam, |c| &prontas[c].vista);
                    let (x, y) = anterior.posicao(i, (x, y), alfa);
                    let ap = trans.aparencia(id);
                    let opaco = ap.map_or(1.0, |a| a.alfa)
                        * na.map_or(1.0, |c| f64::from(camadas_fundo[c].opacidade));
                    let k = (m.escala * ap.map_or(1.0, |a| a.escala)) as f32;
                    let (w, h) = (info.largura as f32 * k, info.altura as f32 * k);
                    let item = ItemDesenho::SpriteAlfa {
                        alfa: (opaco * 255.0).round().clamp(0.0, 255.0) as u8,
                        handle,
                        recorte: None,
                        destino: vista.retangulo(RetF {
                            x: (x + m.dx) as f32 - w / 2.0,
                            y: (y + m.dy) as f32 - h / 2.0,
                            w,
                            h,
                        }),
                        rotacao: m.rot,
                        flip_x: false,
                        flip_y: m.flip_y,
                    };
                    maos.insert(id, (m.atras, item));
                }
            }
            let mut mundo: Vec<(f64, ItemDesenho)> = Vec::with_capacity(desenhados.len());
            let mut nas: Vec<Vec<(f64, ItemDesenho)>> = vec![Vec::new(); prontas.len()];
            // `Brilho` de cada objeto, o halo dele e a luz que ele dá no escuro.
            let brilhos: HashMap<u64, crate::brilho::Brilho> = cena
                .query(&[crate::brilho::COMPONENTE])
                .into_iter()
                .filter_map(|id| {
                    let v = cena.get(id)?.componente(crate::brilho::COMPONENTE)?;
                    let b = crate::brilho::ler(&v, "", true).ok()?;
                    b.aparece().then_some((id, b))
                })
                .collect();
            let (mut halos, mut focos) = (Vec::new(), Vec::new());
            for (id, y, item) in desenhados {
                let na = nas_camadas.get(&id).copied();
                let zoom = na.map_or(cam.zoom(), |c| prontas[c].vista.zoom());
                if let Some(b) = brilhos.get(&id) {
                    let forca = b.forca_agora(tempo_jogo);
                    if let Some((h, foco)) =
                        halo_do_item(&mut render, &item, b, forca, zoom as f32)?
                    {
                        halos.push(h);
                        focos.push(foco);
                    }
                }
                let mundo = match na {
                    Some(c) => &mut nas[c],
                    None => &mut mundo,
                };
                let mao = maos.remove(&id);
                let (atras, frente) = match mao {
                    Some((true, m)) => (Some(m), None),
                    Some((false, m)) => (None, Some(m)),
                    None => (None, None),
                };
                mundo.extend(atras.map(|m| (y, m)));
                let Some(c) = trans.contorno(id) else {
                    mundo.push((y, item));
                    mundo.extend(frente.map(|m| (y, m)));
                    continue;
                };
                let traco = contorno_do_item(&mut render, &item, &c, zoom as f32)?;
                if c.lado == crate::contorno::Lado::Externo {
                    mundo.extend(traco.map(|t| (y, t)));
                    mundo.push((y, item));
                } else {
                    mundo.push((y, item));
                    mundo.extend(traco.map(|t| (y, t)));
                }
                mundo.extend(frente.map(|m| (y, m)));
            }
            if ordenar_y {
                // Estável: objetos na mesma altura mantêm a ordem da cena.
                for l in nas.iter_mut().chain([&mut mundo]) {
                    l.sort_by(|a, b| a.0.total_cmp(&b.0));
                }
            }
            let vistas: Vec<Option<VistaCamera>> = prontas
                .iter()
                .map(|p| p.visivel.then_some(p.vista))
                .collect();
            let (mut camadas_atras, mut camadas_frente) = (Vec::new(), Vec::new());
            for (p, objetos) in prontas.iter_mut().zip(nas) {
                let alvo = if p.frente {
                    &mut camadas_frente
                } else {
                    &mut camadas_atras
                };
                alvo.append(&mut p.itens);
                alvo.extend(objetos.into_iter().map(|(_, i)| i));
            }
            let area = (tela_viva.0 as f32, tela_viva.1 as f32);
            let escurecer = match crate::luz::ambiente(&cena.estado) {
                Ok(Some(ambiente)) => {
                    focos.extend(lanternas.focos(
                        &cena,
                        tempo_jogo,
                        &mira,
                        |id| match nas_camadas.get(&id) {
                            Some(c) => vistas[*c],
                            None => Some(cam),
                        },
                        |id| trans.aparencia(id).map_or(0.0, |a| a.rot),
                    ));
                    let m = crate::luz::mapa(ambiente, &focos, area);
                    render
                        .mapa_de_luz(m.w, m.h, &m.rgba)?
                        .map(|h| ItemDesenho::Escurecer(h, m.destino))
                }
                _ => None,
            };
            let itens = camadas_atras
                .into_iter()
                .chain(tiles_atras)
                .chain(mundo.into_iter().map(|(_, i)| i))
                .chain(tiles_frente)
                .chain(nuvem)
                .chain(hitboxes)
                .chain(camadas_frente)
                .chain(escurecer)
                .chain(halos)
                .chain(filtros.desenhar(&cena.estado, (tela_viva.0 as f32, tela_viva.1 as f32)))
                .chain(vinhetas_de_efeito);
            let mut textos = hud_jogo::montar(&hud_elementos, &cena.estado);
            if menu_aberto(&menu) {
                // Menu aberto: só o menu aparece por cima do jogo parado (sem HUD nem controles).
            } else if entrada_fisica || controles_ui.tem_alvos() {
                // Teclado/mouse em uso, ou o dev fez os próprios controles: nenhum controle padrão do motor.
            } else if entrada.controles().is_some() {
                // Controles configurados: ficam sempre na tela do celular; no PC, só depois do primeiro toque.
                if modo_pacote && (toque_usado || cfg!(target_os = "android")) {
                    let vista = if celular {
                        entrada.com_teclado_na_tela()
                    } else {
                        entrada.clone()
                    };
                    let controles = crate::input::desenho_controles(&vista, tela_viva);
                    let bordas = crate::input::suavizar(&controles);
                    textos.extend(controles.into_iter().chain(bordas));
                }
            } else {
                let vista = if celular {
                    entrada.com_teclado_na_tela()
                } else {
                    entrada.clone()
                };
                let controles = crate::input::desenho_direcional(&vista, tela_viva);
                let bordas = crate::input::suavizar(&controles);
                textos.extend(controles.into_iter().chain(bordas));
                if botao_acao && toque_usado {
                    let controles = crate::input::desenho_acao(&entrada, tela_viva);
                    let bordas = crate::input::suavizar(&controles);
                    textos.extend(controles.into_iter().chain(bordas));
                }
            }
            let mut textos_ttf = hud_jogo::montar_ttf(&hud_elementos, &cena.estado);
            if let Some(m) = menu.as_ref().filter(|m| m.aberto()) {
                let valores = Valores {
                    tela_cheia,
                    resolucao: cfg_tela.resolucoes.get(resolucao).copied(),
                    volume,
                };
                let d = m.desenhar(tela_viva, &valores, &fontes);
                textos = d.textos;
                textos_ttf = d.ttf;
            } else if !fim && !entrada_fisica && (toque_usado || cfg!(target_os = "android")) {
                if let Some(b) = menu.as_ref().and_then(|m| m.menus().botao_pausa.as_ref()) {
                    textos.extend(menu::desenhar_botao_pausa(b, tela_viva, Cor(255, 255, 255)));
                }
            }
            let glifos = cache_glifos.preparar(&mut render, &fontes, &textos_ttf, tela_viva)?;
            // Interface: sem menu aberto (o menu cobre o jogo). Letras TTF viram texturas uma a uma, para o
            // recorte e a ordem de desenho valerem também para o texto.
            let mut cmds_ui: Vec<crate::render::CmdUi> = Vec::new();
            // Textos do mapa: por cima do mundo e por baixo da interface.
            {
                let vista = VistaCamera::ler(&cena.estado, alfa, tela_viva);
                let area = (tela_viva.0 as f32, tela_viva.1 as f32);
                let opaco = |id| {
                    let da_camada = nas_camadas
                        .get(&id)
                        .map_or(1.0, |c| f64::from(camadas_fundo[*c].opacidade));
                    trans.aparencia(id).map_or(1.0, |a| a.alfa) * da_camada
                };
                // O texto acompanha a camada do objeto dele.
                let vista_de = |id: u64| match nas_camadas.get(&id) {
                    Some(c) => vistas.get(*c).copied().flatten(),
                    None => Some(vista),
                };
                let tempo = total_passos as f64 * DT_FIXO;
                for (t, a) in
                    crate::texto_mapa::montar(&cena, vista_de, &fontes, area, opaco, tempo)
                {
                    let traco = t.traco.map(|_| t.cor);
                    for (h, r) in cache_glifos.preparar(&mut render, &fontes, &[t], tela_viva)? {
                        cmds_ui.push(match traco {
                            Some(cor) => crate::render::CmdUi::Imagem(h, cor, a, None, r),
                            None => crate::render::CmdUi::Sprite(h, a, r),
                        });
                    }
                }
            }
            if menu_aberto(&menu) {
                ui_eventos.extend(ponteiro_ui.limpar());
                controles_ui.solta_tudo();
            } else if !interface.is_empty() || !telas.vazio() {
                let ctx = crate::ui::Contexto {
                    estado: &cena.estado,
                    fontes: &fontes,
                };
                let area = (tela_viva.0 as f32, tela_viva.1 as f32);
                let inter = crate::ui::Interacao {
                    teclado: entrada_fisica,
                    celular: aparelho || toque_usado,
                    ..ponteiro_ui.inter
                };
                let mut knobs = if celular {
                    controles_ui.knobs_com_teclado(entrada.eixos_de_fora_da_interface())
                } else {
                    controles_ui.knobs.clone()
                };
                for l in std::iter::once(interface.as_slice())
                    .chain(telas.vistas(area).map(|v| v.elementos))
                    .chain(std::iter::once(interface_topo.as_slice()))
                {
                    crate::ui::avancar_interruptores(
                        l,
                        &cena.estado,
                        real as f32,
                        &mut interruptores,
                    );
                }
                knobs.extend(interruptores.iter().map(|(i, k)| (*i, *k)));
                knobs.extend(ponteiro_ui.esperando().map(|i| (i, (1.0, 0.0))));
                // `estado.interface` primeiro; por cima, as nomeadas na ordem em que foram abertas; no topo, o diálogo.
                let parada = |elementos| crate::interfaces::Vista {
                    elementos,
                    transformacao: crate::interfaces::Transformacao::NENHUMA,
                    clicavel: true,
                };
                let (mut alvos, mut areas) = (Vec::new(), Vec::new());
                let camadas = std::iter::once(parada(&interface))
                    .chain(telas.vistas(area))
                    .chain(std::iter::once(parada(&interface_topo)));
                for (camada, v) in camadas.enumerate() {
                    let mut m = crate::ui::montar(
                        v.elementos,
                        &ctx,
                        area,
                        &inter,
                        &ponteiro_ui.rolagem,
                        &knobs,
                    );
                    let inicio_camada = cmds_ui.len();
                    por_comandos(
                        &mut render,
                        m.cmds,
                        &mut imagens_ui,
                        &mut cache_glifos,
                        &fontes,
                        tela_viva,
                        &mut cmds_ui,
                    )?;
                    v.transformacao.desenho(&mut cmds_ui[inicio_camada..], area);
                    v.transformacao
                        .toque(&mut m.alvos, &mut m.areas, camada, area);
                    if v.clicavel {
                        alvos.extend(m.alvos);
                        areas.extend(m.areas);
                    }
                }
                controles_ui.definir_alvos(&alvos);
                ponteiro_ui.alvos = alvos;
                ponteiro_ui.areas = areas;
                soltar_controles(&mut cena, &controles_ui, telas.tomar_soltos());
            }
            // Cortina e círculo da troca de cena: por cima de tudo, na tela lógica inteira.
            let panos = fx.panos((tela_viva.0 as f32, tela_viva.1 as f32));
            if !panos.is_empty() {
                cmds_ui.push(crate::render::CmdUi::Recorte(None));
                cmds_ui.extend(
                    panos
                        .into_iter()
                        .map(|(cor, r)| crate::render::CmdUi::Ret(cor, 255, r)),
                );
            }
            if let Some(a) = &mut na_app {
                use crate::render::CmdUi;
                let area = (tela_viva.0 as f32, tela_viva.1 as f32);
                cmds_ui.push(CmdUi::Recorte(None));
                if a.aberto() {
                    let (x, y, w, h) = (0.0, 0.0, area.0, area.1);
                    cmds_ui.push(CmdUi::Ret(Cor(6, 11, 24), 184, RetF { x, y, w, h }));
                }
                if a.no_ranking() {
                    // As fotos chegam da app a meio da partida; uma que não abra não se tenta outra vez.
                    for arq in crate::ui::imagens_usadas(a.elementos()) {
                        let Some(nome) = arq.strip_prefix("rede/") else {
                            continue;
                        };
                        if imagens_app.contains_key(&arq) || !fotos_vistas.insert(arq.clone()) {
                            continue;
                        }
                        if let Some(h) = crate::rede::ler_foto(nome)
                            .and_then(|b| render.carregar_sprite_liso(&b).ok())
                        {
                            imagens_app.insert(arq, (h, 1, 1));
                        }
                    }
                }
                let m = a.montar(area);
                por_comandos(
                    &mut render,
                    m.cmds,
                    &mut imagens_app,
                    &mut glifos_app,
                    &a.fontes,
                    tela_viva,
                    &mut cmds_ui,
                )?;
            }
            if let Some(v) = &vigia {
                v.descansar();
            }
            desenhista.quadro_misto(
                &mut render,
                itens,
                &linhas,
                aviso,
                tela,
                &HudJogo {
                    textos: &textos,
                    glifos: &glifos,
                    sobre: &camadas,
                    ui: &cmds_ui,
                },
            )?;
        } else {
            desenhista.quadro(
                &mut render,
                cena.posicoes()
                    .enumerate()
                    .map(|(i, (_, x, y))| anterior.posicao(i, (x, y), alfa)),
                &linhas,
                aviso,
                tela,
            )?;
        }

        if let Some(d) = &mut dentro {
            d.mostrar();
        }
        quadros_janela += 1;
        let dj = agora.duration_since(inicio_janela).as_secs_f64();
        if dj >= 1.0 {
            fps = quadros_janela as f64 / dj;
            quadro_ms = dj * 1000.0 / quadros_janela as f64;
            println!(
                "player: fps {:.1} | quadro medio {:.2} ms | n {} | passos/quadro {} (max {}) | saturados {} (descartado {:.2} s) | {}",
                fps,
                quadro_ms,
                cena.len(),
                ult_passos,
                max_passos_visto,
                relogio.saturados,
                relogio.descartado,
                if pausado { "pausado" } else { "rodando" }
            );
            quadros_janela = 0;
            inicio_janela = agora;
        }
        if !vsync {
            std::thread::sleep(Duration::from_millis(2));
        }
        if let Some(s) = op.auto_sair {
            if agora.duration_since(inicio).as_secs_f64() >= s {
                if let Some(arq) = &op.captura {
                    render.capturar(arq)?;
                }
                break;
            }
        }
    }
    crate::rede::guardar_ja();
    // Android: se o desligamento normal travar (som, janela), o processo morre em 2 s do mesmo jeito; senão a próxima
    // abertura do jogo encontraria o SDL ainda ligado.
    #[cfg(target_os = "android")]
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(2));
        std::process::exit(0);
    });
    println!(
        "player: saiu normalmente | quadros {total_quadros} | passos {total_passos} | saturados {} | carga final {carga}",
        relogio.saturados
    );
    Ok(())
}

/// Comandos da interface -> comandos de desenho, com as texturas das imagens e das letras.
fn por_comandos(
    render: &mut RendererSdl,
    cmds: Vec<crate::ui::Cmd>,
    imagens: &mut ImagensUi,
    glifos: &mut crate::texto_ttf::CacheGlifos,
    fontes: &HashMap<String, Arc<crate::texto_ttf::Fonte>>,
    tela_viva: (f64, f64),
    saida: &mut Vec<crate::render::CmdUi>,
) -> Result<(), String> {
    for c in cmds {
        match c {
            crate::ui::Cmd::Imagem(im, a, r) => {
                if let Some(&(h, iw, ih)) = imagens.get(&im.arquivo) {
                    let h = if im.silhueta { render.silhueta(h)? } else { h };
                    use crate::render::{CmdUi, Recorte};
                    match im.fatias {
                        Some(f) => {
                            let k = im.escala_do_canto();
                            for ((x, y, w, hh), d) in crate::ui::fatiar_em(r, (iw, ih), f, k) {
                                let rec = Recorte { x, y, w, h: hh };
                                saida.push(CmdUi::Imagem(h, im.cor, a, Some(rec), d));
                            }
                        }
                        None => saida.push(CmdUi::Imagem(h, im.cor, a, None, r)),
                    }
                }
            }
            crate::ui::Cmd::Contorno(c, im, raio, a, r) => {
                // Sem imagem, a forma é o retângulo do motor com os cantos do estilo.
                let (arq, fatias) = match &im {
                    Some(i) => (
                        i.arquivo.as_str(),
                        i.fatias.map(|f| (f, i.escala_do_canto())),
                    ),
                    None if raio > 0.0 => ("motor/arredondado.png", Some(([24.0; 4], raio / 24.0))),
                    None => ("motor/quadrado.png", None),
                };
                if !imagens.contains_key(arq) {
                    let Some((info, b)) = crate::recursos::imagem(arq) else {
                        continue;
                    };
                    let h = textura(render, arq, b)?;
                    imagens.insert(arq.to_string(), (h, info.largura, info.altura));
                }
                let pedido = crate::render::PedidoContorno {
                    imagem: Some(imagens[arq].0),
                    recorte: None,
                    fatias,
                    w: r.w,
                    h: r.h,
                    grossura: c.grossura as f32,
                    lado: c.lado,
                };
                if let Some((h, b)) = render.contorno(pedido)? {
                    saida.push(crate::render::CmdUi::Imagem(
                        h,
                        cor_de_f64(c.cor),
                        a,
                        None,
                        crescer(r, b),
                    ));
                }
            }
            crate::ui::Cmd::Ret(cor, a, r) => saida.push(crate::render::CmdUi::Ret(cor, a, r)),
            crate::ui::Cmd::Recorte(r) => saida.push(crate::render::CmdUi::Recorte(r)),
            crate::ui::Cmd::Texto(t, a) => {
                let traco = t.traco.map(|_| t.cor);
                for (h, r) in glifos.preparar(render, fontes, &[t], tela_viva)? {
                    // O contorno é uma máscara branca: a cor entra ao desenhar.
                    saida.push(match traco {
                        Some(cor) => crate::render::CmdUi::Imagem(h, cor, a, None, r),
                        None => crate::render::CmdUi::Sprite(h, a, r),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Uma interface fechou: os botões e joysticks dela voltam ao repouso (salvo se outra na tela usa o mesmo nome).
fn soltar_controles(
    cena: &mut Cena,
    controles: &crate::ui::EntradasUi,
    soltos: crate::interfaces::Soltos,
) {
    let vivos = controles.nomes_livres();
    for nome in soltos.botoes.iter().filter(|n| !vivos.contains(n)) {
        let _ = cena.var_definir(&format!("botao_{nome}"), &serde_json::json!(false));
    }
    let joysticks = controles.joysticks_vars();
    for vars in soltos.joysticks {
        if joysticks.iter().any(|(v, _)| *v == vars) {
            continue;
        }
        for n in [&vars.x, &vars.y, &vars.forca].into_iter().flatten() {
            let _ = cena.var_definir(n, &serde_json::json!(0.0));
        }
        if let Some(n) = &vars.ativo {
            let _ = cena.var_definir(n, &serde_json::json!(false));
        }
    }
}

fn trocar(cena: &mut Cena, relogio: &mut Relogio, n: u32, desde: &mut f64) -> Result<u32, String> {
    *cena = criar_cena(n)?;
    relogio.zerar();
    *desde = 0.0;
    Ok(n)
}

/// O aviso fica vermelho só por 2 s depois da última saturação (o total continua no console).
fn recente(ultima: Option<Instant>, agora: Instant) -> bool {
    ultima.is_some_and(|t| agora.duration_since(t).as_secs_f64() < 2.0)
}

fn cor_de_f64(c: [f64; 3]) -> Cor {
    let n = |x: f64| x.round().clamp(0.0, 255.0) as u8;
    Cor(n(c[0]), n(c[1]), n(c[2]))
}

fn multiplicar(a: Cor, b: Cor) -> Cor {
    let m = |p: u8, q: u8| (u16::from(p) * u16::from(q) / 255) as u8;
    Cor(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

fn misturar_cor(a: Cor, b: Cor, k: f64) -> Cor {
    let m = |p: u8, q: u8| f64::from(p) + (f64::from(q) - f64::from(p)) * k;
    cor_de_f64([m(a.0, b.0), m(a.1, b.1), m(a.2, b.2)])
}

/// Cresce `b` para cada lado.
fn crescer(r: RetF, b: f32) -> RetF {
    RetF {
        x: r.x - b,
        y: r.y - b,
        w: r.w + 2.0 * b,
        h: r.h + 2.0 * b,
    }
}

/// O contorno de um objeto do mapa, com o giro, o espelho e a opacidade dele.
fn contorno_do_item(
    render: &mut RendererSdl,
    item: &ItemDesenho,
    c: &crate::contorno::Contorno,
    zoom: f32,
) -> Result<Option<ItemDesenho>, String> {
    let (imagem, recorte, destino, rotacao, flip_x, flip_y, alfa) = match *item {
        ItemDesenho::Cor(_, r) => (None, None, r, 0.0, false, false, 255),
        ItemDesenho::CorAlfa(_, a, r) => (None, None, r, 0.0, false, false, a),
        ItemDesenho::SpriteAlfa {
            alfa,
            handle,
            recorte,
            destino,
            rotacao,
            flip_x,
            flip_y,
        }
        | ItemDesenho::SpriteCor {
            alfa,
            handle,
            recorte,
            destino,
            rotacao,
            flip_x,
            flip_y,
            ..
        } => (
            Some(handle),
            recorte,
            destino,
            rotacao,
            flip_x,
            flip_y,
            alfa,
        ),
        ItemDesenho::Sprite {
            handle,
            recorte,
            destino,
            rotacao,
            flip_x,
            flip_y,
        } => (Some(handle), recorte, destino, rotacao, flip_x, flip_y, 255),
        ItemDesenho::Escurecer(..) | ItemDesenho::Somar { .. } => return Ok(None),
    };
    let pedido = crate::render::PedidoContorno {
        imagem,
        recorte,
        fatias: None,
        w: destino.w,
        h: destino.h,
        grossura: c.grossura as f32 * zoom,
        lado: c.lado,
    };
    Ok(render
        .contorno(pedido)?
        .map(|(handle, b)| ItemDesenho::SpriteCor {
            cor: cor_de_f64(c.cor),
            alfa,
            handle,
            recorte: None,
            destino: crescer(destino, b),
            rotacao,
            flip_x,
            flip_y,
            capa: None,
        }))
}

/// O halo de `Brilho` do objeto já desenhado e a luz que ele dá.
fn halo_do_item(
    render: &mut RendererSdl,
    item: &ItemDesenho,
    b: &crate::brilho::Brilho,
    forca: f64,
    zoom: f32,
) -> Result<Option<(ItemDesenho, crate::luz::Foco)>, String> {
    let Some(ItemDesenho::SpriteCor {
        cor,
        alfa,
        handle,
        destino,
        rotacao,
        flip_x,
        flip_y,
        ..
    }) = contorno_do_item(render, item, &b.traco(), zoom)?
    else {
        return Ok(None);
    };
    let forca = forca * f64::from(alfa) / 255.0;
    // A luz é meio branca: o próprio desenho aparece com as cores dele.
    let foco = crate::luz::Foco {
        x: destino.x + destino.w / 2.0,
        y: destino.y + destino.h / 2.0,
        raio: destino.w.max(destino.h) * 0.8,
        cor: b.cor.map(|c| ((c + 255.0) / 2.0) as f32),
        forca: (forca * 1.2) as f32,
        cone: None,
    };
    let halo = ItemDesenho::Somar {
        cor,
        alfa: (forca * 255.0).round().clamp(0.0, 255.0) as u8,
        handle,
        destino,
        rotacao,
        flip_x,
        flip_y,
    };
    Ok(Some((halo, foco)))
}

/// Largura e altura do desenho do objeto, sem mudanças de aparência.
fn natural(v: &pacote::Visual, s: Option<&SpritePronto>) -> (f32, f32) {
    match s {
        Some(s) => (s.largura * s.escala, s.altura * s.escala),
        None => (v.w as f32, v.h as f32),
    }
}

/// Antes de mudar a largura ou a altura aos poucos: diz às transições de que tamanho o objeto parte.
fn medir_para(
    trans: &mut crate::transicoes::Transicoes,
    id: Option<u64>,
    p: &crate::transicoes::Pedido,
    ids: &[u64],
    visuais: &[pacote::Visual],
    sprites: &[Option<SpritePronto>],
) {
    use crate::transicoes::{Caminho, Campo};
    if !matches!(p.caminho, Caminho::Visual(Campo::Largura | Campo::Altura)) {
        return;
    }
    if let Some((id, i)) = id.and_then(|id| Some((id, ids.iter().position(|x| *x == id)?))) {
        let (w, h) = natural(&visuais[i], sprites[i].as_ref());
        trans.definir_natural(id, w, h);
    }
}

/// Cor que multiplica um sprite e, no modo `cobrir`, a silhueta por cima (`None` = sem silhueta).
fn pintura(
    cor: Cor,
    alfa: u8,
    ap: Option<&crate::transicoes::Aparencia>,
    capa: Option<&SpriteHandle>,
    t: f64,
) -> (Cor, Option<(SpriteHandle, Cor, u8)>) {
    let Some((ap, propria)) = ap.and_then(|a| Some((a, cor_de_f64(a.cor_agora(t)?)))) else {
        return (cor, None);
    };
    if !ap.cobrir {
        return (multiplicar(cor, propria), None);
    }
    let capa = capa.map(|h| (*h, propria, (f64::from(alfa) * ap.forca).round() as u8));
    (cor, capa)
}

/// Junta a tinta/pisca de `tingir`/`piscar` com a aparência de `interpolar` (cor multiplica, opacidade multiplica).
fn combinar_aparencia(
    t: Option<(crate::render::Cor, u8)>,
    ap: Option<&crate::transicoes::Aparencia>,
) -> Option<(crate::render::Cor, u8)> {
    let Some(ap) = ap else { return t };
    let (c, a) = t.unwrap_or((crate::render::Cor(255, 255, 255), 255));
    let m = |x: u8, k: f64| (f64::from(x) * k / 255.0).round().clamp(0.0, 255.0) as u8;
    Some((
        crate::render::Cor(m(c.0, ap.cor[0]), m(c.1, ap.cor[1]), m(c.2, ap.cor[2])),
        (f64::from(a) * ap.alfa).round().clamp(0.0, 255.0) as u8,
    ))
}

/// Um nome de tecla errado num `quando("tecla", ...)` nunca dispararia: melhor avisar já na carga.
fn conferir_teclas(scripts: &crate::scripts::Scripts) -> Result<(), String> {
    for (arquivo, t) in scripts.teclas() {
        if Keycode::from_name(&t).is_none() {
            return Err(format!(
                "script {arquivo}: quando(\"tecla\", \"{t}\"): não existe essa tecla"
            ));
        }
    }
    Ok(())
}

/// Botão de toque da interface (`entrada`) com o mesmo nome de uma ação de `estado.acoes` (ex.: ATACAR e a tecla J):
/// vale qualquer um dos dois. Sem isto a ação (solta) apagava o toque logo depois de ele valer.
fn juntar_toques_ui(vars: &mut HashMap<String, bool>, apertados: Vec<String>, livre: bool) {
    for nome in apertados {
        *vars.entry(nome).or_insert(false) |= livre;
    }
}

#[cfg(test)]
mod testes_controle {
    use super::*;
    use crate::acoes::Botao;
    use crate::input::Direcao;

    #[test]
    fn analogico_tem_zona_morta_e_chega_a_um() {
        assert_eq!(sem_zona_morta(0), 0.0);
        assert_eq!(sem_zona_morta(7000), 0.0);
        assert!(sem_zona_morta(16000) > 0.0 && sem_zona_morta(16000) < 0.5);
        assert!((sem_zona_morta(32767) - 1.0).abs() < 1e-6);
        assert!((sem_zona_morta(-32768) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn botoes_do_sdl_viram_botoes_nossos() {
        use sdl2::controller::Button as B;
        assert_eq!(botao_do_sdl(B::A), Some(Botao::A));
        assert_eq!(botao_do_sdl(B::DPadLeft), Some(Botao::Esq));
        assert_eq!(botao_do_sdl(B::Back), Some(Botao::Voltar));
        assert_eq!(botao_do_sdl(B::Guide), None);
    }

    #[test]
    fn direcional_e_a_movem_so_se_o_jogo_nao_trocou_o_controle() {
        let mut entrada = crate::input::Entrada::default();
        let (mut menu, mut efeitos, mut pad) = (None, Vec::new(), HashSet::new());
        let padrao = crate::acoes::Config::default();
        reagir_pad(
            Botao::Dir,
            true,
            &padrao,
            &mut entrada,
            &mut menu,
            &mut efeitos,
            &mut pad,
        );
        assert_eq!(entrada.eixos().0, 1.0);
        reagir_pad(
            Botao::A,
            true,
            &padrao,
            &mut entrada,
            &mut menu,
            &mut efeitos,
            &mut pad,
        );
        assert!(entrada.acao());
        reagir_pad(
            Botao::Dir,
            false,
            &padrao,
            &mut entrada,
            &mut menu,
            &mut efeitos,
            &mut pad,
        );
        assert_eq!(entrada.eixos().0, 0.0);

        // O jogo declarou `direita` e `acao`: o controle não liga mais esses dois sozinho.
        let mut cfg = crate::acoes::Config::default();
        cfg.embutidas[1] = Some(crate::acoes::Acao::default());
        cfg.embutidas[4] = Some(crate::acoes::Acao::default());
        let mut entrada = crate::input::Entrada::default();
        reagir_pad(
            Botao::Dir,
            true,
            &cfg,
            &mut entrada,
            &mut menu,
            &mut efeitos,
            &mut pad,
        );
        reagir_pad(
            Botao::A,
            true,
            &cfg,
            &mut entrada,
            &mut menu,
            &mut efeitos,
            &mut pad,
        );
        assert_eq!(entrada.eixos().0, 0.0);
        assert!(!entrada.acao());
        assert!(pad.contains(&Botao::Dir) && pad.contains(&Botao::A));
        let _ = Direcao::Cima;
    }

    #[test]
    fn toque_de_botao_nao_e_apagado_por_acao_de_mesmo_nome() {
        // `estado.acoes` "atacar" (tecla J solta) e botão de toque "atacar" apertado: vale o toque.
        let mut v: HashMap<String, bool> = HashMap::from([("atacar".to_string(), false)]);
        juntar_toques_ui(
            &mut v,
            vec!["atacar".to_string(), "livre".to_string()],
            true,
        );
        assert!(v["atacar"]);
        assert!(v["livre"]);
        // Tecla apertada e toque solto: continua valendo a tecla.
        let mut v: HashMap<String, bool> = HashMap::from([("atacar".to_string(), true)]);
        juntar_toques_ui(&mut v, vec![], true);
        assert!(v["atacar"]);
        // Menu aberto (não livre): o toque não vale.
        let mut v: HashMap<String, bool> = HashMap::new();
        juntar_toques_ui(&mut v, vec!["atacar".to_string()], false);
        assert!(!v["atacar"]);
    }
}
