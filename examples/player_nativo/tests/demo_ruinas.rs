//! "Ruínas do Eco" (jogo vitrine): carrega, roda sem erro e dá para vencer e perder pelas regras e scripts.
use player_nativo::{armas, componentes, ia, pacote, quests::Quests, regras, scripts::Scripts};
use runtime_core::Cena;
use serde_json::json;
use std::path::Path;

const PASTA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/jogos/ruinas-do-eco");

struct Jogo {
    cena: Cena,
    regras: Vec<regras::Regra>,
    scripts: Scripts,
    quests: Quests,
    extras: Vec<(String, serde_json::Value)>,
    erros: Vec<String>,
    defs: componentes::Defs,
    fila: Vec<componentes::Chamada>,
    catalogo: armas::Catalogo,
    armas: armas::Armas,
    sons: Vec<String>,
    coletaveis: player_nativo::coletaveis::Coletaveis,
    tintas: Vec<(u64, player_nativo::tintas::Pedido)>,
    efeitos: Vec<player_nativo::efeitos::Efeito>,
}

impl Jogo {
    fn novo() -> Jogo {
        let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("pacote");
        let regras = regras::ler(&pk.cena.estado).expect("regras");
        let scripts = Scripts::novo(&pk.scripts, &pk.cena).expect("scripts");
        let quests = Quests::ler(&pk.cena.estado).unwrap().unwrap();
        Jogo {
            defs: componentes::ler(&pk.cena.estado).expect("componentes"),
            fila: Vec::new(),
            catalogo: armas::ler(&pk.cena.estado).expect("armas"),
            armas: armas::Armas::novo(),
            sons: Vec::new(),
            coletaveis: player_nativo::coletaveis::Coletaveis::novo(),
            tintas: Vec::new(),
            efeitos: Vec::new(),
            cena: pk.cena,
            regras,
            scripts,
            quests,
            extras: Vec::new(),
            erros: Vec::new(),
        }
    }

    /// Um passo na ordem do player: IA, física, regras, scripts, quests.
    fn passo(&mut self) {
        ia::antes(&mut self.cena, pacote::DT_PASSO);
        self.armas.antes(&mut self.cena, pacote::DT_PASSO);
        self.cena
            .avancar(pacote::DT_PASSO, pacote::TELA)
            .expect("passo");
        let mut evs = self.cena.eventos_pendentes();
        evs.append(&mut self.extras);
        let a = self.armas.passo(
            &mut self.cena,
            &self.catalogo,
            pacote::DT_PASSO,
            &evs,
            false,
        );
        self.erros.extend(a.erros);
        self.fila.extend(a.chamadas);
        self.sons.extend(a.emitidos);
        evs.extend(a.eventos);
        let et0 = regras::Etiquetas::de_cena(&self.cena);
        let c = self.coletaveis.passo(
            &mut self.cena,
            &et0,
            player_nativo::coletaveis::Entrada::default(),
            pacote::DT_PASSO,
        );
        self.erros.extend(c.erros);
        self.fila.extend(c.chamadas.iter().cloned());
        self.sons.extend(c.emitidos);
        evs.extend(c.eventos);
        if c.destruiu {
            self.cena.flush();
        }
        let (para_armas, resto): (Vec<_>, Vec<_>) = std::mem::take(&mut self.fila)
            .into_iter()
            .partition(|c| c.comando.starts_with("armas."));
        self.fila = resto;
        for c in &para_armas {
            self.armas.pedir(&self.cena, &self.catalogo, c);
        }
        if !self.fila.is_empty() {
            let r =
                componentes::executar(&self.defs, &mut self.cena, std::mem::take(&mut self.fila));
            self.erros.extend(r.erros);
            self.sons.extend(r.emitidos);
            evs.extend(r.eventos);
        }
        let et = regras::Etiquetas::de_cena(&self.cena);
        let s = regras::aplicar(&self.regras, &mut self.cena, &et, &evs).expect("regras");
        self.erros.extend(s.erros);
        self.tintas.extend(s.tintas.iter().copied());
        self.efeitos.extend(s.efeitos.iter().copied());
        self.fila.extend(s.chamadas.iter().cloned());
        self.sons.extend(s.emitidos);
        if !s.destruidos.is_empty() || a.destruiu {
            self.cena.flush();
        }
        let ss = self
            .scripts
            .passo(&mut self.cena, pacote::DT_PASSO, &evs, false);
        self.erros.extend(ss.erros);
        for n in self.quests.passo(&mut self.cena) {
            self.extras
                .push(("componente".into(), json!({"nome": n, "entidade": 0})));
        }
    }

    fn var(&mut self, nome: &str) -> f64 {
        self.cena.var_ler(nome).unwrap().as_f64().unwrap()
    }

    fn id(&self, nome: &str) -> u64 {
        self.cena
            .find(nome)
            .unwrap_or_else(|| panic!("sem {nome}"))
            .id
    }

    /// Põe o jogador em cima de um objeto (para ele "tocar") e roda alguns passos.
    fn ir_ate(&mut self, nome: &str) {
        let alvo = self.id(nome);
        let (x, y) = (
            self.cena.numero(alvo, "Transform", "x").unwrap(),
            self.cena.numero(alvo, "Transform", "y").unwrap(),
        );
        let j = self.id("jogador");
        self.cena.definir_numero(j, "Transform", "x", x);
        self.cena.definir_numero(j, "Transform", "y", y);
        for _ in 0..3 {
            self.passo();
        }
    }

    fn dialogo(&mut self, nome: &str) {
        self.extras
            .push(("componente".into(), json!({"nome": nome, "entidade": 0})));
        self.passo();
    }
}

#[test]
fn carrega_e_roda_sem_erro_com_inimigos_e_scripts() {
    let mut j = Jogo::novo();
    for _ in 0..600 {
        j.passo();
    }
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    assert_eq!(j.var("fim"), 0.0);
}

#[test]
fn vitoria_registra_a_pontuacao_no_placar_e_no_melhor() {
    let mut j = Jogo::novo();
    j.dialogo("dialogo.aceitou");
    assert_eq!(j.var("quest_cristais"), 1.0);
    j.ir_ate("zona_ruina");
    assert_eq!(j.var("ruina"), 1.0);
    for i in 1..=5 {
        j.ir_ate(&format!("cristal{i}"));
    }
    assert_eq!(j.var("item_cristal"), 5.0);
    for _ in 0..3 {
        j.passo();
    }
    assert_eq!(j.var("quest_cristais"), 2.0);
    assert_eq!(j.var("altar_ativo"), 1.0);
    j.ir_ate("altar");
    assert_eq!(j.var("fim"), 1.0);
    for _ in 0..4 {
        j.passo();
    }
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    let placar = &j.cena.estado["dados"]["placar"];
    assert_eq!(placar.as_array().map(Vec::len), Some(1), "{placar}");
    let pontos = j.var("pontuacao");
    assert!(pontos >= 500.0, "5 cristais valem 500: {pontos}");
    assert_eq!(j.var("melhor"), pontos);
}

#[test]
fn altar_antes_dos_cristais_nao_vence() {
    let mut j = Jogo::novo();
    j.ir_ate("altar");
    assert_eq!(j.var("fim"), 0.0);
}

#[test]
fn lobo_tira_vida_uma_vez_e_a_imunidade_passa() {
    let mut j = Jogo::novo();
    j.ir_ate("lobo1");
    let depois = j.var("vida");
    assert_eq!(
        depois, 4.0,
        "um golpe só, mesmo com vários passos encostado"
    );
    assert_eq!(j.var("imune"), 1.0);
    j.ir_ate("anciao"); // foge do lobo
    for _ in 0..90 {
        j.passo();
    }
    assert_eq!(j.var("imune"), 0.0, "1,2 s depois pode apanhar de novo");
}

#[test]
fn sem_vida_o_jogo_termina_em_derrota() {
    let mut j = Jogo::novo();
    j.cena.var_definir("vida", &json!(0)).unwrap();
    j.passo();
    j.passo();
    assert_eq!(j.var("fim"), 2.0);
}

#[test]
fn comprar_pocao_gasta_3_moedas_ou_avisa() {
    let mut j = Jogo::novo();
    j.dialogo("dialogo.comprar");
    assert_eq!(j.var("aviso"), 1.0, "sem moedas");
    assert_eq!(j.var("item_pocao"), 0.0);
    j.cena.var_definir("item_moeda", &json!(4)).unwrap();
    j.dialogo("dialogo.comprar");
    assert_eq!(j.var("item_moeda"), 1.0);
    assert_eq!(j.var("item_pocao"), 1.0);
}

#[test]
fn o_jogador_anda_de_verdade_e_na_diagonal_nao_corre_mais() {
    let mut j = Jogo::novo();
    let id = j.id("jogador");
    let x0 = j.cena.numero(id, "Transform", "x").unwrap();
    j.cena.entrada = (1.0, 0.0);
    for _ in 0..30 {
        j.passo();
    }
    let x1 = j.cena.numero(id, "Transform", "x").unwrap();
    assert!(x1 - x0 > 40.0, "andou só {}", x1 - x0);
    let (xa, ya) = (x1, j.cena.numero(id, "Transform", "y").unwrap());
    j.cena.entrada = (1.0, 1.0);
    for _ in 0..30 {
        j.passo();
    }
    let dx = j.cena.numero(id, "Transform", "x").unwrap() - xa;
    let dy = j.cena.numero(id, "Transform", "y").unwrap() - ya;
    assert!(
        (dx * dx + dy * dy).sqrt() < 100.0,
        "diagonal rápida demais: {dx} {dy}"
    );
}

#[test]
fn npcs_falam_pelo_componente_falar_e_o_dialogo_depende_da_missao() {
    use player_nativo::falar::{Entrada, Falar};
    let mut j = Jogo::novo();
    let mut f = Falar::novo();
    let tecla = Entrada {
        tecla: true,
        ..Entrada::default()
    };
    j.ir_ate("anciao");
    assert_eq!(
        f.passo(&mut j.cena, Entrada::default()),
        None,
        "chegar perto não abre"
    );
    assert_eq!(
        j.cena.var_ler("falar_perto").unwrap(),
        json!(true),
        "mostra a dica"
    );
    assert_eq!(f.passo(&mut j.cena, tecla), Some("anciao".into()));
    j.dialogo("dialogo.aceitou");
    assert_eq!(
        f.passo(&mut j.cena, tecla),
        Some("anciao_dica".into()),
        "missão ativa"
    );
    j.ir_ate("mercador");
    assert_eq!(f.passo(&mut j.cena, tecla), Some("mercador".into()));
    // clicar (tocar) no próprio NPC também chama
    let m = j.id("mercador");
    let (x, y) = (
        j.cena.numero(m, "Transform", "x").unwrap(),
        j.cena.numero(m, "Transform", "y").unwrap(),
    );
    let toque = Entrada {
        toque: Some((x + 5.0, y)),
        ..Entrada::default()
    };
    assert_eq!(f.passo(&mut j.cena, toque), Some("mercador".into()));
}

#[test]
fn o_jogo_vitrine_declara_filtros_que_acompanham_as_variaveis() {
    let j = Jogo::novo();
    let f = player_nativo::filtros::ler(&j.cena.estado).expect("filtros válidos");
    assert!(!f.vazio(), "o jogo usa vinheta, noite e tom de dano");
    let itens = f.desenhar(&j.cena.estado, (800.0, 450.0));
    assert!(!itens.is_empty(), "a vinheta sempre aparece");
}

fn tocar_todos(j: &mut Jogo, base: &str, n: usize) {
    for i in 1..=n {
        j.ir_ate(&format!("{base}{i}"));
    }
}

#[test]
fn missao_dos_coelhos_paga_oito_moedas() {
    let mut j = Jogo::novo();
    assert_eq!(j.var("quest_coelhos"), 0.0);
    j.dialogo("dialogo.aceitou_coelhos");
    assert_eq!(j.var("quest_coelhos"), 1.0);
    tocar_todos(&mut j, "coelho", 3);
    for _ in 0..3 {
        j.passo();
    }
    assert_eq!(j.var("item_coelho"), 3.0);
    assert_eq!(j.var("quest_coelhos"), 2.0);
    assert_eq!(
        j.var("item_moeda"),
        3.0 + 8.0,
        "3 das capturas + 8 da recompensa"
    );
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

#[test]
fn missao_dos_cogumelos_da_uma_pocao() {
    let mut j = Jogo::novo();
    j.dialogo("dialogo.aceitou_cogumelos");
    assert_eq!(j.var("quest_cogumelos"), 1.0);
    tocar_todos(&mut j, "cogumelo_item", 4);
    for _ in 0..3 {
        j.passo();
    }
    assert_eq!(j.var("item_cogumelo"), 4.0);
    assert_eq!(j.var("quest_cogumelos"), 2.0);
    assert_eq!(j.var("item_pocao"), 1.0);
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

#[test]
fn bau_so_abre_depois_de_o_mercador_contar_do_tesouro() {
    use player_nativo::falar::{Entrada, Falar};
    let mut j = Jogo::novo();
    let mut f = Falar::novo();
    let tecla = Entrada {
        tecla: true,
        ..Entrada::default()
    };
    j.ir_ate("bau");
    assert_eq!(f.passo(&mut j.cena, tecla).as_deref(), Some("bau_trancado"));
    j.dialogo("dialogo.aceitou_tesouro");
    assert_eq!(j.var("quest_tesouro"), 1.0);
    j.ir_ate("bau");
    assert_eq!(f.passo(&mut j.cena, tecla).as_deref(), Some("bau_abrir"));
    j.dialogo("dialogo.bau");
    for _ in 0..3 {
        j.passo();
    }
    assert_eq!(j.var("bau_aberto"), 1.0);
    assert_eq!(j.var("quest_tesouro"), 2.0);
    assert_eq!(j.var("item_moeda"), 15.0);
    j.ir_ate("bau");
    assert_eq!(f.passo(&mut j.cena, tecla).as_deref(), Some("bau_vazio"));
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

#[test]
fn arvores_sao_props_que_esmaecem_e_as_soltas_tem_hitbox_no_tronco() {
    let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("pacote");
    let esmaece = pk
        .sprites
        .iter()
        .flatten()
        .filter(|s| s.esmaecer.is_some())
        .count();
    assert!(
        esmaece > 150,
        "copas, pilares e estátuas esmaecem: {esmaece}"
    );
    let arvores_com_corpo = (1..400)
        .filter_map(|i| pk.cena.find(&format!("arvore{i}")))
        .filter(|e| e.componente("Body").is_some())
        .count();
    assert!(
        arvores_com_corpo >= 30,
        "árvores soltas bloqueiam só no tronco: {arvores_com_corpo}"
    );
    let jogador = pk.cena.find("jogador").unwrap();
    let corpo = jogador.componente("Body").unwrap();
    assert_eq!(corpo["h"], 10, "o corpo do jogador fica só nos pés");
}

/// Põe um lobo parado `dx` pixels a leste do jogador (IA desligada: o teste mede só a arma).
fn lobo_a_leste(j: &mut Jogo, dx: f64) -> u64 {
    let lobo = j.id("lobo1");
    let jog = j.id("jogador");
    let (x, y) = (
        j.cena.numero(jog, "Transform", "x").unwrap(),
        j.cena.numero(jog, "Transform", "y").unwrap(),
    );
    j.cena.definir_numero(lobo, "Transform", "x", x + dx);
    j.cena.definir_numero(lobo, "Transform", "y", y);
    lobo
}

#[test]
fn espada_derruba_o_lobo_com_knockback_e_conta_para_a_missao() {
    let mut j = Jogo::novo();
    for _ in 0..3 {
        j.passo();
    }
    assert_eq!(j.cena.var_ler("arma_atual").unwrap(), json!("espada"));
    let lobo = lobo_a_leste(&mut j, 24.0);
    j.cena.var_definir("botao_atacar", &json!(true)).unwrap();
    let mut empurrado = false;
    for _ in 0..900 {
        j.passo();
        if j.cena.get(lobo).is_none() {
            break;
        }
        let vx = j.cena.numero(lobo, "Velocity", "vx").unwrap_or(0.0);
        empurrado |= vx > 150.0;
    }
    assert!(
        j.cena.get(lobo).is_none(),
        "3 golpes de dano 1 derrubam o lobo (vida 3)"
    );
    assert!(empurrado, "o golpe empurra o lobo para longe");
    assert_eq!(j.var("lobos_abatidos"), 1.0);
    assert!(j.sons.iter().any(|s| s == "golpe"));
    assert!(j.sons.iter().any(|s| s == "morte"));
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

#[test]
fn pistola_acerta_de_longe_gasta_municao_e_recarrega() {
    let mut j = Jogo::novo();
    for _ in 0..3 {
        j.passo();
    }
    j.cena
        .var_definir("botao_trocar_arma", &json!(true))
        .unwrap();
    j.passo();
    j.cena
        .var_definir("botao_trocar_arma", &json!(false))
        .unwrap();
    j.passo();
    assert_eq!(j.cena.var_ler("arma_atual").unwrap(), json!("pistola"));
    assert_eq!(j.var("arma_municao"), 8.0);
    for _ in 0..20 {
        j.passo();
    }
    let lobo = lobo_a_leste(&mut j, 150.0);
    j.cena.var_definir("botao_atacar", &json!(true)).unwrap();
    for _ in 0..8 {
        j.passo();
    }
    j.cena.var_definir("botao_atacar", &json!(false)).unwrap();
    for _ in 0..40 {
        j.passo();
    }
    let vida_ou_morto = j
        .cena
        .get(lobo)
        .and_then(|_| j.cena.numero(lobo, "vida", "atual"));
    assert!(
        vida_ou_morto.is_none_or(|v| v < 3.0),
        "a bala acertou de longe: {vida_ou_morto:?}"
    );
    assert!(j.var("arma_municao") < 8.0);
    assert!(j.sons.iter().any(|s| s == "tiro"));
    // esvazia o pente e espera a recarga
    j.cena.var_definir("botao_atacar", &json!(true)).unwrap();
    for _ in 0..200 {
        j.passo();
        if j.cena.var_ler("arma_recarregando").unwrap() == json!(true) {
            break;
        }
    }
    j.cena.var_definir("botao_atacar", &json!(false)).unwrap();
    assert_eq!(j.cena.var_ler("arma_recarregando").unwrap(), json!(true));
    for _ in 0..90 {
        j.passo();
    }
    assert_eq!(j.var("arma_municao"), 8.0, "recarregou sozinha");
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

#[test]
fn espingarda_atira_em_leque_e_balas_somem_no_alcance() {
    let mut j = Jogo::novo();
    for _ in 0..3 {
        j.passo();
    }
    for _ in 0..2 {
        j.cena
            .var_definir("botao_trocar_arma", &json!(true))
            .unwrap();
        j.passo();
        j.cena
            .var_definir("botao_trocar_arma", &json!(false))
            .unwrap();
        j.passo();
    }
    assert_eq!(j.cena.var_ler("arma_atual").unwrap(), json!("espingarda"));
    for _ in 0..20 {
        j.passo();
    }
    let antes = j.cena.len();
    j.cena.var_definir("botao_atacar", &json!(true)).unwrap();
    j.passo();
    j.cena.var_definir("botao_atacar", &json!(false)).unwrap();
    assert_eq!(j.cena.len(), antes + 5, "5 balas por tiro");
    for _ in 0..240 {
        j.passo();
    }
    assert_eq!(
        j.cena.len(),
        antes,
        "as balas somem ao passar do alcance ou bater em algo"
    );
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

#[test]
fn dano_do_lobo_tinge_pisca_e_pede_vinheta() {
    let mut j = Jogo::novo();
    let jog = j.id("jogador");
    j.ir_ate("lobo1");
    assert!(
        j.efeitos
            .iter()
            .any(|e| matches!(e.tipo, player_nativo::efeitos::Tipo::Vinheta { .. })),
        "vinheta vermelha"
    );
    let ao_jogador = |f: fn(&player_nativo::tintas::Pedido) -> bool| {
        j.tintas.iter().any(|(id, p)| *id == jog && f(p))
    };
    assert!(ao_jogador(|p| matches!(
        p,
        player_nativo::tintas::Pedido::Tingir { .. }
    )));
    assert!(ao_jogador(|p| matches!(
        p,
        player_nativo::tintas::Pedido::Piscar { .. }
    )));
}

#[test]
fn moeda_e_coletavel_com_ima_e_vira_item() {
    let mut j = Jogo::novo();
    assert_eq!(j.var("item_moeda"), 0.0);
    j.ir_ate("moeda1");
    for _ in 0..30 {
        j.passo();
    }
    assert_eq!(j.var("item_moeda"), 1.0, "uma moeda, uma vez só");
    assert!(j.sons.iter().any(|s| s == "moeda"));
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}

#[test]
fn machado_do_chao_vira_arma_do_jogador_e_a_mira_livre_atira() {
    let mut j = Jogo::novo();
    let sv = |j: &mut Jogo, v: &str| j.cena.var_ler(v).unwrap();
    assert_eq!(
        sv(&mut j, "arma_atual"),
        json!(""),
        "ainda não usou nenhuma arma"
    );
    j.ir_ate("machado");
    for _ in 0..5 {
        j.passo();
    }
    assert!(j.erros.is_empty(), "{:?}", j.erros);
    assert_eq!(
        sv(&mut j, "arma_atual"),
        json!("machado"),
        "pegou e equipou"
    );
    assert_eq!(sv(&mut j, "arma_nome"), json!("Machado"));
    assert!(j.cena.find("machado").is_none(), "o objeto sumiu do chão");
    // Troca até a pistola e atira só mexendo o joystick de mira (sem apertar atacar).
    let mut achou = false;
    for _ in 0..6 {
        j.cena
            .var_definir("botao_trocar_arma", &json!(true))
            .unwrap();
        j.passo();
        j.cena
            .var_definir("botao_trocar_arma", &json!(false))
            .unwrap();
        j.passo();
        if sv(&mut j, "arma_atual") == json!("pistola") {
            achou = true;
            break;
        }
    }
    assert!(achou, "chegou na pistola");
    for _ in 0..30 {
        j.passo();
    }
    assert_eq!(sv(&mut j, "arma_municao"), json!(8));
    j.cena.var_definir("mira_x", &json!(0.0)).unwrap();
    j.cena.var_definir("mira_y", &json!(1.0)).unwrap();
    j.cena.var_definir("mirando", &json!(true)).unwrap();
    j.passo();
    j.passo();
    assert_eq!(sv(&mut j, "arma_municao"), json!(7), "atirou ao mirar");
    assert!(j.erros.is_empty(), "{:?}", j.erros);
}
