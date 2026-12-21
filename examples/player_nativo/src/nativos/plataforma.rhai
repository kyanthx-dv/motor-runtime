// Movimento nativo de plataforma (tipo "plataforma"): anda com setas/WASD/joystick e pula com Espaço ou o botão de ação.
// Vale para a entidade com a etiqueta "jogador" que não tem `Script` próprio.
// Acelera e freia com suavidade, coyote time (0,1 s), pulo guardado (0,12 s), pulo variável e queda mais pesada.
fn ao_iniciar(e) {
    e.salvar("chao", 0.0);
    e.salvar("guardado", 0.0);
    e.salvar("antes", false);
    e.salvar("subindo", false);
}

fn ao_colidir(e, outro) {
    // Conta como chão se o topo do outro está abaixo do centro (bater a cabeça no teto não dá pulo).
    if outro.y - outro.altura / 2.0 > e.y {
        e.salvar("chao", 0.1);
    }
}

fn a_cada_passo(e, dt) {
    let velocidade = 220.0;
    let aceleracao_chao = 1800.0;
    let aceleracao_ar = 1100.0;
    let atrito = 2200.0;
    let forca_pulo = 620.0;
    let queda_extra = 520.0;

    let chao = e.obter("chao") - dt;
    let no_chao = chao > 0.0;

    let alvo = e.entrada_x * velocidade;
    let a = if e.entrada_x == 0.0 { atrito } else if no_chao { aceleracao_chao } else { aceleracao_ar };
    let passo = a * dt;
    let vx = e.vx;
    if vx < alvo - passo {
        e.vx = vx + passo;
    } else if vx > alvo + passo {
        e.vx = vx - passo;
    } else {
        e.vx = alvo;
    }

    let apertou = e.acao && !e.obter("antes");
    e.salvar("antes", e.acao);
    let guardado = if apertou { 0.12 } else { e.obter("guardado") - dt };
    if (guardado > 0.0 || e.acao) && no_chao && e.vy > -50.0 {
        e.vy = -forca_pulo;
        chao = 0.0;
        guardado = 0.0;
        e.salvar("subindo", true);
        e.emitir("pulo");
    }
    e.salvar("guardado", guardado);

    if e.obter("subindo") {
        if e.vy >= 0.0 {
            e.salvar("subindo", false);
        } else if !e.acao {
            e.vy = e.vy * 0.45;
            e.salvar("subindo", false);
        }
    }

    if e.vy > 0.0 {
        e.vy = e.vy + queda_extra * dt;
    }
    e.salvar("chao", chao);
}
