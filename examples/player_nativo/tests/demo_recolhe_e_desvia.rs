//! O pacote de exemplo "Recolhe e Desvia" carrega, passa pelas regras e é jogável sem SDL.
use player_nativo::animacao_sprite::{quadro_atual, Folha};
use player_nativo::{hud_jogo, pacote, regras, scripts::Scripts};
use runtime_core::Cena;
use std::path::Path;

const PASTA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/jogos/recolhe-e-desvia");
const TELA: (f64, f64) = pacote::TELA;

fn passo(cena: &mut Cena, r: &[regras::Regra], et: &regras::Etiquetas) -> bool {
    cena.avancar(pacote::DT_PASSO, TELA).expect("passo");
    let evs = cena.eventos_pendentes();
    let s = regras::aplicar(r, cena, et, &evs).expect("regras");
    if !s.destruidos.is_empty() {
        cena.flush();
    }
    s.parar
}

fn numero(cena: &mut Cena, v: &str) -> f64 {
    cena.var_ler(v).unwrap().as_f64().unwrap()
}

#[test]
fn carrega_com_regras_e_hud_validos() {
    let pk = pacote::carregar_pasta(Path::new(PASTA)).expect("pacote");
    let r = regras::ler(&pk.cena.estado).expect("regras");
    assert_eq!(r.len(), 4);
    assert_eq!(hud_jogo::ler(&pk.cena.estado).expect("hud").len(), 5);
    assert_eq!(pk.visuais.len(), pk.cena.len());
    // Todo `emitir` da demo tem som cadastrado e decodificável.
    let nomes: Vec<&str> = pk.sons.iter().map(|(n, _)| n.as_str()).collect();
    for esperado in ["moeda", "dano", "vitoria", "derrota"] {
        assert!(nomes.contains(&esperado), "falta som {esperado}");
    }
    assert!(pk.sons.iter().all(|(_, s)| !s.amostras.is_empty()));
    assert_eq!(pk.fontes.len(), 1, "o HUD da demo usa uma fonte TTF");
}

#[test]
fn jogador_andando_para_a_direita_coleta_a_moeda_do_caminho() {
    let mut pk = pacote::carregar_pasta(Path::new(PASTA)).unwrap();
    let r = regras::ler(&pk.cena.estado).unwrap();
    let et = regras::Etiquetas::de_cena(&pk.cena);
    let antes = pk.cena.len();
    pk.cena.entrada = (1.0, 0.0);
    for _ in 0..90 {
        passo(&mut pk.cena, &r, &et);
    }
    assert!(numero(&mut pk.cena, "pontos") >= 1.0);
    assert!(pk.cena.len() < antes);
}

#[test]
fn partida_longa_nao_quebra_e_respeita_os_limites() {
    let mut pk = pacote::carregar_pasta(Path::new(PASTA)).unwrap();
    let r = regras::ler(&pk.cena.estado).unwrap();
    let et = regras::Etiquetas::de_cena(&pk.cena);
    let antes = pk.cena.len();
    for i in 0..3600 {
        // zigue-zague para varrer a arena
        pk.cena.entrada = match (i / 120) % 4 {
            0 => (1.0, 0.0),
            1 => (0.0, 1.0),
            2 => (-1.0, 0.0),
            _ => (0.0, -1.0),
        };
        passo(&mut pk.cena, &r, &et);
    }
    let (p, v) = (
        numero(&mut pk.cena, "pontos"),
        numero(&mut pk.cena, "vidas"),
    );
    assert!((0.0..=10.0).contains(&p), "pontos {p}");
    assert!((-6.0..=3.0).contains(&v), "vidas {v}");
    assert!(pk.cena.len() <= antes);
    // câmera segue e fica dentro da arena
    let cam = &pk.cena.estado["camera"];
    let (x, y) = (cam["x"].as_f64().unwrap(), cam["y"].as_f64().unwrap());
    assert!(
        (0.0..=1200.0).contains(&x) && (0.0..=675.0).contains(&y),
        "{x},{y}"
    );
}

#[test]
fn juntar_dez_moedas_vence_e_para() {
    let mut pk = pacote::carregar_pasta(Path::new(PASTA)).unwrap();
    let r = regras::ler(&pk.cena.estado).unwrap();
    let et = regras::Etiquetas::de_cena(&pk.cena);
    // Atalho de teste: coloca o jogador em cima de cada moeda, uma por vez (gatilho a cada passo).
    let moedas: Vec<u64> = pk
        .cena
        .ids()
        .into_iter()
        .filter(|&id| et.tem(id, "moeda"))
        .collect();
    assert_eq!(moedas.len(), 10);
    let jogador = pk.cena.find("jogador").unwrap().id;
    let mut parou = false;
    for m in moedas {
        let (x, y) = pk
            .cena
            .get(m)
            .unwrap()
            .componente("Transform")
            .map_or((0.0, 0.0), |t| {
                (t["x"].as_f64().unwrap(), t["y"].as_f64().unwrap())
            });
        pk.cena.definir_numero(jogador, "Transform", "x", x);
        pk.cena.definir_numero(jogador, "Transform", "y", y);
        for _ in 0..3 {
            parou |= passo(&mut pk.cena, &r, &et);
        }
    }
    assert!(parou, "a 10ª moeda devia parar o jogo");
    assert_eq!(pk.cena.var_ler("venceu").unwrap(), serde_json::json!(true));
}

#[test]
fn moedas_e_jogador_usam_folhas_de_sprites_animadas() {
    let mut pk = pacote::carregar_pasta(Path::new(PASTA)).unwrap();
    let com_folha: Vec<_> = pk.sprites.iter().flatten().collect();
    assert_eq!(com_folha.len(), 11, "10 moedas + jogador");
    for s in &com_folha {
        let (qw, qh) = s.quadro.expect("cada sprite da demo é uma folha");
        let (info, _) = pk.assets.obter(&s.arquivo).expect("asset");
        let f = Folha::nova(info.largura, info.altura, qw, qh).expect("folha");
        assert!(f.colunas >= 4, "{}", s.arquivo);
    }
    // A animação avança sozinha: depois de meio segundo o quadro do jogador mudou.
    let id = pk.cena.find("jogador").expect("jogador").id;
    let inicio = quadro_atual(pk.cena.get(id).unwrap());
    for _ in 0..30 {
        pk.cena.avancar(pacote::DT_PASSO, TELA).unwrap();
    }
    let depois = quadro_atual(pk.cena.get(id).unwrap());
    assert_ne!(inicio, depois, "quadro devia ter avançado");
}

#[test]
fn moedas_flutuam_por_script_sem_erro() {
    let mut pk = pacote::carregar_pasta(Path::new(PASTA)).unwrap();
    assert_eq!(pk.scripts.len(), 1, "um único arquivo serve às 10 moedas");
    let mut sc = Scripts::novo(&pk.scripts, &pk.cena).expect("scripts");
    let moeda = pk.cena.find("moeda_1").expect("moeda").id;
    let y0 = pk.cena.numero(moeda, "Transform", "y").unwrap();
    let mut mudou = false;
    for _ in 0..60 {
        pk.cena.avancar(pacote::DT_PASSO, TELA).unwrap();
        let s = sc.passo(&mut pk.cena, pacote::DT_PASSO, &[]);
        assert!(s.erros.is_empty(), "{:?}", s.erros);
        let y = pk.cena.numero(moeda, "Transform", "y").unwrap();
        assert!((y - y0).abs() <= 3.01, "y {y} saiu da faixa de y0 {y0}");
        mudou |= (y - y0).abs() > 0.5;
    }
    assert!(mudou, "a moeda devia ter se mexido");
}
