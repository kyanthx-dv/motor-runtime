// Inimigo que passa da base custa uma vida. O modelo (parado, fora da tela) não é afetado.
fn a_cada_passo(e, dt) {
    if e.vy > 0.0 && e.y > 470.0 {
        e.somar("vidas", -1);
        e.emitir("dano");
        e.destruir();
        if e.ler("vidas") <= 1 {
            e.definir("fim", true);
            e.emitir("derrota");
            e.parar();
        }
    }
}
