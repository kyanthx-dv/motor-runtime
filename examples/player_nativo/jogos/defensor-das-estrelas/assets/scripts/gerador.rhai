// Cria inimigos em ritmo crescente: quanto mais pontos, mais rápidos e mais frequentes.
fn a_cada_passo(e, dt) {
    // Tela de título: o jogo começa quando o botão de ação é apertado.
    if !e.ler("jogando") {
        if e.acao { e.definir("jogando", true); }
        return;
    }
    let espera = e.obter("espera");
    if type_of(espera) == "()" { espera = 1.0; }
    espera -= dt;
    if espera <= 0.0 {
        let pontos = e.ler("pontos");
        let descida = 70.0 + e.sortear(0.0, 40.0) + pontos * 3.0;
        e.clonar("modelo_inimigo", e.sortear(30.0, 770.0), -20.0, e.sortear(-25.0, 25.0), descida);
        espera = 1.1 - pontos * 0.025;
        if espera < 0.3 { espera = 0.3; }
    }
    e.salvar("espera", espera);
}
