//! Pacote manual de jogo (etapa 1): uma pasta `jogo/` com `cena.json` (formato do contrato) e `assets/` (vazia por enquanto).
//! O JSON é lido, validado e convertido UMA vez, no arranque; o laço por quadro só usa a `Cena` já montada e a lista de
//! visuais. Sem SDL aqui: testável em qualquer lugar. Não é o exportador final.
//!
//! Visual de cada entidade com `Transform`: componente opcional `Retangulo { w, h, cor: [r, g, b] }` (inteiros;
//! padrão 6x6 cinza). Entidades sem `Transform` existem na cena mas não são desenhadas. A ordem das entidades no
//! JSON é a ordem de desenho (a primeira fica atrás).

use crate::render::Cor;
use runtime_core::{serializador, Cena, ModoGrade};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const ARQUIVO_CENA: &str = "cena.json";

pub type AssetBytes = Arc<Vec<u8>>;

#[derive(Debug, Default, Clone)]
pub struct AssetCache {
    pub png: BTreeMap<String, (runtime_core::sprite::PngInfo, AssetBytes)>,
}

impl AssetCache {
    /// A imagem do jogo ou, se não houver, a de dentro do player com esse nome (sempre à mão, sem declarar nada).
    pub fn obter(&self, caminho: &str) -> Option<&(runtime_core::sprite::PngInfo, AssetBytes)> {
        self.png
            .get(caminho)
            .or_else(|| crate::recursos::imagem(caminho))
    }
}
const LADO_PADRAO: u32 = 6;
const LADO_MAX: u32 = 10_000;
const COR_PADRAO: Cor = Cor(200, 200, 200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visual {
    pub w: u32,
    pub h: u32,
    pub cor: Cor,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpriteVisual {
    pub arquivo: String,
    pub origem_x: f32,
    pub origem_y: f32,
    pub flip_x: bool,
    pub flip_y: bool,
    /// `espelhar: "auto"`: vira para o lado em que anda. `olha_esquerda`: a arte original olha para a esquerda.
    pub espelhar_auto: bool,
    pub olha_esquerda: bool,
    pub escala: f32,
    pub rotacao: f64,
    /// Tamanho de um quadro (folha de sprites animada); `None` = a imagem inteira.
    pub quadro: Option<(u32, u32)>,
    /// `esmaecer`: opacidade mínima (0 a 1) quando o jogador passa por trás do objeto (copa de árvore, telhado).
    pub esmaecer: Option<f32>,
}

/// Retângulo de desenho `(x, y, w, h)` de uma entidade, em pixels lógicos: a posição do runtime é o CENTRO do
/// retângulo, então o canto superior esquerdo fica meia largura/altura para trás. É a única regra de conversão:
/// o player e o `--despejar` usam esta função, e o editor segue a mesma convenção.
pub fn retangulo(x: f64, y: f64, v: &Visual) -> (f32, f32, f32, f32) {
    (
        x as f32 - v.w as f32 / 2.0,
        y as f32 - v.h as f32 / 2.0,
        v.w as f32,
        v.h as f32,
    )
}

/// Roda `passos` passos fixos (1/60 s) do pacote em `pasta` SEM janela e devolve uma linha por entidade desenhável:
/// `ret x y w h r g b` (canto superior esquerdo, 2 casas). Serve para comparar, de forma determinística, o que o
/// player desenharia com o que o editor mostra.
pub fn despejar(pasta: &Path, passos: u32) -> Result<String, String> {
    let mut pk = carregar_pasta(pasta)?;
    let tela = crate::tela::orientacao(&pk.cena.estado).base();
    for _ in 0..passos {
        pk.cena.avancar(DT_PASSO, tela).map_err(|e| e.detalhe)?;
    }
    let mut s = String::new();
    for ((_, x, y), v) in pk.cena.posicoes().zip(pk.visuais.iter()) {
        let (rx, ry, w, h) = retangulo(x, y, v);
        s.push_str(&format!(
            "ret {rx:.2} {ry:.2} {w:.2} {h:.2} {} {} {}\n",
            v.cor.0, v.cor.1, v.cor.2
        ));
    }
    Ok(s)
}

/// Tela lógica da cena na horizontal (a mesma que a ABI usa). Na vertical: `tela::Orientacao::base`.
pub const TELA: (f64, f64) = (800.0, 450.0);
/// Passo fixo do jogo e a chamada que o laço faz por passo (um fio acima, para o acumulador do núcleo não ficar curto).
pub const DT_FIXO: f64 = 1.0 / 60.0;
pub const DT_PASSO: f64 = DT_FIXO + 1e-9;

/// Cena pronta para rodar. `visuais[i]` é o visual da i-ésima entidade que tem `Transform`, na mesma ordem de
/// `Cena::posicoes()`.
pub struct Pacote {
    pub cena: Cena,
    pub visuais: Vec<Visual>,
    pub sprites: Vec<Option<SpriteVisual>>,
    pub assets: AssetCache,
    /// `estado.sons` decodificados (nome do `emitir` → som), na ordem do JSON.
    pub sons: Vec<(String, Arc<crate::audio::Som>)>,
    /// Fontes TTF/OTF usadas pelo HUD (caminho em `assets/` → fonte).
    pub fontes: Vec<(String, Arc<crate::texto_ttf::Fonte>)>,
    /// Scripts Rhai usados pelas entidades (caminho em `assets/` → texto), sem repetição.
    pub scripts: Vec<(String, String)>,
    /// Imagens dos cursores de sprite (`estado.cursor`), já em RGBA8 (caminho em `assets/` → imagem).
    pub cursores: Vec<(String, crate::cursor::Imagem)>,
    /// O que faltava no jogo e foi remendado para ele abrir (ver `remendos`); vai para o registro de erros.
    pub avisos: Vec<String>,
}

/// Lê e valida o texto do `cena.json`. Todo erro é uma frase legível que cita o arquivo.
pub fn carregar_texto(texto: &str) -> Result<Pacote, String> {
    montar_cena(ler_json(texto)?, None)
}

fn ler_json(texto: &str) -> Result<Value, String> {
    serde_json::from_str(texto).map_err(|e| {
        format!(
            "{ARQUIVO_CENA}: JSON inválido na linha {}, coluna {} ({e})",
            e.line(),
            e.column()
        )
    })
}

/// Chamado antes dos preparos (`true`) e depois deles (`false`).
type Remendar<'a> = &'a mut dyn FnMut(&mut Value, bool) -> Vec<String>;

/// `remendar` conserta a cena em vez de a recusar; devolve os avisos.
fn montar_cena(mut json: Value, remendar: Option<Remendar>) -> Result<Pacote, String> {
    crate::aparencia::abrir_cores(&mut json);
    let mut remendar = remendar;
    let mut avisos = remendar
        .as_mut()
        .map(|f| f(&mut json, true))
        .unwrap_or_default();
    crate::componentes::preparar(&mut json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::dialogo::preparar(&mut json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::props::preparar(&mut json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::armas::preparar(&mut json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::falar::preparar(&mut json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::inventario::preparar(&mut json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::quests::preparar(&mut json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    preparar_modelos(&mut json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    garantir_velocity_do_jogador(&mut json);
    garantir_velocity_da_ia(&mut json);
    if let Some(f) = remendar {
        avisos.extend(f(&mut json, false));
    }
    let mut cena = Cena::nova();
    serializador::de_json(&mut cena, &json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    aplicar_tipo(&mut cena)?;
    aplicar_fisica_grade(&mut cena)?;
    crate::ia::validar(&cena).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    if crate::falar::Falar::existe(&cena) {
        let nomes = crate::dialogo::nomes(&cena.estado);
        if nomes.is_empty() {
            return Err(format!(
                "{ARQUIVO_CENA}: `Falar` precisa de `estado.dialogos`"
            ));
        }
        crate::falar::validar(&cena, &nomes).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    }
    crate::coletaveis::validar(&cena).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::padroes::ler(&cena.estado).map_err(|e| e.to_string())?;
    let catalogo_armas =
        crate::armas::ler(&cena.estado).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::armas::validar(&cena, &catalogo_armas).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::dados::ler(&cena.estado).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    crate::dados::sincronizar_tamanhos(&mut cena);
    let mut visuais = Vec::with_capacity(cena.len());
    let mut sprites = Vec::with_capacity(cena.len());
    for (id, _, _) in cena.posicoes() {
        let ent = cena
            .get(id)
            .ok_or_else(|| format!("{ARQUIVO_CENA}: entidade {id} sumiu durante o carregamento"))?;
        visuais.push(visual_da_entidade(id, ent)?);
        sprites.push(sprite_visual_de(id, ent)?);
    }
    Ok(Pacote {
        cena,
        visuais,
        sprites,
        assets: AssetCache::default(),
        sons: Vec::new(),
        fontes: Vec::new(),
        scripts: Vec::new(),
        cursores: Vec::new(),
        avisos,
    })
}

/// Os modelos passam pelos mesmos preparos dos objetos do mapa (valores padrão dos componentes).
fn preparar_modelos(json: &mut Value) -> Result<(), String> {
    let Some(estado) = json.get("estado") else {
        return Ok(());
    };
    crate::nascer::ler_modelos(estado)?;
    let Some(modelos) = estado.get("modelos").and_then(Value::as_object).cloned() else {
        return Ok(());
    };
    let mut base = estado.clone();
    if let Some(m) = base.as_object_mut() {
        m.remove("modelos");
    }
    for (nome, lista) in modelos {
        let mut um = serde_json::json!({"estado": base.clone(), "entidades": lista});
        crate::componentes::preparar(&mut um)
            .and_then(|()| crate::props::preparar(&mut um))
            .map_err(|e| format!("modelo \"{nome}\": {e}"))?;
        garantir_velocity_da_ia(&mut um);
        json["estado"]["modelos"][nome] = um["entidades"].take();
    }
    Ok(())
}

/// `estado.tipo`: "plataforma" ou "rpg". Define a gravidade padrão quando a cena não traz a sua
/// (plataforma cai, rpg não), sem mexer em quem já declarou `gravidade`.
/// Com `estado.tipo` (e sem `movimento_nativo: false`), o jogador do movimento nativo anda mudando a `Velocity`; sem
/// esse componente ele ficaria parado sem nenhum aviso. Então ele ganha `Velocity {0, 0}` se faltar.
fn garantir_velocity_do_jogador(json: &mut Value) {
    let nativo = json.get("estado").is_some_and(|e| {
        e.get("tipo").is_some() && e.get("movimento_nativo") != Some(&Value::Bool(false))
    });
    if !nativo {
        return;
    }
    let Some(lista) = json.get_mut("entidades").and_then(Value::as_array_mut) else {
        return;
    };
    for e in lista {
        let Some(o) = e.as_object_mut() else { continue };
        let eh_jogador = o.get("nome").and_then(Value::as_str) == Some("jogador")
            || o.get("Etiquetas")
                .and_then(Value::as_array)
                .is_some_and(|a| a.iter().any(|t| t.as_str() == Some("jogador")));
        if eh_jogador && !o.contains_key("Script") && !o.contains_key("Velocity") {
            o.insert("Velocity".into(), serde_json::json!({"vx": 0, "vy": 0}));
        }
    }
}

/// Quem tem `IA` anda mudando a `Velocity`; sem esse componente ficaria parado sem aviso, então ganha `{0, 0}`.
fn garantir_velocity_da_ia(json: &mut Value) {
    let Some(lista) = json.get_mut("entidades").and_then(Value::as_array_mut) else {
        return;
    };
    for e in lista {
        if let Some(o) = e.as_object_mut() {
            if o.contains_key("IA") && !o.contains_key("Velocity") {
                o.insert("Velocity".into(), serde_json::json!({"vx": 0, "vy": 0}));
            }
        }
    }
}

fn aplicar_tipo(cena: &mut Cena) -> Result<(), String> {
    let Some(t) = cena.estado.get("tipo") else {
        return Ok(());
    };
    let tipo = t.as_str().and_then(|n| match n {
        "plataforma" => Some(1400.0),
        "rpg" => Some(0.0),
        _ => None,
    });
    let Some(g) = tipo else {
        return Err(format!(
            "{ARQUIVO_CENA}: estado.tipo é \"plataforma\" ou \"rpg\" (veio {t})"
        ));
    };
    if cena.estado.get("gravidade").is_none() {
        if let Some(m) = cena.estado.as_object_mut() {
            m.insert("gravidade".into(), serde_json::json!({"x": 0, "y": g}));
        }
    }
    Ok(())
}

/// `estado.fisica_grade`: `"auto"` (padrão), `\"sempre\"` ou `\"nunca\"`. Só muda a velocidade (a grade espacial poda pares
/// de colisão e dá o mesmo resultado da varredura completa). Mapas cheios de props (floresta com centenas de troncos)
/// pedem `\"sempre\"`: o modo automático desiste da grade quando a cena é densa.
fn aplicar_fisica_grade(cena: &mut Cena) -> Result<(), String> {
    // O núcleo pára em 1600: pouco para balas, carros e quedas longas.
    cena.vel_max = 4000.0;
    cena.fisica_grade = match cena.estado.get("fisica_grade") {
        None => return Ok(()),
        Some(Value::String(s)) if s == "auto" => ModoGrade::Auto,
        Some(Value::String(s)) if s == "sempre" => ModoGrade::Sempre,
        Some(Value::String(s)) if s == "nunca" => ModoGrade::Nunca,
        Some(_) => {
            return Err("estado.fisica_grade deve ser \"auto\", \"sempre\" ou \"nunca\"".into())
        }
    };
    Ok(())
}

pub(crate) fn sprite_visual_de(
    id: u64,
    ent: &runtime_core::Entidade,
) -> Result<Option<SpriteVisual>, String> {
    let Some(comp) = ent.componente("Sprite") else {
        return Ok(None);
    };
    let Some(m) = comp.as_object() else {
        return Err(format!(
            "{ARQUIVO_CENA}: entidade {id}: Sprite não é um descritor v1"
        ));
    };
    let arquivo = m
        .get("arquivo")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{ARQUIVO_CENA}: entidade {id}: Sprite.arquivo ausente"))?;
    let origem = m.get("origem").and_then(Value::as_object);
    let numero = |obj: Option<&serde_json::Map<String, Value>>, chave: &str, padrao: f64| {
        obj.and_then(|o| o.get(chave))
            .and_then(Value::as_f64)
            .unwrap_or(padrao)
    };
    let ox = numero(origem, "x", 0.5);
    let oy = numero(origem, "y", 0.5);
    if !(0.0..=1.0).contains(&ox) || !(0.0..=1.0).contains(&oy) {
        return Err(format!(
            "{ARQUIVO_CENA}: entidade {id}: Sprite.origem fora de 0..1"
        ));
    }
    let quadro = match m.get("quadro") {
        None => None,
        Some(q) => {
            let o = q.as_object().ok_or_else(|| {
                format!("{ARQUIVO_CENA}: entidade {id}: Sprite.quadro precisa ser {{w, h}}")
            })?;
            let lado = |k: &str| -> Result<u32, String> {
                o.get(k)
                    .and_then(Value::as_u64)
                    .filter(|v| (1..=4096).contains(v))
                    .map(|v| v as u32)
                    .ok_or_else(|| {
                        format!(
                            "{ARQUIVO_CENA}: entidade {id}: Sprite.quadro.{k} precisa ser inteiro de 1 a 4096"
                        )
                    })
            };
            Some((lado("w")?, lado("h")?))
        }
    };
    let esmaecer = match m.get("esmaecer") {
        None | Some(Value::Bool(false)) => Ok(None),
        Some(Value::Bool(true)) => Ok(Some(crate::props::ALFA_PADRAO)),
        Some(Value::Number(n)) => n
            .as_f64()
            .filter(|a| (0.0..=1.0).contains(a))
            .map(|a| Some(a as f32))
            .ok_or_else(|| {
                format!("{ARQUIVO_CENA}: entidade {id}: Sprite.esmaecer vai de 0 a 1 (opacidade quando o jogador está atrás)")
            }),
        Some(_) => Err(format!(
            "{ARQUIVO_CENA}: entidade {id}: Sprite.esmaecer é true, false ou a opacidade (0 a 1)"
        )),
    };
    let espelhar_auto = match m.get("espelhar") {
        None => Ok(false),
        Some(Value::String(s)) if s == "auto" => Ok(true),
        Some(Value::String(s)) if s == "nao" => Ok(false),
        Some(_) => Err(format!(
            "{ARQUIVO_CENA}: entidade {id}: Sprite.espelhar deve ser \"auto\" ou \"nao\""
        )),
    };
    let olha_esquerda = match m.get("olha") {
        None => Ok(false),
        Some(Value::String(s)) if s == "direita" => Ok(false),
        Some(Value::String(s)) if s == "esquerda" => Ok(true),
        Some(_) => Err(format!(
            "{ARQUIVO_CENA}: entidade {id}: Sprite.olha deve ser \"direita\" ou \"esquerda\""
        )),
    };
    let transform_value = ent.componente("Transform");
    let transform = transform_value.as_ref().and_then(Value::as_object);
    let escala = numero(transform, "escala", 1.0);
    let rotacao = numero(transform, "rot", 0.0);
    if !escala.is_finite() || escala <= 0.0 || !rotacao.is_finite() {
        return Err(format!(
            "{ARQUIVO_CENA}: entidade {id}: Transform.escala ou rot inválida"
        ));
    }
    Ok(Some(SpriteVisual {
        arquivo: arquivo.to_string(),
        origem_x: ox as f32,
        origem_y: oy as f32,
        flip_x: m.get("flip_x").and_then(Value::as_bool).unwrap_or(false),
        flip_y: m.get("flip_y").and_then(Value::as_bool).unwrap_or(false),
        espelhar_auto: espelhar_auto?,
        olha_esquerda: olha_esquerda?,
        escala: escala as f32,
        rotacao,
        quadro,
        esmaecer: esmaecer?,
    }))
}

/// Lê `<pasta>/cena.json` do disco (computador).
pub fn carregar_pasta(pasta: &Path) -> Result<Pacote, String> {
    carregar_pasta_cena(pasta, None)
}

/// Caminho da cena dentro do pacote: `cena.json` (principal) ou `cenas/<nome>.json`.
pub fn caminho_da_cena(cena: Option<&str>) -> Result<String, String> {
    match cena {
        None => Ok(ARQUIVO_CENA.to_string()),
        Some(n) if crate::progresso::nome_valido(n, false) => Ok(format!("cenas/{n}.json")),
        Some(n) => Err(format!("nome de cena inválido: \"{n}\"")),
    }
}

/// Como `carregar_pasta`, mas de uma cena extra (`cenas/<nome>.json`) quando `cena` é dada.
pub fn carregar_pasta_cena(pasta: &Path, cena: Option<&str>) -> Result<Pacote, String> {
    ler_pasta(pasta, cena, false)
}

/// Como `carregar_pasta_cena`, mas o que falta é remendado (`remendos`): é o que o player usa.
pub fn abrir_pasta_cena(pasta: &Path, cena: Option<&str>) -> Result<Pacote, String> {
    ler_pasta(pasta, cena, true)
}

fn ler_pasta(pasta: &Path, cena: Option<&str>, remendar: bool) -> Result<Pacote, String> {
    let caminho = pasta.join(caminho_da_cena(cena)?);
    let texto = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("não foi possível ler {}: {e}", caminho.display()))?;
    let texto = match cena {
        None => texto,
        Some(_) => {
            let principal = std::fs::read_to_string(pasta.join(ARQUIVO_CENA)).unwrap_or_default();
            crate::tela::herdar_orientacao(texto, &principal)
        }
    };
    let ler = |rel: &str| {
        let real = resolver_exato(&pasta.join("assets"), rel)?;
        std::fs::read(&real).map_err(|e| format!("não foi possível ler asset {rel}: {e}"))
    };
    if remendar {
        abrir_texto_com_assets(&texto, ler)
    } else {
        carregar_texto_com_assets(&texto, ler)
    }
}

/// Fonte lisa que vem dentro do player: `"fonte": "motor/padrao.ttf"` vale em qualquer jogo, sem arquivo em `assets/`.
pub const FONTE_PADRAO: &str = "motor/padrao.ttf";

/// Carrega todos os Sprite v1 antes do primeiro quadro. A chave é o caminho JSON
/// exato; não há normalização que permita trocar maiúsculas ou atravessar assets/.
pub fn carregar_texto_com_assets<F>(texto: &str, mut ler: F) -> Result<Pacote, String>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    let ler = std::cell::RefCell::new(|caminho: &str| com_embutidos(&mut ler, caminho));
    let direto = |caminho: &str| (ler.borrow_mut())(caminho);
    let json = ler_json(texto)?;
    let (traduzida, aviso) = crate::linguas::preparar(&json, direto(crate::linguas::ARQUIVO).ok());
    let rankings = crate::rede::preparar(direto(crate::rede::ARQUIVO).ok());
    let mut pacote = completar(
        montar_cena(traduzida.unwrap_or(json), None)?,
        direto,
        direto,
    )?;
    pacote.avisos.extend(aviso.into_iter().chain(rankings));
    Ok(pacote)
}

/// Um arquivo do jogo com o mesmo caminho vence o de dentro do player (`motor/...`).
fn com_embutidos<F>(ler: &mut F, caminho: &str) -> Result<Vec<u8>, String>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    ler(caminho).or_else(|e| {
        crate::recursos::embutido(caminho)
            .map(<[u8]>::to_vec)
            .ok_or(e)
    })
}

/// Como `carregar_texto_com_assets`, mas arquivos e referências em falta não impedem o jogo de abrir (`remendos`).
pub fn abrir_texto_com_assets<F>(texto: &str, mut ler: F) -> Result<Pacote, String>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    let json = ler_json(texto)?;
    let (traduzida, aviso) = crate::linguas::preparar(&json, ler(crate::linguas::ARQUIVO).ok());
    let rankings = crate::rede::preparar(ler(crate::rede::ARQUIVO).ok());
    let mut leitor =
        crate::remendos::Leitor::novo(|caminho: &str| com_embutidos(&mut ler, caminho));
    let mut montar = |json: Value| {
        montar_cena(
            json,
            Some(&mut |json: &mut Value, antes: bool| {
                if antes {
                    return crate::remendos::antes(json);
                }
                leitor.sprites(json);
                crate::remendos::referencias(json)
            }),
        )
    };
    let mut avisos: Vec<String> = aviso.into_iter().chain(rankings).collect();
    let pacote = match traduzida {
        None => montar(json)?,
        // Um texto traduzido pode não caber onde o original cabia: aí vale o original, e o jogo abre na mesma.
        Some(t) => match montar(t).and_then(|p| textos_cabem(&p.cena.estado).map(|()| p)) {
            Ok(p) => p,
            Err(e) => {
                avisos.push(format!("tradução ({}): {e}", crate::linguas::atual()));
                crate::linguas::desistir();
                montar(json)?
            }
        },
    };
    let leitor = std::cell::RefCell::new(leitor);
    let mut pacote = completar(
        pacote,
        |caminho: &str| leitor.borrow_mut().ler(caminho),
        |caminho: &str| leitor.borrow_mut().procurar(caminho),
    )?;
    pacote.avisos.extend(leitor.into_inner().avisos());
    pacote.avisos.extend(avisos);
    Ok(pacote)
}

/// Os menus e a interface leem-se depois de o pacote abrir; com uma tradução, é preciso saber já se a aceitam.
fn textos_cabem(estado: &Value) -> Result<(), String> {
    let base = crate::tela::orientacao(estado).base();
    crate::menu::ler_na_tela(estado, (base.0 as f32, base.1 as f32))?;
    crate::interfaces::ler(estado).map(|_| ())
}

/// Lê os arquivos que a cena usa. `procurar` serve para os que podem não existir (nomes citados em scripts).
fn completar<F, G>(mut pacote: Pacote, mut ler: F, mut procurar: G) -> Result<Pacote, String>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
    G: FnMut(&str) -> Result<Vec<u8>, String>,
{
    pacote.assets = carregar_assets(&pacote.cena, |caminho| ler(caminho))?;
    let mut caminhos: Vec<String> = Vec::new();
    for id in pacote.cena.ids() {
        let Some(comp) = pacote.cena.get(id).and_then(|e| e.componente("Script")) else {
            continue;
        };
        let arq = comp
            .get("arquivo")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{ARQUIVO_CENA}: entidade {id}: Script.arquivo ausente"))?;
        runtime_core::sprite::validar_caminho(arq)
            .map_err(|e| format!("{ARQUIVO_CENA}: entidade {id}: Script.arquivo: {e}"))?;
        if !arq.ends_with(".rhai") && !arq.ends_with(".luau") {
            return Err(format!(
                "{ARQUIVO_CENA}: entidade {id}: Script.arquivo precisa terminar em .rhai ou .luau"
            ));
        }
        if !caminhos.iter().any(|c| c == arq) {
            caminhos.push(arq.to_string());
        }
    }
    for arq in crate::scripts::scripts_da_cena(&pacote.cena.estado)? {
        runtime_core::sprite::validar_caminho(&arq).map_err(|e| format!("estado.scripts: {e}"))?;
        if !arq.ends_with(".rhai") && !arq.ends_with(".luau") {
            return Err(format!(
                "estado.scripts: \"{arq}\" precisa terminar em .rhai ou .luau"
            ));
        }
        if !caminhos.contains(&arq) {
            caminhos.push(arq);
        }
    }
    for arq in
        crate::nascer::partes(&pacote.cena.estado).filter_map(|e| e["Script"]["arquivo"].as_str())
    {
        if !caminhos.iter().any(|c| c == arq) {
            caminhos.push(arq.to_string());
        }
    }
    let mut i = 0;
    while let Some(arq) = caminhos.get(i).cloned() {
        i += 1;
        let bytes = ler(&arq).map_err(|e| format!("script {arq}: {e}"))?;
        if bytes.len() > crate::scripts::MAX_BYTES_SCRIPT {
            return Err(format!(
                "script {arq}: passa de {} bytes",
                crate::scripts::MAX_BYTES_SCRIPT
            ));
        }
        let texto = String::from_utf8(bytes).map_err(|_| format!("script {arq}: não é UTF-8"))?;
        // Scripts que este dá a objetos criados por ele (`e:criar{script = "..."}`).
        for outro in crate::nascer::citados(&texto, ".luau") {
            if !caminhos.contains(&outro) && procurar(&outro).is_ok() {
                caminhos.push(outro);
            }
        }
        pacote.scripts.push((arq, texto));
    }
    imagens_que_nascem(&mut pacote, &mut ler, &mut procurar)?;
    if pacote
        .scripts
        .iter()
        .any(|(n, t)| n.ends_with(".luau") && crate::dialogo::script_fala(t))
    {
        crate::dialogo::preparar_para_scripts(&mut pacote.cena.estado)?;
    }
    let mut segundos = 0u64;
    for (nome, arquivo) in crate::audio::ler_sons(&pacote.cena.estado)? {
        let bytes = ler(&arquivo).map_err(|e| format!("estado.sons.{nome} ({arquivo}): {e}"))?;
        let som = crate::audio::decodificar(&bytes)
            .map_err(|e| format!("estado.sons.{nome} ({arquivo}): {e}"))?;
        segundos += som.amostras.len() as u64 / u64::from(som.taxa.max(1));
        if crate::na_app::ligado() && segundos > crate::na_app::MAX_SEGUNDOS_DE_SOM {
            return Err(format!(
                "os sons juntos passam de {} minutos",
                crate::na_app::MAX_SEGUNDOS_DE_SOM / 60
            ));
        }
        pacote.sons.push((nome, Arc::new(som)));
    }
    let mut vistas = std::collections::HashSet::new();
    for e in crate::hud_jogo::ler(&pacote.cena.estado)? {
        let Some(arq) = e.fonte else { continue };
        if !vistas.insert(arq.clone()) {
            continue;
        }
        let bytes = ler(&arq).map_err(|m| format!("hud \"{}\" ({arq}): {m}", e.id))?;
        let fonte = crate::texto_ttf::Fonte::de_bytes(&bytes)
            .map_err(|m| format!("hud \"{}\" ({arq}): {m}", e.id))?;
        pacote.fontes.push((arq, Arc::new(fonte)));
    }
    let mut do_mapa = crate::texto_mapa::fontes(&pacote.cena)?;
    // Um script pode escrever num objeto que ainda não tem texto.
    let escreve = |t: &str| {
        ["escrever(", "write(", "texto"]
            .iter()
            .any(|p| t.contains(p))
    };
    if !do_mapa.iter().any(|f| f == FONTE_PADRAO)
        && pacote
            .scripts
            .iter()
            .any(|(n, t)| n.ends_with(".luau") && escreve(t))
    {
        do_mapa.push(FONTE_PADRAO.to_string());
    }
    for arq in do_mapa {
        if !vistas.insert(arq.clone()) {
            continue;
        }
        let bytes = ler(&arq).map_err(|m| format!("Texto ({arq}): {m}"))?;
        let fonte =
            crate::texto_ttf::Fonte::de_bytes(&bytes).map_err(|m| format!("Texto ({arq}): {m}"))?;
        pacote.fontes.push((arq, Arc::new(fonte)));
    }
    // Fontes da interface (`estado.interface` e `estado.interfaces`).
    let conjunto = crate::interfaces::ler(&pacote.cena.estado)?;
    for arq in conjunto.listas().flat_map(crate::ui::fontes_usadas) {
        if !vistas.insert(arq.clone()) {
            continue;
        }
        let bytes = ler(&arq).map_err(|m| format!("interface ({arq}): {m}"))?;
        let fonte = crate::texto_ttf::Fonte::de_bytes(&bytes)
            .map_err(|m| format!("interface ({arq}): {m}"))?;
        pacote.fontes.push((arq, Arc::new(fonte)));
    }
    let base = crate::tela::orientacao(&pacote.cena.estado).base();
    // A fonte do estilo dos menus entra junto (e `estado.menus` é validado já na carga do pacote).
    if let Some(arq) =
        crate::menu::ler_na_tela(&pacote.cena.estado, (base.0 as f32, base.1 as f32))?
            .and_then(|m| m.estilo.fonte)
            .filter(|arq| vistas.insert(arq.clone()))
    {
        let bytes = ler(&arq).map_err(|m| format!("estado.menus.estilo ({arq}): {m}"))?;
        let fonte = crate::texto_ttf::Fonte::de_bytes(&bytes)
            .map_err(|m| format!("estado.menus.estilo ({arq}): {m}"))?;
        pacote.fontes.push((arq, Arc::new(fonte)));
    }
    // Cursores de sprite: lidos e conferidos já na carga (tamanho, ponto de clique).
    if let Some(c) = crate::cursor::ler(&pacote.cena.estado)? {
        for f in [&c.jogo, &c.menu, &c.botao].into_iter().flatten() {
            let crate::cursor::Forma::Sprite { arquivo, ponto } = f else {
                continue;
            };
            let bytes = ler(arquivo).map_err(|e| format!("estado.cursor ({arquivo}): {e}"))?;
            let img = crate::cursor::decodificar(&bytes, *ponto)
                .map_err(|e| format!("estado.cursor ({arquivo}): {e}"))?;
            if !pacote.cursores.iter().any(|(a, _)| a == arquivo) {
                pacote.cursores.push((arquivo.clone(), img));
            }
        }
    }
    Ok(pacote)
}

/// Lê `estado.sprites_extra`: lista (até 512) de caminhos de PNG dentro de `assets/`.
pub fn sprites_extra(estado: &Value) -> Result<Vec<String>, String> {
    let Some(v) = estado.get("sprites_extra") else {
        return Ok(Vec::new());
    };
    let lista = v
        .as_array()
        .filter(|l| l.len() <= 512)
        .ok_or("estado.sprites_extra precisa ser uma lista de até 512 imagens")?;
    let mut saida = Vec::new();
    for item in lista {
        let caminho = item
            .as_str()
            .ok_or("estado.sprites_extra: cada item é o caminho de uma imagem (texto)")?;
        runtime_core::sprite::validar_caminho(caminho)
            .map_err(|e| format!("estado.sprites_extra ({caminho}): {e}"))?;
        saida.push(caminho.to_string());
    }
    Ok(saida)
}

/// Caminhos de `estado.particulas.*.imagem` (só os válidos; o erro de contrato sai em `particulas::ler`).
pub fn imagens_particulas(estado: &Value) -> Vec<String> {
    let mut v: Vec<String> = estado
        .get("particulas")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|d| d.get("imagem").and_then(Value::as_str))
        .filter(|c| runtime_core::sprite::validar_caminho(c).is_ok())
        .map(str::to_string)
        .collect();
    v.sort();
    v.dedup();
    v
}

fn carregar_assets<F>(cena: &Cena, mut ler: F) -> Result<AssetCache, String>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    let mut cache = AssetCache::default();
    for id in cena.ids() {
        let Some(ent) = cena.get(id) else { continue };
        let Some(sprite) = ent.componente("Sprite") else {
            continue;
        };
        let Some(m) = sprite.as_object() else {
            return Err(format!(
                "cena.json: entidade {id}: Sprite não é um descritor v1"
            ));
        };
        let Some(caminho) = m.get("arquivo").and_then(Value::as_str) else {
            return Err(format!("cena.json: entidade {id}: Sprite.arquivo ausente"));
        };
        runtime_core::sprite::validar_caminho(caminho)
            .map_err(|e| format!("cena.json: entidade {id}: {e}"))?;
        if cache.png.contains_key(caminho) {
            continue;
        }
        let bytes =
            ler(caminho).map_err(|e| format!("cena.json: entidade {id} ({caminho}): {e}"))?;
        let info = runtime_core::sprite::inspecionar_png_bytes(&bytes)
            .map_err(|e| format!("cena.json: entidade {id} ({caminho}): {e}"))?;
        cache
            .png
            .insert(caminho.to_string(), (info, Arc::new(bytes)));
    }
    // `estado.sprites_extra`: imagens que um script pode pôr no lugar do desenho (`trocar_sprite`).
    for caminho in sprites_extra(&cena.estado)? {
        if cache.png.contains_key(&caminho) {
            continue;
        }
        let bytes = ler(&caminho).map_err(|e| format!("estado.sprites_extra ({caminho}): {e}"))?;
        let info = runtime_core::sprite::inspecionar_png_bytes(&bytes)
            .map_err(|e| format!("estado.sprites_extra ({caminho}): {e}"))?;
        cache.png.insert(caminho, (info, Arc::new(bytes)));
    }
    // Armas na mão (`estado.armas.<arma>.na_mao.imagem`).
    for caminho in crate::armas::ler(&cena.estado)?.imagens() {
        if cache.png.contains_key(&caminho) {
            continue;
        }
        let bytes = ler(&caminho).map_err(|e| format!("estado.armas ({caminho}): {e}"))?;
        let info = runtime_core::sprite::inspecionar_png_bytes(&bytes)
            .map_err(|e| format!("estado.armas ({caminho}): {e}"))?;
        cache.png.insert(caminho, (info, Arc::new(bytes)));
    }
    // Imagens das partículas (`estado.particulas.<emissor>.imagem`).
    for caminho in imagens_particulas(&cena.estado) {
        if cache.png.contains_key(&caminho) {
            continue;
        }
        let bytes = ler(&caminho).map_err(|e| format!("estado.particulas ({caminho}): {e}"))?;
        let info = runtime_core::sprite::inspecionar_png_bytes(&bytes)
            .map_err(|e| format!("estado.particulas ({caminho}): {e}"))?;
        cache.png.insert(caminho, (info, Arc::new(bytes)));
    }
    // Tilesets dos mapas (`Tiles.tileset.arquivo`).
    for m in &crate::tilemap::ler(cena)? {
        let Some(t) = &m.tileset else { continue };
        if !cache.png.contains_key(&t.arquivo) {
            let bytes =
                ler(&t.arquivo).map_err(|e| format!("Tiles: tileset {}: {e}", t.arquivo))?;
            let info = runtime_core::sprite::inspecionar_png_bytes(&bytes)
                .map_err(|e| format!("Tiles: tileset {}: {e}", t.arquivo))?;
            cache.png.insert(t.arquivo.clone(), (info, Arc::new(bytes)));
        }
        let info = &cache.png[&t.arquivo].0;
        crate::tilemap::conferir(m, info.largura, info.altura)?;
    }
    // Imagens de `Aparencia`.
    for caminho in crate::aparencia::imagens(&crate::aparencia::bases(cena)?) {
        if cache.png.contains_key(&caminho) {
            continue;
        }
        let bytes = ler(&caminho).map_err(|e| format!("Aparencia.imagem ({caminho}): {e}"))?;
        let info = runtime_core::sprite::inspecionar_png_bytes(&bytes)
            .map_err(|e| format!("Aparencia.imagem ({caminho}): {e}"))?;
        cache.png.insert(caminho, (info, Arc::new(bytes)));
    }
    // Imagens das camadas; erro de `estado.camadas` aparece depois, ao ler.
    for caminho in crate::camadas::imagens(&crate::camadas::ler(&cena.estado).unwrap_or_default()) {
        if cache.png.contains_key(&caminho) {
            continue;
        }
        let bytes = ler(&caminho).map_err(|e| format!("estado.camadas ({caminho}): {e}"))?;
        let info = runtime_core::sprite::inspecionar_png_bytes(&bytes)
            .map_err(|e| format!("estado.camadas ({caminho}): {e}"))?;
        cache.png.insert(caminho, (info, Arc::new(bytes)));
    }
    // Imagens da interface (`estilo.imagem`): carregadas junto; erro de `estado.interface` aparece depois, ao ler.
    if let Ok(conjunto) = crate::interfaces::ler(&cena.estado) {
        for caminho in conjunto.listas().flat_map(crate::ui::imagens_usadas) {
            if cache.png.contains_key(&caminho) {
                continue;
            }
            let bytes = ler(&caminho).map_err(|e| format!("interface: imagem {caminho}: {e}"))?;
            let info = runtime_core::sprite::inspecionar_png_bytes(&bytes)
                .map_err(|e| format!("interface: imagem {caminho}: {e}"))?;
            cache.png.insert(caminho, (info, Arc::new(bytes)));
        }
    }
    Ok(cache)
}

/// Imagens de objetos que ainda não existem: as dos modelos e as que os scripts citam pelo nome.
fn imagens_que_nascem<F, G>(
    pacote: &mut Pacote,
    ler: &mut F,
    procurar: &mut G,
) -> Result<(), String>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
    G: FnMut(&str) -> Result<Vec<u8>, String>,
{
    // (imagem, é obrigatória?)
    let mut lista: Vec<(String, bool)> = crate::nascer::partes(&pacote.cena.estado)
        .flat_map(|e| [&e["Sprite"]["arquivo"], &e["Aparencia"]["imagem"]])
        .filter_map(|v| v.as_str().map(|s| (s.to_string(), true)))
        .collect();
    for (_, texto) in &pacote.scripts {
        lista.extend(
            crate::nascer::citados(texto, ".png")
                .into_iter()
                .map(|a| (a, false)),
        );
        if texto.contains(":criar") {
            lista.extend(["circulo", "arredondado"].map(|f| (format!("motor/{f}.png"), true)));
        }
    }
    for (arq, obrigatoria) in lista {
        if pacote.assets.png.contains_key(&arq) {
            continue;
        }
        let lido = if obrigatoria {
            ler(&arq)
        } else {
            procurar(&arq)
        };
        let r = lido.and_then(|b| {
            let info =
                runtime_core::sprite::inspecionar_png_bytes(&b).map_err(|e| e.to_string())?;
            Ok((info, Arc::new(b)))
        });
        match r {
            Ok(x) => {
                pacote.assets.png.insert(arq, x);
            }
            Err(e) if obrigatoria => return Err(format!("modelo: imagem {arq}: {e}")),
            Err(_) => {}
        }
    }
    Ok(())
}

fn resolver_exato(raiz: &Path, caminho: &str) -> Result<PathBuf, String> {
    let mut atual = raiz.to_path_buf();
    for parte in caminho.split('/') {
        let mut encontrado = None;
        let entradas = std::fs::read_dir(&atual)
            .map_err(|e| format!("não foi possível acessar assets: {e}"))?;
        for entrada in entradas {
            let entrada = entrada.map_err(|e| e.to_string())?;
            if entrada.file_name().to_str() == Some(parte) {
                let tipo = entrada
                    .file_type()
                    .map_err(|e| format!("não foi possível ler asset: {e}"))?;
                if tipo.is_symlink() {
                    return Err(format!("asset passa por link simbólico: assets/{caminho}"));
                }
                encontrado = Some(entrada.path());
                break;
            }
        }
        atual = encontrado.ok_or_else(|| format!("asset não encontrado: assets/{caminho}"))?;
    }
    if !atual.is_file() {
        return Err("asset não é um arquivo regular".into());
    }
    Ok(atual)
}

/// Entidade com `Tiles` e sem `Retangulo` é só um mapa (desenhado por `tilemap`): o visual dela é vazio (0 x 0).
pub(crate) fn visual_da_entidade(id: u64, ent: &runtime_core::Entidade) -> Result<Visual, String> {
    let ret = ent.componente("Retangulo");
    // Mapa de tiles e texto solto não têm o quadrado padrão; `Texto.so` esconde até o que tem tamanho.
    let sem_caixa = ret.is_none()
        && ["Tiles", "Texto"]
            .iter()
            .any(|c| ent.componente(c).is_some());
    if sem_caixa || crate::texto_mapa::so_texto(ent) {
        return Ok(Visual {
            w: 0,
            h: 0,
            cor: COR_PADRAO,
        });
    }
    visual_de(id, ret)
}

fn visual_de(id: u64, comp: Option<Value>) -> Result<Visual, String> {
    let Some(comp) = comp else {
        return Ok(Visual {
            w: LADO_PADRAO,
            h: LADO_PADRAO,
            cor: COR_PADRAO,
        });
    };
    let erro = |d: &str| format!("{ARQUIVO_CENA}: entidade {id}: Retangulo {d}");
    let Value::Object(m) = &comp else {
        return Err(erro("precisa ser um objeto"));
    };
    let lado = |k: &str| -> Result<u32, String> {
        match m.get(k) {
            None => Ok(LADO_PADRAO),
            Some(v) => match v.as_f64() {
                Some(f) if (1.0..=LADO_MAX as f64).contains(&f) && f.fract() == 0.0 => Ok(f as u32),
                _ => Err(erro(&format!(
                    "{k} precisa ser um inteiro de 1 a {LADO_MAX}"
                ))),
            },
        }
    };
    let msg_cor = "cor precisa ser [r, g, b] com inteiros de 0 a 255";
    let cor = match m.get("cor") {
        None => COR_PADRAO,
        Some(Value::Array(a)) if a.len() == 3 => {
            let mut c = [0u8; 3];
            for (i, x) in a.iter().enumerate() {
                c[i] = match x.as_u64() {
                    Some(n) if n <= 255 => n as u8,
                    _ => return Err(erro(msg_cor)),
                };
            }
            Cor(c[0], c[1], c[2])
        }
        Some(_) => return Err(erro(msg_cor)),
    };
    Ok(Visual {
        w: lado("w")?,
        h: lado("h")?,
        cor,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::path::PathBuf;

    fn pasta_jogo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("jogo")
    }

    #[test]
    fn retangulo_e_centrado_na_posicao() {
        let v = Visual {
            w: 20,
            h: 10,
            cor: Cor(1, 2, 3),
        };
        assert_eq!(retangulo(100.0, 80.0, &v), (90.0, 75.0, 20.0, 10.0));
    }

    #[test]
    fn despejar_parado_e_em_movimento() {
        let d = std::env::temp_dir().join(format!("despejar_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cena = |extra: &str| {
            format!(
                r#"{{"formato":1,"estado":{{}},"entidades":[{{"id":1,"Transform":{{"x":100,"y":80}},"Retangulo":{{"w":20,"h":20,"cor":[1,2,3]}}{extra}}}]}}"#
            )
        };
        std::fs::write(d.join(ARQUIVO_CENA), cena("")).unwrap();
        assert_eq!(
            despejar(&d, 0).unwrap(),
            "ret 90.00 70.00 20.00 20.00 1 2 3\n"
        );
        assert_eq!(
            despejar(&d, 60).unwrap(),
            "ret 90.00 70.00 20.00 20.00 1 2 3\n"
        );
        std::fs::write(
            d.join(ARQUIVO_CENA),
            cena(r#","Velocity":{"vx":60,"vy":0}"#),
        )
        .unwrap();
        // 60 passos de 1/60 s a 60 px/s: o centro anda 60 px
        assert_eq!(
            despejar(&d, 60).unwrap(),
            "ret 150.00 70.00 20.00 20.00 1 2 3\n"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn comp(c: &Cena, nome: &str, campo: &str) -> f64 {
        c.find(nome)
            .and_then(|e| e.componente("Transform"))
            .and_then(|t| t.get(campo).and_then(Value::as_f64))
            .unwrap()
    }

    #[test]
    fn estrutura_do_pacote() {
        assert!(pasta_jogo().join("cena.json").is_file());
        assert!(pasta_jogo().join("assets").is_dir());
    }

    #[test]
    fn carrega_a_cena_manual_do_repositorio() {
        let p = carregar_pasta(&pasta_jogo()).unwrap();
        assert_eq!(p.cena.len(), 12);
        assert_eq!(p.visuais.len(), 12); // todas as 12 têm Transform
        assert!(p.assets.png.is_empty());
        assert_eq!(p.cena.find("heroi").map(|e| e.id), Some(11));
        assert_eq!(p.cena.find("espada").map(|e| e.id), Some(12));
        assert_eq!(
            p.visuais[10],
            Visual {
                w: 18,
                h: 18,
                cor: Cor(64, 196, 255)
            }
        );
    }

    #[test]
    fn a_cena_manual_roda_com_passo_fixo_e_a_espada_segue_o_heroi() {
        let mut p = carregar_pasta(&pasta_jogo()).unwrap();
        let (x0, y0) = (comp(&p.cena, "heroi", "x"), comp(&p.cena, "heroi", "y"));
        for _ in 0..60 {
            p.cena.avancar(1.0 / 60.0 + 1e-9, (800.0, 450.0)).unwrap();
        }
        let (x1, y1) = (comp(&p.cena, "heroi", "x"), comp(&p.cena, "heroi", "y"));
        assert!((x1 - x0 - 12.0).abs() < 0.5, "{x0} -> {x1}"); // vx = 12 px/s por 1 s
        assert_eq!(y1, y0);
        let esp = comp(&p.cena, "espada", "x");
        assert!((esp - (x1 + 18.0)).abs() < 0.5, "espada {esp}, heroi {x1}");
    }

    #[test]
    fn json_com_erro_de_sintaxe_diz_arquivo_linha_e_coluna() {
        let Err(e) = carregar_texto("{\n  \"formato\": 1,\n  \"entidades\": [,]\n}") else {
            panic!("devia falhar");
        };
        assert!(e.starts_with("cena.json: JSON inválido na linha 3"), "{e}");
    }

    #[test]
    fn erro_do_contrato_vem_com_codigo_estavel() {
        let Err(e) = carregar_texto("{\"formato\":1,\"entidades\":42}") else {
            panic!("devia falhar");
        };
        assert!(
            e.contains("cena.json") && e.contains("save_invalido"),
            "{e}"
        );
        let Err(e) = carregar_texto("{\"formato\":99,\"entidades\":[]}") else {
            panic!("devia falhar");
        };
        assert!(e.contains("formato_futuro"), "{e}");
    }

    #[test]
    fn retangulo_invalido_diz_qual_entidade_e_o_que_esta_errado() {
        let base = |r: &str| {
            format!("{{\"entidades\":[{{\"id\":7,\"nome\":\"a\",\"Transform\":{{\"x\":1,\"y\":2}},\"Retangulo\":{r}}}]}}")
        };
        for ruim in [
            "{\"cor\":[1,2]}",
            "{\"cor\":[1,2,300]}",
            "{\"cor\":\"vermelho\"}",
            "{\"w\":0}",
            "{\"h\":20000}",
            "{\"w\":3.5}",
            "5",
        ] {
            let Err(e) = carregar_texto(&base(ruim)) else {
                panic!("devia falhar: {ruim}");
            };
            assert!(
                e.contains("entidade 7") && e.contains("Retangulo"),
                "{ruim}: {e}"
            );
        }
        assert!(carregar_texto(&base("{\"w\":3,\"h\":4,\"cor\":[1,2,3]}")).is_ok());
    }

    #[test]
    fn entidade_sem_retangulo_ganha_o_visual_padrao_e_sem_transform_nao_e_desenhada() {
        let p = carregar_texto(
            "{\"entidades\":[{\"id\":1,\"nome\":\"a\",\"Transform\":{\"x\":1,\"y\":2}},{\"id\":2,\"nome\":\"b\"}]}",
        )
        .unwrap();
        assert_eq!(p.cena.len(), 2);
        assert_eq!(p.visuais.len(), 1);
        assert_eq!(p.visuais[0].w, 6);
    }

    #[test]
    fn sprite_carrega_uma_vez_e_respeita_maiusculas() {
        let d = std::env::temp_dir().join(format!("sprite_cache_{}", std::process::id()));
        std::fs::create_dir_all(d.join("assets/personagens")).unwrap();
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&2u32.to_be_bytes());
        png.extend_from_slice(&3u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&[0; 4]);
        std::fs::write(d.join("assets/personagens/Heroi.PNG"), png).unwrap();
        std::fs::write(
            d.join(ARQUIVO_CENA),
            r#"{"formato":1,"entidades":[
            {"id":1,"Transform":{"x":1,"y":2},"Sprite":{"arquivo":"personagens/Heroi.PNG"}},
            {"id":2,"Transform":{"x":3,"y":4},"Sprite":{"arquivo":"personagens/Heroi.PNG"}}
        ]}"#,
        )
        .unwrap();
        let p = carregar_pasta(&d).unwrap();
        assert_eq!(p.assets.png.len(), 1);
        assert_eq!(p.assets.png["personagens/Heroi.PNG"].0.largura, 2);
        let mut ruim = std::fs::read_to_string(d.join(ARQUIVO_CENA)).unwrap();
        ruim = ruim.replace("Heroi.PNG", "heroi.PNG");
        std::fs::write(d.join(ARQUIVO_CENA), ruim).unwrap();
        let e = match carregar_pasta(&d) {
            Ok(_) => panic!("o caminho com maiúsculas diferentes devia falhar"),
            Err(e) => e,
        };
        assert!(e.contains("asset não encontrado"), "{e}");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn sprite_visual_preserva_origem_flip_escala_e_cache() {
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&4u32.to_be_bytes());
        png.extend_from_slice(&6u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&[0; 4]);
        let texto = r#"{"formato":1,"entidades":[
            {"id":1,"Transform":{"x":10,"y":20,"escala":2,"rot":0.25},
             "Sprite":{"arquivo":"Heroi.PNG","origem":{"x":0,"y":1},"flip_x":true,"flip_y":false}},
            {"id":2,"Transform":{"x":30,"y":40},"Sprite":{"arquivo":"Heroi.PNG"}}
        ]}"#;
        let mut leituras = 0;
        let p = carregar_texto_com_assets(texto, |rel| {
            if [crate::linguas::ARQUIVO, crate::rede::ARQUIVO].contains(&rel) {
                return Err("não há traduções".into());
            }
            leituras += 1;
            assert_eq!(rel, "Heroi.PNG");
            Ok(png.clone())
        })
        .unwrap();
        assert_eq!(leituras, 1);
        assert_eq!(p.assets.png["Heroi.PNG"].0.largura, 4);
        assert_eq!(p.sprites.len(), 2);
        assert_eq!(
            p.sprites[0],
            Some(SpriteVisual {
                arquivo: "Heroi.PNG".into(),
                origem_x: 0.0,
                origem_y: 1.0,
                flip_x: true,
                flip_y: false,
                espelhar_auto: false,
                olha_esquerda: false,
                escala: 2.0,
                rotacao: 0.25,
                quadro: None,
                esmaecer: None,
            })
        );
    }

    #[test]
    fn arquivo_ausente_cita_o_caminho() {
        let Err(e) = carregar_pasta(Path::new("/nao/existe/jogo")) else {
            panic!("devia falhar");
        };
        assert!(
            e.contains("cena.json") && e.contains("não foi possível ler"),
            "{e}"
        );
    }

    #[test]
    fn sprite_quadro_invalido_e_recusado() {
        let cena = |quadro: &str| {
            format!(
                r#"{{"formato":1,"estado":{{}},"entidades":[{{"id":1,"nome":"a","Transform":{{"x":0,"y":0}},"Retangulo":{{"w":4,"h":4,"cor":[1,2,3]}},"Sprite":{{"arquivo":"a.png","quadro":{quadro}}}}}]}}"#
            )
        };
        for ruim in [r#"{"w":0,"h":8}"#, r#"{"w":8}"#, r#"{"w":8,"h":9999}"#, "5"] {
            let r = carregar_texto_com_assets(&cena(ruim), |_| Ok(Vec::new()));
            let Err(e) = r else {
                panic!("devia recusar {ruim}")
            };
            assert!(e.contains("Sprite.quadro"), "{ruim}: {e}");
        }
    }

    #[test]
    fn sprites_extra_entram_nos_assets_e_erros_sao_claros() {
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&4u32.to_be_bytes());
        png.extend_from_slice(&6u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&[0; 4]);
        let cena = |extra: &str| {
            format!(
                r#"{{"formato":1,"estado":{{"sprites_extra":{extra}}},"entidades":[
                {{"id":1,"nome":"a","Transform":{{"x":1,"y":1}},"Sprite":{{"arquivo":"a.png"}}}}]}}"#
            )
        };
        let p =
            carregar_texto_com_assets(&cena(r#"["b.png","a.png"]"#), |_| Ok(png.clone())).unwrap();
        assert!(p.assets.obter("b.png").is_some(), "imagem extra carregada");
        assert!(p.assets.obter("a.png").is_some());
        for ruim in [r#""b.png""#, "[1]", r#"["../b.png"]"#] {
            let r = carregar_texto_com_assets(&cena(ruim), |_| Ok(png.clone()));
            assert!(r.is_err(), "{ruim} deveria ser recusado");
        }
        let Err(e) = carregar_texto_com_assets(&cena(r#"["falta.png"]"#), |rel| {
            if rel == "falta.png" {
                Err("não existe".into())
            } else {
                Ok(png.clone())
            }
        }) else {
            panic!("imagem que falta precisa dar erro");
        };
        assert!(
            e.contains("sprites_extra") && e.contains("falta.png"),
            "{e}"
        );
    }

    #[test]
    fn prop_vira_sprite_com_esmaecer_e_corpo_no_tronco() {
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&4u32.to_be_bytes());
        png.extend_from_slice(&6u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&[0; 4]);
        let texto = r#"{"formato":1,"estado":{"fisica_grade":"sempre"},"entidades":[
            {"id":1,"nome":"arvore","Transform":{"x":50,"y":80},
             "Prop":{"arquivo":"arvore.png","escala":2,"tronco":{"w":10,"h":8},"esmaecer":0.3}},
            {"id":2,"nome":"flor","Transform":{"x":9,"y":9},"Prop":{"arquivo":"arvore.png"}}]}"#;
        let p = carregar_texto_com_assets(texto, |_| Ok(png.clone())).unwrap();
        let a = p.sprites[0].as_ref().unwrap();
        assert_eq!(a.esmaecer, Some(0.3));
        assert_eq!((a.origem_x, a.origem_y), (0.5, 0.92));
        assert_eq!(a.escala, 2.0);
        assert_eq!(p.sprites[1].as_ref().unwrap().esmaecer, None);
        let corpo = |nome: &str| p.cena.find(nome).unwrap().componente("Body");
        assert!(corpo("arvore").is_some(), "o tronco vira Body");
        assert!(corpo("flor").is_none(), "sem tronco é só decoração");
        assert_eq!(p.cena.fisica_grade, ModoGrade::Sempre);
    }

    #[test]
    fn esmaecer_e_fisica_grade_invalidos_sao_recusados() {
        let cena = |sprite: &str, estado: &str| {
            format!(
                r#"{{"formato":1,"estado":{estado},"entidades":[{{"id":1,"nome":"a","Transform":{{"x":0,"y":0}},"Retangulo":{{"w":4,"h":4,"cor":[1,2,3]}}{sprite}}}]}}"#
            )
        };
        for ruim in ["2", "\"sim\"", "[1]"] {
            let s = format!(r#","Sprite":{{"arquivo":"a.png","esmaecer":{ruim}}}"#);
            let Err(e) = carregar_texto_com_assets(&cena(&s, "{}"), |_| Ok(Vec::new())) else {
                panic!("devia recusar esmaecer {ruim}")
            };
            assert!(e.contains("esmaecer"), "{ruim}: {e}");
        }
        let Err(e) =
            carregar_texto_com_assets(
                &cena("", r#"{"fisica_grade":"talvez"}"#),
                |_| Ok(Vec::new()),
            )
        else {
            panic!("devia recusar")
        };
        assert!(e.contains("fisica_grade"), "{e}");
    }

    #[test]
    fn jogador_do_movimento_nativo_ganha_velocity() {
        let cena = |extra: &str, estado: &str| {
            format!(
                r#"{{"formato":1,"estado":{estado},"entidades":[{{"id":1,"nome":"jogador","Transform":{{"x":1,"y":1}}{extra}}}]}}"#
            )
        };
        let tem = |p: &Pacote| p.cena.get(1).unwrap().componente("Velocity").is_some();
        assert!(tem(&carregar_texto(&cena("", r#"{"tipo":"rpg"}"#)).unwrap()));
        assert!(
            !tem(&carregar_texto(&cena("", "{}")).unwrap()),
            "sem tipo: nada muda"
        );
        assert!(!tem(&carregar_texto(&cena(
            "",
            r#"{"tipo":"rpg","movimento_nativo":false}"#
        ))
        .unwrap()));
        let com_script = cena(
            r#","Script":{"arquivo":"scripts/x.rhai"}"#,
            r#"{"tipo":"rpg"}"#,
        );
        assert!(!tem(&carregar_texto(&com_script).unwrap()));
    }

    #[test]
    fn a_fonte_padrao_vem_dentro_do_player() {
        let cena = |f: &str| {
            format!(
                r#"{{"formato":1,"estado":{{"interface":[{{"tipo":"texto","texto":"Olá","fonte":"{f}"}}],
                   "interfaces":{{"loja":{{"elementos":[{{"tipo":"texto","texto":"Pão","fonte":"{f}"}}]}}}}}},"entidades":[]}}"#
            )
        };
        let p = carregar_texto_com_assets(&cena(FONTE_PADRAO), |a| Err(format!("falta {a}")))
            .expect("sem arquivo nenhum em assets");
        assert_eq!(p.fontes.len(), 1);
        assert!(!p.fontes[0].1.posicionar("Olá", 20.0).is_empty());
        assert!(
            carregar_texto_com_assets(&cena("fontes/x.ttf"), |a| Err(format!("falta {a}")))
                .is_err()
        );
    }
}
