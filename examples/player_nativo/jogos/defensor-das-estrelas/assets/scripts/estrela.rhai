// Estrelas de fundo descem devagar, cada uma na sua velocidade, e voltam ao topo.
fn a_cada_passo(e, dt) {
    let v = 15.0 + (e.id % 4) * 12.0;
    e.y += v * dt;
    if e.y > 455.0 { e.y = -5.0; }
}
