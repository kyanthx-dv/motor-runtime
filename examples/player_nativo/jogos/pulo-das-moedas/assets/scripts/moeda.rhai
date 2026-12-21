// As moedas flutuam suavemente, fora de fase umas das outras.
fn ao_iniciar(e) {
    e.salvar("y0", e.y);
}

fn a_cada_passo(e, dt) {
    e.y = e.obter("y0") + sin(e.tempo * 3.0 + e.x * 0.02) * 4.0;
}
