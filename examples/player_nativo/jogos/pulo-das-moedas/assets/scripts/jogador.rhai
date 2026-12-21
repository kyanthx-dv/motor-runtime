// Plataforma com "sensação" melhor: anda com as setas/WASD (ou toque na metade esquerda) e pula com Espaço
// (ou toque na metade direita). Tudo ajustável nas constantes abaixo.
//  - aceleração e atrito: arranca e para com suavidade (no ar controla menos);
//  - coyote time: ainda pode pular 0,1 s depois de sair da plataforma;
//  - pulo guardado: apertar pular um pouco ANTES de pousar vale (0,12 s); segurar o botão pula de novo ao pousar;
//  - pulo variável: soltar o botão cedo corta o pulo (pulo curto); segurar dá o pulo cheio;
//  - queda mais pesada que a subida, para o pulo não ficar "boiando".
fn ao_iniciar(e) {
    e.salvar("chao", 0.0);
    e.salvar("guardado", 0.0);
    e.salvar("antes", false);
    e.salvar("subindo", false);
}

fn ao_colidir(e, outro) {
    // Só conta como chão se o topo do outro está abaixo do centro do jogador (bater a cabeça no teto não dá pulo).
    if outro.etiquetas.contains("chao") && outro.y - outro.altura / 2.0 > e.y {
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

    // Horizontal: vai em direção à velocidade desejada sem teleportar.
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

    // Pulo guardado: o aperto vale por um tempinho.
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

    // Pulo variável: soltou o botão no meio da subida, corta a subida.
    if e.obter("subindo") {
        if e.vy >= 0.0 {
            e.salvar("subindo", false);
        } else if !e.acao {
            e.vy = e.vy * 0.45;
            e.salvar("subindo", false);
        }
    }

    // Queda mais pesada.
    if e.vy > 0.0 {
        e.vy = e.vy + queda_extra * dt;
    }
    e.salvar("chao", chao);

    // Caiu no buraco: perde uma vida e volta ao início da fase.
    if e.y > 520.0 {
        // As escritas só valem depois da função: por isso a conta é feita aqui, em cima do valor lido.
        let restantes = e.ler("vidas") - 1;
        e.somar("vidas", -1);
        e.emitir("dano");
        if restantes <= 0 {
            e.definir("fim", true);
            e.emitir("derrota");
            e.parar();
        }
        e.x = 60.0;
        e.y = 330.0;
        e.vx = 0.0;
        e.vy = 0.0;
        e.salvar("subindo", false);
    }
}
