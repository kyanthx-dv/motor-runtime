-- Tocar numa árvore manda o aviso "ir"; o botão "machado" da interface dá o golpe.
quando("aviso", "ir", function(e, x)
    e:interpolar("Transform.x", x - 55, 0.25)
end)

quando("botao", "machado", function(e)
    if e.vars.ocupado then return end
    e.vars.ocupado = true
    e:interpolar("Transform.y", 205, 0.12)
    esperar(0.12)
    e:interpolar("Transform.y", 250, 0.08)
    esperar(0.08)
    e:avisar("golpe", e.x + 55)
    e:interpolar("Transform.y", 235, 0.15)
    esperar(0.15)
    e.vars.ocupado = false
end)
