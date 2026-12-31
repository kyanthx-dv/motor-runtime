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
local function ler_vel(o, k) return o and o:atributo("Velocity", k) or 0 end
local function acesa(o, c, k)
    if not o then return false end
    local v = o:atributo(c, k)
    if v == nil then return o:atributo(c, "raio") ~= nil or o:atributo(c, "cor") ~= nil end
    return v == true
end
local function andando(o)
    local x, y = o.vx or o:atributo("Velocity", "vx") or 0, o.vy or o:atributo("Velocity", "vy") or 0
    if math.abs(x) + math.abs(y) > 5 then return math.atan2(y, x) end
    return nil
end
local function rumo(a, b) return b and math.atan2(b.y - a.y, b.x - a.x) end
local function angulo_ate(e, o) return o and math.deg(math.atan2(o.y - e.y, o.x - e.x)) or 0 end
local function virar(o, a, mais) if a then o:interpolar("Sprite.rot", a + (mais or 0), 0) end end
local function atirar(e, n, o, a, v, d)
    a = a or o.giro
    local x, y = math.cos(a), math.sin(a)
    e:clonar(n, o.x + x * d, o.y + y * d, x * v, y * v)
end
local function ler_ui(e, id, k) return e:ler_ui(id, k) or 0 end
local function andar_ate(e, o, v, perto)
    local d = o and math.dist(e.x, e.y, o.x, o.y) or 0
    e.vx = d > perto and (o.x - e.x) / d * v or 0
    e.vy = d > perto and (o.y - e.y) / d * v or 0
end
local meus = {}

meus["dar dano"] = function(e, valor)
    jogo.pontos = jogo.pontos + valor
    esperar(0.05)
end

quando("comecar", function(e)
    e:interpolar("Sprite.alfa", 0.4, 0)
    e:mudar_ui("total", "opacidade", 0.3, 0)
    e:mudar_ui("total", "visivel", false)
    e:interpolar("ui." .. "total" .. ".w", 90, 0.05, {curva = "sai"})
    esperar(0.05)
    e:interpolar("ui." .. "total" .. ".h", 40, 0.05, {vai_e_volta = true})
    e:interpolar("Sprite.largura", 64, 0)
    e:interpolar("Sprite.altura", 12, 0.05)
    esperar(0.05)
    esperar(0.05)
    jogo.largo = e.largura
    jogo.largo_ui = ler_ui(e, "total", "w")
    virar(e, e:mira(nil, e.x, e.y), math.rad(90))
    do
        local alvo = e:objeto("chao")
        if alvo then
            virar(alvo, andando(alvo))
        end
    end
    virar(e, rumo(e, e:objeto("chao")))
    atirar(e, "alvo", e, e.giro, 300, 5)
    e:mudar_luz{ligada = true, raio = 60}
    esperar(0.05)
    if acesa(e:objeto(e.id), "Luz", "ligada") and (not e:no_celular()) then
        e:mudar_luz{ligada = not acesa(e:objeto(e.id), "Luz", "ligada")}
    end
    esperar(0.05)
    jogo.apagou = acesa(e:objeto(e.id), "Luz", "ligada") == false
    jogo.angulos = math.deg(e:mira() or 0) * angulo_ate(e, e:objeto("chao"))
    e:salvar_jogo()
    if e:tem_jogo_salvo() then
        e:carregar_jogo()
        e:novo_jogo()
    end
    e:interpolar("Sprite.alfa", e.opacidade + -0.1, 0)
    esperar(0.05)
    jogo.opaco = e.opacidade * 100
    jogo.opaco_ui = ler_ui(e, "total", "opacidade") * 100
    jogo.curto = e:abreviar(1540)
end)

quando("criado", "bola", function(e, outro)
    jogo.nasceu = jogo.nasceu + 1
end)

quando("sumiu", "alvo", function(e, outro)
    jogo.morreu = jogo.morreu + 1
end)

quando("destruido", function(e)
    jogo.fui = jogo.fui + 1
end)

quando("fim_da_cena", function(e)
    jogo.acabou = jogo.acabou + 1
end)

quando("clicado", "heroi", function(e, outro)
    do
        local alvo = e:objeto(outro.id)
        if alvo then
            alvo:interpolar("Sprite.escala", 2, 0)
        end
    end
end)

quando("comecar", function(e)
    local forca_total = 0
    local obj_alvo_dele = 0
    local obj_novo = 0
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
    e:mudar_camada("fundo")
    do
        local alvo = e:objeto("alvo")
        if alvo then
            alvo:mudar_camada()
        end
    end
    esperar(0.05)
    e:interpolar("Sprite.alfa", e.opacidade + -0.1, 0)
    do
        local alvo = e:objeto("alvo")
        if alvo then
            alvo:interpolar("Sprite.rot", alvo.giro + math.rad(5), 0)
        end
    end
    do
        local alvo = e:objeto("alvo")
        if alvo then
            alvo:interpolar("Sprite.escala", (e.opacidade * 100) / 50, 0)
        end
    end
    do
        local alvo = e:objeto("alvo")
        if alvo then
            alvo:escrever(traduzir("n: ") .. tostring(jogo.pontos))
        end
    end
    e:interpolar("Sprite.escala", 2, 0.05, {curva = "elastico"})
    esperar(0.05)
    e:interpolar("Sprite.escala", 1, 0.05)
    e:interpolar("Sprite.cor", {235, 90, 90}, 0.1)
    e:desligar("contorno")
    e:mudar_luz{ligada = true, raio = 200, cor = {255, 200, 120}, forca = 150 / 100, tremor = 20 / 100}
    do
        local alvo = e:objeto("chao")
        if alvo then
            alvo:mudar_luz{ligada = false}
        end
    end
    do
        local alvo = e:objeto("chao")
        if alvo then
            alvo:mudar_brilho{ligado = true, cor = {80, 210, 255}, tamanho = 10, forca = 80 / 100, pulsar = 1}
        end
    end
    do
        local alvo = e:objeto("chao")
        if alvo then
            alvo:mudar_brilho{ligado = false}
        end
    end
    e:escurecer(80 / 100, 0.05)
    e:interpolar("Transform.x", 300, 0.05)
    e:interpolar("Transform.y", 120, 0.05)
    esperar(0.05)
    e.vx = math.cos(math.rad(90)) * 100
    e.vy = math.sin(math.rad(90)) * 100
    e.vx = 0
    e.vy = 0
    e.vx = e.entrada_x * 150
    e.vy = e.entrada_y * 150
    andar_ate(e, e:objeto("alvo"), 80, 2)
    e.vx = 0
    e.vy = 0
    e:clonar("alvo", math.random(1, 9), 100)
    e:velocidade(50 / 100, 0.01)
    if lingua() == "en" then
        jogo.nota = traduzir("Boa!")
    end
    enviar_pontos("Recorde", jogo.pontos)
    guardar_na_nuvem("nível", 3)
    if ler_da_nuvem("nível") ~= nil then jogo.nota = ler_da_nuvem("nível") end
    if ler_da_nuvem("nada") ~= nil then jogo.nota = ler_da_nuvem("nada") end
    if na_app() and tem_internet() then
        jogo.nota = nome_do_jogador()
    end
    mostrar_ranking("Recorde")
    e:mudar_ui("total", "texto", traduzir("Total: ") .. tostring(jogo.pontos))
    e:emitir("moeda")
    e:abrir_interface("loja")
    e:fechar_interface("loja")
    jogo.nota = math.round(distancia(e, e:objeto("alvo")))
    e:avisar("pronto")
    do
        local alvo = e:perto("bicho", 900)
        obj_alvo_dele = alvo and alvo.id
        if alvo then e:lembrar(alvo) end
    end
    e:guardar("alvo", e:objeto(obj_alvo_dele))
    do
        local alvo = e:sorteado("bicho")
        e.vars.obj_v_alvo = alvo and alvo.id
        if alvo then e:lembrar(alvo) end
    end
    esperar(0.05)
    if e:guardado("alvo") ~= nil then
        do
            local alvo = e:guardado("alvo")
            if alvo then
                alvo:interpolar("Velocity.vx", 12, 0)
            end
        end
        do
            local alvo = e:objeto(e.vars.obj_v_alvo)
            if alvo then
                alvo:interpolar("Velocity.vx", ler_vel(alvo, "vx") + 3, 0)
            end
        end
        do
            local alvo = e:objeto(obj_alvo_dele)
            if alvo then
                alvo:piscar(0.5)
            end
        end
    end
    for _, cada in e:todos("bicho") do
        jogo.bichos = jogo.bichos + e:contar("bicho")
        do
            local alvo = e:objeto(cada.id)
            if alvo then
                alvo:desligar("contorno")
            end
        end
    end
    e:clonar("bicho", 70, 80, 5, 6)
    esperar_quadro()
    do
        local alvo = e:ultima_copia()
        obj_novo = alvo and alvo.id
        if alvo then e:lembrar(alvo) end
    end
    do
        local alvo = e:objeto(obj_novo)
        if alvo then
            alvo:interpolar("Transform.x", 77, 0)
        end
    end
    e:interpolar("Sprite.escala", 1.5, 0.05, {repetir = 2, vai_e_volta = true})
    esperar(0.05 * 2 * 2)
    andar_ate(e, e:objeto(obj_novo), 80, 40)
    e.vx = 0
    e.vy = 0
    e:tocar("moeda", 40 / 100)
    e:musica("moeda", 60 / 100)
    e:parar_musica()
    e:particulas("faisca", e.x, e.y, {quantidade = 12, cor = {255, 0, 0}, tamanho = 5})
    e:ir_para("fase2", "fade", 0.3)
    jogo.resposta = perguntar("Ana", "Vamos?", "Sim", "Não", "Talvez", "Depois")
    if jogo.resposta == 1 then
    end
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
    falar("Ana", traduzir("Itens: ") .. tostring(jogo.itens))
    if perguntar("Ana", "Vamos?", "Sim", "Não") == 1 then
        e:parar()
    else
        jogo.itens = jogo.itens + 1000
    end
    e:dialogo("velho")
    if jogo.quest_moedas == 0 then jogo.quest_moedas = 1 end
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
    e:ritmo(math.clamp(50 / 100, 0, 4), math.max(0.01, 0.05))
    do
        local alvo = e:objeto("alvo")
        if alvo then
            alvo:ritmo(math.clamp(100 / 100, 0, 4))
        end
    end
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

quando("comecar", function(e)
    local obj_bola = 0
    local obj_velho = 0
    do
        local alvo = e:objeto("some")
        obj_velho = alvo and alvo.id
        if alvo then e:lembrar(alvo) end
    end
    esperar(0.05)
    do
        local alvo = e:objeto(obj_velho)
        if alvo then
            alvo:destruir()
        end
    end
    esperar(0.05)
    do
        local alvo = e:lembrado(obj_velho)
        if alvo then e:clonar(alvo, ler_x(e:lembrado(obj_velho)) + 5, 60, 3, 0) end
    end
    e:criar{nome = "bola", forma = "circulo", x = 1, y = 2, w = 20, h = 20, cor = {0, 255, 0}, vx = 1, vy = 2, vida = 10, etiqueta = "bolas", corpo = "sensor", texto = traduzir("n") .. tostring(1)}
    esperar_quadro()
    do
        local alvo = e:ultima_copia()
        obj_bola = alvo and alvo.id
        if alvo then e:lembrar(alvo) end
    end
    do
        local alvo = e:objeto(obj_bola)
        if alvo then
            alvo:interpolar("Transform.y", 44, 0)
        end
    end
    math.noiseSeed(7)
    do
        local colunas, linhas, lado, mapa_x, mapa_y = e:tamanho_do_mapa("chao")
        for coluna = 1, colunas do
            for linha = 1, linhas do
                if math.noise(coluna / 9, (mapa_y + (linha - 0.5) * lado) / 9) * 100 >= 0 then
                    e:pintar_celula("chao", coluna, linha, 1)
                end
                if (coluna * linhas + linha) % 200 == 0 then esperar_quadro() end
            end
        end
    end
    e:pintar("chao", 25, 5, 2)
    esperar(0.05)
    jogo.tile = e:tile_em("chao", 25, 5) + e:tile_em("chao", 5, 5)
end)

quando("aviso", "pronto", function(e)
    jogo.recebi = 1
end)

quando("evento", "dialogo.aceitou", function(e)
    jogo.quest_moedas = 1
end)

quando("evento", "quest.moedas.completa", function(e)
    jogo.premio = 1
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

quando("tela", "apertou", function(e)
    if e:tela_apertada() or e:tecla("W") then
        jogo.toque = e.toque_x + e.toque_y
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

--[==[VEYRA_BLOCOS {"versao":1,"blocos":[{"t":"comecar","corpo":[{"t":"mudar","a":"opaco","o":{"o":"eu"},"v":40},{"t":"ui_mudar","a":"opaco","id":"total","v":30,"s":0,"c":"suave","e":false},{"t":"ui_ver","f":"esconder","id":"total"},{"t":"ui_mudar","a":"w","id":"total","v":90,"s":0.05,"c":"sai","e":true},{"t":"ui_mudar","a":"h","id":"total","v":40,"s":0.05,"c":"suave","e":false,"vv":true},{"t":"mudar","a":"largura","o":{"o":"eu"},"v":64},{"t":"aos_poucos","a":"altura","o":{"o":"eu"},"v":12,"s":0.05,"c":"suave","e":true},{"t":"esperar","s":0.05},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"largo"},"v":{"v":"attr","a":"largura","o":{"o":"eu"}}},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"largo_ui"},"v":{"v":"ui","a":"w","n":"total"}},{"t":"virar","o":{"o":"eu"},"p":"mira","g":90},{"t":"virar","o":{"o":"nome","n":"chao"},"p":"anda"},{"t":"virar_para","o":{"o":"eu"},"d":{"o":"nome","n":"chao"}},{"t":"atirar","n":"alvo","o":{"o":"eu"},"p":"frente","v":300,"d":5},{"t":"luz","o":{"o":"eu"},"r":60},{"t":"esperar","s":0.05},{"t":"se","c":{"v":"e_ou","op":"and","a":{"v":"ligado","p":"luz","o":{"o":"eu"}},"b":{"v":"nao","a":{"v":"celular"}}},"corpo":[{"t":"ligar","l":"trocar","p":"luz","o":{"o":"eu"}}]},{"t":"esperar","s":0.05},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"apagou"},"v":{"v":"cmp","op":"==","a":{"v":"ligado","p":"luz","o":{"o":"eu"}},"b":false}},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"angulos"},"v":{"v":"conta","op":"*","a":{"v":"mira"},"b":{"v":"angulo_ate","o":{"o":"nome","n":"chao"}}}},{"t":"jogo_salvar"},{"t":"se","c":{"v":"tem_save"},"corpo":[{"t":"jogo_carregar"},{"t":"jogo_novo"}]},{"t":"somar","v":-10,"a":"opaco","o":{"o":"eu"}},{"t":"esperar","s":0.05},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"opaco"},"v":{"v":"attr","a":"opaco","o":{"o":"eu"}}},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"opaco_ui"},"v":{"v":"ui","a":"opaco","n":"total"}},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"curto"},"v":{"v":"abreviar","a":1540}}]},{"t":"criado","quem":"bola","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"nasceu"}}]},{"t":"sumiu","quem":"alvo","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"morreu"}}]},{"t":"destruido","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"fui"}}]},{"t":"cena_fim","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"acabou"}}]},{"t":"comecar","corpo":[{"t":"fim"}],"dorme":true},{"t":"clicado","quem":"heroi","corpo":[{"t":"mudar","a":"tamanho","o":{"o":"outro"},"v":2}]},{"t":"comecar","corpo":[{"t":"nota","texto":"fecha \u005d==] e \"aspas\"\nduas linhas"},{"t":"var_mudar","n":{"v":"var","onde":"local","n":"força total"},"v":{"v":"conta","op":"+","a":2,"b":{"v":"conta","op":"*","a":3,"b":4}}},{"t":"var_mudar","n":{"v":"var","onde":"objeto","n":"n"},"v":{"v":"var","onde":"local","n":"força total"}},{"t":"var_somar","v":-4,"n":{"v":"var","onde":"objeto","n":"n"}},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"pontos"},"v":{"v":"var","onde":"objeto","n":"n"}},{"t":"repetir","n":3,"corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"pontos"}},{"t":"esperar","s":0.05}]},{"t":"repetir","n":9,"corpo":[{"t":"sair"}]},{"t":"repetir_ate","c":{"v":"cmp","op":">=","a":{"v":"var","onde":"jogo","n":"pontos"},"b":15},"corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"pontos"}}]},{"t":"se","c":{"v":"e_ou","op":"and","a":{"v":"cmp","op":"==","a":{"v":"var","onde":"jogo","n":"pontos"},"b":15},"b":{"v":"nao","a":false}},"corpo":[{"t":"usar","n":"dar dano","v":5}],"senao":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"pontos"},"v":-1}]},{"t":"chance","p":100,"corpo":[{"t":"var_somar","v":100,"n":{"v":"var","onde":"jogo","n":"pontos"}}],"senao":[{"t":"fim"}]},{"t":"mudar","a":"x","o":{"o":"eu"},"v":{"v":"attr","a":"x","o":{"o":"nome","n":"alvo"}}},{"t":"somar","v":10,"a":"y","o":{"o":"eu"}},{"t":"somar","v":-10,"a":"vida","o":{"o":"eu"}},{"t":"somar","v":-10,"a":"vida","o":{"o":"eu"}},{"t":"mudar","a":"y","o":{"o":"nome","n":"alvo"},"v":33},{"t":"somar","v":7,"a":"x","o":{"o":"nome","n":"alvo"}},{"t":"mudar","a":"x","o":{"o":"nome","n":"não existe"},"v":1},{"t":"mudar","a":"angulo","o":{"o":"eu"},"v":90},{"t":"mudar","a":"opaco","o":{"o":"eu"},"v":50},{"t":"camada","o":{"o":"eu"},"n":"fundo"},{"t":"camada","o":{"o":"nome","n":"alvo"},"n":""},{"t":"esperar","s":0.05},{"t":"somar","v":-10,"a":"opaco","o":{"o":"eu"}},{"t":"somar","v":5,"a":"angulo","o":{"o":"nome","n":"alvo"}},{"t":"mudar","a":"tamanho","o":{"o":"nome","n":"alvo"},"v":{"v":"conta","op":"/","a":{"v":"attr","a":"opaco","o":{"o":"eu"}},"b":50}},{"t":"escrever","v":{"v":"juntar","a":"n: ","b":{"v":"var","onde":"jogo","n":"pontos"}},"o":{"o":"nome","n":"alvo"}},{"t":"aos_poucos","a":"tamanho","o":{"o":"eu"},"v":2,"s":0.05,"c":"elastico","e":true},{"t":"aos_poucos","a":"tamanho","o":{"o":"eu"},"v":1,"s":0.05,"c":"suave","e":false},{"t":"cor","o":{"o":"eu"},"c":"#EB5A5A","s":0.1},{"t":"ligar","l":"desligar","p":"contorno","o":{"o":"eu"}},{"t":"luz","o":{"o":"eu"},"r":200,"c":"#FFC878","f":150,"tr":20},{"t":"ligar","l":"desligar","p":"luz","o":{"o":"nome","n":"chao"}},{"t":"neon","o":{"o":"nome","n":"chao"},"c":"#50D2FF","w":10,"f":80,"p":1},{"t":"ligar","l":"desligar","p":"brilho","o":{"o":"nome","n":"chao"}},{"t":"escurecer","v":80,"s":0.05},{"t":"ir","o":{"o":"eu"},"x":300,"y":120,"s":0.05,"e":true},{"t":"angulo","g":90,"v":100},{"t":"parado"},{"t":"controle","v":150},{"t":"seguir","o":{"o":"nome","n":"alvo"},"v":80},{"t":"parado"},{"t":"copia","n":"alvo","x":{"v":"sorteio","a":1,"b":9},"y":100},{"t":"lenta","p":50,"s":0.01},{"t":"se","c":{"v":"cmp","op":"==","a":{"v":"lingua"},"b":"en"},"corpo":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"nota"},"v":{"v":"traduzir","a":"Boa!"}}]},{"t":"ranking_enviar","v":{"v":"var","onde":"jogo","n":"pontos"},"n":"Recorde"},{"t":"nuvem_guardar","v":3,"k":"nível"},{"t":"nuvem_ler","k":"nível","n":{"v":"var","onde":"jogo","n":"nota"}},{"t":"nuvem_ler","k":"nada","n":{"v":"var","onde":"jogo","n":"nota"}},{"t":"se","c":{"v":"e_ou","op":"and","a":{"v":"na_app"},"b":{"v":"internet"}},"corpo":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"nota"},"v":{"v":"nome_jogador"}}]},{"t":"ranking_mostrar","n":"Recorde"},{"t":"texto_ui","id":"total","v":{"v":"juntar","a":"Total: ","b":{"v":"var","onde":"jogo","n":"pontos"}}},{"t":"som","n":"moeda"},{"t":"interface","f":"abrir","n":"loja"},{"t":"interface","f":"fechar","n":"loja"},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"nota"},"v":{"v":"fun","f":"round","a":{"v":"distancia","o":{"o":"nome","n":"alvo"}}}},{"t":"avisar","n":"pronto"},{"t":"guardar","o":{"o":"perto","f":"bicho","d":900},"g":{"onde":"local","n":"alvo dele"}},{"t":"guardar","o":{"o":"var","onde":"local","n":"alvo dele"},"g":{"onde":"jogo","n":"alvo"}},{"t":"guardar","o":{"o":"sorteado","f":"bicho"},"g":{"onde":"objeto","n":"alvo"}},{"t":"esperar","s":0.05},{"t":"se","c":{"v":"existe","o":{"o":"var","onde":"jogo","n":"alvo"}},"corpo":[{"t":"mudar","a":"vx","o":{"o":"var","onde":"jogo","n":"alvo"},"v":12},{"t":"somar","v":3,"a":"vx","o":{"o":"var","onde":"objeto","n":"alvo"}},{"t":"piscar","o":{"o":"var","onde":"local","n":"alvo dele"},"s":0.5}]},{"t":"para_objeto","f":"bicho","corpo":[{"t":"var_somar","v":{"v":"contar","f":"bicho"},"n":{"v":"var","onde":"jogo","n":"bichos"}},{"t":"ligar","l":"desligar","p":"contorno","o":{"o":"cada"}}]},{"t":"copia","n":"bicho","x":70,"y":80,"vx":5,"vy":6,"g":{"onde":"local","n":"novo"}},{"t":"mudar","a":"x","o":{"o":"var","onde":"local","n":"novo"},"v":77},{"t":"aos_poucos","a":"tamanho","o":{"o":"eu"},"v":1.5,"s":0.05,"c":"suave","e":true,"r":2,"vv":true},{"t":"seguir","o":{"o":"var","onde":"local","n":"novo"},"v":80,"d":40},{"t":"parado"},{"t":"som","n":"moeda","v":40},{"t":"musica","n":"moeda","v":60},{"t":"sem_musica"},{"t":"particulas","n":"faisca","o":{"o":"eu"},"q":12,"c":"#FF0000","tam":5},{"t":"cena","n":"fase2","f":"fade","s":0.3},{"t":"perguntar","q":"Ana","v":"Vamos?","a":"Sim","b":"Não","corpo":[],"c":"Talvez","d":"Depois","r":{"v":"var","onde":"jogo","n":"resposta"}},{"t":"lista_por","v":"pedra","n":"mochila"},{"t":"lista_por","v":"chave","n":"mochila"},{"t":"lista_por","v":7,"n":"mochila"},{"t":"lista_tirar","i":1,"n":"mochila"},{"t":"lista_mudar","i":2,"n":"mochila","v":30},{"t":"se","c":{"v":"lista_tem","n":"mochila","a":"chave"},"corpo":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"itens"},"v":{"v":"conta","op":"+","a":{"v":"lista_tam","n":"mochila"},"b":{"v":"lista_item","n":"mochila","i":2}}}]},{"t":"para_cada","n":"mochila","corpo":[{"t":"se","c":{"v":"cmp","op":"==","a":{"v":"item"},"b":"chave"},"corpo":[{"t":"var_somar","v":100,"n":{"v":"var","onde":"jogo","n":"itens"}}]}]},{"t":"lista_limpar","n":"gastos"},{"t":"falar","q":"Ana","v":{"v":"juntar","a":"Itens: ","b":{"v":"var","onde":"jogo","n":"itens"}}},{"t":"perguntar","q":"Ana","v":"Vamos?","a":"Sim","b":"Não","corpo":[{"t":"fim"}],"senao":[{"t":"var_somar","v":1000,"n":{"v":"var","onde":"jogo","n":"itens"}}]},{"t":"dialogo","n":"velho"},{"t":"missao","f":"comecar","n":"moedas"},{"t":"cam_seguir","o":{"o":"eu"}},{"t":"cam_zoom","z":150,"s":0.05,"e":true},{"t":"cam_parar"},{"t":"tremer","f":8,"s":0.4},{"t":"clarao","c":"#FFFFFF","s":0.25},{"t":"particulas","n":"faisca","o":{"o":"nome","n":"alvo"}},{"t":"particulas_em","n":"confete","x":100,"y":100},{"t":"animar","n":"auto","o":{"o":"eu"}},{"t":"ritmo","o":{"o":"eu"},"p":50,"s":0.05},{"t":"ritmo","o":{"o":"nome","n":"alvo"},"p":100},{"t":"pausar"},{"t":"cena","n":"fase2","f":"circulo"},{"t":"recomecar"},{"t":"esperar_ate","c":{"v":"cmp","op":"==","a":{"v":"var","onde":"jogo","n":"recebi"},"b":1}},{"t":"destruir","o":{"o":"nome","n":"alvo"}},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"fim"},"v":1},{"t":"parar"},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"fim"},"v":2}]},{"t":"comecar","corpo":[{"t":"guardar","o":{"o":"nome","n":"some"},"g":{"onde":"local","n":"velho"}},{"t":"esperar","s":0.05},{"t":"destruir","o":{"o":"var","onde":"local","n":"velho"}},{"t":"esperar","s":0.05},{"t":"copia_de","o":{"o":"var","onde":"local","n":"velho"},"x":{"v":"conta","op":"+","a":{"v":"attr","a":"x","o":{"o":"var","onde":"local","n":"velho"}},"b":5},"y":60,"vx":3},{"t":"criar","f":"circulo","x":1,"y":2,"c":"#00FF00","w":20,"h":20,"nome":"bola","et":"bolas","co":"sensor","vx":1,"vy":2,"vida":10,"txt":{"v":"juntar","a":"n","b":1},"g":{"onde":"local","n":"bola"}},{"t":"mudar","a":"y","o":{"o":"var","onde":"local","n":"bola"},"v":44},{"t":"semente","n":7},{"t":"para_tile","m":"chao","corpo":[{"t":"se","c":{"v":"cmp","op":">=","a":{"v":"ruido","x":{"v":"do_tile","q":"coluna"},"y":{"v":"do_tile","q":"y"},"s":9},"b":0},"corpo":[{"t":"tile_celula","k":1,"m":"","c":{"v":"do_tile","q":"coluna"},"l":{"v":"do_tile","q":"linha"}}]}]},{"t":"tile_por","k":2,"m":"chao","x":25,"y":5},{"t":"esperar","s":0.05},{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"tile"},"v":{"v":"conta","op":"+","a":{"v":"tile_em","m":"chao","x":25,"y":5},"b":{"v":"tile_em","m":"chao","x":5,"y":5}}}]},{"t":"definir","n":"dar dano","corpo":[{"t":"var_somar","v":{"v":"param"},"n":{"v":"var","onde":"jogo","n":"pontos"}},{"t":"esperar","s":0.05}]},{"t":"aviso","n":"pronto","corpo":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"recebi"},"v":1}]},{"t":"recado","n":"aceitou","corpo":[{"t":"missao","f":"recomecar","n":"moedas"}]},{"t":"missao_fim","n":"moedas","corpo":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"premio"},"v":1}]},{"t":"quadro","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"passos"}}]},{"t":"cada","s":0.5,"corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"meios"}}]},{"t":"botao","id":"total","como":"tocado","corpo":[{"t":"var_somar","v":1,"n":{"v":"var","onde":"jogo","n":"pontos"}}]},{"t":"tecla","k":"espaco","como":"apertou","corpo":[{"t":"sempre","corpo":[{"t":"sair"}]}]},{"t":"tela","como":"apertou","corpo":[{"t":"se","c":{"v":"e_ou","op":"or","a":{"v":"tela"},"b":{"v":"tecla","k":"W"}},"corpo":[{"t":"var_mudar","n":{"v":"var","onde":"jogo","n":"toque"},"v":{"v":"conta","op":"+","a":{"v":"toque","q":"x"},"b":{"v":"toque","q":"y"}}}]}]},{"t":"clicado","quem":"","corpo":[{"t":"destruir","o":{"o":"eu"}}]},{"t":"tocar","quem":"alvo","corpo":[{"t":"destruir","o":{"o":"outro"}}]}]}]==]
