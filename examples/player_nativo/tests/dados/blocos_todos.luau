-- Feito com blocos no editor da Veyra. Mude pelos blocos: o que for escrito aqui se perde.
local function ler_x(o) return o and o.x or 0 end
local function lista(n) return dados[n] or {} end
local function tem_na_lista(n, v)
    for _, x in dados[n] or {} do
        if x == v then return true end
    end
    return false
end
local function distancia(e, o) return o and math.dist(e.x, e.y, o.x, o.y) or 0 end
local function andar_ate(e, o, v)
    local d = o and math.dist(e.x, e.y, o.x, o.y) or 0
    e.vx = d > 2 and (o.x - e.x) / d * v or 0
    e.vy = d > 2 and (o.y - e.y) / d * v or 0
end
local meus = {}

meus["dar dano"] = function(e, valor)
    jogo.pontos = jogo.pontos + valor
    esperar(0.05)
end

quando("comecar", function(e)
    local forca_total = 0
    -- fecha ]==] e "aspas"
    -- duas linhas
    forca_total = 2 + (3 * 4)
    e.vars.n = forca_total
    e.vars.n = (e.vars.n or 0) + (-4)
    jogo.pontos = (e.vars.n or 0)
    for i = 1, 3 do
        jogo.pontos = jogo.pontos + 1
        esperar(0.05)
    end
    for i = 1, 9 do
        do break end
    end
    while not (jogo.pontos >= 15) do
        jogo.pontos = jogo.pontos + 1
        esperar_quadro()
    end
    if (jogo.pontos == 15) and (not false) then
        meus["dar dano"](e, 5)
    else
        jogo.pontos = -1
    end
    if math.random() * 100 < 100 then
        jogo.pontos = jogo.pontos + 100
    else
        e:parar()
    end
    e.x = ler_x(e:objeto("alvo"))
    e.y += 10
    e:interpolar("vida.atual", (e:atributo("vida", "atual") or 0) + (-10), 0)
    e:interpolar("vida.atual", (e:atributo("vida", "atual") or 0) + (-10), 0)
    do
        local alvo = e:objeto("alvo")
        if alvo then
            alvo:interpolar("Transform.y", 33, 0)
        end
    end
    do
        local alvo = e:objeto("alvo")
        if alvo then
            alvo:interpolar("Transform.x", alvo.x + 7, 0)
        end
    end
    do
        local alvo = e:objeto("não existe")
        if alvo then
            alvo:interpolar("Transform.x", 1, 0)
        end
    end
    e:interpolar("Sprite.rot", math.rad(90), 0)
    e:interpolar("Sprite.alfa", 0.5, 0)
    e:interpolar("Sprite.escala", 2, 0.05, {curva = "elastico"})
    esperar(0.05)
    e:interpolar("Sprite.escala", 1, 0.05)
    e:interpolar("Sprite.cor", {235, 90, 90}, 0.1)
    e:desligar("contorno")
    e:interpolar("Transform.x", 300, 0.05)
    e:interpolar("Transform.y", 120, 0.05)
    esperar(0.05)
    e.vx = math.cos(math.rad(90)) * 100
    e.vy = math.sin(math.rad(90)) * 100
    e.vx = 0
    e.vy = 0
    e.vx = e.entrada_x * 150
    e.vy = e.entrada_y * 150
    andar_ate(e, e:objeto("alvo"), 80)
    e.vx = 0
    e.vy = 0
    e:clonar("alvo", math.random(1, 9), 100)
    e:velocidade(50 / 100, 0.01)
    e:mudar_ui("total", "texto", tostring(tostring("Total: ") .. tostring(jogo.pontos)))
    e:emitir("moeda")
    e:abrir_interface("loja")
    e:fechar_interface("loja")
    jogo.nota = math.round(distancia(e, e:objeto("alvo")))
    e:avisar("pronto")
    e:dados_empurrar("mochila", "pedra")
    e:dados_empurrar("mochila", "chave")
    e:dados_empurrar("mochila", 7)
    e:dados_remover("mochila", 1)
    e:dados_definir("mochila", 2, 30)
    if tem_na_lista("mochila", "chave") then
        jogo.itens = #lista("mochila") + (lista("mochila")[2] or 0)
    end
    for _, item in lista("mochila") do
        if item == "chave" then
            jogo.itens = jogo.itens + 100
        end
    end
    e:dados_limpar("gastos")
    falar("Ana", tostring(tostring("Itens: ") .. tostring(jogo.itens)))
    if perguntar("Ana", "Vamos?", "Sim", "Não") == 1 then
        e:parar()
    else
        jogo.itens = jogo.itens + 1000
    end
    e:dialogo("velho")
    e:camera_seguir(e.nome)
    e:camera_zoom(150 / 100, 0.05)
    esperar(0.05)
    e:camera_seguir()
    e:tremer(8, 0.4)
    e:efeito("flash", {cor = {255, 255, 255}, duracao = 0.25})
    do
        local alvo = e:objeto("alvo")
        if alvo then
            e:particulas("faisca", alvo.x, alvo.y)
        end
    end
    e:particulas("confete", 100, 100)
    e:animar("auto")
    e:pausar()
    e:ir_para("fase2", "circulo")
    e:reiniciar_cena()
    esperar_ate(function() return jogo.recebi == 1 end)
    do
        local alvo = e:objeto("alvo")
        if alvo then
            alvo:destruir()
        end
    end
    jogo.fim = 1
    do return end
    jogo.fim = 2
end)

quando("aviso", "pronto", function(e)
    jogo.recebi = 1
end)

quando("passo", function(e)
    jogo.passos = jogo.passos + 1
end)

a_cada(0.5, function(e)
    jogo.meios = jogo.meios + 1
end)

quando("botao", "total", "tocado", function(e)
    jogo.pontos = jogo.pontos + 1
end)

quando("tecla", "espaco", "apertou", function(e)
    while true do
        do break end
        esperar_quadro()
    end
end)

quando("clicado", function(e)
    e:destruir()
end)

quando("tocar", "alvo", function(e, outro)
    do
        local alvo = e:objeto(outro.id)
        if alvo then
            alvo:destruir()
        end
    end
end)

--[==[VEYRA_BLOCOS {"versao":1,"blocos":[{"t":"comecar","corpo":[{"t":"nota","texto":"fecha \u005d==] e \"aspas\"\nduas linhas"},{"t":"var_mudar","n":{"v":"var","onde":"local","n":"força total"},"v":{"v":"conta","op":"+","a":2,"b":{"v":"conta","op":"*","a":3,"b":4}}},{"t":"var_mudar","n":{"v":"var","onde":"objeto","n":"n"},"v":{"v":"var","onde":"local","n":"força total"}},{"t":"var_somar","v":-4,"n":{"v":"var","onde":"objeto","n":"n"}},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"pontos"},"v":{"v":"var","onde":"objeto","n":"n"}},{"t":"repetir","n":3,"corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"pontos"}},{"t":"esperar","s":0.05}]},{"t":"repetir","n":9,"corpo":[{"t":"sair"}]},{"t":"repetir_ate","c":{"v":"cmp","op":">=","a":{"v":"var","onde":"jogo","n":"pontos"},"b":15},"corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"pontos"}}]},{"t":"se","c":{"v":"e_ou","op":"and","a":{"v":"cmp","op":"==","a":{"v":"var","onde":"jogo","n":"pontos"},"b":15},"b":{"v":"nao","a":false}},"corpo":[{"t":"usar","n":"dar dano","v":5}],"senao":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"pontos"},"v":-1}]},{"t":"chance","p":100,"corpo":[{"t":"var_somar","v":100,"n":{"v":"var","onde":"jogo","n":"pontos"}}],"senao":[{"t":"fim"}]},{"t":"mudar","a":"x","o":{"o":"eu"},"v":{"v":"attr","a":"x","o":{"o":"nome","n":"alvo"}}},{"t":"somar","v":10,"a":"y","o":{"o":"eu"}},{"t":"somar","v":-10,"a":"vida","o":{"o":"eu"}},{"t":"somar","v":-10,"a":"vida","o":{"o":"eu"}},{"t":"mudar","a":"y","o":{"o":"nome","n":"alvo"},"v":33},{"t":"somar","v":7,"a":"x","o":{"o":"nome","n":"alvo"}},{"t":"mudar","a":"x","o":{"o":"nome","n":"não existe"},"v":1},{"t":"mudar","a":"angulo","o":{"o":"eu"},"v":90},{"t":"mudar","a":"opacidade","o":{"o":"eu"},"v":0.5},{"t":"aos_poucos","a":"tamanho","o":{"o":"eu"},"v":2,"s":0.05,"c":"elastico","e":true},{"t":"aos_poucos","a":"tamanho","o":{"o":"eu"},"v":1,"s":0.05,"c":"suave","e":false},{"t":"cor","o":{"o":"eu"},"c":"#EB5A5A","s":0.1},{"t":"ligar","l":"desligar","p":"contorno"},{"t":"ir","o":{"o":"eu"},"x":300,"y":120,"s":0.05,"e":true},{"t":"angulo","g":90,"v":100},{"t":"parado"},{"t":"controle","v":150},{"t":"seguir","o":{"o":"nome","n":"alvo"},"v":80},{"t":"parado"},{"t":"copia","n":"alvo","x":{"v":"sorteio","a":1,"b":9},"y":100},{"t":"lenta","p":50,"s":0.01},{"t":"texto_ui","id":"total","v":{"v":"juntar","a":"Total: ","b":{"v":"var","onde":"jogo","n":"pontos"}}},{"t":"som","n":"moeda"},{"t":"interface","f":"abrir","n":"loja"},{"t":"interface","f":"fechar","n":"loja"},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"nota"},"v":{"v":"fun","f":"round","a":{"v":"distancia","o":{"o":"nome","n":"alvo"}}}},{"t":"avisar","n":"pronto"},{"t":"lista_por","v":"pedra","n":"mochila"},{"t":"lista_por","v":"chave","n":"mochila"},{"t":"lista_por","v":7,"n":"mochila"},{"t":"lista_tirar","i":1,"n":"mochila"},{"t":"lista_mudar","i":2,"n":"mochila","v":30},{"t":"se","c":{"v":"lista_tem","n":"mochila","a":"chave"},"corpo":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"itens"},"v":{"v":"conta","op":"+","a":{"v":"lista_tam","n":"mochila"},"b":{"v":"lista_item","n":"mochila","i":2}}}]},{"t":"para_cada","n":"mochila","corpo":[{"t":"se","c":{"v":"cmp","op":"==","a":{"v":"item"},"b":"chave"},"corpo":[{"t":"var_somar","v":100,"n":{"v":"var","onde":"jogo","n":"itens"}}]}]},{"t":"lista_limpar","n":"gastos"},{"t":"falar","q":"Ana","v":{"v":"juntar","a":"Itens: ","b":{"v":"var","onde":"jogo","n":"itens"}}},{"t":"perguntar","q":"Ana","v":"Vamos?","a":"Sim","b":"Não","corpo":[{"t":"fim"}],"senao":[{"t":"var_somar","v":1000,"n":{"v":"var","onde":"jogo","n":"itens"}}]},{"t":"dialogo","n":"velho"},{"t":"cam_seguir","o":{"o":"eu"}},{"t":"cam_zoom","z":150,"s":0.05,"e":true},{"t":"cam_parar"},{"t":"tremer","f":8,"s":0.4},{"t":"clarao","c":"#FFFFFF","s":0.25},{"t":"particulas","n":"faisca","o":{"o":"nome","n":"alvo"}},{"t":"particulas_em","n":"confete","x":100,"y":100},{"t":"animar","n":"auto"},{"t":"pausar"},{"t":"cena","n":"fase2","f":"circulo"},{"t":"recomecar"},{"t":"esperar_ate","c":{"v":"cmp","op":"==","a":{"v":"var","onde":"jogo","n":"recebi"},"b":1}},{"t":"destruir","o":{"o":"nome","n":"alvo"}},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"fim"},"v":1},{"t":"parar"},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"fim"},"v":2}]},{"t":"definir","n":"dar dano","corpo":[{"t":"var_somar","v":{"v":"param"},"n":{"v":"var","onde":"jogo","n":"pontos"}},{"t":"esperar","s":0.05}]},{"t":"aviso","n":"pronto","corpo":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"recebi"},"v":1}]},{"t":"quadro","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"passos"}}]},{"t":"cada","s":0.5,"corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"meios"}}]},{"t":"botao","id":"total","como":"tocado","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"pontos"}}]},{"t":"tecla","k":"espaco","como":"apertou","corpo":[{"t":"sempre","corpo":[{"t":"sair"}]}]},{"t":"clicado","corpo":[{"t":"destruir","o":{"o":"eu"}}]},{"t":"tocar","quem":"alvo","corpo":[{"t":"destruir","o":{"o":"outro"}}]}]}]==]
