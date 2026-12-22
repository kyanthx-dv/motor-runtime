// Cristal que flutua: o ruído suave (math.noise) desloca o cristal em volta do ponto original.
fn ao_iniciar(e) { e.save("bx", e.x); e.save("by", e.y); }
fn a_cada_passo(e, dt) {
    let t = e.time * 0.7;
    e.x = e.load("bx") + (math.noise(t, e.id * 3.7) - 0.5) * 14.0;
    e.y = e.load("by") + (math.noise(t + 40.0, e.id * 3.7) - 0.5) * 14.0;
}
