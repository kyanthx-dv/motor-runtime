-- As moedas flutuam suavemente, fora de fase umas das outras.
function ao_iniciar(e)
    e:salvar("y0", e.y)
end

function a_cada_passo(e, dt)
    e.y = e:obter("y0") + math.sin(e.tempo * 3 + e.x * 0.02) * 4
end
