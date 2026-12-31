use super::testes::{cena, novo, var};
use crate::scripts::{EntradaScripts, SaidaScripts, Scripts};
use runtime_core::Cena;
use serde_json::{json, Value};

fn passos(s: &mut Scripts, c: &mut Cena, n: usize, dt: f64) -> Vec<String> {
    let mut erros = Vec::new();
    for _ in 0..n {
        erros.extend(s.passo(c, dt, &[], false).erros);
    }
    erros
}

fn pontos(c: &mut Cena) -> f64 {
    var(c, "pontos").as_f64().unwrap()
}

fn ui(tipo: &str) -> Vec<(String, Value)> {
    vec![("ui".into(), json!({"nome": "atacar", "tipo": tipo}))]
}

fn com_botao() -> Cena {
    let mut c = cena();
    c.estado["interface"] = json!([
        {"id": "atacar", "tipo": "botao", "texto": "x", "x": 10, "y": 10, "w": 50, "h": 20}
    ]);
    c
}

#[test]
fn esperar_para_no_meio_e_guarda_as_variaveis_locais() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e)
            local meu = 5
            jogo.pontos = 1
            esperar(1)
            meu += 1
            jogo.pontos += meu
            esperar(1)
            jogo.pontos += meu
         end)",
        &c,
    );
    assert!(passos(&mut s, &mut c, 4, 0.25).is_empty());
    assert_eq!(pontos(&mut c), 1.0);
    passos(&mut s, &mut c, 1, 0.25);
    assert_eq!(pontos(&mut c), 7.0);
    passos(&mut s, &mut c, 3, 0.25);
    assert_eq!(pontos(&mut c), 7.0);
    passos(&mut s, &mut c, 1, 0.25);
    assert_eq!(pontos(&mut c), 13.0);
}

#[test]
fn esperar_num_laco_nao_atrasa_e_laco_infinito_com_espera_nao_trava() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e) while true do esperar(0.1) jogo.pontos += 1 end end)
         a_cada(0.5, function(e) jogo.r += 1 end)",
        &c,
    );
    // 10 s a 60 Hz: 0,1 s não é múltiplo exato do passo, e mesmo assim são 100 voltas.
    assert!(passos(&mut s, &mut c, 601, 1.0 / 60.0).is_empty());
    let n = pontos(&mut c);
    assert!((99.0..=100.0).contains(&n), "{n}");
    let r = var(&mut c, "r").as_f64().unwrap();
    assert!((19.0..=20.0).contains(&r), "{r}");
}

#[test]
fn esperar_ate_e_esperar_quadro() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e)
            local ok = esperar_ate(function() return jogo.r >= 3 end)
            if ok then jogo.pontos = 10 end
            if not esperar_ate(function() return false end, 1) then jogo.pontos = 20 end
         end)
         quando('passo', function(e, dt) jogo.r += 1 end)",
        &c,
    );
    passos(&mut s, &mut c, 3, 0.25);
    assert_eq!(pontos(&mut c), 0.0);
    passos(&mut s, &mut c, 1, 0.25);
    assert_eq!(pontos(&mut c), 10.0);
    passos(&mut s, &mut c, 5, 0.25);
    assert_eq!(pontos(&mut c), 20.0);
}

#[test]
fn e_continua_valendo_depois_da_espera_com_os_valores_de_agora() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e) local x = e.x esperar(0.5) jogo.pontos = e.x - x e.y = 77 end)",
        &c,
    );
    passos(&mut s, &mut c, 1, 0.25);
    c.definir_numero(9, "Transform", "x", 40.0);
    assert!(passos(&mut s, &mut c, 2, 0.25).is_empty());
    assert_eq!(pontos(&mut c), 40.0);
    assert_eq!(c.numero(9, "Transform", "y"), Some(77.0));
}

#[test]
fn objeto_destruido_durante_a_espera_nao_continua() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e) e:destruir() esperar(0.1) jogo.pontos = 99 end)",
        &c,
    );
    assert!(s.passo(&mut c, 0.2, &[], false).destruiu);
    c.flush();
    assert!(passos(&mut s, &mut c, 5, 0.2).is_empty());
    assert_eq!(pontos(&mut c), 0.0);
    assert!(s.tarefas.is_empty());
}

#[test]
fn filho_guardado_continua_depois_da_espera_e_se_sumir_nao_da_erro() {
    let mut c = cena();
    c.create(&json!({"id": 20, "nome": "mao2", "Pai": {"id": 9}, "Transform": {"x": 3, "y": 0}}))
        .unwrap();
    let mut s = novo(
        "quando('comecar', function(e)
            local f = e:filho('mao2')
            esperar(0.5)
            jogo.pontos = f.x
            esperar(0.5)
            jogo.nome = f.nome .. tostring(f.existe) .. f.x
            f:destruir()
         end)",
        &c,
    );
    passos(&mut s, &mut c, 1, 0.25);
    c.definir_numero(20, "Transform", "x", 8.0);
    passos(&mut s, &mut c, 2, 0.25);
    assert_eq!(pontos(&mut c), 8.0);
    c.destroy(20);
    c.flush();
    assert!(passos(&mut s, &mut c, 3, 0.25).is_empty());
    assert_eq!(var(&mut c, "nome"), json!("mao2false8"));
}

#[test]
fn botao_acao_tecla_e_aviso() {
    let mut c = com_botao();
    let mut s = novo(
        "quando('botao', 'atacar', function(e) jogo.pontos += 1 end)
         quando('botao', 'atacar', 'segurou', function(e) jogo.pontos += 10 end)
         quando('acao', 'pular', function(e) jogo.pontos += 100 end)
         quando('tecla', 'espaco', 'soltou', function(e) e:avisar('oi', {n = 1000}) end)
         quando('aviso', 'oi', function(e, v) jogo.pontos += v.n end)",
        &c,
    );
    assert!(s.quer_entrada());
    s.passo(&mut c, 0.1, &ui("clicou"), false);
    assert_eq!(pontos(&mut c), 1.0);
    s.passo(&mut c, 0.1, &ui("segurou"), false);
    assert_eq!(pontos(&mut c), 11.0);
    let apertado = EntradaScripts {
        acoes: ["pular".to_string()].into(),
        teclas: ["space".to_string()].into(),
        toque: None,
        ..EntradaScripts::default()
    };
    for _ in 0..3 {
        s.definir_entrada(apertado.clone());
        s.passo(&mut c, 0.1, &[], false);
    }
    // Apertado por três passos: dispara uma vez só.
    assert_eq!(pontos(&mut c), 111.0);
    s.passo(&mut c, 0.1, &[], false);
    assert_eq!(pontos(&mut c), 111.0);
    s.passo(&mut c, 0.1, &[], false);
    assert_eq!(pontos(&mut c), 1111.0);
    s.passo(&mut c, 0.1, &[], false);
    assert_eq!(pontos(&mut c), 1111.0);
}

#[test]
fn tocar_dispara_so_no_comeco_do_contato_e_filtra() {
    let mut c = cena();
    let mut s = novo(
        "quando('tocar', 'moeda', function(e, o) jogo.pontos += 1 jogo.nome = o.nome end)
         quando('tocar', 'outra', function(e, o) jogo.pontos += 100 end)",
        &c,
    );
    let toque = vec![("gatilho".to_string(), json!({"para": 9, "outro": 2}))];
    for _ in 0..20 {
        s.passo(&mut c, 0.05, &toque, false);
    }
    assert_eq!(pontos(&mut c), 1.0);
    assert_eq!(var(&mut c, "nome"), json!("modelo"));
    passos(&mut s, &mut c, 5, 0.05);
    s.passo(&mut c, 0.05, &toque, false);
    assert_eq!(pontos(&mut c), 2.0);
}

#[test]
fn clicado_so_quando_o_toque_e_em_cima_do_objeto() {
    let mut c = cena();
    let mut s = novo("quando('clicado', function(e, p) jogo.pontos += 1 end)", &c);
    for (x, y) in [(5.0, -5.0), (300.0, 0.0)] {
        s.definir_entrada(EntradaScripts {
            toque: Some((x, y)),
            ..Default::default()
        });
        s.passo(&mut c, 0.1, &[], false);
    }
    passos(&mut s, &mut c, 2, 0.1);
    assert_eq!(pontos(&mut c), 1.0);
}

#[test]
fn evento_de_componente_chega_so_ao_dono_e_a_cena() {
    let mut c = cena();
    let src = "quando('evento', 'vida.morreu', function(e, de) jogo.pontos += 1 end)";
    let mut s = novo(src, &c);
    let ev = |id: u64| {
        vec![(
            "componente".to_string(),
            json!({"nome": "vida.morreu", "entidade": id}),
        )]
    };
    s.passo(&mut c, 0.1, &ev(9), false);
    s.passo(&mut c, 0.1, &ev(2), false);
    assert_eq!(pontos(&mut c), 1.0);
    c.estado["scripts"] = json!(["scripts/a.luau"]);
    let mut s = novo(src, &c);
    s.passo(&mut c, 0.1, &ev(2), false);
    assert_eq!(pontos(&mut c), 2.0);
}

fn so_da_cena(src: &str) -> (Scripts, Cena) {
    let mut c = com_botao();
    c.destroy(9);
    c.flush();
    c.estado["scripts"] = json!(["scripts/a.luau"]);
    (novo(src, &c), c)
}

#[test]
fn script_da_cena_roda_sem_objeto_e_avisa_o_que_nao_existe_nele() {
    let (mut s, mut c) = so_da_cena(
        "quando('comecar', function(e) e.x = 5 e.vars.n = 2 esperar(0.1) jogo.pontos = e.vars.n + e.id e:clonar('modelo', 1, 2) end)
         a_cada(1, function(e) e:destruir() e:colorir('#FF0000') end)",
    );
    assert!(!s.vazio());
    assert!(passos(&mut s, &mut c, 1, 0.1).is_empty());
    let saida: SaidaScripts = s.passo(&mut c, 0.1, &[], false);
    assert_eq!((pontos(&mut c), saida.criados.len()), (2.0, 1));
    let erros = passos(&mut s, &mut c, 9, 0.1);
    assert_eq!(erros.len(), 2, "{erros:?}");
    assert!(erros[0].contains("não existe no script da cena"));
}

#[test]
fn interface_que_congela_o_jogo_ainda_ouve_botoes_e_espera() {
    let (mut s, mut c) = so_da_cena(
        "quando('botao', 'atacar', function(e) jogo.pontos += 1 esperar(0.2) jogo.pontos += 10 end)
         quando('comecar', function(e) esperar(0.2) jogo.r = 1 end)
         a_cada(0.1, function(e) jogo.nome = 'andou' end)",
    );
    passos(&mut s, &mut c, 1, 0.05);
    assert!(!s.de_interface());
    s.passo_congelado(&mut c, 0.05, &ui("clicou"));
    assert!(s.de_interface());
    for _ in 0..5 {
        s.passo_congelado(&mut c, 0.05, &[]);
    }
    assert_eq!(pontos(&mut c), 11.0);
    // O resto do jogo não andou.
    assert_eq!(var(&mut c, "r"), json!(0));
    assert_eq!(var(&mut c, "nome"), json!(""));
    assert!(!s.de_interface());
    passos(&mut s, &mut c, 4, 0.05);
    assert_eq!(var(&mut c, "r"), json!(1.0));
}

#[test]
fn jogo_mostra_o_que_acabou_de_escrever_e_ler_continua_com_o_valor_de_antes() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e)
            e:somar('pontos', 5)
            jogo.pontos += 1
            if jogo.pontos == 6 and e:ler('pontos') == 0 then jogo.nome = 'ok' end
         end)",
        &c,
    );
    assert!(passos(&mut s, &mut c, 1, 0.1).is_empty());
    assert_eq!((pontos(&mut c), var(&mut c, "nome")), (6.0, json!("ok")));
}

#[test]
fn erros_desligam_so_o_script_e_dizem_o_que_fazer() {
    for (src, parte) in [
        ("function a_cada_passo(e, dt) esperar(1) end", "não funciona aqui"),
        ("quando('passo', function(e) esperar(1) end)", "não funciona aqui"),
        ("quando('comecar', function(e) esperar('a') end)", "de 0 a 86400"),
        ("quando('comecar', function(e) esperar(0/0) end)", "de 0 a 86400"),
        ("quando('comecar', function(e) quando('passo', function() end) end)", "fora das funções"),
        ("quando('comecar', function(e) while true do end end)", "limite de operações"),
        ("quando('comecar', function(e) esperar(0) while true do pcall(function() while true do end end) end end)", "limite de operações"),
        ("quando('comecar', function(e) jogo.pontos = {} end)", "só cabe número"),
        ("quando('comecar', function(e) esperar(0) local a = nil print(a.b) end)", "a.luau:1"),
    ] {
        let mut c = cena();
        let mut s = novo(src, &c);
        let erros = passos(&mut s, &mut c, 4, 0.1);
        assert_eq!(erros.len(), 1, "{src}: {erros:?}");
        assert!(erros[0].contains(parte), "{src}: {}", erros[0]);
    }
}

#[test]
fn quando_errado_impede_de_abrir_com_explicacao() {
    let c = cena();
    for (src, parte) in [
        ("quando('toca', function() end)", "não existe (use comecar"),
        ("quando('botao', function() end)", "falta o id"),
        ("quando('botao', 'a', 'dobro', function() end)", "dobro"),
        ("quando('comecar')", "falta a função"),
        ("quando('comecar', 'x', function() end)", "sobra"),
        ("a_cada(0, function() end)", "maior que 0"),
        ("esperar(1)", "não funciona aqui"),
    ] {
        let e = Scripts::novo(&[("scripts/a.luau".into(), src.into())], &c)
            .err()
            .unwrap_or_else(|| panic!("abriu: {src}"));
        assert!(e.contains(parte), "{src}: {e}");
    }
}

#[test]
fn botao_que_nao_existe_vira_aviso_e_nao_erro_fatal() {
    let mut c = cena();
    let mut s = novo("quando('botao', 'nada', function() end)", &c);
    let e = passos(&mut s, &mut c, 3, 0.1);
    assert_eq!(e.len(), 1);
    assert!(e[0].contains("não existe elemento \"nada\""));
}

#[test]
fn esperas_demais_sao_cortadas_e_objetos_guardados_nao_pedem_depois() {
    let mut c = com_botao();
    let mut s = novo(
        "guardado = nil
         quando('botao', 'atacar', function(e) guardado = e esperar(50) end)
         quando('aviso', 'x', function(e) guardado:somar('pontos', 1) end)",
        &c,
    );
    let mut erros = Vec::new();
    for _ in 0..70 {
        erros.extend(s.passo(&mut c, 0.01, &ui("clicou"), false).erros);
    }
    assert_eq!(s.tarefas.len(), 64);
    assert_eq!(erros.len(), 6);
}

#[test]
fn cada_copia_tem_as_suas_esperas() {
    let mut c = cena();
    for id in [30, 31] {
        c.create(
            &json!({"id": id, "nome": "n", "Transform": {"x": id, "y": 0},
            "Script": {"arquivo": "scripts/a.luau"}}),
        )
        .unwrap();
    }
    let mut s = novo(
        "quando('comecar', function(e) local x = e.x e.vars.k = x esperar(0.2) jogo.pontos += e.vars.k + e.x - x end)",
        &c,
    );
    assert!(passos(&mut s, &mut c, 4, 0.1).is_empty());
    assert_eq!(pontos(&mut c), 61.0);
}

#[test]
fn clicar_no_filho_vale_para_o_pai() {
    let mut c = cena();
    c.create(
        &json!({"id": 21, "nome": "copa", "Pai": {"id": 9}, "Transform": {"x": 0, "y": -200},
        "Retangulo": {"w": 40, "h": 40, "cor": [1, 2, 3]}}),
    )
    .unwrap();
    let mut s = novo("quando('clicado', function(e) jogo.pontos += 1 end)", &c);
    s.definir_entrada(EntradaScripts {
        toque: Some((5.0, -210.0)),
        ..Default::default()
    });
    s.passo(&mut c, 0.1, &[], false);
    assert_eq!(pontos(&mut c), 1.0);
}

#[test]
fn objeto_pelo_nome_ou_pelo_id() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e)
            local m = e:objeto('modelo')
            jogo.nome = m.nome .. tostring(e:objeto('nada')) .. tostring(e:objeto(m.id).x == m.x)
            e:objeto(m.id):destruir()
         end)",
        &c,
    );
    let saida = s.passo(&mut c, 0.1, &[], false);
    assert!(
        saida.erros.is_empty() && saida.destruiu,
        "{:?}",
        saida.erros
    );
    assert_eq!(var(&mut c, "nome"), json!("modeloniltrue"));
}

#[test]
fn somar_duas_vezes_no_mesmo_passo_nao_perde_nenhuma() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e)
            local m = e:objeto('modelo')
            local antes = m.x
            for i = 1, 3 do
                m:interpolar('Transform.x', m:atributo('Transform', 'x') + 10, 0)
            end
            jogo.pontos = m.x - antes
         end)",
        &c,
    );
    let saida = s.passo(&mut c, 0.1, &[], false);
    assert!(saida.erros.is_empty(), "{:?}", saida.erros);
    assert_eq!(pontos(&mut c), 30.0);
}

#[test]
fn pedidos_do_jogo_saem_conferidos_e_na_ordem() {
    use crate::pedidos::Pedido;
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e)
            e:tremer(6, 0.3)
            e:efeito('flash', {cor = {255, 0, 0}, duracao = 0.2})
            e:particulas('faisca')
            e:particulas('faisca', 7, 8)
            e:pausar()
            e:salvar_jogo()
            e:dialogo('velho')
            e:ir_para('fase2', 'circulo', 0.3)
            e:ir_para('Fase 2')
            e:efeito('girar')
            e:reiniciar_cena()
         end)",
        &c,
    );
    let r = s.passo(&mut c, 0.1, &[], false);
    assert_eq!(r.jogo.len(), 9, "{:?}", r.jogo);
    assert!(matches!(&r.jogo[2], Pedido::Particulas(n, ..) if n == "faisca"));
    assert_eq!(
        r.jogo[3],
        Pedido::Particulas("faisca".into(), 7.0, 8.0, None)
    );
    assert!(matches!(&r.jogo[7], Pedido::IrPara(n, Some(_)) if n == "fase2"));
    assert_eq!(r.jogo[8], Pedido::Reiniciar);
    assert_eq!(r.erros.len(), 2, "{:?}", r.erros);
}

#[test]
fn perguntar_espera_a_caixa_fechar_e_devolve_a_resposta() {
    use crate::pedidos::Pedido;
    let mut c = cena();
    c.estado["vars"]["dialogo_aberto"] = json!(false);
    c.estado["vars"]["dialogo_resposta"] = json!(0);
    let mut s = novo(
        "quando('comecar', function(e)
            falar('Ana', 'Oi')
            local r = perguntar('Ana', 'Vamos?', 'Sim', 'Não')
            jogo.pontos = r
         end)",
        &c,
    );
    let fala = |r: &SaidaScripts| match &r.jogo[..] {
        [Pedido::Fala { texto, opcoes, .. }] => (texto.clone(), opcoes.len()),
        o => panic!("{o:?}"),
    };
    let r = s.passo(&mut c, 0.1, &[], false);
    assert_eq!(fala(&r), ("Oi".to_string(), 0));
    c.var_definir("dialogo_aberto", &json!(true)).unwrap();
    for _ in 0..3 {
        assert!(s.passo(&mut c, 0.1, &[], false).jogo.is_empty());
    }
    c.var_definir("dialogo_aberto", &json!(false)).unwrap();
    let r = s.passo(&mut c, 0.1, &[], false);
    assert_eq!(fala(&r), ("Vamos?".to_string(), 2));
    c.var_definir("dialogo_aberto", &json!(true)).unwrap();
    passos(&mut s, &mut c, 2, 0.1);
    c.var_definir("dialogo_aberto", &json!(false)).unwrap();
    c.var_definir("dialogo_resposta", &json!(2)).unwrap();
    assert!(passos(&mut s, &mut c, 1, 0.1).is_empty());
    assert_eq!(pontos(&mut c), 2.0);
}

#[test]
fn a_lista_ja_mostra_o_que_o_script_acabou_de_por() {
    let mut c = cena();
    c.estado["dados"] = json!({"mochila": ["pedra"]});
    let mut s = novo(
        "quando('comecar', function(e)
            local antes = #dados.mochila
            e:dados_empurrar('mochila', 'chave')
            e:dados_definir('mochila', 1, 'ouro')
            jogo.pontos = antes * 10 + #dados.mochila
            for _, item in dados.mochila do
                if item == 'ouro' then jogo.pontos += 100 end
            end
         end)",
        &c,
    );
    assert!(passos(&mut s, &mut c, 2, 0.1).is_empty());
    assert_eq!(pontos(&mut c), 112.0);
    assert_eq!(c.estado["dados"]["mochila"], json!(["ouro", "chave"]));
}

fn com_inimigos() -> Cena {
    let mut c = Cena::nova();
    runtime_core::serializador::de_json(
        &mut c,
        &json!({"formato": 1, "estado": {"vars": {"pontos": 0}}, "entidades": [
            {"id": 1, "nome": "heroi", "Transform": {"x": 0, "y": 0}, "Script": {"arquivo": "scripts/a.luau"}},
            {"id": 2, "nome": "lobo", "Etiquetas": ["inimigo"], "Transform": {"x": 90, "y": 0},
             "Velocity": {"vx": 0, "vy": 0}, "vida": {"atual": 7}},
            {"id": 3, "nome": "urso", "Etiquetas": ["inimigo"], "Transform": {"x": 0, "y": 40}},
            {"id": 4, "nome": "pedra", "Transform": {"x": 1, "y": 1}}]}),
    )
    .unwrap();
    c
}

#[test]
fn procura_pelo_nome_ou_etiqueta() {
    let mut c = com_inimigos();
    let mut s = novo(
        "quando('comecar', function(e)
            assert(e:perto('inimigo').nome == 'urso')
            assert(e:perto('inimigo', 30) == nil)
            assert(e:perto('inimigo', nil, 100, 0).nome == 'lobo')
            assert(e:perto('heroi') == nil, 'nunca ele mesmo')
            assert(e:contar('inimigo') == 2 and e:contar('') == 4 and e:contar('nada') == 0)
            assert(e:sorteado('inimigo') and e:sorteado('nada') == nil)
            for _, o in e:todos('inimigo') do jogo.pontos += o.id end
         end)",
        &c,
    );
    let erros = passos(&mut s, &mut c, 1, 0.1);
    assert!(erros.is_empty(), "{erros:?}");
    assert_eq!(pontos(&mut c), 5.0);
}

#[test]
fn variavel_de_objeto_segue_o_objeto_e_esvazia_quando_ele_some() {
    let mut c = com_inimigos();
    let mut s = novo(
        "quando('comecar', function(e)
            e:guardar('alvo', e:objeto('lobo'))
            e:guardar('nada', nil)
            local alvo = e:objeto('lobo').id
            e.vars.alvo = alvo
            esperar(0.1)
            assert(e:guardado('alvo').nome == 'lobo' and e:guardado('nada') == nil)
            assert(e:objeto(alvo):atributo('vida', 'atual') == 7)
            e:guardado('alvo'):interpolar('Velocity.vx', 30, 0)
            e:guardado('alvo'):desligar('contorno')
            e:guardado('alvo'):piscar(0.2)
            e:guardado('alvo'):destruir()
            esperar(0.1)
            assert(e:guardado('alvo') == nil and e:objeto(e.vars.alvo) == nil)
            e:clonar('urso', 5, 6)
            esperar_quadro()
            local n = e:ultima_copia()
            jogo.pontos = n.x + n.y
         end)",
        &c,
    );
    let mut erros = Vec::new();
    let mut tintas = Vec::new();
    for _ in 0..8 {
        let r = s.passo(&mut c, 0.1, &[], false);
        erros.extend(r.erros);
        tintas.extend(r.tintas);
        c.flush();
    }
    assert!(erros.is_empty(), "{erros:?}");
    assert_eq!(tintas.first().map(|t| t.0), Some(2), "piscou o lobo");
    assert_eq!(pontos(&mut c), 11.0);
}

#[test]
fn tecla_e_tela_apertadas() {
    let mut c = cena();
    let mut s = novo(
        "quando('tela', function(e) jogo.pontos += e.toque_x end)
         quando('tela', 'soltou', function(e) jogo.pontos += 100 end)
         quando('passo', function(e)
            if e:tela_apertada() then jogo.pontos += 1 end
            if e:tecla('espaco') then jogo.pontos += 1000 end
         end)",
        &c,
    );
    assert!(s.quer_entrada());
    let mut passo = |toque: Option<(f64, f64)>, tela: bool, tecla: &str| {
        s.definir_entrada(EntradaScripts {
            toque,
            tela,
            ponteiro: (7.0, 8.0),
            teclas: [tecla.to_string()].into(),
            ..EntradaScripts::default()
        });
        let r = s.passo(&mut c, 0.1, &[], false);
        assert!(r.erros.is_empty(), "{:?}", r.erros);
        pontos(&mut c)
    };
    assert_eq!(passo(None, false, ""), 0.0);
    assert_eq!(passo(Some((7.0, 8.0)), true, ""), 8.0);
    assert_eq!(passo(None, true, "space"), 1009.0);
    assert_eq!(passo(None, false, ""), 1109.0);
    // Toque tão curto que começou e acabou no mesmo passo.
    assert_eq!(passo(Some((7.0, 8.0)), false, ""), 1216.0);
}

#[test]
fn objeto_apagado_deixa_os_ultimos_dados_e_ainda_da_copias() {
    let mut c = com_inimigos();
    let mut s = novo(
        "quando('comecar', function(e)
            e:guardar('alvo', e:objeto('lobo'))
            esperar(0.1)
            e:objeto('lobo'):destruir()
            esperar(0.2)
            assert(e:guardado('alvo') == nil)
            local antes = e:lembrado('alvo')
            assert(antes and not antes.existe and antes.x == 90 and antes.nome == 'lobo')
            assert(antes:atributo('vida', 'atual') == 7)
            antes:destruir() -- não faz nada, nem erro
            e:clonar(antes, 33, 44)
            esperar_quadro()
            local n = e:ultima_copia()
            jogo.pontos = n.x + n:atributo('vida', 'atual')
         end)",
        &c,
    );
    let (mut erros, mut nascidos) = (Vec::new(), Vec::new());
    for _ in 0..10 {
        let r = s.passo(&mut c, 0.1, &[], false);
        erros.extend(r.erros);
        nascidos.extend(r.nascidos);
        c.flush();
    }
    assert!(erros.is_empty(), "{erros:?}");
    assert_eq!(nascidos.len(), 1);
    assert_eq!(pontos(&mut c), 40.0);
    let n = c.get(nascidos[0]).unwrap();
    assert_eq!(n.componente("Etiquetas").unwrap(), json!(["inimigo"]));
}

#[test]
fn cria_do_zero_por_modelo_e_pinta_tiles() {
    let mut c = com_inimigos();
    c.estado["modelos"] = json!({"arvore": [
        {"id": 1, "nome": "tronco", "Transform": {"x": 0, "y": 0}},
        {"id": 2, "nome": "copa", "Transform": {"x": 0, "y": -20}, "Pai": {"id": 1, "dx": 0, "dy": -20}}]});
    c.create(&json!({"nome": "chao", "Transform": {"x": 0, "y": 0}, "Tiles": {
        "tamanho": 10, "colunas": 60, "linhas": 50, "paleta": [{"cor": [1, 2, 3]}, {"cor": [4, 5, 6], "solido": true}],
        "dados": vec![0; 3000]}}))
        .unwrap();
    let mut s = novo(
        "quando('comecar', function(e)
            e:criar{nome = 'bola', forma = 'circulo', x = 7, y = 8, cor = {255, 0, 0}, corpo = 'sensor'}
            e:clonar('arvore', 200, 100)
            local colunas, linhas = e:tamanho_do_mapa('chao')
            for c = 1, colunas do
                for l = 1, linhas do e:pintar_celula('chao', c, l, 1) end
            end
            e:pintar('chao', 15, 5, 2)
            e:criar{forma = 'estrela'}
            esperar_quadro()
            local _, _, lado, x, y = e:tamanho_do_mapa('chao')
            assert(lado == 10 and x == 0 and y == 0)
            assert(e:tile_em('chao', 15, 5) == 2 and e:tile_em('chao', 5, 5) == 1 and e:tile_em('chao', -1, 0) == 0)
            e:pintar('chao', 5, 5, 9)
            e:pintar('nada', 5, 5, 1)
         end)",
        &c,
    );
    let r = s.passo(&mut c, 0.1, &[], false);
    assert_eq!(r.erros.len(), 1, "{:?}", r.erros);
    assert!(r.erros[0].contains("forma"));
    assert_eq!(r.nascidos.len(), 3);
    let copa = c.find("copa").unwrap().id;
    assert_eq!(c.numero(copa, "Transform", "y"), Some(80.0));
    let mapa = c.find("chao").unwrap().id;
    assert_eq!(c.tile_em(mapa, 595.0, 495.0), 1.0);
    assert_eq!(c.tile_em(mapa, 15.0, 5.0), 2.0);
    c.tiles();
    c.flush();
    assert_eq!(c.find_all("_tile").len(), 1, "o colisor do tile sólido");
    let r = s.passo(&mut c, 0.1, &[], false);
    assert_eq!(r.erros.len(), 2, "{:?}", r.erros);
}

#[test]
fn os_textos_dos_scripts_traduzem_se() {
    crate::linguas::pedir("en");
    let arquivo = r#"{"textos": {"Boa!": {"en": "Nice!"}}}"#.as_bytes().to_vec();
    crate::linguas::preparar(&json!({}), Some(arquivo));
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e) jogo.nome = traduzir('Boa!') .. lingua() .. traduzir('zzz') end)",
        &c,
    );
    assert_eq!(passos(&mut s, &mut c, 2, 0.1), Vec::<String>::new());
    assert_eq!(var(&mut c, "nome"), json!("Nice!enzzz"));
}

#[test]
fn a_app_da_veyra_nos_scripts() {
    crate::rede::preparar(Some(br#"{"Recorde": {}}"#.to_vec()));
    crate::rede::abrir(None, None, false);
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e)
            guardar_na_nuvem('nivel', 3)
            enviar_pontos('Recorde', 50)
            jogo.nome = tostring(na_app()) .. tostring(tem_internet()) .. nome_do_jogador()
                .. tostring(ler_da_nuvem('nivel')) .. tostring(ler_da_nuvem('nada'))
            mostrar_ranking('Recorde')
        end)",
        &c,
    );
    assert_eq!(passos(&mut s, &mut c, 2, 0.1), Vec::<String>::new());
    assert_eq!(var(&mut c, "nome"), json!("falsefalseJogador3nil"));
    assert_eq!(crate::rede::quadro("Recorde").eu, Some((1, 50.0)));
    let mut s = novo(
        "quando('comecar', function(e) mostrar_ranking('Outro') end)",
        &c,
    );
    let e = passos(&mut s, &mut c, 2, 0.1);
    assert!(e[0].contains("não tem o ranking"), "{e:?}");
}

#[test]
fn destruido_roda_uma_vez_e_sabe_onde_o_objeto_estava() {
    let mut c = cena();
    let mut s = novo(
        "quando('comecar', function(e) e.x = 77 esperar(0.5) e:destruir() end)
         quando('destruido', function(e)
            jogo.pontos += 1
            jogo.r = e.x
            e.x = 5
            e:destruir()
            e:tingir(255, 0, 0, 1)
            esperar(0.1)
            jogo.pontos += 100
         end)",
        &c,
    );
    assert!(passos(&mut s, &mut c, 1, 0.25).is_empty());
    assert_eq!(pontos(&mut c), 0.0);
    for _ in 0..6 {
        let erros = passos(&mut s, &mut c, 1, 0.25);
        assert!(erros.is_empty(), "{erros:?}");
        c.flush();
    }
    assert_eq!(pontos(&mut c), 1.0);
    assert_eq!(var(&mut c, "r").as_f64(), Some(77.0));
    assert!(s.vazio());
}

#[test]
fn destruido_nao_se_perde_com_o_jogo_congelado() {
    let mut c = cena();
    let mut s = novo("quando('destruido', function(e) jogo.pontos += 1 end)", &c);
    passos(&mut s, &mut c, 1, 0.25);
    c.destroy(9);
    c.flush();
    s.passo_congelado(&mut c, 0.1, &[]);
    assert_eq!(pontos(&mut c), 0.0);
    assert!(!s.vazio());
    passos(&mut s, &mut c, 3, 0.25);
    assert_eq!(pontos(&mut c), 1.0);
}

#[test]
fn fim_da_cena_roda_quando_o_jogo_avisa() {
    let mut c = cena();
    let mut s = novo(
        "quando('fim_da_cena', function(e) jogo.pontos += 3 end)",
        &c,
    );
    assert!(s.quer_fim());
    passos(&mut s, &mut c, 2, 0.25);
    assert_eq!(pontos(&mut c), 0.0);
    assert!(s.acabar(&mut c).erros.is_empty());
    assert_eq!(pontos(&mut c), 3.0);
}
