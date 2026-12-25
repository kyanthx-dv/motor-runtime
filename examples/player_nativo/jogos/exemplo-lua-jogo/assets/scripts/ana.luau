-- Ana conversa quando o jogador encosta nela e leva para a caverna.
quando("tocar", "jogador", function(e)
    falar("Ana", "Que bom que você veio! Achei uma caverna no meio da floresta.")
    local resposta = perguntar("Ana", "Quer entrar comigo?", "Quero!", "Agora não")
    if resposta == 1 then
        e:dados_empurrar("mochila", "lanterna")
        falar("Ana", "Então leve esta lanterna.")
        e:particulas("confete")
        esperar(0.8)
        e:ir_para("caverna", "circulo", 0.6)
    else
        falar("Ana", "Tudo bem. Estou aqui se mudar de ideia.")
    end
end)
