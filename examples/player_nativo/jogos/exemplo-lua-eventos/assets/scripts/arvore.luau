quando("comecar", function(e) e.vars.vida = 3 end)

quando("clicado", function(e) e:avisar("ir", e.x) end)

quando("aviso", "golpe", function(e, x)
    if math.abs(x - e.x) > 30 or e.vars.vida <= 0 then return end
    e.vars.vida -= 1
    local copa = e:filho("copa")
    -- Treme: três vezes para cada lado.
    local lugar = e.x
    for i = 1, 3 do
        e.x = lugar + 5
        esperar(0.04)
        e.x = lugar - 5
        esperar(0.04)
    end
    e.x = lugar
    if e.vars.vida > 0 then return end

    -- Quebrou: some aos poucos, dá madeira e nasce de novo.
    jogo.madeira += 3
    e:interpolar("Sprite.alfa", 0, 0.4)
    copa:interpolar("Sprite.alfa", 0, 0.4)
    esperar(3)
    e:interpolar("Sprite.alfa", 1, 0.6)
    copa:interpolar("Sprite.alfa", 1, 0.6)
    e.vars.vida = 3
end)
