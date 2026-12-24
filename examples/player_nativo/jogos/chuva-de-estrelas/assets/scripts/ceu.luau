-- Solta estrelas (e pedras) do alto, cada vez mais depressa.
function ao_iniciar(e)
    e:salvar("espera", 0.6)
end

function a_cada_passo(e, dt)
    if e:ler("fim") then
        return
    end
    local espera = e:obter("espera") - dt
    if espera <= 0 then
        local pontos = e:ler("pontos")
        local modelo = if e:sortear(0, 1) < 0.25 then "pedra" else "estrela"
        e:clonar(modelo, e:sortear(40, 410), -30, 0, 170 + pontos * 6)
        espera = math.max(0.35, 0.9 - pontos * 0.02)
    end
    e:salvar("espera", espera)
end
