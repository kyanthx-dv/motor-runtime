// As moedas flutuam suavemente. Cada moeda guarda a própria altura inicial e balança fora de fase com as outras.
fn ao_iniciar(e) {
    e.salvar("y0", e.y);
}

fn a_cada_passo(e, dt) {
    e.y = e.obter("y0") + sin(e.tempo * 3.0 + e.x * 0.02) * 3.0;
}
