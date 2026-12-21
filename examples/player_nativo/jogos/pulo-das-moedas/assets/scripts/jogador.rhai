// Plataforma: anda com as setas/WASD (ou toque na metade esquerda) e pula com Espaço (ou toque na metade direita).
// "chao" guarda por quanto tempo ainda vale pular depois de tocar numa plataforma (tolerância de 0,1 s).
fn ao_iniciar(e) {
    e.salvar("chao", 0.0);
}

fn ao_colidir(e, outro) {
    // Só conta como chão se o topo do outro está abaixo do centro do jogador (bater a cabeça no teto não dá pulo).
    if outro.etiquetas.contains("chao") && outro.y - outro.altura / 2.0 > e.y {
        e.salvar("chao", 0.1);
    }
}

fn a_cada_passo(e, dt) {
    e.vx = e.entrada_x * 220.0;

    let chao = e.obter("chao") - dt;
    if e.acao && chao > 0.0 && e.vy > -50.0 {
        e.vy = -620.0;
        chao = 0.0;
        e.emitir("pulo");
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
    }
}
