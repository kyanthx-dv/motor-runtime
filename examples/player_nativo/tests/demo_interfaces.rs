//! Exemplo `exemplo-interfaces`: loja que congela o jogo, troca de interface e troca de cena com cortina e círculo.
use player_nativo::efeitos::{Sentido, TipoTransicao};
use player_nativo::{interfaces, pacote, regras};
use serde_json::json;
use std::path::Path;

fn pasta() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("jogos/exemplo-interfaces")
}

struct Jogo {
    p: pacote::Pacote,
    regras: Vec<regras::Regra>,
    telas: interfaces::Gerente,
    eventos: Vec<String>,
}

impl Jogo {
    fn abrir() -> Jogo {
        let p = pacote::carregar_pasta(&pasta()).expect("exemplo-interfaces carrega");
        let regras = regras::ler(&p.cena.estado).unwrap();
        let telas = interfaces::Gerente::novo(interfaces::ler(&p.cena.estado).unwrap().nomeadas);
        Jogo {
            p,
            regras,
            telas,
            eventos: Vec::new(),
        }
    }

    /// Um clique num elemento (mais os eventos de interface pendentes), como o player faz num passo.
    fn clicar(&mut self, id: &str) -> regras::Saida {
        let mut evs = vec![("ui".to_string(), json!({"nome": id, "tipo": "clicou"}))];
        evs.extend(
            self.eventos
                .drain(..)
                .map(|n| ("componente".to_string(), json!({"nome": n, "entidade": 0}))),
        );
        let etiquetas = regras::Etiquetas::de_cena(&self.p.cena);
        let saida = regras::aplicar(&self.regras, &mut self.p.cena, &etiquetas, &evs).unwrap();
        for pedido in &saida.interfaces {
            self.eventos.extend(self.telas.pedir(pedido).unwrap());
        }
        saida
    }

    fn num(&mut self, v: &str) -> f64 {
        self.p.cena.var_ler(v).unwrap().as_f64().unwrap()
    }
}

#[test]
fn abrir_comprar_trocar_e_fechar_a_loja() {
    let mut j = Jogo::abrir();
    assert!(!j.telas.congela());
    j.clicar("abrir_loja");
    assert!(j.telas.aberta("loja") && j.telas.congela());
    j.clicar("comprar");
    assert_eq!(j.num("moedas"), 40.0);
    assert_eq!(j.num("pocoes"), 1.0);
    assert_eq!(j.num("visitas"), 1.0);
    j.clicar("abrir_ajuda");
    assert!(j.telas.aberta("ajuda") && !j.telas.aberta("loja"));
    j.clicar("voltar_loja");
    j.clicar("fechar_loja");
    assert!(!j.telas.congela() && j.telas.abertas().is_empty());
}

#[test]
fn as_cenas_trocam_com_cortina_e_circulo() {
    let mut j = Jogo::abrir();
    let ida = j.clicar("ir_fase2");
    assert_eq!(ida.ir_para.as_deref(), Some("fase2"));
    assert_eq!(
        ida.transicao.unwrap().tipo,
        TipoTransicao::Cortina(Sentido::Esq)
    );
    let f2 = pacote::carregar_pasta_cena(&pasta(), Some("fase2")).expect("fase2 carrega");
    interfaces::ler(&f2.cena.estado).unwrap();
    let volta = regras::ler(&f2.cena.estado).unwrap();
    let mut cena = f2.cena;
    let etiquetas = regras::Etiquetas::de_cena(&cena);
    let evs = [(
        "ui".to_string(),
        json!({"nome": "voltar", "tipo": "clicou"}),
    )];
    let s = regras::aplicar(&volta, &mut cena, &etiquetas, &evs).unwrap();
    assert_eq!(s.transicao.unwrap().tipo, TipoTransicao::Circulo);
}
