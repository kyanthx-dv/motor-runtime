//! O que um jogo sabe da app da Veyra: quem joga, a nuvem de cada jogador e os rankings.
//!
//! O jogo nunca fala com a internet. Ele conversa com a app por dois arquivos numa pasta que só ela escolhe (`--canal`):
//! - `entrada.json`, escrito pela app: `{"nome", "internet", "enviado", "nuvem": {..}, "rankings": [{"nome", "maior",
//!   "linhas": [{"nome", "pontos", "eu", "foto"}], "eu": {"n", "pontos"}}], "foto"}` (as fotos são arquivos em `fotos/`);
//! - `saida.json`, escrito aqui: `{"vez", "nuvem": {chave: valor ou null}, "pontos": {ranking: melhor}}`. A `vez` sobe a
//!   cada mudança; quando a app devolve o mesmo número em `enviado`, o que está em `saida.json` já chegou ao servidor.
//!
//! Sem app (editor, .exe, APK) há só um arquivo ao lado do save, e tudo fica no aparelho.
//!
//! Os rankings de um jogo estão em `assets/rankings.json`: `{"Recorde": {"ganha": "maior"}}`.
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const ARQUIVO: &str = "rankings.json";
pub const MAX_RANKINGS: usize = 10;
const MAX_NOME: usize = 30;
const MAX_CHAVES: usize = 50;
const MAX_CHAVE: usize = 40;
const MAX_TEXTO: usize = 1000;
/// Tudo o que um jogador guarda num jogo (o servidor recusa acima disto).
const MAX_NUVEM: usize = 16 * 1024;
const MAX_PONTOS: f64 = 1e12;
const MAX_ENTRADA: u64 = 1024 * 1024;
const ESPERA: Duration = Duration::from_millis(900);

#[derive(Debug, Clone, PartialEq)]
pub struct Linha {
    pub n: usize,
    pub nome: String,
    pub pontos: f64,
    pub eu: bool,
    /// Arquivo em `fotos/`, ou vazio.
    pub foto: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Quadro {
    /// Os primeiros, por ordem.
    pub linhas: Vec<Linha>,
    /// O meu lugar (0 = ainda não se sabe) e o meu melhor.
    pub eu: Option<(usize, f64)>,
    pub minha_foto: String,
}

/// Por ordem, e o meu (lugar, pontos).
type Primeiros = (Vec<Linha>, Option<(usize, f64)>);

#[derive(Default)]
struct Rede {
    canal: Option<PathBuf>,
    saida: Option<PathBuf>,
    na_app: bool,
    internet: bool,
    nome: String,
    foto: String,
    /// O que o jogo tem na nuvem, já com o que mudou aqui.
    nuvem: Map<String, Value>,
    mudou: Map<String, Value>,
    pontos: BTreeMap<String, f64>,
    /// Ranking → ganha o maior.
    rankings: BTreeMap<String, bool>,
    /// O mesmo, dito pela app: pode ter mudado depois de o jogo ser feito.
    trocados: BTreeMap<String, bool>,
    /// Ranking → os primeiros e o meu lugar, como a app os deu.
    quadros: BTreeMap<String, Primeiros>,
    vez: u64,
    por_gravar: bool,
    gravado: Option<Instant>,
    lido: Option<Instant>,
    entrada_de: Option<SystemTime>,
}

thread_local! {
    static REDE: RefCell<Rede> = RefCell::new(Rede::default());
}

fn melhor(maior: bool, a: f64, b: f64) -> f64 {
    if maior {
        a.max(b)
    } else {
        a.min(b)
    }
}

/// O nome de uma foto, se for só um nome: nunca um caminho.
fn nome_da_foto(v: &Value) -> String {
    v.as_str()
        .filter(|n| {
            n.len() <= 80
                && n.strip_suffix(".png").is_some_and(|b| {
                    !b.is_empty()
                        && b.chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                })
        })
        .unwrap_or("")
        .to_string()
}

/// Uma foto que a app pôs em `fotos/`: PNG pequeno.
pub fn ler_foto(nome: &str) -> Option<Vec<u8>> {
    let nome = nome_da_foto(&json!(nome));
    let p = REDE
        .with_borrow(|x| x.canal.clone())?
        .join("fotos")
        .join(&nome);
    if nome.is_empty() || std::fs::metadata(&p).ok()?.len() > MAX_ENTRADA {
        return None;
    }
    let b = std::fs::read(p).ok()?;
    let i = runtime_core::sprite::inspecionar_png_bytes(&b).ok()?;
    (i.largura <= 256 && i.altura <= 256).then_some(b)
}

fn valor_bom(v: &Value) -> bool {
    match v {
        Value::Bool(_) | Value::Number(_) => true,
        Value::String(t) => t.chars().count() <= MAX_TEXTO,
        _ => false,
    }
}

fn nome_bom(n: &str) -> bool {
    !n.trim().is_empty() && n.chars().count() <= MAX_NOME && !n.chars().any(char::is_control)
}

/// Lê `assets/rankings.json`: nome → ganha o maior.
pub fn do_jogo(bytes: &[u8]) -> Result<BTreeMap<String, bool>, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("{ARQUIVO}: {e}"))?;
    let o = v
        .as_object()
        .ok_or_else(|| format!("{ARQUIVO}: precisa ser um objeto"))?;
    if o.len() > MAX_RANKINGS {
        return Err(format!("{ARQUIVO}: no máximo {MAX_RANKINGS} rankings"));
    }
    o.iter()
        .map(|(n, r)| {
            if !nome_bom(n) {
                return Err(format!(
                    "{ARQUIVO}: \"{n}\": o nome tem de 1 a {MAX_NOME} letras"
                ));
            }
            match r["ganha"].as_str() {
                None | Some("maior") => Ok((n.clone(), true)),
                Some("menor") => Ok((n.clone(), false)),
                Some(x) => Err(format!(
                    "{ARQUIVO}: \"{n}\": ganha \"{x}\" não existe; use maior ou menor"
                )),
            }
        })
        .collect()
}

/// Os rankings deste jogo. Um arquivo estragado só avisa.
pub fn preparar(bytes: Option<Vec<u8>>) -> Option<String> {
    let (r, aviso) = match bytes.as_deref().map(do_jogo) {
        Some(Ok(r)) => (r, None),
        Some(Err(e)) => (BTreeMap::new(), Some(e)),
        None => (BTreeMap::new(), None),
    };
    REDE.with_borrow_mut(|x| x.rankings = r);
    aviso
}

pub fn tem_rankings() -> bool {
    REDE.with_borrow(|x| !x.rankings.is_empty())
}

fn ler(p: &Path) -> Option<Value> {
    if std::fs::metadata(p).ok()?.len() > MAX_ENTRADA {
        return None;
    }
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

/// Começa uma partida. `canal`: a pasta da app; `local`: o arquivo deste aparelho, quando não há app.
pub fn abrir(canal: Option<&Path>, local: Option<PathBuf>, na_app: bool) {
    REDE.with_borrow_mut(|x| {
        *x = Rede {
            canal: canal.map(Path::to_path_buf),
            saida: canal.map(|c| c.join("saida.json")).or(local),
            na_app,
            rankings: std::mem::take(&mut x.rankings),
            ..Default::default()
        };
        let enviado = x.ler_entrada(true).unwrap_or(0);
        let Some(s) = x.saida.as_deref().and_then(ler) else {
            x.vez = enviado;
            return;
        };
        x.vez = s["vez"].as_u64().unwrap_or(0).max(enviado);
        // O que a app já mandou está na entrada; o que ficou por mandar continua a valer.
        if canal.is_some() && s["vez"].as_u64().unwrap_or(0) <= enviado {
            return;
        }
        for (k, v) in s["nuvem"].as_object().into_iter().flatten() {
            if v.is_null() {
                x.nuvem.remove(k);
            } else if valor_bom(v) {
                x.nuvem.insert(k.clone(), v.clone());
            } else {
                continue;
            }
            x.mudou.insert(k.clone(), v.clone());
        }
        for (k, v) in s["pontos"].as_object().into_iter().flatten() {
            if let Some(n) = v.as_f64() {
                x.pontos.insert(k.clone(), n);
            }
        }
    });
}

impl Rede {
    /// Lê o que a app escreveu. `tudo`: também a nuvem, que só entra no começo (depois quem manda é o jogo).
    fn ler_entrada(&mut self, tudo: bool) -> Option<u64> {
        let p = self.canal.as_ref()?.join("entrada.json");
        let de = std::fs::metadata(&p).ok()?.modified().ok();
        if !tudo && de == self.entrada_de {
            return None;
        }
        let e = ler(&p)?;
        self.entrada_de = de;
        self.internet = e["internet"] == true;
        self.nome = e["nome"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(MAX_NOME)
            .collect();
        self.foto = nome_da_foto(&e["foto"]);
        if tudo {
            self.nuvem = e["nuvem"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter(|(_, v)| valor_bom(v))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect()
                })
                .unwrap_or_default();
        }
        self.quadros.clear();
        for r in e["rankings"].as_array().into_iter().flatten() {
            let Some(nome) = r["nome"].as_str() else {
                continue;
            };
            if let Some(m) = r["maior"].as_bool() {
                self.trocados.insert(nome.to_string(), m);
            }
            let linhas = r["linhas"]
                .as_array()
                .into_iter()
                .flatten()
                .take(100)
                .filter_map(|l| {
                    Some(Linha {
                        n: 0,
                        nome: l["nome"].as_str()?.chars().take(MAX_NOME).collect(),
                        pontos: l["pontos"].as_f64()?,
                        eu: l["eu"] == true,
                        foto: nome_da_foto(&l["foto"]),
                    })
                })
                .collect();
            let eu = r["eu"]["pontos"]
                .as_f64()
                .map(|p| (r["eu"]["n"].as_u64().unwrap_or(0) as usize, p));
            self.quadros.insert(nome.to_string(), (linhas, eu));
        }
        e["enviado"].as_u64()
    }

    fn mudar(&mut self) {
        self.vez += 1;
        self.por_gravar = true;
    }

    fn gravar(&mut self) {
        if !self.por_gravar {
            return;
        }
        self.por_gravar = false;
        self.gravado = Some(Instant::now());
        let Some(p) = &self.saida else { return };
        let texto =
            json!({"vez": self.vez, "nuvem": self.mudou, "pontos": self.pontos}).to_string();
        let tmp = p.with_extension("tmp");
        let r = p
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, texto))
            .and_then(|()| std::fs::rename(&tmp, p));
        if let Err(e) = r {
            eprintln!("player: não deu para guardar o que vai para a app: {e}");
        }
    }
}

/// Uma vez por quadro: grava o que mudou e lê o que a app escreveu, no máximo uma vez por segundo.
pub fn passo() {
    REDE.with_borrow_mut(|x| {
        let ja = |t: Option<Instant>| t.is_none_or(|t| t.elapsed() >= ESPERA);
        if x.por_gravar && ja(x.gravado) {
            x.gravar();
        }
        if x.canal.is_some() && ja(x.lido) {
            x.lido = Some(Instant::now());
            x.ler_entrada(false);
        }
    });
}

/// O jogo vai fechar ou ficar em segundo plano.
pub fn guardar_ja() {
    REDE.with_borrow_mut(Rede::gravar);
}

pub fn na_app() -> bool {
    REDE.with_borrow(|x| x.na_app)
}

pub fn internet() -> bool {
    REDE.with_borrow(|x| x.internet)
}

/// O nome de quem joga; fora da app, "Jogador" na língua em uso.
pub fn nome() -> String {
    let n = REDE.with_borrow(|x| x.nome.clone());
    if !n.is_empty() {
        return n;
    }
    match crate::linguas::atual().as_str() {
        "en" => "Player",
        "es" => "Jugador",
        _ => "Jogador",
    }
    .into()
}

pub fn ler_nuvem(chave: &str) -> Option<Value> {
    REDE.with_borrow(|x| x.nuvem.get(chave).cloned())
}

/// `None` apaga.
pub fn por_nuvem(chave: &str, v: Option<Value>) -> Result<(), String> {
    let onde = "guardar_na_nuvem";
    let k = chave.trim();
    if k.is_empty() || k.chars().count() > MAX_CHAVE || k.chars().any(char::is_control) {
        return Err(format!("{onde}: o nome tem de 1 a {MAX_CHAVE} letras"));
    }
    if v.as_ref().is_some_and(|v| !valor_bom(v)) {
        return Err(format!(
            "{onde}: guarde um número, sim/não ou um texto de até {MAX_TEXTO} letras"
        ));
    }
    REDE.with_borrow_mut(|x| {
        if x.nuvem.get(k) == v.as_ref() {
            return Ok(());
        }
        if let Some(v) = &v {
            let mut nova = x.nuvem.clone();
            nova.insert(k.into(), v.clone());
            if nova.len() > MAX_CHAVES {
                return Err(format!("{onde}: no máximo {MAX_CHAVES} nomes por jogador"));
            }
            if Value::Object(nova.clone()).to_string().len() > MAX_NUVEM {
                return Err(format!("{onde}: passa de {} KB", MAX_NUVEM / 1024));
            }
            x.nuvem = nova;
        } else {
            x.nuvem.remove(k);
        }
        x.mudou.insert(k.into(), v.unwrap_or(Value::Null));
        x.mudar();
        Ok(())
    })
}

fn existe(x: &Rede, onde: &str, ranking: &str) -> Result<bool, String> {
    x.rankings
        .get(ranking)
        .map(|m| x.trocados.get(ranking).copied().unwrap_or(*m))
        .ok_or_else(|| format!("{onde}: o jogo não tem o ranking \"{ranking}\""))
}

/// Só fica o melhor de cada um.
pub fn enviar_pontos(ranking: &str, pontos: f64) -> Result<(), String> {
    let onde = "enviar_pontos";
    if !pontos.is_finite() || pontos.abs() > MAX_PONTOS {
        return Err(format!("{onde}: esse número não serve"));
    }
    // Três casas chegam para tempos, e o servidor guarda o mesmo número.
    let pontos = (pontos * 1000.0).round() / 1000.0;
    REDE.with_borrow_mut(|x| {
        let maior = existe(x, onde, ranking)?;
        let antes = x.pontos.get(ranking).copied();
        let novo = antes.map_or(pontos, |a| melhor(maior, a, pontos));
        if antes != Some(novo) {
            x.pontos.insert(ranking.into(), novo);
            x.mudar();
        }
        Ok(())
    })
}

pub fn conferir_ranking(ranking: &str) -> Result<(), String> {
    REDE.with_borrow(|x| existe(x, "mostrar_ranking", ranking).map(|_| ()))
}

/// O ranking como está agora, já com o que fiz nesta partida.
pub fn quadro(ranking: &str) -> Quadro {
    REDE.with_borrow(|x| {
        let maior = existe(x, "", ranking).unwrap_or(true);
        let (linhas, eu) = x.quadros.get(ranking).cloned().unwrap_or_default();
        let feito = x.pontos.get(ranking).copied();
        let meu = match (eu.map(|e| e.1), feito) {
            (Some(a), Some(b)) => Some(melhor(maior, a, b)),
            (a, b) => a.or(b),
        };
        let cheio = linhas.len() >= 100;
        let mut l: Vec<Linha> = linhas.into_iter().filter(|l| !l.eu).collect();
        let mut lugar = eu.map_or(0, |e| e.0);
        if let Some(p) = meu {
            // Num empate, quem chegou primeiro fica à frente.
            let i = l
                .iter()
                .position(|o| if maior { p > o.pontos } else { p < o.pontos })
                .unwrap_or(l.len());
            // A lista pode vir cortada: em último dela, vale o lugar que o servidor deu.
            let cortada = i == l.len() && (cheio || lugar > l.len() + 1);
            if !cortada {
                l.insert(
                    i,
                    Linha {
                        n: 0,
                        nome: x.nome.clone(),
                        pontos: p,
                        eu: true,
                        foto: x.foto.clone(),
                    },
                );
                lugar = i + 1;
            }
        }
        for (i, o) in l.iter_mut().enumerate() {
            o.n = i + 1;
        }
        Quadro {
            linhas: l,
            minha_foto: x.foto.clone(),
            eu: meu.map(|p| (lugar, p)),
        }
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rede_{n}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rankings() {
        let b = br#"{"Recorde": {"ganha": "maior"}, "Tempo": {"ganha": "menor"}}"#;
        assert_eq!(preparar(Some(b.to_vec())), None);
    }

    #[test]
    fn a_nuvem_vem_da_app_e_o_que_mudou_volta() {
        let d = pasta("nuvem");
        let entrada = |enviado: u64, nivel: i32| {
            let e = json!({"nome": "kyan", "internet": true, "enviado": enviado, "nuvem": {"nível": nivel, "mau": [1]}});
            std::fs::write(d.join("entrada.json"), e.to_string()).unwrap();
        };
        entrada(4, 3);
        abrir(Some(&d), None, true);
        assert!(na_app() && internet());
        assert_eq!(nome(), "kyan");
        assert_eq!(ler_nuvem("nível"), Some(json!(3)));
        assert_eq!(ler_nuvem("mau"), None);
        por_nuvem("nível", Some(json!(3))).unwrap();
        guardar_ja();
        assert!(!d.join("saida.json").exists(), "nada mudou");
        por_nuvem("nível", Some(json!(7))).unwrap();
        guardar_ja();
        assert_eq!(
            ler(&d.join("saida.json")).unwrap(),
            json!({"vez": 5, "nuvem": {"nível": 7}, "pontos": {}})
        );
        // A app não chegou a mandar: ao abrir de novo vale o que ficou aqui.
        abrir(Some(&d), None, true);
        assert_eq!(ler_nuvem("nível"), Some(json!(7)));
        // Mandou: vale o que ela diz (outro aparelho pode ter mudado depois).
        entrada(5, 9);
        abrir(Some(&d), None, true);
        assert_eq!(ler_nuvem("nível"), Some(json!(9)));
        por_nuvem("nível", None).unwrap();
        assert_eq!(ler_nuvem("nível"), None);
        guardar_ja();
        assert_eq!(ler(&d.join("saida.json")).unwrap()["vez"], 6);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sem_app_fica_no_aparelho_e_ha_limites() {
        let d = pasta("local");
        rankings();
        let f = d.join("sub").join("jogo.nuvem.json");
        abrir(None, Some(f.clone()), false);
        assert!(!na_app() && !internet());
        por_nuvem("a", Some(json!("x"))).unwrap();
        enviar_pontos("Recorde", 10.0).unwrap();
        guardar_ja();
        abrir(None, Some(f), false);
        assert_eq!(ler_nuvem("a"), Some(json!("x")));
        assert_eq!(quadro("Recorde").eu, Some((1, 10.0)));
        assert!(por_nuvem("", Some(json!(1))).is_err());
        assert!(por_nuvem("a", Some(json!([1]))).is_err());
        assert!(por_nuvem("a", Some(json!("x".repeat(1001)))).is_err());
        for i in 0..20 {
            let _ = por_nuvem(&format!("k{i}"), Some(json!("x".repeat(1000))));
        }
        assert!(
            REDE.with_borrow(|x| Value::Object(x.nuvem.clone()).to_string().len()) <= MAX_NUVEM
        );
        assert!(enviar_pontos("Nada", 1.0).is_err());
        assert!(enviar_pontos("Recorde", f64::NAN).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn o_ranking_mostra_logo_o_que_fiz() {
        let d = pasta("ranking");
        rankings();
        let l = |n: &str, p: i32, eu: bool| json!({"nome": n, "pontos": p, "eu": eu});
        let e = json!({"nome": "eu", "internet": true, "enviado": 0, "rankings": [
            {"nome": "Recorde", "maior": true, "linhas": [l("a", 90, false), l("b", 50, false), l("eu", 20, true)], "eu": {"n": 3, "pontos": 20}},
            {"nome": "Tempo", "maior": false, "linhas": [l("a", 9, false)]}]});
        std::fs::write(d.join("entrada.json"), e.to_string()).unwrap();
        abrir(Some(&d), None, true);
        let nomes = |r: &str| {
            quadro(r)
                .linhas
                .iter()
                .map(|l| l.nome.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(quadro("Recorde").eu, Some((3, 20.0)));
        enviar_pontos("Recorde", 5.0).unwrap();
        assert_eq!(nomes("Recorde"), ["a", "b", "eu"], "pior não conta");
        enviar_pontos("Recorde", 60.0).unwrap();
        assert_eq!(nomes("Recorde"), ["a", "eu", "b"]);
        assert_eq!(quadro("Recorde").eu, Some((2, 60.0)));
        assert_eq!(quadro("Tempo").eu, None);
        enviar_pontos("Tempo", 8.25).unwrap();
        assert_eq!(nomes("Tempo"), ["eu", "a"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn as_fotos_sao_so_nomes_da_pasta() {
        let d = pasta("fotos");
        std::fs::create_dir_all(d.join("fotos")).unwrap();
        let bola = crate::recursos::embutido("motor/app-sair.png").unwrap();
        std::fs::write(d.join("fotos").join("a_1.png"), bola).unwrap();
        std::fs::write(d.join("fora.png"), bola).unwrap();
        std::fs::write(d.join("entrada.json"), r#"{"foto": "a_1.png"}"#).unwrap();
        abrir(Some(&d), None, true);
        assert!(ler_foto("a_1.png").is_some());
        for n in [
            "../fora.png",
            "fora.png",
            "A.png",
            "",
            ".png",
            "/etc/passwd",
        ] {
            assert!(ler_foto(n).is_none(), "{n}");
        }
        std::fs::write(d.join("fotos").join("b.png"), "lixo").unwrap();
        assert!(ler_foto("b.png").is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn um_arquivo_de_rankings_estragado_so_avisa() {
        for mau in ["{", "[]", r#"{"a": {"ganha": "x"}}"#, r#"{"": {}}"#] {
            assert!(preparar(Some(mau.as_bytes().to_vec())).is_some(), "{mau}");
            assert!(!tem_rankings());
        }
    }
}
