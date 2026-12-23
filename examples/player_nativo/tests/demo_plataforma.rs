//! "Pulo das Moedas": plataforma com gravidade, pulo por script e câmera, jogável sem SDL.
use player_nativo::{pacote, regras, scripts::Scripts};
use runtime_core::Cena;
use serde_json::json;
use std::path::Path;

const PASTA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/jogos/pulo-das-moedas");
const PASTA_LUA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/jogos/pulo-das-moedas-lua");
const TELA: (f64, f64) = pacote::TELA;

struct Jogo {
    cena: Cena,
    regras: Vec<regras::Regra>,
    scripts: Scripts,
    emitidos: Vec<String>,
    erros: Vec<String>,
    parou: bool,
    ir_para: Option<String>,
}

impl Jogo {
    fn novo() -> Jogo {
        Jogo::da_cena(None)
    }

    fn da_cena(nome: Option<&str>) -> Jogo {
        Jogo::da_pasta(PASTA, nome)
    }

    fn da_pasta(pasta: &str, nome: Option<&str>) -> Jogo {
        let pk = pacote::carregar_pasta_cena(Path::new(pasta), nome).expect("pacote");
        let regras = regras::ler(&pk.cena.estado).expect("regras");
        let scripts = Scripts::novo(&pk.scripts, &pk.cena).expect("scripts");
        Jogo {
            cena: pk.cena,
            regras,
            scripts,
            emitidos: Vec::new(),
            erros: Vec::new(),
            parou: false,
            ir_para: None,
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
        if s.ir_para.is_some() {
            self.ir_para = s.ir_para.clone();
        }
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

impl Jogo {
    fn y(&self) -> f64 {
        let id = self.cena.find("jogador").unwrap().id;
        self.cena.numero(id, "Transform", "y").unwrap()
    }
    fn x(&self) -> f64 {
        let id = self.cena.find("jogador").unwrap().id;
        self.cena.numero(id, "Transform", "x").unwrap()
    }
}

#[test]
fn carrega_com_scripts_e_regras() {
    let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("pacote");
    assert_eq!(pk.scripts.len(), 2);
    assert_eq!(regras::ler(&pk.cena.estado).unwrap().len(), 3);
    let tela = player_nativo::tela::ler(&pk.cena.estado).unwrap();
    assert_eq!(
        tela.resolucoes.len(),
        3,
        "F10 alterna entre 3 tamanhos de janela"
    );
}

#[test]
fn o_jogador_cai_e_fica_em_pe_no_chao() {
    let mut j = Jogo::novo();
    for _ in 0..90 {
        j.passo(false);
    }
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    // Chão em y = 380; o jogador tem 28 de altura.
    assert!((j.y() - 366.0).abs() < 3.0, "y = {}", j.y());
}

#[test]
fn pular_sobe_e_volta_ao_chao_e_nao_pula_no_ar() {
    let mut j = Jogo::novo();
    for _ in 0..90 {
        j.passo(false);
    }
    let chao = j.y();
    let mut menor = chao;
    j.passo(true);
    for _ in 0..20 {
        j.passo(true); // segurar no ar não pode dar pulos extras
        menor = menor.min(j.y());
    }
    assert!(chao - menor > 60.0, "subiu só {}", chao - menor);
    assert!(chao - menor < 150.0, "subiu demais {}", chao - menor);
    assert!(j.emitidos.iter().any(|n| n == "pulo"));
    for _ in 0..90 {
        j.passo(false);
    }
    assert!((j.y() - chao).abs() < 3.0, "voltou para y = {}", j.y());
}

#[test]
fn andar_para_a_direita_move_o_jogador() {
    let mut j = Jogo::novo();
    for _ in 0..60 {
        j.passo(false);
    }
    let x0 = j.x();
    j.cena.entrada = (1.0, 0.0);
    for _ in 0..30 {
        j.passo(false);
    }
    assert!(j.x() - x0 > 80.0, "andou {}", j.x() - x0);
}

#[test]
fn cair_no_buraco_custa_uma_vida_e_volta_ao_inicio() {
    let mut j = Jogo::novo();
    let id = j.cena.find("jogador").unwrap().id;
    j.cena.definir_numero(id, "Transform", "x", 560.0);
    j.cena.definir_numero(id, "Transform", "y", 600.0);
    j.passo(false);
    j.passo(false);
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    assert_eq!(j.var("vidas"), 2.0);
    assert!(j.x() < 100.0, "x = {}", j.x());
    assert!(j.emitidos.iter().any(|n| n == "dano"));
}

#[test]
fn tres_quedas_encerram_o_jogo() {
    let mut j = Jogo::novo();
    let id = j.cena.find("jogador").unwrap().id;
    for _ in 0..3 {
        j.cena.definir_numero(id, "Transform", "y", 600.0);
        j.passo(false);
        j.passo(false);
    }
    assert!(j.parou);
    assert_eq!(j.cena.var_ler("fim").unwrap(), json!(true));
    assert!(j.emitidos.iter().any(|n| n == "derrota"));
}

#[test]
fn dez_moedas_vencem_o_jogo() {
    let mut j = Jogo::novo();
    let et = regras::Etiquetas::de_cena(&j.cena);
    let moedas: Vec<u64> = j
        .cena
        .ids()
        .into_iter()
        .filter(|&id| et.tem(id, "moeda"))
        .collect();
    assert_eq!(moedas.len(), 10);
    let jogador = j.cena.find("jogador").unwrap().id;
    for m in moedas {
        let x = j.cena.numero(m, "Transform", "x").unwrap();
        let y = j.cena.numero(m, "Transform", "y").unwrap();
        j.cena.definir_numero(jogador, "Transform", "x", x);
        j.cena.definir_numero(jogador, "Transform", "y", y);
        for _ in 0..3 {
            j.passo(false);
        }
    }
    // A fase 1 não termina o jogo: manda para a loja (que leva à fase 2).
    assert!(!j.parou);
    assert_eq!(j.ir_para.as_deref(), Some("loja"));
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

#[test]
fn bater_a_cabeca_no_teto_nao_da_pulo_infinito() {
    let mut j = Jogo::novo();
    let id = j.cena.find("jogador").unwrap().id;
    // Logo abaixo da plataforma_1 (x = 350, parte de baixo em y = 293).
    j.cena.definir_numero(id, "Transform", "x", 350.0);
    for _ in 0..90 {
        j.passo(false);
    }
    let mut pulos = 0;
    for _ in 0..240 {
        j.passo(true); // segura o pulo por 4 segundos
        let agora = j.emitidos.iter().filter(|n| *n == "pulo").count();
        if agora > pulos {
            // Cada pulo começa no chão (y ≈ 366); no teto (y ≈ 307) seria o bug.
            assert!(j.y() > 350.0, "pulou no ar, em y = {}", j.y());
            pulos = agora;
        }
    }
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    assert!(pulos >= 2, "devia pular de novo ao pousar ({pulos})");
}

/// Os menus do jogo valem no PC e no celular: cabem na tela, a fonte do estilo veio no pacote e os textos cabem.
#[test]
fn menus_do_jogo_sao_validos_e_cabem_nos_botoes() {
    use player_nativo::menu;
    let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("pacote");
    let fontes: std::collections::HashMap<_, _> = pk.fontes.into_iter().collect();
    let menus = menu::ler(&pk.cena.estado, TELA.1 as f32)
        .expect("menus")
        .expect("o jogo tem menus");
    menus.conferir(&fontes).expect("textos cabem nos botões");
    assert!(menus.inicio.is_some() && menus.pausa.is_some() && menus.botao_pausa.is_some());
    // No celular a tela de configurações fica só com o volume (tela cheia e resolução somem).
    let celular = menus.clone().para_plataforma(true);
    assert!(celular.inicio.is_some() && celular.pausa.is_some());
    let botoes = |m: &menu::Menus, tela: &str| {
        m.telas
            .iter()
            .find(|t| t.nome == tela)
            .map(|t| t.botoes.len())
            .unwrap()
    };
    assert_eq!(botoes(&menus, "principal"), 5);
    assert_eq!(botoes(&celular, "principal"), 5);
    assert_eq!(botoes(&celular, "pausa"), 4);
    assert_eq!(botoes(&menus, "config"), 4);
    assert_eq!(botoes(&celular, "config"), 2, "volume e voltar");
    // Com a fonte TTF de verdade, o desenho centra o texto de cada botão (x do texto + metade da largura = centro).
    let mut c = menu::Controlador::novo(menus);
    c.abrir_inicio();
    let d = c.desenhar(
        TELA,
        &menu::Valores {
            tela_cheia: false,
            resolucao: None,
            volume: 100,
        },
        &fontes,
    );
    assert_eq!(d.ttf.len(), 6, "título e 5 botões");
    assert!(d
        .ttf
        .iter()
        .all(|t| t.fonte == "fontes/LiberationSans-Bold.ttf"));
}

/// As duas fases: a fase 2 é válida, só traz o que uma cena extra pode trazer, e a vitória da fase 1 leva a ela.
#[test]
fn as_duas_fases_se_encaixam() {
    use player_nativo::progresso;
    let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("fase 1");
    let cenas = progresso::ler_cenas(&pk.cena.estado).unwrap();
    assert_eq!(cenas, vec!["loja", "fase2"]);
    let persistir = progresso::ler_persistir(&pk.cena.estado).unwrap();
    assert_eq!(persistir, vec!["pontos", "vidas", "colhidas"]);
    assert!(progresso::ler_id(&pk.cena.estado).unwrap().is_some());
    let r1 = regras::ler(&pk.cena.estado).unwrap();
    assert_eq!(regras::destinos(&r1), vec!["loja"]);

    let f2 = pacote::carregar_pasta_cena(Path::new(PASTA), Some("fase2")).expect("fase 2");
    progresso::conferir_extra(&f2.cena.estado, "fase2").unwrap();
    assert!(regras::destinos(&regras::ler(&f2.cena.estado).unwrap()).is_empty());
    assert!(f2.cena.ids().len() > 10);
    // A loja é uma cena só de interface e leva à fase 2.
    let loja = pacote::carregar_pasta_cena(Path::new(PASTA), Some("loja")).expect("loja");
    progresso::conferir_extra(&loja.cena.estado, "loja").unwrap();
    assert_eq!(
        regras::destinos(&regras::ler(&loja.cena.estado).unwrap()),
        vec!["fase2"]
    );

    // As variáveis persistidas passam: 10 moedas e 2 vidas na fase 1 viram o começo da fase 2.
    let mut f1 = pk.cena;
    f1.var_definir("pontos", &json!(10)).unwrap();
    f1.var_definir("vidas", &json!(2)).unwrap();
    let mut nova = f2.cena;
    progresso::aplicar(&mut nova, &persistir, &progresso::capturar(&f1, &persistir));
    assert_eq!(nova.estado["vars"]["pontos"].as_f64(), Some(10.0));
    assert_eq!(nova.estado["vars"]["vidas"].as_f64(), Some(2.0));
    assert_eq!(nova.estado["vars"]["fase"].as_f64(), Some(2.0));
    assert!(pacote::carregar_pasta_cena(Path::new(PASTA), Some("../x")).is_err());
    assert!(pacote::carregar_pasta_cena(Path::new(PASTA), Some("nao-existe")).is_err());
}

/// Fase 2: com as 10 moedas da fase 1 já na conta, mais 8 moedas vencem o jogo.
#[test]
fn oito_moedas_da_fase_2_vencem_o_jogo() {
    let mut j = Jogo::da_cena(Some("fase2"));
    j.cena
        .var_definir("colhidas", &json!(10))
        .expect("moedas colhidas persistidas");
    let et = regras::Etiquetas::de_cena(&j.cena);
    let moedas: Vec<u64> = j
        .cena
        .ids()
        .into_iter()
        .filter(|&id| et.tem(id, "moeda"))
        .collect();
    assert_eq!(moedas.len(), 10);
    let jogador = j.cena.find("jogador").unwrap().id;
    let mut pegas = 0;
    for m in moedas {
        if j.parou {
            break;
        }
        pegas += 1;
        let x = j.cena.numero(m, "Transform", "x").unwrap();
        let y = j.cena.numero(m, "Transform", "y").unwrap();
        j.cena.definir_numero(jogador, "Transform", "x", x);
        j.cena.definir_numero(jogador, "Transform", "y", y);
        for _ in 0..3 {
            j.passo(false);
        }
    }
    assert!(j.parou);
    assert_eq!(pegas, 8, "vence na oitava moeda");
    assert!(j.ir_para.is_none());
    assert_eq!(j.cena.var_ler("venceu").unwrap(), json!(true));
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

/// O cursor de sprite do jogo é lido e conferido na carga: imagem decodificada e ponto de clique dentro dela.
#[test]
fn cursor_do_jogo_vem_no_pacote() {
    use player_nativo::cursor::{self, Forma};
    let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("pacote");
    let c = cursor::ler(&pk.cena.estado)
        .unwrap()
        .expect("o jogo tem cursor");
    assert_eq!(c.jogo, Some(Forma::Escondido));
    assert_eq!(c.arquivos(), vec!["imagens/cursor.png"]);
    let (arq, img) = &pk.cursores[0];
    assert_eq!(arq, "imagens/cursor.png");
    assert_eq!((img.largura, img.altura), (32, 32));
    assert_eq!(img.rgba.len(), 32 * 32 * 4);
    assert!(
        img.rgba.chunks(4).any(|p| p[3] > 0),
        "imagem não pode ser toda transparente"
    );
}

/// A cópia em Lua do jogo tem que se comportar igual à original em Rhai, passo a passo.
#[test]
fn a_versao_em_lua_faz_o_mesmo_que_a_rhai() {
    for cena in [None, Some("fase2")] {
        let mut rhai = Jogo::da_pasta(PASTA, cena);
        let mut lua = Jogo::da_pasta(PASTA_LUA, cena);
        for passo in 0..1200 {
            // Pula, segura um tanto, solta cedo, pula de novo.
            let acao = (passo / 37) % 3 == 1;
            rhai.passo(acao);
            lua.passo(acao);
            assert!(
                (rhai.x() - lua.x()).abs() < 1e-9 && (rhai.y() - lua.y()).abs() < 1e-9,
                "passo {passo}: ({}, {}) x ({}, {})",
                rhai.x(),
                rhai.y(),
                lua.x(),
                lua.y()
            );
        }
        assert!(lua.erros.is_empty(), "{:?}", lua.erros);
        assert_eq!(rhai.emitidos, lua.emitidos);
        assert!(lua.emitidos.iter().any(|s| s == "pulo"));
        assert_eq!(rhai.var("vidas"), lua.var("vidas"));
    }
}
