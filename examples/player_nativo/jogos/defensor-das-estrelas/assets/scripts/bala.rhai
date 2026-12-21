// Some ao sair pela parte de cima. O modelo (parado, fora da tela) não é afetado: só vale com velocidade para cima.
fn a_cada_passo(e, dt) {
    if e.vy < 0.0 && e.y < -10.0 {
        e.destruir();
    }
}
