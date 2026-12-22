// Regras de vida do jogador: invencibilidade curta, cura, relógio, dicas e pontuação final.
fn a_cada_passo(e, dt) {
    // movimento: o script manda na velocidade do jogador (escritas do script valem por cima do movimento nativo)
    let ix = e.input_x; let iy = e.input_y;
    let n = math.sqrt(ix * ix + iy * iy);
    if n > 1.0 { ix = ix / n; iy = iy / n; }
    e.vx = ix * 150.0; e.vy = iy * 150.0;

    // ciclo de dia e noite (filtro "noite") e vermelho de dor (filtro "tom"), conduzidos por variáveis
    let ciclo = math.sin(e.get("tempo").to_float() * 0.03) * 1.3;
    e.set("noite", math.clamp(ciclo, 0.0, 0.85));
    if e.get("imune").to_float() == 1.0 { e.set("dano_tom", 0.4 * (1.0 - e.get("imune_t").to_float() / 1.2)); } else { e.set("dano_tom", 0.0); }

    // enquanto conversa, o jogador fica parado (o mundo continua)
    if e.get("dialogo_aberto") { e.vx = 0.0; e.vy = 0.0; }

    let fim = e.get("fim").to_float();
    if fim == 0.0 { e.add("tempo", dt); }

    if e.get("imune").to_float() == 1.0 {
        e.add("imune_t", dt);
        if e.get("imune_t").to_float() > 1.2 { e.set("imune", 0); e.set("imune_t", 0); }
    }
    if e.get("dica").to_float() == 1.0 {
        e.add("dica_t", dt);
        if e.get("dica_t").to_float() > 9.0 { e.set("dica", 0); }
    }
    if e.get("aviso").to_float() == 1.0 {
        e.add("aviso_t", dt);
        if e.get("aviso_t").to_float() > 2.5 { e.set("aviso", 0); e.set("aviso_t", 0); }
    }

    // poção: uma cura por aperto (Q)
    if e.get("botao_curar") {
        if e.get("curar_prev").to_float() == 0.0 {
            e.set("curar_prev", 1);
            if e.get("item_pocao").to_float() > 0.0 && e.get("vida").to_float() < 5.0 && fim == 0.0 {
                e.add("item_pocao", -1);
                e.add("vida", 1);
            }
        }
    } else {
        e.set("curar_prev", 0);
    }

    if e.get("vida").to_float() <= 0.0 && fim == 0.0 { e.set("fim", 2); }

    // vitória: calcula a pontuação uma única vez e guarda no placar (lista persistente)
    if fim == 1.0 && e.get("registrado").to_float() == 0.0 {
        let bonus = 300.0 - e.get("tempo").to_float();
        if bonus < 0.0 { bonus = 0.0; }
        let extras = 0.0;  // 150 pontos por missão extra concluída
        if e.get("quest_coelhos").to_float() == 2.0 { extras += 150.0; }
        if e.get("quest_cogumelos").to_float() == 2.0 { extras += 150.0; }
        if e.get("quest_tesouro").to_float() == 2.0 { extras += 150.0; }
        if e.get("quest_lobos").to_float() == 2.0 { extras += 150.0; }
        extras += e.get("guardas_abatidos").to_float() * 50.0;
        let pontos = (e.get("item_cristal").to_float() * 100.0 + e.get("item_moeda").to_float() * 10.0
                      + e.get("vida").to_float() * 50.0 + bonus * 2.0 + extras).to_int();
        e.set("pontuacao", pontos);
        e.set("registrado", 1);
        e.dados_empurrar("placar", pontos);
    }

    // melhor pontuação: maior valor da lista
    let melhor = 0;
    for p in dados.placar { if p > melhor { melhor = p; } }
    e.set("melhor", melhor);
}
