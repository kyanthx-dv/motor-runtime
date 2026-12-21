//! "Defensor das Estrelas": jogo com scripts (nave que atira, gerador de inimigos), clonagem de entidades,
//! regras de colisão e folhas de sprites animadas, jogável sem SDL.
use player_nativo::{pacote, regras, scripts::Scripts};
use runtime_core::Cena;
use serde_json::json;
use std::path::Path;

const PASTA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/jogos/defensor-das-estrelas");
const TELA: (f64, f64) = pacote::TELA;

struct Jogo {
    cena: Cena,
    regras: Vec<regras::Regra>,
    scripts: Scripts,
    emitidos: Vec<String>,
    erros: Vec<String>,
    parou: bool,
}

impl Jogo {
    fn novo() -> Jogo {
        let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("pacote");
        let regras = regras::ler(&pk.cena.estado).expect("regras");
        let scripts = Scripts::novo(&pk.scripts, &pk.cena).expect("scripts");
        Jogo {
            cena: pk.cena,
            regras,
            scripts,
            emitidos: Vec::new(),
            erros: Vec::new(),
            parou: false,
        }
    }

    /// Um passo na mesma ordem do player: física, regras, scripts, limpeza.
    fn passo(&mut self, acao: bool) {
        self.cena.avancar(pacote::DT_PASSO, TELA).expect("passo");
        let evs = self.cena.eventos_pendentes();
        let et = regras::Etiquetas::de_cena(&self.cena);
        let s = regras::aplicar(&self.regras, &mut self.cena, &et, &evs).expect("regras");
        self.emitidos.extend(s.emitidos);
        self.parou |= s.parar;
        if !s.destruidos.is_empty() {
            self.cena.flush();
        }
        let ss = self
            .scripts
            .passo(&mut self.cena, pacote::DT_PASSO, &evs, acao);
        self.emitidos.extend(ss.emitidos);
        self.erros.extend(ss.erros);
        self.parou |= ss.parar;
        if ss.destruiu {
            self.cena.flush();
        }
    }

    fn var(&mut self, nome: &str) -> f64 {
        self.cena.var_ler(nome).unwrap().as_f64().unwrap()
    }
}

#[test]
fn carrega_com_scripts_sprites_e_regras() {
    let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("pacote");
    assert_eq!(pk.scripts.len(), 5);
    assert_eq!(pk.sons.len(), 6, "5 efeitos + a música");
    assert_eq!(regras::ler(&pk.cena.estado).unwrap().len(), 4);
    assert_eq!(pk.visuais.len(), pk.cena.len());
    let folhas = pk.sprites.iter().flatten().filter(|s| s.quadro.is_some());
    assert_eq!(folhas.count(), 3, "nave, bala e inimigo");
}

#[test]
fn segurar_o_botao_de_acao_atira_e_cria_balas() {
    let mut j = Jogo::novo();
    let inicio = j.cena.len();
    for _ in 0..60 {
        j.passo(true);
    }
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    assert!(j.emitidos.iter().any(|n| n == "tiro"));
    let balas = j
        .cena
        .ids()
        .into_iter()
        .filter(|id| {
            j.cena
                .get(*id)
                .and_then(|e| e.componente("Etiquetas"))
                .is_some_and(|t| t == json!(["bala"]))
        })
        .count();
    assert!(balas >= 3, "balas {balas}");
    assert!(j.cena.len() > inicio);
}

#[test]
fn a_tela_de_titulo_segura_os_inimigos_ate_apertar_a_acao() {
    let mut j = Jogo::novo();
    let inicio = j.cena.len();
    for _ in 0..300 {
        j.passo(false);
    }
    assert_eq!(j.cena.len(), inicio, "nada nasce antes de começar");
    j.passo(true);
    assert_eq!(j.cena.var_ler("jogando").unwrap(), json!(true));
    // Já jogando, os inimigos passam a nascer sozinhos.
    for _ in 0..180 {
        j.passo(false);
    }
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    assert!(j.cena.len() > inicio);
}

#[test]
fn sem_apertar_nada_nao_atira() {
    let mut j = Jogo::novo();
    for _ in 0..60 {
        j.passo(false);
    }
    assert!(!j.emitidos.iter().any(|n| n == "tiro"));
}

#[test]
fn bala_que_acerta_inimigo_marca_ponto_e_some_com_os_dois() {
    let mut j = Jogo::novo();
    let bala = j.cena.find("modelo_bala").unwrap().id;
    let inimigo = j.cena.find("modelo_inimigo").unwrap().id;
    let b = j.cena.clonar(bala, &json!({"x": 100, "y": 100})).unwrap();
    let i = j
        .cena
        .clonar(inimigo, &json!({"x": 100, "y": 100}))
        .unwrap();
    j.passo(false);
    assert_eq!(j.var("pontos"), 1.0);
    assert!(j.cena.get(b).is_none() && j.cena.get(i).is_none());
    assert!(j.emitidos.iter().any(|n| n == "explosao"));
}

#[test]
fn inimigo_que_encosta_na_nave_custa_uma_vida() {
    let mut j = Jogo::novo();
    let nave = j.cena.find("jogador").unwrap().id;
    let (x, y) = (
        j.cena.numero(nave, "Transform", "x").unwrap(),
        j.cena.numero(nave, "Transform", "y").unwrap(),
    );
    let inimigo = j.cena.find("modelo_inimigo").unwrap().id;
    j.cena.clonar(inimigo, &json!({"x": x, "y": y})).unwrap();
    j.passo(false);
    assert_eq!(j.var("vidas"), 2.0);
    assert!(j.emitidos.iter().any(|n| n == "dano"));
}

#[test]
fn partida_longa_sem_erro_e_sem_explosao_de_entidades() {
    let mut j = Jogo::novo();
    let inicio = j.cena.len();
    for k in 0..3600 {
        // A nave varre a tela atirando; o jogo pode terminar (vitória ou derrota) e então congela como no player.
        j.cena.entrada = ((k as f64 / 90.0).sin(), 0.0);
        if j.parou {
            break;
        }
        j.passo(true);
    }
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    assert!(j.cena.len() < inicio + 200, "entidades {}", j.cena.len());
}
