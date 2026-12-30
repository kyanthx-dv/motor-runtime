//! O jogo aberto por dentro da app da Veyra (`--app`).
//!
//! Um jogo publicado é de outra pessoa, por isso aqui o player não confia em nada do que ele diz:
//! - `--id-jogo` manda no lugar do `id_jogo` da cena, para um jogo nunca ler nem estragar o save de outro;
//! - o arquivo tem limites de tamanho, de imagens e de som (`conferir_limites`), medidos antes de abrir;
//! - dois botões pequenos, compartilhar e sair, ficam por cima de tudo. São desenhados e clicados fora da interface do
//!   jogo: nenhum script, regra ou menu os alcança;
//! - se um quadro travar, o `Vigia` fecha o jogo sozinho.
//!
//! O canto dos botões é o direito, ou o esquerdo se o jogo já tiver lá alguma coisa clicável. `estado.app.botoes`
//! (`"direita"` ou `"esquerda"`) escolhe à mão.
use crate::empacotar;
use crate::render::RetF;
use crate::texto_ttf::Fonte;
use crate::ui::{self, Contexto, Elemento, Interacao, Montagem, Ponteiro};
use runtime_core::Cena;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Arquivo de um jogo publicado (o servidor recusa acima de 20 MB).
pub const MAX_ARQUIVO: usize = 20 * 1024 * 1024;
/// Todas as imagens abertas: 4 bytes por ponto na memória do aparelho.
pub const MAX_PONTOS: u64 = 96 * 1024 * 1024;
/// Todos os sons de uma cena, já abertos.
pub const MAX_SEGUNDOS_DE_SOM: u64 = 40 * 60;
/// Imagem que já pesa num celular fraco: só avisa.
const LADO_PESADO: u32 = 2048;
const TRAVADO: Duration = Duration::from_secs(20);

const LETRA: &str = "motor/app-texto.ttf";
const TITULO: &str = "motor/app-titulo.ttf";
/// Botão: 44 de toque, 32 de desenho.
const BOTAO: f32 = 44.0;
const MARGEM: f32 = 6.0;

static ABERTO: AtomicBool = AtomicBool::new(false);

/// Este processo está a correr um jogo da app (vale para os limites que só existem lá).
pub fn ligado() -> bool {
    ABERTO.load(Ordering::Relaxed)
}

pub fn ligar() {
    ABERTO.store(true, Ordering::Relaxed);
}

#[derive(Debug, Clone, Default)]
pub struct Dados {
    /// Nome do jogo, no painel de sair.
    pub nome: String,
    /// O que o botão de compartilhar copia (no celular quem compartilha é a app).
    pub convite: String,
}

fn png_da_lista(arquivos: &BTreeMap<String, Vec<u8>>) -> impl Iterator<Item = (&str, u32, u32)> {
    arquivos.iter().filter_map(|(n, b)| {
        let i = runtime_core::sprite::inspecionar_png_bytes(b).ok()?;
        Some((n.as_str(), i.largura, i.altura))
    })
}

/// Recusa um pacote feito para esgotar o aparelho.
pub fn conferir_limites(
    tamanho: usize,
    arquivos: &BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    if tamanho > MAX_ARQUIVO {
        return Err(format!(
            "o jogo tem {:.1} MB e o máximo é {} MB",
            tamanho as f64 / 1048576.0,
            MAX_ARQUIVO / 1048576
        ));
    }
    let pontos: u64 = png_da_lista(arquivos)
        .map(|(_, w, h)| u64::from(w) * u64::from(h))
        .sum();
    if pontos > MAX_PONTOS {
        return Err(format!(
            "as imagens juntas ocupam {} MB de memória e o máximo é {} MB",
            pontos * 4 / 1048576,
            MAX_PONTOS * 4 / 1048576
        ));
    }
    Ok(())
}

/// Os dois botões de cada canto, na tela lógica de `area`: compartilhar e sair.
fn botoes(area: (f32, f32), direita: bool) -> [RetF; 2] {
    let x = if direita {
        area.0 - MARGEM - 2.0 * BOTAO
    } else {
        MARGEM
    };
    // O X fica sempre na ponta de fora.
    let (a, b) = if direita {
        (x, x + BOTAO)
    } else {
        (x + BOTAO, x)
    };
    [a, b].map(|x| RetF {
        x,
        y: MARGEM,
        w: BOTAO,
        h: BOTAO,
    })
}

fn tocam(a: RetF, b: RetF) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// O canto dos botões nesta cena, e se mesmo assim tapam alguma coisa clicável do jogo.
pub fn canto(
    cena: &Cena,
    fontes: &HashMap<String, Arc<Fonte>>,
    area: (f32, f32),
) -> Result<(bool, bool), String> {
    let mut clicaveis: Vec<RetF> = Vec::new();
    let conjunto = crate::interfaces::ler(&cena.estado)?;
    let ctx = Contexto {
        estado: &cena.estado,
        fontes,
    };
    let inter = Interacao {
        celular: true,
        ..Default::default()
    };
    for l in [&conjunto.fixa, &conjunto.topo] {
        let m = ui::montar(l, &ctx, area, &inter, &HashMap::new(), &HashMap::new());
        clicaveis.extend(m.alvos.iter().map(|a| a.area));
    }
    if let Some(b) = crate::menu::ler_na_tela(&cena.estado, area)?
        .as_ref()
        .and_then(|m| m.botao_pausa.as_ref())
    {
        let r = b.raio * area.0.min(area.1);
        clicaveis.push(RetF {
            x: b.x * area.0 - r,
            y: b.y * area.1 - r,
            w: 2.0 * r,
            h: 2.0 * r,
        });
    }
    let tapa = |direita| {
        botoes(area, direita)
            .iter()
            .any(|b| clicaveis.iter().any(|c| tocam(*b, *c)))
    };
    let direita = match cena.estado["app"]["botoes"].as_str() {
        Some("direita") => true,
        Some("esquerda") => false,
        _ => !tapa(true) || tapa(false),
    };
    Ok((direita, tapa(direita)))
}

/// O que o jogo pediu ao player neste evento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pedido {
    /// O evento é do jogo.
    Nada,
    /// O evento ficou aqui.
    Meu,
    /// O painel acabou de abrir: o jogo larga tudo o que estava apertado.
    Abriu,
    Fechou,
    Compartilhar,
    Sair,
}

/// Os textos do painel, na língua da pessoa.
fn textos(lingua: &str) -> [&'static str; 5] {
    match lingua {
        "en" => [
            "Leave the game?",
            "Anything the game hasn't saved is lost.",
            "Cancel",
            "Leave game",
            "Invite copied",
        ],
        "es" => [
            "¿Salir del juego?",
            "Se pierde lo que el juego no guardó.",
            "Cancelar",
            "Salir del juego",
            "Invitación copiada",
        ],
        _ => [
            "Sair do jogo?",
            "O que o jogo ainda não salvou se perde.",
            "Cancelar",
            "Sair do jogo",
            "Convite copiado",
        ],
    }
}

pub struct NaApp {
    estado: Value,
    elementos: Vec<Elemento>,
    pub fontes: HashMap<String, Arc<Fonte>>,
    ponteiro: Ponteiro,
    dedo: Option<i64>,
    aberto: bool,
    /// Segundos que faltam ao aviso "Convite copiado".
    aviso: f32,
}

impl NaApp {
    pub fn novo(d: &Dados, direita: bool) -> Result<NaApp, String> {
        let mut fontes = HashMap::new();
        for f in [LETRA, TITULO] {
            let b = crate::recursos::embutido(f).ok_or("fonte da app em falta")?;
            fontes.insert(f.to_string(), Arc::new(Fonte::de_bytes(b)?));
        }
        let [pergunta, perde, cancelar, sair, copiado] = textos(&crate::linguas::pedida());
        let ancora = if direita { "topo_dir" } else { "topo_esq" };
        let lado = if direita { -1.0 } else { 1.0 };
        let fechado = json!([{"variavel": "aberto", "op": "==", "valor": false}]);
        let aberto = json!([{"variavel": "aberto", "op": "==", "valor": true}]);
        let icone = |id: &str, n: f32, arquivo: &str| {
            json!({"id": id, "tipo": "painel", "ancora": ancora, "x": lado * (MARGEM + n * BOTAO), "y": MARGEM,
                "w": BOTAO, "h": BOTAO, "se": fechado, "clicavel": true, "estilo": {"cor": [0, 0, 0], "alfa": 0},
                "filhos": [{"tipo": "painel", "ancora": "centro", "w": 32, "h": 32,
                    "estilo": {"cor": [11, 18, 32], "alfa": 0.4, "raio": 16},
                    "filhos": [{"tipo": "imagem", "arquivo": arquivo, "ancora": "centro", "w": 17, "h": 17}]}]})
        };
        let botao = |id: &str, x: i32, t: &str, cor: Value, hover: Value, letra: Value| {
            json!({"id": id, "tipo": "painel", "ancora": "base_esq", "x": x, "y": -20, "w": 148, "h": 46,
                "clicavel": true, "estilo": {"cor": cor, "raio": 12}, "hover": {"cor": hover},
                "filhos": [{"tipo": "texto", "texto": t, "ancora": "centro", "fonte": LETRA, "tamanho": 16, "cor": letra}]})
        };
        let estado = json!({
            "vars": {"aberto": false, "aviso": false, "nome": d.nome.trim()},
            "interface": [
                icone("sair", 0.0, "motor/app-sair.png"),
                icone("compartilhar", 1.0, "motor/app-compartilhar.png"),
                {"tipo": "painel", "ancora": "topo", "y": 12, "w": 190, "h": 36, "estilo": {"cor": [18, 28, 48], "raio": 12},
                 "se": [{"variavel": "aviso", "op": "==", "valor": true}, {"variavel": "aberto", "op": "==", "valor": false}],
                 "filhos": [{"tipo": "texto", "texto": copiado, "ancora": "centro", "fonte": LETRA, "tamanho": 15}]},
                {"id": "painel", "tipo": "painel", "ancora": "centro", "w": 348, "h": 196, "se": aberto, "clicavel": true,
                 "estilo": {"cor": [18, 28, 48], "raio": 22},
                 "filhos": [
                    {"tipo": "texto", "texto": pergunta, "x": 20, "y": 18, "fonte": TITULO, "tamanho": 24},
                    {"tipo": "texto", "texto": "{nome}", "x": 20, "y": 51, "w": 308, "modo": "uma", "fonte": LETRA,
                     "tamanho": 15, "cor": [163, 176, 198]},
                    {"tipo": "texto", "texto": perde, "x": 20, "y": 84, "w": 308,
                     "modo": "uma", "fonte": LETRA, "tamanho": 15, "cor": [163, 176, 198]},
                    botao("cancelar", 20, cancelar, json!([28, 41, 67]), json!([38, 54, 86]), json!([241, 244, 249])),
                    botao("confirmar", 180, sair, json!([107, 232, 187]), json!([140, 240, 205]), json!([11, 42, 31]))
                 ]}
            ]
        });
        let elementos = ui::ler_fixa(&estado, &mut HashSet::new(), &mut 0)?;
        Ok(NaApp {
            estado,
            elementos,
            fontes,
            ponteiro: Ponteiro::default(),
            dedo: None,
            aberto: false,
            aviso: 0.0,
        })
    }

    pub fn elementos(&self) -> &[Elemento] {
        &self.elementos
    }

    /// Com o painel aberto o jogo continua a correr, mas não recebe toques nem teclas.
    pub fn aberto(&self) -> bool {
        self.aberto
    }

    fn por(&mut self, aberto: bool) -> Pedido {
        self.aberto = aberto;
        self.estado["vars"]["aberto"] = json!(aberto);
        // As áreas são as do quadro anterior: até o próximo desenho, nada é clicável.
        self.ponteiro = Ponteiro::default();
        self.dedo = None;
        if aberto {
            Pedido::Abriu
        } else {
            Pedido::Fechou
        }
    }

    /// Botão Voltar do celular ou Esc: abre o painel, ou fecha-o.
    pub fn voltar(&mut self) -> Pedido {
        self.por(!self.aberto)
    }

    /// O convite foi copiado: diz isso por uns segundos.
    pub fn avisar(&mut self) {
        self.aviso = 2.5;
        self.estado["vars"]["aviso"] = json!(true);
    }

    pub fn passo(&mut self, dt: f32) {
        if self.aviso > 0.0 {
            self.aviso -= dt;
            self.estado["vars"]["aviso"] = json!(self.aviso > 0.0);
        }
    }

    pub fn mover(&mut self, p: (f32, f32)) -> Pedido {
        self.ponteiro.mover(p);
        self.meu(self.dedo.is_some())
    }

    /// `dedo`: quem toca (o mouse é -1). Um segundo dedo, com o primeiro nos botões, é do jogo.
    pub fn apertar(&mut self, dedo: i64, p: (f32, f32)) -> Pedido {
        if self.dedo.is_some() {
            return self.meu(false);
        }
        self.ponteiro.apertar(p);
        let sobre = self.ponteiro.sobre_algo();
        if sobre {
            self.dedo = Some(dedo);
        }
        self.meu(sobre)
    }

    pub fn soltar(&mut self, dedo: i64, p: (f32, f32)) -> Pedido {
        if self.dedo != Some(dedo) {
            return self.meu(false);
        }
        self.dedo = None;
        let ev = self.ponteiro.soltar(p);
        self.ponteiro.limpar_sobre();
        let clicado = ev.iter().find(|(_, t)| *t == "clicou").map(|(i, _)| i);
        match clicado.map(String::as_str) {
            Some("sair") => self.por(true),
            Some("cancelar") => self.por(false),
            Some("confirmar") => Pedido::Sair,
            Some("compartilhar") => Pedido::Compartilhar,
            _ => Pedido::Meu,
        }
    }

    fn meu(&self, sim: bool) -> Pedido {
        if sim || self.aberto {
            Pedido::Meu
        } else {
            Pedido::Nada
        }
    }

    /// O desenho deste quadro. Também guarda onde se pode clicar.
    pub fn montar(&mut self, area: (f32, f32)) -> Montagem {
        let ctx = Contexto {
            estado: &self.estado,
            fontes: &self.fontes,
        };
        let m = ui::montar(
            &self.elementos,
            &ctx,
            area,
            &self.ponteiro.inter,
            &HashMap::new(),
            &HashMap::new(),
        );
        self.ponteiro.alvos.clone_from(&m.alvos);
        m
    }
}

/// Mensagem que a `JogoActivity` da app recebe para abrir a janela de compartilhar do Android.
#[cfg(target_os = "android")]
const MENSAGEM_COMPARTILHAR: u32 = 0x8001;

/// No celular pede à app para compartilhar. `false` no computador, onde o convite vai para a área de transferência.
pub fn compartilhar() -> bool {
    #[cfg(target_os = "android")]
    {
        extern "C" {
            fn SDL_AndroidSendMessage(comando: u32, param: i32) -> i32;
        }
        // SAFETY: função do SDL (2.0.22 em diante), sem ponteiros.
        unsafe { SDL_AndroidSendMessage(MENSAGEM_COMPARTILHAR, 0) == 0 }
    }
    #[cfg(not(target_os = "android"))]
    false
}

/// A língua que a app passa (`--lingua`), se passar.
pub fn lingua_do_celular(args: &[String]) -> Option<String> {
    args.get(args.iter().position(|a| a == "--lingua")? + 1)
        .cloned()
}

/// O que a app passa ao abrir um jogo no celular: `--jogo ARQ --app NOME --id-jogo ID --pasta-save DIR`.
pub fn opcoes_do_celular(args: &[String]) -> Option<(String, Dados, String, String)> {
    let v = |n: &str| Some(args.get(args.iter().position(|a| a == n)? + 1)?.clone());
    let dados = Dados {
        nome: v("--app")?,
        convite: String::new(),
    };
    Some((v("--jogo")?, dados, v("--id-jogo")?, v("--pasta-save")?))
}

/// Fecha o jogo se um quadro nunca acabar. Só conta enquanto o player trabalha: com a app em segundo plano o SDL
/// segura o laço à espera de eventos, e isso não é travar.
pub struct Vigia {
    desde: Arc<AtomicU64>,
    inicio: Instant,
}

impl Vigia {
    pub fn novo(ao_travar: impl FnOnce() + Send + 'static) -> Vigia {
        Vigia::com_prazo(TRAVADO, ao_travar)
    }

    fn com_prazo(prazo: Duration, ao_travar: impl FnOnce() + Send + 'static) -> Vigia {
        let desde = Arc::new(AtomicU64::new(0));
        let inicio = Instant::now();
        let d = Arc::downgrade(&desde);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(prazo / 8);
                let Some(d) = d.upgrade() else { return };
                let t = d.load(Ordering::Relaxed);
                if t > 0 && inicio.elapsed().as_millis() as u64 > t + prazo.as_millis() as u64 {
                    break;
                }
            }
            ao_travar();
        });
        Vigia { desde, inicio }
    }

    pub fn trabalhar(&self) {
        let t = self.inicio.elapsed().as_millis() as u64;
        self.desde.store(t.max(1), Ordering::Relaxed);
    }

    pub fn descansar(&self) {
        self.desde.store(0, Ordering::Relaxed);
    }
}

/// Confere um jogo antes de publicar (ou antes de jogar): abre todas as cenas como o player faria, sem janela.
/// `{"ok": bool, "erro": texto, "orientacao": .., "cenas": n, "avisos": [..], "imagem_pesada": {..}, "tapa": bool}`
pub fn conferir(bytes: &[u8]) -> Value {
    match conferir_ou_erro(bytes) {
        Ok(v) => v,
        Err(e) => json!({"ok": false, "erro": e}),
    }
}

fn conferir_ou_erro(bytes: &[u8]) -> Result<Value, String> {
    crate::linguas::pedir("");
    let arquivos = empacotar::desempacotar(bytes)?;
    conferir_limites(bytes.len(), &arquivos)?;
    let mut pk = empacotar::abrir_bytes_cena(bytes, None)?;
    let mut avisos = std::mem::take(&mut pk.avisos);
    let tela = crate::tela::ler(&pk.cena.estado)?;
    let base = tela.orientacao.base();
    let area = (base.0 as f32, base.1 as f32);
    crate::scripts::Scripts::novo(&pk.scripts, &pk.cena)?;
    let fontes = pk.fontes.iter().cloned().collect();
    let (_, mut tapa) = canto(&pk.cena, &fontes, area)?;
    let nomes = crate::progresso::ler_cenas(&pk.cena.estado)?;
    for n in &nomes {
        let r = empacotar::abrir_bytes_cena(bytes, Some(n)).and_then(|pk| {
            crate::scripts::Scripts::novo(&pk.scripts, &pk.cena)?;
            let fontes = pk.fontes.iter().cloned().collect();
            Ok((canto(&pk.cena, &fontes, area)?.1, pk.avisos))
        });
        match r {
            Ok((t, a)) => {
                tapa |= t;
                avisos.extend(a.into_iter().map(|a| format!("cena {n}: {a}")));
            }
            Err(e) => avisos.push(format!("a cena {n} não abre: {e}")),
        }
    }
    // Cada tradução é aberta uma vez: o Dev sabe já se alguma não cabe.
    let linguas = match arquivos.get(&format!("assets/{}", crate::linguas::ARQUIVO)) {
        Some(b) => crate::linguas::do_jogo(b).unwrap_or_default(),
        None => Default::default(),
    };
    for l in linguas.iter().take(12) {
        crate::linguas::pedir(l);
        for c in std::iter::once(None).chain(nomes.iter().map(|n| Some(n.as_str()))) {
            if let Ok(pk) = empacotar::abrir_bytes_cena(bytes, c) {
                avisos.extend(pk.avisos.into_iter().filter(|a| a.starts_with("tradução")));
            }
        }
    }
    let pesada = png_da_lista(&arquivos)
        .max_by_key(|(_, w, h)| *w.max(h))
        .filter(|(_, w, h)| *w.max(h) > LADO_PESADO)
        .map(|(n, w, h)| json!({"arquivo": n.trim_start_matches("assets/"), "largura": w, "altura": h}));
    avisos.truncate(20);
    Ok(json!({
        "ok": true,
        "orientacao": if base.0 >= base.1 { "horizontal" } else { "vertical" },
        "cenas": nomes.len() + 1,
        "avisos": avisos,
        "linguas": linguas,
        "imagem_pesada": pesada,
        "tapa": tapa,
    }))
}

/// `conferir` para a app no celular (FFI). O texto devolvido é JSON e tem de voltar por `veyra_liberar`.
///
/// # Safety
/// `dados` aponta para `n` bytes legíveis durante a chamada.
#[no_mangle]
pub unsafe extern "C" fn veyra_conferir(dados: *const u8, n: usize) -> *mut std::ffi::c_char {
    let r = std::panic::catch_unwind(|| {
        if dados.is_null() || n > MAX_ARQUIVO + 1 {
            return json!({"ok": false, "erro": "o jogo passa do tamanho máximo"});
        }
        // SAFETY: garantido por quem chama.
        conferir(unsafe { std::slice::from_raw_parts(dados, n) })
    })
    .unwrap_or_else(|_| json!({"ok": false, "erro": "o jogo faz o motor falhar ao abrir"}));
    std::ffi::CString::new(r.to_string()).map_or(std::ptr::null_mut(), std::ffi::CString::into_raw)
}

/// # Safety
/// `p` veio de `veyra_conferir` e só é liberado uma vez.
#[no_mangle]
pub unsafe extern "C" fn veyra_liberar(p: *mut std::ffi::c_char) {
    if !p.is_null() {
        // SAFETY: garantido por quem chama.
        drop(unsafe { std::ffi::CString::from_raw(p) });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pacote(estado: Value, extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let cena = json!({"formato": 1, "estado": estado, "entidades": [
            {"id": 1, "nome": "q", "Transform": {"x": 100, "y": 100}, "Retangulo": {"w": 20, "h": 20, "cor": [1, 2, 3]}}]});
        let mut a = BTreeMap::from([("cena.json".to_string(), cena.to_string().into_bytes())]);
        a.extend(extra.iter().map(|(n, b)| (n.to_string(), b.clone())));
        empacotar::empacotar(&a).unwrap()
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = Vec::new();
        let mut e = png::Encoder::new(&mut b, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut e = e.write_header().unwrap();
        e.write_image_data(&vec![0; (w * h * 4) as usize]).unwrap();
        drop(e);
        b
    }

    fn clicar(a: &mut NaApp, p: (f32, f32)) -> Pedido {
        a.montar((800.0, 450.0));
        a.apertar(-1, p);
        a.soltar(-1, p)
    }

    #[test]
    fn os_botoes_abrem_fecham_e_saem() {
        let d = Dados {
            nome: "Guarda {nome} de um parque com um nome mesmo muito comprido".into(),
            convite: String::new(),
        };
        let mut a = NaApp::novo(&d, true).unwrap();
        assert_eq!(
            clicar(&mut a, (400.0, 200.0)),
            Pedido::Nada,
            "o meio é do jogo"
        );
        assert_eq!(clicar(&mut a, (727.0, 28.0)), Pedido::Compartilhar);
        assert_eq!(clicar(&mut a, (772.0, 28.0)), Pedido::Abriu);
        assert!(a.aberto());
        assert_eq!(
            clicar(&mut a, (5.0, 440.0)),
            Pedido::Meu,
            "nada chega ao jogo por baixo"
        );
        assert_eq!(clicar(&mut a, (320.0, 280.0)), Pedido::Fechou);
        assert!(!a.aberto());
        assert_eq!(a.voltar(), Pedido::Abriu);
        assert_eq!(clicar(&mut a, (480.0, 280.0)), Pedido::Sair);
        // Apertar num botão e soltar fora não conta.
        a.voltar();
        a.montar((800.0, 450.0));
        assert_eq!(a.apertar(3, (772.0, 28.0)), Pedido::Meu);
        assert_eq!(
            a.apertar(4, (100.0, 300.0)),
            Pedido::Nada,
            "o outro dedo joga"
        );
        assert_eq!(a.soltar(3, (400.0, 300.0)), Pedido::Meu);
        assert!(!a.aberto());
    }

    #[test]
    fn os_botoes_fogem_do_que_o_jogo_tem_no_canto() {
        let ver = |e: Value| {
            let c = crate::pacote::carregar_texto(
                &json!({"formato": 1, "estado": e, "entidades": []}).to_string(),
            )
            .unwrap()
            .cena;
            canto(&c, &HashMap::new(), (800.0, 450.0)).unwrap()
        };
        let b = |x: i32, a: &str| json!({"id": a, "tipo": "botao", "texto": "x", "ancora": a, "x": x, "y": 4, "w": 60, "h": 40});
        assert_eq!(ver(json!({})), (true, false));
        assert_eq!(
            ver(json!({"interface": [b(-4, "topo_dir")]})),
            (false, false)
        );
        assert_eq!(
            ver(json!({"interface": [b(-4, "topo_dir"), b(4, "topo_esq")]})),
            (true, true)
        );
        assert_eq!(ver(json!({"app": {"botoes": "esquerda"}})), (false, false));
    }

    #[test]
    fn um_pacote_feito_para_esgotar_o_aparelho_e_recusado() {
        let bom = conferir(&pacote(json!({}), &[("assets/a.png", png(8, 8))]));
        assert_eq!(bom["ok"], true, "{bom}");
        assert_eq!(bom["orientacao"], "horizontal");
        let pesada = conferir(&pacote(json!({}), &[("assets/a.png", png(2100, 4))]));
        assert_eq!(pesada["imagem_pesada"]["arquivo"], "a.png");
        let muitas: Vec<(String, Vec<u8>)> = (0..7)
            .map(|i| (format!("assets/{i}.png"), png(4096, 4096)))
            .collect();
        let muitas: Vec<(&str, Vec<u8>)> = muitas
            .iter()
            .map(|(n, b)| (n.as_str(), b.clone()))
            .collect();
        let r = conferir(&pacote(json!({}), &muitas));
        assert!(r["erro"].as_str().unwrap().contains("memória"), "{r}");
        let r = conferir(&pacote(
            json!({}),
            &[("assets/x.bin", vec![7; MAX_ARQUIVO])],
        ));
        assert!(r["erro"].as_str().unwrap().contains("MB"), "{r}");
        for lixo in [&b""[..], b"MOTORPK1", &[0xff; 4000]] {
            assert_eq!(conferir(lixo)["ok"], false);
        }
        let r = conferir(&pacote(
            json!({"scripts": ["a.luau"]}),
            &[("assets/a.luau", b"isto nao e lua".to_vec())],
        ));
        assert_eq!(r["ok"], false, "{r}");
    }

    #[test]
    fn as_opcoes_do_celular_so_valem_completas() {
        let a = |t: &str| t.split(' ').map(String::from).collect::<Vec<_>>();
        let (jogo, d, id, dir) = opcoes_do_celular(&a(
            "app --jogo /x/a.motor --app Gruta --id-jogo ab-1 --pasta-save /x/s",
        ))
        .unwrap();
        assert_eq!((jogo.as_str(), d.nome.as_str()), ("/x/a.motor", "Gruta"));
        assert_eq!((id.as_str(), dir.as_str()), ("ab-1", "/x/s"));
        assert!(opcoes_do_celular(&a("app --jogo /x/a.motor --app Gruta --id-jogo")).is_none());
    }

    #[test]
    fn o_vigia_so_fecha_o_que_travou() {
        let (t, r) = std::sync::mpsc::channel();
        let v = Vigia::com_prazo(Duration::from_millis(80), move || {
            let _ = t.send(());
        });
        v.descansar();
        assert!(
            r.recv_timeout(Duration::from_millis(250)).is_err(),
            "parado à espera não é travar"
        );
        v.trabalhar();
        assert!(r.recv_timeout(Duration::from_secs(5)).is_ok());
    }
}
