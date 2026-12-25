-- O baú treme, abre com uma explosão e dá moedas.
local aberto = false

quando("tocar", "jogador", function(e)
    if aberto then return end
    aberto = true
    e:camera_seguir("bau")
    e:camera_zoom(3, 0.6)
    esperar(0.7)
    e:tremer(8, 0.8)
    e:animar("aberto")
    e:particulas("explosao")
    esperar(0.8)
    e:particulas("brilho")
    jogo.moedas += 50
    e:salvar_jogo()
    falar("", "Você achou 50 moedas!")
    e:camera_zoom(2, 0.5)
    e:camera_seguir("jogador")
end)
