-- Mudar cores e a interface por código (cada linha tem o mesmo nome em inglês: colorize, cover, rainbow, set_ui).
function ao_iniciar(e)
    e:salvar("vez", 0)
end

function a_cada_passo(e, dt)
    if e:ler("mudar") then
        e:definir("mudar", false)
        local vez = e:obter("vez") + 1
        e:salvar("vez", vez)
        -- Pintar: num desenho branco a cor sai exata.
        local cor = if vez % 2 == 1 then {160, 60, 220} else {80, 200, 120}
        e:colorir(cor, 0.5)
        e:mudar_ui("mudar", "estilo.imagem.cor", cor, 0.5)
        e:mudar_ui("titulo", "texto", "Mudou " .. vez .. "x")
    end
end
