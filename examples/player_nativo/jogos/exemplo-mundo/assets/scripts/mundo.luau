-- Gera um mundo pela semente: água, areia, grama e pedra pela altura, com árvores de um modelo.
local LARGURA_DO_RELEVO = 14

quando("comecar", function(e)
    math.noiseSeed(jogo.semente)
    local colunas, linhas = e:tamanho_do_mapa("mundo")
    for c = 1, colunas do
        for l = 1, linhas do
            local altura = math.noise(c / LARGURA_DO_RELEVO, l / LARGURA_DO_RELEVO)
            local tile = 4
            if altura < 0.42 then tile = 1
            elseif altura < 0.47 then tile = 2
            elseif altura < 0.64 then tile = 3 end
            e:pintar_celula("mundo", c, l, tile)
            if tile == 3 and math.noise(c * 0.9 + 50, l * 0.9) > 0.66 then
                e:clonar("arvore", c * 16 - 8, l * 16 - 2)
            end
        end
        if c % 5 == 0 then esperar_quadro() end
    end
    e:criar{nome = "placa", x = 400, y = 40, texto = "Mundo {semente}", cor = {255, 240, 190}}
end)

-- Tocar na tela cria uma bola que brilha.
quando("tela", function(e)
    e:criar{forma = "circulo", x = e.toque_x, y = e.toque_y, w = 14, h = 14, cor = {255, 120, 60}}
    e:particulas("brilho", e.toque_x, e.toque_y)
end)
