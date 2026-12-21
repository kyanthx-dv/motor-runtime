//! Casos que o JS não consegue expressar em vetores (ele não distingue `5` de `5.0`) ou que são
//! estreitamentos deliberados do contrato (veja "Divergências assumidas" em contracts/CONTRATO.md).

use runtime_core::{Cena, Codigo, ModoGrade};
use serde_json::Value;

fn json(s: &str) -> Value {
    serde_json::from_str(s).expect("JSON de teste")
}

fn codigo(c: &mut Cena, s: &str) -> Option<Codigo> {
    c.create(&json(s)).err().map(|e| e.codigo)
}

#[test]
fn cinco_ponto_zero_e_inteiro() {
    let mut c = Cena::nova();
    assert_eq!(c.create(&json(r#"{"id":5.0,"nome":"a"}"#)), Ok(5));
    assert_eq!(c.proximo_id(), 6);
    assert_eq!(
        c.create(&json(r#"{"id":5}"#)).unwrap_err().codigo,
        Codigo::IdDuplicado
    );
}

#[test]
fn ids_fora_do_intervalo_seguro_sao_recusados() {
    let mut c = Cena::nova();
    assert_eq!(
        codigo(&mut c, r#"{"id":9007199254740992}"#),
        Some(Codigo::IdInvalido)
    );
    assert_eq!(codigo(&mut c, r#"{"id":1e300}"#), Some(Codigo::IdInvalido));
    assert_eq!(
        c.create(&json(r#"{"id":9007199254740991}"#)),
        Ok(9007199254740991)
    );
}

#[test]
fn nome_nao_textual_e_recusado() {
    let mut c = Cena::nova();
    assert_eq!(codigo(&mut c, r#"{"nome":5}"#), Some(Codigo::NomeInvalido));
    // nomes "falsos" do JS viram texto vazio
    assert_eq!(
        c.create(&json(r#"{"nome":0}"#))
            .map(|id| c.get(id).unwrap().nome.clone()),
        Ok(String::new())
    );
}

#[test]
fn lista_nao_e_dados_de_entidade() {
    let mut c = Cena::nova();
    assert_eq!(codigo(&mut c, "[]"), Some(Codigo::CreateDadosInvalidos));
}

#[test]
fn tamanho_de_texto_conta_unidades_utf16_como_o_js() {
    let mut c = Cena::nova();
    // cada emoji vale 2 unidades em JS: 100 emojis = 200 (aceito), 101 = 202 (recusado)
    let attr = |n: usize| format!(r#"{{"Attr":{{"a":"{}"}}}}"#, "😀".repeat(n));
    assert_eq!(codigo(&mut c, &attr(100)), None);
    assert_eq!(codigo(&mut c, &attr(101)), Some(Codigo::AttrInvalido));
    let etiqueta = |n: usize| format!(r#"{{"Etiquetas":["{}"]}}"#, "😀".repeat(n));
    assert_eq!(codigo(&mut c, &etiqueta(15)), None);
    assert_eq!(
        codigo(&mut c, &etiqueta(16)),
        Some(Codigo::EtiquetasInvalido)
    );
}

#[test]
fn contador_avanca_mesmo_quando_a_validacao_recusa() {
    let mut c = Cena::nova();
    assert_eq!(
        codigo(&mut c, r#"{"Transform":{"x":"a","y":0}}"#),
        Some(Codigo::TransformInvalido)
    );
    assert_eq!(c.proximo_id(), 2);
    assert_eq!(c.create(&json("{}")), Ok(2));
}

#[test]
fn query_continua_correta_com_mais_de_128_nomes_de_componente() {
    // Acima de 128 nomes distintos o índice de bits é desligado e a query usa o caminho lento: mesmo resultado.
    let mut c = Cena::nova();
    for i in 0..130 {
        c.create(&json(&format!(r#"{{"A":1,"C{i}":{{}}}}"#)))
            .unwrap();
    }
    assert_eq!(c.query(&["A"]).len(), 130);
    assert_eq!(c.query(&["C129"]), vec![130]);
    assert_eq!(c.query(&["A", "C0"]), vec![1]);
    assert!(c.query(&["Nada"]).is_empty());
    c.create(&json(r#"{"Modelo":{}}"#)).unwrap();
    c.jogando = true;
    assert_eq!(c.query(&["Modelo"]), Vec::<u64>::new());
    c.clear();
    c.create(&json(r#"{"Z":1}"#)).unwrap();
    assert_eq!(c.query(&["Z"]), vec![1]);
}

#[test]
fn numero_e_definir_numero() {
    let mut c = Cena::nova();
    let id = c
        .create(&json(
            r#"{"Transform":{"x":1,"y":2,"escala":2},"Pai":{"id":9},"Attr":{"a":1,"b":"t"}}"#,
        ))
        .unwrap();
    assert_eq!(c.numero(id, "Transform", "x"), Some(1.0));
    assert_eq!(c.numero(id, "Transform", "z"), None);
    assert_eq!(c.numero(id, "Attr", "b"), None);
    assert!(c.definir_numero(id, "Transform", "x", 5.5));
    assert_eq!(c.numero(id, "Transform", "x"), Some(5.5));
    assert!(
        !c.definir_numero(id, "Transform", "z", 1.0),
        "campo inexistente"
    );
    assert!(
        !c.definir_numero(id, "Transform", "x", f64::NAN),
        "não finito"
    );
    assert!(
        !c.definir_numero(id, "Transform", "escala", 3.0),
        "escala tem regra própria"
    );
    assert!(
        !c.definir_numero(id, "Pai", "id", 3.0),
        "Pai.id alimenta o índice"
    );
    assert!(
        !c.definir_numero(id, "Attr", "b", 3.0),
        "só campos que já são número"
    );
    assert!(
        !c.definir_numero(99, "Transform", "x", 1.0),
        "entidade inexistente"
    );
}

#[test]
fn campos_tipados_voltam_ao_json_e_sobrevivem_ao_clonar() {
    let mut c = Cena::nova();
    let id = c
        .create(&json(
            r#"{"Transform":{"x":1,"y":2,"escala":2,"px":9},"Velocity":{"vx":3,"vy":4}}"#,
        ))
        .unwrap();
    c.para_cada_movel(|_, p, v| {
        p.0 += v.0;
        p.1 += v.1;
    });
    let e = c.get(id).unwrap().para_json();
    assert_eq!(e["Transform"]["x"].as_f64(), Some(4.0));
    assert_eq!(e["Transform"]["y"].as_f64(), Some(6.0));
    assert_eq!(e["Transform"]["escala"].as_f64(), Some(2.0));
    assert_eq!(e["Transform"]["px"].as_f64(), Some(9.0));
    assert_eq!(e["Velocity"]["vx"].as_f64(), Some(3.0));
    let copia = c.clonar(id, &json(r#"{"x":50}"#)).unwrap();
    assert_eq!(c.numero(copia, "Transform", "x"), Some(50.0));
    assert_eq!(c.numero(copia, "Transform", "y"), Some(6.0));
    assert_eq!(c.numero(copia, "Velocity", "vy"), Some(4.0));
    assert!(c.definir_numero(copia, "Velocity", "vy", 7.0));
    assert_eq!(
        c.get(copia).unwrap().componente("Velocity").unwrap()["vy"].as_f64(),
        Some(7.0)
    );
}

#[test]
fn laco_movel_ignora_modelo_quando_jogando_e_quem_nao_tem_os_dois() {
    let mut c = Cena::nova();
    c.create(&json(
        r#"{"Transform":{"x":0,"y":0},"Velocity":{"vx":1,"vy":1}}"#,
    ))
    .unwrap();
    c.create(&json(r#"{"Transform":{"x":0,"y":0}}"#)).unwrap();
    c.create(&json(
        r#"{"Modelo":{},"Transform":{"x":0,"y":0},"Velocity":{"vx":1,"vy":1}}"#,
    ))
    .unwrap();
    let mut vistos = Vec::new();
    c.para_cada_movel(|id, _, _| vistos.push(id));
    assert_eq!(vistos, vec![1, 3]);
    c.jogando = true;
    vistos.clear();
    c.para_cada_movel(|id, _, _| vistos.push(id));
    assert_eq!(vistos, vec![1]);
}

#[test]
fn lista_respeita_limite_de_1000_itens() {
    let mut c = Cena::nova();
    for i in 0..1000 {
        c.lista_adicionar("l", &Value::from(i as f64)).unwrap();
    }
    let e = c.lista_adicionar("l", &Value::from(1.0)).unwrap_err();
    assert_eq!(e.codigo.como_str(), "lista_cheia");
    assert_eq!(c.lista_tamanho("l"), 1000);
}

#[test]
fn lista_respeita_limite_de_50_listas() {
    let mut c = Cena::nova();
    for i in 0..50 {
        c.lista_garantir(&format!("l{i}")).unwrap();
    }
    let e = c.lista_garantir("outra").unwrap_err();
    assert_eq!(e.codigo.como_str(), "lista_limite");
    assert_eq!(c.lista_nomes().len(), 50);
}

// ---- Grade espacial da física: tem que dar EXATAMENTE o mesmo que a varredura de todos os pares ----

fn lcg(estado: &mut u64) -> f64 {
    *estado = estado
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*estado >> 11) as f64) / ((1u64 << 53) as f64)
}

/// Cena pseudoaleatória: paredes/chão grandes e fixos, rampa e sensor, mais `n` corpos de tamanhos e camadas variados.
fn cena_aleatoria(semente: u64, n: usize, grade: ModoGrade) -> Cena {
    let mut r = semente;
    let mut c = Cena::nova();
    c.fisica_grade = grade;
    c.estado = serde_json::from_str(r#"{"gravidade":{"x":0,"y":500}}"#).unwrap();
    let fixos = [
        r#"{"nome":"chao","Transform":{"x":300,"y":590},"Body":{"w":600,"h":20,"massa":0}}"#,
        r#"{"nome":"pe","Transform":{"x":-10,"y":300},"Body":{"w":20,"h":700,"massa":0}}"#,
        r#"{"nome":"pd","Transform":{"x":610,"y":300},"Body":{"w":20,"h":700,"massa":0}}"#,
        r#"{"nome":"rampa","Transform":{"x":400,"y":560},"Body":{"forma":"poligono","pontos":[[-90,25],[90,25],[90,-30]],"massa":0}}"#,
        r#"{"nome":"zona","Transform":{"x":120,"y":540},"Body":{"w":90,"h":50,"massa":0,"sensor":true}}"#,
        r#"{"nome":"gigante","Transform":{"x":300,"y":300},"Body":{"raio":250,"massa":0,"sensor":true}}"#,
    ];
    for t in fixos {
        c.create(&serde_json::from_str(t).unwrap()).unwrap();
    }
    for i in 0..n {
        let k = (lcg(&mut r) * 3.0).floor();
        let x = 20.0 + lcg(&mut r) * 560.0;
        let y = -300.0 + lcg(&mut r) * 500.0;
        let vx = lcg(&mut r) * 200.0 - 100.0;
        let vy = lcg(&mut r) * 100.0;
        let camada = ["a", "b", "padrao"][i % 3];
        let extra = if i % 7 == 0 {
            r#","colide":["a","padrao"]"#
        } else {
            ""
        };
        let corpo = match i % 4 {
            0 => format!(
                r#"{{"raio":{},"massa":{},"camada":"{camada}"{extra},"elasticidade":0.5}}"#,
                3.0 + k * 3.0,
                1.0 + k
            ),
            1 => format!(
                r#"{{"w":{},"h":{},"massa":{},"camada":"{camada}"{extra}}}"#,
                6.0 + k * 6.0,
                8.0 + k * 4.0,
                1.0 + k
            ),
            2 => format!(
                r#"{{"forma":"poligono","pontos":[[-5,-5],[7,-4],[0,8]],"massa":{},"camada":"{camada}"{extra}}}"#,
                1.0 + k
            ),
            _ => format!(
                r#"{{"raio":{},"massa":{},"sensor":{}}}"#,
                4.0 + k,
                1.0 + k,
                i % 8 == 3
            ),
        };
        let t = format!(
            r#"{{"nome":"c{i}","Transform":{{"x":{x},"y":{y}}},"Velocity":{{"vx":{vx},"vy":{vy}}},"Body":{corpo}}}"#
        );
        c.create(&serde_json::from_str(&t).unwrap()).unwrap();
    }
    c
}

fn instantaneo(c: &mut Cena) -> (String, Vec<String>) {
    let mut s = String::new();
    for id in c.query(&["Transform"]) {
        s.push_str(&format!(
            "{id}:{:?},{:?},{:?},{:?};",
            c.numero(id, "Transform", "x"),
            c.numero(id, "Transform", "y"),
            c.numero(id, "Velocity", "vx"),
            c.numero(id, "Velocity", "vy")
        ));
    }
    let ev = c
        .eventos_pendentes()
        .into_iter()
        .map(|(n, d)| format!("{n}{d:?}"))
        .collect();
    (s, ev)
}

#[test]
fn grade_da_fisica_e_identica_a_varredura_completa() {
    for (semente, n) in [
        (1u64, 60usize),
        (2, 120),
        (3, 250),
        (4, 400),
        (5, 90),
        (6, 700),
    ] {
        let mut a = cena_aleatoria(semente, n, ModoGrade::Sempre);
        let mut b = cena_aleatoria(semente, n, ModoGrade::Nunca);
        let mut auto = cena_aleatoria(semente, n, ModoGrade::Auto);
        for passo in 0..80 {
            a.passo(1.0 / 60.0, (800.0, 450.0)).unwrap();
            b.passo(1.0 / 60.0, (800.0, 450.0)).unwrap();
            auto.passo(1.0 / 60.0, (800.0, 450.0)).unwrap();
            let (sa, ea) = instantaneo(&mut a);
            let (sb, eb) = instantaneo(&mut b);
            let (sc, ec) = instantaneo(&mut auto);
            assert!(
                sc == sb && ec == eb,
                "semente {semente}, n {n}: modo Auto difere da varredura completa no passo {passo}"
            );
            assert!(
                sa == sb,
                "semente {semente}, n {n}: posições/velocidades diferem no passo {passo}"
            );
            assert!(
                ea == eb,
                "semente {semente}, n {n}: eventos diferem no passo {passo}"
            );
        }
    }
}

#[test]
fn tempo_respeita_limites_e_limpeza() {
    use runtime_core::Cena;
    let mut c = Cena::nova();
    for i in 0..5000 {
        c.depois(1.0, i).unwrap();
    }
    assert_eq!(
        c.depois(1.0, 5000).unwrap_err().codigo.como_str(),
        "tempo_limite"
    );
    c.limpar_tempo();
    c.depois(0.0, 1).unwrap();
    c.passo(1.0 / 60.0, (800.0, 450.0)).unwrap();
    let ev = c.eventos_pendentes();
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].0, "tempo");
}

#[test]
fn quadro_posicoes_plano_e_ordenado() {
    use runtime_core::quadro::CAMPOS_POSICAO;
    use runtime_core::Cena;
    use serde_json::{Map, Value};
    let mut c = Cena::nova();
    let mk = |nome: &str, x: f64, y: f64| {
        let mut t = Map::new();
        t.insert("x".into(), Value::from(x));
        t.insert("y".into(), Value::from(y));
        let mut m = Map::new();
        m.insert("nome".into(), Value::from(nome));
        m.insert("Transform".into(), Value::Object(t));
        Value::Object(m)
    };
    c.create(&mk("a", 1.0, 2.0)).unwrap();
    c.create(&mk("b", 3.0, 4.5)).unwrap();
    let mut sem = Map::new();
    sem.insert("nome".into(), Value::from("sem_transform"));
    c.create(&Value::Object(sem)).unwrap();
    let mut buf = Vec::new();
    c.quadro_posicoes(&mut buf);
    assert_eq!(CAMPOS_POSICAO, 3);
    assert_eq!(buf, vec![1.0, 1.0, 2.0, 2.0, 3.0, 4.5]);
    c.destroy(1);
    c.flush();
    c.quadro_posicoes(&mut buf);
    assert_eq!(buf, vec![2.0, 3.0, 4.5]);
}

#[test]
fn laco_fixo_segue_a_politica_do_engine_js() {
    use runtime_core::laco::{Avanco, DT};
    use runtime_core::Cena;
    let tela = (800.0, 450.0);
    let mut c = Cena::nova();
    // 1/120 s: nenhum passo; o seguinte completa um.
    let a = c.avancar(DT / 2.0, tela).unwrap();
    assert_eq!(a.passos, 0);
    assert!((a.fracao - 0.5).abs() < 1e-12);
    let a = c.avancar(DT / 2.0, tela).unwrap();
    assert_eq!(a.passos, 1);
    // 3 passos de uma vez.
    let a = c.avancar(DT * 3.0 + 1e-6, tela).unwrap();
    assert_eq!(a.passos, 3);
    assert_eq!(c.passos, 4);
    // 10 passos de atraso (0,1667 s): roda 5 e descarta o resto.
    let a = c.avancar(DT * 10.0, tela).unwrap();
    assert_eq!(
        a,
        Avanco {
            passos: 5,
            fracao: 0.0
        }
    );
    assert!((c.tempo_perdido() - DT * 5.0).abs() < 1e-5);
    // delta acima de maxDelta (0,25) é cortado e contado.
    let antes = c.tempo_perdido();
    let a = c.avancar(2.0, tela).unwrap();
    assert_eq!(a.passos, 5);
    assert!((c.tempo_perdido() - antes - (1.75 + 0.25 - 5.0 * DT)).abs() < 1e-5);
    assert!(c.avancar(f64::NAN, tela).is_err());
    assert!(c.avancar(-1.0, tela).is_err());
    assert!(c.definir_laco(0.0, 5).is_err());
}

#[test]
fn laco_por_passo_equivale_ao_quadro_inteiro() {
    use runtime_core::laco::DT;
    use runtime_core::Cena;
    let tela = (800.0, 450.0);
    let (mut a, mut b) = (Cena::nova(), Cena::nova());
    for delta in [0.004, 0.02, 0.05, 0.3, 0.0, 0.017, 0.2] {
        let r = a.avancar(delta, tela).unwrap();
        let n = b.preparar_quadro(delta).unwrap();
        let mut rodou = 0;
        while b.passo_pendente(tela).unwrap() {
            rodou += 1;
        }
        assert_eq!((r.passos, rodou), (n, n));
        assert_eq!(a.passos, b.passos);
        assert!((r.fracao - b.fracao()).abs() < 1e-15);
        assert!((a.tempo_perdido() - b.tempo_perdido()).abs() < 1e-15);
    }
    assert!(!b.passo_pendente(tela).unwrap());
    assert!(a.passos > 0 && DT > 0.0);
}

mod comandos {
    use runtime_core::comandos::MAX_COMANDOS;
    use runtime_core::Cena;
    use serde_json::Value;

    fn j(s: &str) -> Value {
        serde_json::from_str::<Value>(s).unwrap()
    }

    fn cena() -> Cena {
        let mut c = Cena::nova();
        c.create(&j(
            r#"{"nome":"a","Transform":{"x":1.0,"y":2.0},"Velocity":{"vx":0.0,"vy":0.0}}"#,
        ))
        .unwrap();
        c
    }
    fn codigo(c: &mut Cena, lote: Value) -> String {
        c.aplicar_comandos(&lote)
            .unwrap_err()
            .codigo
            .como_str()
            .to_string()
    }

    #[test]
    fn lote_valido_aplica_tudo_e_devolve_ids_criados() {
        let mut c = cena();
        let ids = c
            .aplicar_comandos(&j(r#"[
                {"op":"definir","id":1,"comp":"Transform","campo":"x","valor":10.5},
                {"op":"criar","dados":{"nome":"b","Transform":{"x":0.0,"y":0.0}}},
                {"op":"depois","seg":0.0,"token":7},
                {"op":"tween","id":1,"comp":"Velocity","campo":"vx","valor":5.0,"dur":0.0,"fim":8},
                {"op":"emitir","nome":"ola","dados":{"n":1}},
                {"op":"destruir","id":1}
            ]"#))
            .unwrap();
        assert_eq!(ids.len(), 1);
        assert_eq!(c.numero(1, "Transform", "x"), Some(10.5));
        assert_eq!(c.numero(1, "Velocity", "vx"), Some(5.0));
        let ev = c.eventos_pendentes();
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].0, "ola");
    }

    #[test]
    fn um_comando_ruim_recusa_o_lote_inteiro() {
        let mut c = cena();
        let r = c.aplicar_comandos(&j(r#"[
            {"op":"definir","id":1,"comp":"Transform","campo":"x","valor":99.0},
            {"op":"criar","dados":{"nome":"b"}},
            {"op":"definir","id":1,"comp":"Transform","campo":"nada","valor":1.0}
        ]"#));
        let e = r.unwrap_err();
        assert_eq!(e.codigo.como_str(), "comando_invalido");
        assert!(e.detalhe.starts_with("comando 2:"));
        // nada mudou: x continua 1, nenhuma entidade nova
        assert_eq!(c.numero(1, "Transform", "x"), Some(1.0));
        assert!(c.find_all("b").is_empty());
        assert!(c.eventos_pendentes().is_empty());
    }

    #[test]
    fn validacoes_e_codigos_estaveis() {
        let mut c = cena();
        assert_eq!(codigo(&mut c, j(r#"{"op":"definir"}"#)), "lote_invalido");
        assert_eq!(codigo(&mut c, j(r#"[1]"#)), "comando_invalido");
        assert_eq!(
            codigo(&mut c, j(r#"[{"op":"voar"}]"#)),
            "comando_desconhecido"
        );
        assert_eq!(
            codigo(
                &mut c,
                j(r#"[{"op":"definir","id":1,"comp":"Transform","campo":"x","valor":null}]"#)
            ),
            "comando_invalido"
        );
        assert_eq!(
            codigo(
                &mut c,
                j(r#"[{"op":"definir","id":1,"comp":"Transform","campo":"escala","valor":2.0}]"#)
            ),
            "comando_invalido"
        );
        assert_eq!(
            codigo(&mut c, j(r#"[{"op":"destruir","id":42}]"#)),
            "comando_invalido"
        );
        assert_eq!(
            codigo(
                &mut c,
                j(r#"[{"op":"criar","dados":{"Transform":{"x":"a"}}}]"#)
            ),
            "transform_invalido"
        );
        assert_eq!(
            codigo(&mut c, j(r#"[{"op":"criar","dados":{"id":1}}]"#)),
            "id_duplicado"
        );
        assert_eq!(
            codigo(
                &mut c,
                j(r#"[{"op":"criar","dados":{"id":9}},{"op":"criar","dados":{"id":9}}]"#)
            ),
            "id_duplicado"
        );
        assert_eq!(
            codigo(&mut c, j(r#"[{"op":"depois","seg":-1.0,"token":1}]"#)),
            "tempo_segundos_invalido"
        );
        assert_eq!(
            codigo(
                &mut c,
                j(
                    r#"[{"op":"tween","id":1,"comp":"Transform","campo":"x","valor":1.0,"dur":1.0,"curva":"zzz"}]"#
                )
            ),
            "tween_curva_invalida"
        );
        assert_eq!(
            codigo(&mut c, j(r#"[{"op":"emitir","nome":""}]"#)),
            "comando_invalido"
        );
        let grande: Vec<Value> = (0..=MAX_COMANDOS)
            .map(|_| j(r#"{"op":"emitir","nome":"x"}"#))
            .collect();
        assert_eq!(codigo(&mut c, Value::Array(grande)), "lote_invalido");
    }

    #[test]
    fn limite_de_temporizadores_conta_o_lote_inteiro() {
        let mut c = cena();
        for i in 0..4999 {
            c.depois(1.0, i).unwrap();
        }
        let r = c.aplicar_comandos(&j(r#"[
            {"op":"depois","seg":1.0,"token":1},
            {"op":"depois","seg":1.0,"token":2}
        ]"#));
        assert_eq!(r.unwrap_err().codigo.como_str(), "tempo_limite");
        // o primeiro do lote não ficou aplicado
        c.depois(1.0, 3).unwrap();
        assert!(c.depois(1.0, 4).is_err());
    }
}

// ---- Body.lados: só os lados listados bloqueiam ----

/// Uma bolinha cai (ou sobe) em direção a uma plataforma fixa com `lados`; devolve o y final da bolinha.
fn bolinha_e_plataforma(lados: &str, y0: f64, vy: f64) -> f64 {
    let mut c = Cena::nova();
    c.estado = json(r#"{"gravidade":{"x":0,"y":0}}"#);
    c.create(&json(&format!(
        r#"{{"nome":"p","Transform":{{"x":100,"y":100}},"Body":{{"w":100,"h":10,"massa":0{lados}}}}}"#
    )))
    .unwrap();
    let b = c
        .create(&json(&format!(
            r#"{{"nome":"b","Transform":{{"x":100,"y":{y0}}},"Velocity":{{"vx":0,"vy":{vy}}},"Body":{{"w":10,"h":10,"massa":1}}}}"#
        )))
        .unwrap();
    for _ in 0..60 {
        c.passo(1.0 / 60.0, (800.0, 450.0)).unwrap();
    }
    let y = c.posicoes().find(|(i, _, _)| *i == b).unwrap().2;
    y
}

#[test]
fn lados_sem_o_campo_bloqueia_como_sempre() {
    assert!(bolinha_e_plataforma("", 60.0, 100.0) < 100.0);
    assert!(bolinha_e_plataforma("", 140.0, -100.0) > 100.0);
}

#[test]
fn plataforma_so_de_cima_segura_por_cima_e_deixa_passar_por_baixo() {
    let l = r#","lados":["cima"]"#;
    assert!(
        bolinha_e_plataforma(l, 60.0, 100.0) < 100.0,
        "por cima: bloqueia"
    );
    assert!(
        bolinha_e_plataforma(l, 140.0, -100.0) < 100.0,
        "por baixo: atravessa"
    );
}

#[test]
fn lados_nenhum_atravessa_e_todos_bloqueia() {
    assert!(bolinha_e_plataforma(r#","lados":"nenhum""#, 60.0, 100.0) > 100.0);
    assert!(bolinha_e_plataforma(r#","lados":"todos""#, 60.0, 100.0) < 100.0);
    // Valor inválido não muda o comportamento antigo.
    assert!(bolinha_e_plataforma(r#","lados":"xyz""#, 60.0, 100.0) < 100.0);
}
