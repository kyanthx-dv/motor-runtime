-- Quem pega as estrelas. Anda para os lados com o joystick (ou setas) e corre com o botão CORRER (ou Espaço).
function a_cada_passo(e, dt)
    if e:ler("fim") then
        e.vx = 0
        return
    end
    local velocidade = if e.acao then 420 else 260
    local alvo = e.entrada_x * velocidade
    e.vx = e.vx + (alvo - e.vx) * math.min(1, dt * 14)
    e.vy = 0
    -- Não sai da tela em pé (450 de largura).
    e.x = math.clamp(e.x, 45, 405)
end
