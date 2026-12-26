use crate::pacote;
use crate::scripts::{SaidaScripts, Scripts};
use runtime_core::Cena;
use serde_json::{json, Value};

pub(super) fn cena() -> Cena {
    let texto = json!({
        "formato": 1,
        "estado": {"vars": {"pontos": 0, "nome": "", "r": 0}, "dados": {"placar": [10, 20], "loja": {"ouro": 5}}},
        "entidades": [
            {"id": 1, "nome": "a", "Transform": {"x": 10, "y": 20}, "Velocity": {"vx": 0, "vy": 0},
             "Retangulo": {"w": 4, "h": 4, "cor": [1, 2, 3]}},
            {"id": 2, "nome": "modelo", "Etiquetas": ["moeda"], "Transform": {"x": 0, "y": 0},
             "Retangulo": {"w": 4, "h": 4, "cor": [1, 2, 3]}},
            {"id": 3, "nome": "mao", "Pai": {"id": 1}, "Transform": {"x": 11, "y": 20},
             "Retangulo": {"w": 4, "h": 4, "cor": [1, 2, 3]}}
        ]
    })
    .to_string();
    let mut c = pacote::carregar_texto(&texto).expect("cena").cena;
    c.create(&json!({"id": 9, "nome": "ator", "Transform": {"x": 0, "y": 0}, "Velocity": {"vx": 0, "vy": 0},
        "Script": {"arquivo": "scripts/a.luau"}}))
        .expect("ator");
    c
}

pub(super) fn novo(src: &str, c: &Cena) -> Scripts {
    Scripts::novo(&[("scripts/a.luau".to_string(), src.to_string())], c).expect("script")
}

fn rodar(src: &str) -> (Cena, SaidaScripts) {
    let mut c = cena();
    let mut s = novo(src, &c);
    let saida = s.passo(&mut c, 0.5, &[], true);
    (c, saida)
}

pub(super) fn var(c: &mut Cena, n: &str) -> Value {
    c.var_ler(n).unwrap_or(Value::Null)
}

#[test]
fn move_variaveis_tipos_e_apelidos() {
    let (mut c, s) = rodar(
        "function a_cada_passo(e: any, dt: number)
           e.x += 10 * dt; e.vy = 5
           e:somar('pontos', 2); e:add('pontos', 1)
           if e.action then e:set('nome', e.name) end
           e:emit('moeda'); e:stop()
         end",
    );
    assert!(s.erros.is_empty(), "{:?}", s.erros);
    assert_eq!(c.numero(9, "Transform", "x"), Some(5.0));
    assert_eq!(c.numero(9, "Velocity", "vy"), Some(5.0));
    assert_eq!(var(&mut c, "pontos").as_f64(), Some(3.0));
    assert_eq!(var(&mut c, "nome"), json!("ator"));
    assert_eq!(s.emitidos, vec!["moeda".to_string()]);
    assert!(s.parar);
}

#[test]
fn dados_comecam_em_1_e_sao_somente_leitura() {
    let (mut c, s) = rodar(
        "function a_cada_passo(e, dt)
           e:set('r', dados.placar[1] + #dados.placar + data.loja.ouro)
           e:dados_remover('placar', 1); e:dados_empurrar('placar', 30); e:dados_somar('loja', 'ouro', 2)
         end",
    );
    assert!(s.erros.is_empty(), "{:?}", s.erros);
    assert_eq!(var(&mut c, "r").as_f64(), Some(17.0));
    assert_eq!(c.estado["dados"]["placar"], json!([20, 30]));
    assert_eq!(c.estado["dados"]["loja"]["ouro"].as_f64(), Some(7.0));
    let (_, s) = rodar("function a_cada_passo(e, dt) dados.placar[1] = 99 end");
    assert_eq!(s.erros.len(), 1);
}

#[test]
fn copia_o_original_mesmo_depois_de_destruido() {
    let mut c = cena();
    let mut s = novo(
        "function a_cada_passo(e, dt) e:clonar('modelo', 50, 60) end",
        &c,
    );
    for id in c.find_all("modelo") {
        c.destroy(id);
    }
    c.flush();
    assert!(c.find("modelo").is_none());
    let r = s.passo(&mut c, 0.1, &[], false);
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    let id = c.find("modelo").expect("nasceu do original").id;
    assert_eq!(c.numero(id, "Transform", "x"), Some(50.0));
    assert_eq!(c.numero(id, "Transform", "y"), Some(60.0));
}

#[test]
fn memoria_do_objeto_clonar_parentes_e_colisao() {
    let mut c = cena();
    let mut s = novo(
        "function ao_iniciar(e) e:save('n', 0); e:clone('modelo', 5, 6) end
         function a_cada_passo(e, dt) e:save('n', e:load('n') + 1); e:set('pontos', e:load('n')) end
         function ao_colidir(e, o)
           if o.etiquetas[1] == 'moeda' and o.largura == 0 then e:set('nome', o.nome); e:set('r', o.id) end
         end",
        &c,
    );
    let colisao = ("colisao".to_string(), json!({"para": 9, "outro": 2}));
    let s1 = s.passo(&mut c, 0.1, &[colisao], false);
    assert!(s1.erros.is_empty(), "{:?}", s1.erros);
    assert_eq!(s1.criados.len(), 1);
    assert_eq!(var(&mut c, "nome"), json!("modelo"));
    assert_eq!(var(&mut c, "r").as_f64(), Some(2.0));
    s.passo(&mut c, 0.1, &[], false);
    assert_eq!(var(&mut c, "pontos").as_f64(), Some(2.0));

    // Pai e filho: o ator passa a ser o objeto "a", que tem a filha "mao".
    let mut c = cena();
    c.create(&json!({"id": 10, "nome": "dedo", "Pai": {"id": 9}, "Transform": {"x": 1, "y": 2}}))
        .expect("filho");
    let mut s = novo(
        "function a_cada_passo(e, dt)
           local f = e:child(1)
           if e:child('dedo').id == f.id and f:parent().name == 'ator' and #e:children() == 1 and not e:parent() then
             f:destroy()
           end
         end",
        &c,
    );
    let saida = s.passo(&mut c, 0.1, &[], false);
    assert!(saida.erros.is_empty(), "{:?}", saida.erros);
    assert!(saida.destruiu);
}

#[test]
fn laco_infinito_e_memoria_desligam_so_aquele_script() {
    for src in [
        "function a_cada_passo(e, dt) while true do end end",
        "function a_cada_passo(e, dt) while true do pcall(function() while true do end end) end end",
        "function a_cada_passo(e, dt) local t = {} for i = 1, 10000 do t[i] = string.rep('x', 100000) .. i end end",
    ] {
        let mut c = cena();
        let mut s = novo(src, &c);
        let saida = s.passo(&mut c, 0.1, &[], false);
        assert_eq!(saida.erros.len(), 1, "{src}: {:?}", saida.erros);
        assert!(s.passo(&mut c, 0.1, &[], false).erros.is_empty());
    }
}

#[test]
fn erro_tem_arquivo_e_linha_e_sintaxe_falha_ao_carregar() {
    let (_, s) = rodar("function a_cada_passo(e, dt)\n local a = nil\n return a.x\nend");
    assert!(s.erros[0].contains("scripts/a.luau:3"), "{:?}", s.erros);
    let c = cena();
    let r = Scripts::novo(&[("scripts/a.luau".into(), "function (".into())], &c);
    assert!(r.err().unwrap_or_default().contains("scripts/a.luau"));
}

#[test]
fn sorteio_e_ruido_iguais_aos_do_rhai_e_sem_acesso_ao_sistema() {
    let mut luau = rodar(
        "function a_cada_passo(e, dt)
           math.randomSeed(42)
           e:set('r', math.random() + math.noise(0.3, 0.7))
           if os == nil and io == nil and require == nil and loadstring == nil then e:set('pontos', 1) end
         end",
    );
    assert!(luau.1.erros.is_empty(), "{:?}", luau.1.erros);
    assert_eq!(var(&mut luau.0, "pontos").as_f64(), Some(1.0));
    let mut c = cena();
    let rhai = "fn a_cada_passo(e, dt) { math.randomSeed(42);
        e.definir(\"r\", math.random() + math.noise(0.3, 0.7)); }";
    c.create(&json!({"id": 20, "nome": "r", "Transform": {"x": 0, "y": 0}, "Script": {"arquivo": "scripts/b.rhai"}}))
        .expect("rhai");
    let mut s = Scripts::novo(
        &[
            ("scripts/a.luau".into(), "".into()),
            ("scripts/b.rhai".into(), rhai.into()),
        ],
        &c,
    )
    .expect("scripts");
    assert!(s.passo(&mut c, 0.1, &[], false).erros.is_empty());
    assert_eq!(var(&mut c, "r"), var(&mut luau.0, "r"));
}

#[test]
fn script_que_estoura_a_memoria_nao_derruba_os_outros() {
    let mut c = cena();
    c.create(&json!({"id": 20, "nome": "bom", "Transform": {"x": 0, "y": 0}, "Script": {"arquivo": "scripts/b.luau"}}))
        .expect("bom");
    let guloso = "guardado = {} function a_cada_passo(e, dt) for i = 1, 10000 do guardado[i] = string.rep('x', 100000) .. i end end";
    let bom = "function a_cada_passo(e, dt) local t = {} for i = 1, 100 do t[i] = string.rep('y', 10000) .. i end e:add('pontos', 1) end";
    let mut s = Scripts::novo(
        &[
            ("scripts/a.luau".into(), guloso.into()),
            ("scripts/b.luau".into(), bom.into()),
        ],
        &c,
    )
    .expect("scripts");
    let primeiro = s.passo(&mut c, 0.1, &[], false);
    assert_eq!(primeiro.erros.len(), 1, "{:?}", primeiro.erros);
    for _ in 0..20 {
        assert!(s.passo(&mut c, 0.1, &[], false).erros.is_empty());
    }
    assert_eq!(var(&mut c, "pontos").as_f64(), Some(21.0));
}

/// Cada caso tentava derrubar ou congelar o jogo; agora termina rápido, com erro ou sem efeito.
#[test]
fn scripts_abusivos_nao_derrubam_nem_congelam() {
    for corpo in [
        "local t = table.create(64, 1) for i = 1, 4 do t = table.create(64, t) end e:dados_empurrar('placar', t)",
        "local s = string.rep('a', 1000000) for i = 1, 5000 do e:emitir(s) end",
        "e:set('nome', string.rep('a', 100000))",
        "pcall(table.move, {}, 1, 2 ^ 31 - 3, 2, {}) string.rep('', 2 ^ 31) table.move({}, 1, 1e18, 2)",
        "local s = string.rep('a', 1000000) while true do local x = s .. 'b' end",
        "for i = 1, 6000 do e:emitir('x') end",
        "local t = {} table.move({9}, 1, 1, 1, dados.placar)",
        "local s = string.rep('a', 1024 * 1024) print(table.unpack(table.create(7000, s)))",
        "local a = {} for i = 1, 64 do a['k' .. i] = string.rep('a', 4096) end for i = 1, 5000 do e:chamar('eu', 'x', a) end",
    ] {
        let mut c = cena();
        let mut s = novo(&format!("function a_cada_passo(e, dt) {corpo} end"), &c);
        let inicio = std::time::Instant::now();
        let saida = s.passo(&mut c, 0.1, &[], false);
        assert!(inicio.elapsed().as_secs() < 5, "{corpo}");
        assert!(saida.emitidos.len() <= 4096, "{corpo}");
        assert_eq!(c.estado["dados"]["placar"], json!([10, 20]), "{corpo}");
        assert_eq!(var(&mut c, "nome"), json!(""), "{corpo}");
    }
}

#[test]
fn e_guardado_nao_vale_depois_e_dados_funciona_de_qualquer_jeito() {
    let mut c = cena();
    let mut s = novo(
        "function a_cada_passo(e, dt)
           if velho then velho:emitir('x') end
           velho = e
         end",
        &c,
    );
    assert!(s.passo(&mut c, 0.1, &[], false).erros.is_empty());
    let saida = s.passo(&mut c, 0.1, &[], false);
    assert_eq!(saida.erros.len(), 1);
    assert!(saida.emitidos.is_empty());

    let (mut c, s) = rodar(
        "function a_cada_passo(e, dt)
           local d = data
           for _, v in pairs(d.placar) do e:add('pontos', v) end
           dados = { meu = 1 }
           if dados.meu == 1 then e:set('r', math.random(3, 3) + math.random(1)) end
         end",
    );
    assert!(s.erros.is_empty(), "{:?}", s.erros);
    assert_eq!(var(&mut c, "pontos").as_f64(), Some(30.0));
    assert_eq!(var(&mut c, "r").as_f64(), Some(4.0));
}

#[test]
fn ritmo_abranda_o_script_do_objeto_e_volta() {
    let (mut c, s) = rodar(
        "function ao_iniciar(e) e:ritmo(0.5, 1) end
         function a_cada_passo(e, dt) e.x += 10 * dt end",
    );
    assert!(s.erros.is_empty(), "{:?}", s.erros);
    assert_eq!(c.ritmo(9), 0.5);
    let mut s = novo("function a_cada_passo(e, dt) e.x += 10 * dt end", &c);
    let antes = c.numero(9, "Transform", "x").unwrap();
    s.passo(&mut c, 0.5, &[], false);
    assert_eq!(c.numero(9, "Transform", "x"), Some(antes + 2.5));
    crate::ritmo::antes(&mut c, 1.0);
    assert_eq!(c.ritmo(9), 1.0);
    let (_, s) = rodar("function ao_iniciar(e) e:ritmo(9) end");
    assert!(s.erros[0].contains("ritmo"), "{:?}", s.erros);
}

#[test]
fn filho_movido_por_script_fica_onde_foi_posto() {
    let (mut c, s) =
        rodar("function ao_iniciar(e) e:objeto('mao'):interpolar('Transform.x', 40, 0) end");
    assert!(s.erros.is_empty(), "{:?}", s.erros);
    let mut t = crate::transicoes::Transicoes::default();
    for (id, p) in s.props {
        t.pedir(&mut c, id, p).unwrap();
    }
    t.avancar(&mut c, 0.1);
    c.avancar(0.1, (800.0, 450.0)).unwrap();
    assert_eq!(c.numero(3, "Transform", "x"), Some(40.0));
    // E continua a seguir o pai.
    c.mover_para(1, 20.0, 20.0);
    c.avancar(0.1, (800.0, 450.0)).unwrap();
    assert_eq!(c.numero(3, "Transform", "x"), Some(50.0));
}

/// As variáveis são copiadas uma vez e partilhadas: o objeto seguinte tem de ver o que o anterior mudou.
#[test]
fn o_objeto_seguinte_ve_as_variaveis_que_o_anterior_mudou() {
    let mut c = cena();
    for _ in 0..3 {
        c.create(&json!({"nome": "b", "Transform": {"x": 0, "y": 0}, "Script": {"arquivo": "scripts/a.luau"}}))
            .unwrap();
    }
    let mut s = novo(
        "function a_cada_passo(e, dt)
           e:piscar(0.1)
           e:somar('pontos', 1)
           jogo.nome = jogo.nome .. tostring(jogo.pontos)
         end",
        &c,
    );
    let r = s.passo(&mut c, 0.1, &[], false);
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert_eq!(var(&mut c, "pontos").as_f64(), Some(4.0));
    assert_eq!(var(&mut c, "nome"), json!("1234"));
}
