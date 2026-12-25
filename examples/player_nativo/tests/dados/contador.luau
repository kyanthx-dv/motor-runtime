-- Feito com blocos no editor da Veyra. Mude pelos blocos: o que for escrito aqui se perde.

quando("comecar", function(e)
    e:criar{x = 400, y = 120, texto = "Cliques: 0"}
    esperar_quadro()
    do
        local alvo = e:ultima_copia()
        e.vars.obj_placar = alvo and alvo.id
    end
end)

quando("tela", "apertou", function(e)
    e.vars.cliques = (e.vars.cliques or 0) + 1
    do
        local alvo = e:objeto(e.vars.obj_placar)
        if alvo then
            alvo:escrever(tostring("Cliques: ") .. tostring((e.vars.cliques or 0)))
        end
    end
end)

--[==[VEYRA_BLOCOS {"versao":1,"blocos":[{"t":"comecar","corpo":[{"t":"criar","f":"texto","x":400,"y":120,"txt":"Cliques: 0","g":{"onde":"objeto","n":"placar"}}]},{"t":"tela","como":"apertou","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"objeto","n":"cliques"}},{"t":"escrever","v":{"v":"juntar","a":"Cliques: ","b":{"v":"var","onde":"objeto","n":"cliques"}},"o":{"o":"var","onde":"objeto","n":"placar"}}]}]}]==]
