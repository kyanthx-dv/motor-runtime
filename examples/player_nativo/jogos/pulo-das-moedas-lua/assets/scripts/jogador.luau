-- Mesmo jogador do "Pulo das Moedas", escrito em Lua (Luau). Anda com as setas/WASD (ou toque na metade
-- esquerda) e pula com Espaço (ou toque na metade direita).
--  - aceleração e atrito: arranca e para com suavidade (no ar controla menos);
--  - coyote time: ainda pode pular 0,1 s depois de sair da plataforma;
--  - pulo guardado: apertar pular um pouco ANTES de pousar vale (0,12 s);
--  - pulo variável: soltar o botão cedo corta o pulo;
--  - queda mais pesada que a subida.
function ao_iniciar(e)
    e:salvar("chao", 0)
    e:salvar("guardado", 0)
    e:salvar("antes", false)
    e:salvar("subindo", false)
end

function ao_colidir(e, outro)
    -- Só conta como chão se o topo do outro está abaixo do centro do jogador.
    if table.find(outro.etiquetas, "chao") and outro.y - outro.altura / 2 > e.y then
        e:salvar("chao", 0.1)
    end
end

function a_cada_passo(e, dt)
    local velocidade = 220
    local aceleracao_chao = 1800
    local aceleracao_ar = 1100
    local atrito = 2200
    local forca_pulo = 620
    local queda_extra = 520

    local chao = e:obter("chao") - dt
    local no_chao = chao > 0

    -- Horizontal: vai em direção à velocidade desejada sem teleportar.
    local alvo = e.entrada_x * velocidade
    local a = if e.entrada_x == 0 then atrito elseif no_chao then aceleracao_chao else aceleracao_ar
    local passo = a * dt
    local vx = e.vx
    if vx < alvo - passo then
        e.vx = vx + passo
    elseif vx > alvo + passo then
        e.vx = vx - passo
    else
        e.vx = alvo
    end

    -- Pulo guardado: o aperto vale por um tempinho.
    local apertou = e.acao and not e:obter("antes")
    e:salvar("antes", e.acao)
    local guardado = if apertou then 0.12 else e:obter("guardado") - dt
    if (guardado > 0 or e.acao) and no_chao and e.vy > -50 then
        e.vy = -forca_pulo
        chao = 0
        guardado = 0
        e:salvar("subindo", true)
        e:emitir("pulo")
    end
    e:salvar("guardado", guardado)

    -- Pulo variável: soltou o botão no meio da subida, corta a subida.
    if e:obter("subindo") then
        if e.vy >= 0 then
            e:salvar("subindo", false)
        elseif not e.acao then
            e.vy *= 0.45
            e:salvar("subindo", false)
        end
    end

    -- Queda mais pesada.
    if e.vy > 0 then
        e.vy += queda_extra * dt
    end
    e:salvar("chao", chao)

    -- Caiu no buraco: perde uma vida e volta ao início da fase.
    if e.y > 520 then
        -- As escritas em variáveis só valem depois da função: a conta usa o valor lido.
        local restantes = e:ler("vidas") - 1
        e:somar("vidas", -1)
        e:emitir("dano")
        if restantes <= 0 then
            e:definir("fim", true)
            e:emitir("derrota")
            e:parar()
        end
        e.x = 60
        e.y = 330
        e.vx = 0
        e.vy = 0
        e:salvar("subindo", false)
    end
end
