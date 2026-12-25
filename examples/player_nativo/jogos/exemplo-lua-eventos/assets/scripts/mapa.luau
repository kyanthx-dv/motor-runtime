-- Script da cena: roda sem precisar de nenhum objeto (veja "scripts" em cena.json).
quando("comecar", function(e)
    esperar_ate(function() return jogo.madeira >= 9 end)
    jogo.ajuda = "Muito bem! Já dá para uma casa."
end)
