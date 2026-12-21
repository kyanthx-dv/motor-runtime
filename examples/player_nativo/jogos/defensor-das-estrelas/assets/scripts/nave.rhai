// A nave atira enquanto o botão de ação está apertado (Espaço ou toque na metade direita), com intervalo entre tiros.
fn a_cada_passo(e, dt) {
    let espera = e.obter("espera");
    if type_of(espera) == "()" { espera = 0.0; }
    espera -= dt;
    if e.acao && espera <= 0.0 {
        e.clonar("modelo_bala", e.x, e.y - 22.0, 0.0, -480.0);
        e.emitir("tiro");
        espera = 0.2;
    }
    e.salvar("espera", espera);
}
