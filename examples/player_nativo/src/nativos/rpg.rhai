// Movimento nativo de RPG visto de cima (tipo "rpg"): 4 direções com diagonal na mesma velocidade.
// Vale para a entidade com a etiqueta "jogador" que não tem `Script` próprio. Sem gravidade.
fn a_cada_passo(e, dt) {
    let velocidade = 160.0;
    let aceleracao = 1600.0;
    let atrito = 2000.0;

    let ax = e.entrada_x;
    let ay = e.entrada_y;
    let m = (ax * ax + ay * ay).sqrt();
    if m > 1.0 {
        ax = ax / m;
        ay = ay / m;
    }
    let alvo_x = ax * velocidade;
    let alvo_y = ay * velocidade;
    let a = if m == 0.0 { atrito } else { aceleracao };
    let passo = a * dt;

    let vx = e.vx;
    if vx < alvo_x - passo {
        e.vx = vx + passo;
    } else if vx > alvo_x + passo {
        e.vx = vx - passo;
    } else {
        e.vx = alvo_x;
    }
    let vy = e.vy;
    if vy < alvo_y - passo {
        e.vy = vy + passo;
    } else if vy > alvo_y + passo {
        e.vy = vy - passo;
    } else {
        e.vy = alvo_y;
    }
}
