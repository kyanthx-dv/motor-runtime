# API dos scripts (Rhai e Lua) — referência única

Script = arquivo `.rhai` ligado a uma entidade com `"Script": {"arquivo": "scripts/x.rhai"}`. A sintaxe parece JavaScript
(`let`, `if`, `for`, `fn`, `+=`). Funções do arquivo, todas opcionais:

```js
fn ao_iniciar(e) { }              // uma vez, antes do primeiro passo
fn a_cada_passo(e, dt) { }        // todo passo fixo; dt em segundos
fn ao_colidir(e, outro) { }       // outro: id, nome, etiquetas, x, y, largura, altura
```

Escritas valem só depois que a função termina. Erro no script desliga só aquele script; o jogo continua e o erro vai
para a lista `erros`. `eval` e `import` não existem. Há limite de operações, de profundidade e de tamanho.

## A entidade `e`

Cada item tem o nome em inglês e o original em português (os dois funcionam; o português é o apelido antigo).

| Inglês | Português | O que faz |
|---|---|---|
| `e.x`, `e.y`, `e.vx`, `e.vy` | igual | posição e velocidade (ler e escrever) |
| `e.id`, `e.name`, `e.time` | `e.nome`, `e.tempo` | id, nome, tempo de vida em segundos |
| `e.input_x`, `e.input_y`, `e.action` | `e.entrada_x`, `e.entrada_y`, `e.acao` | direção (-1..1) e botão de ação |
| `e.get("v")` | `e.ler("v")` | lê variável do jogo (valor de antes do passo) |
| `e.set("v", x)` | `e.definir("v", x)` | define variável |
| `e.add("v", n)` | `e.somar("v", n)` | soma na variável |
| `e.emit("som")` | `e.emitir("som")` | toca/emite um som ou evento |
| `e.speed(0.3, 2)` / `e.speed(1)` | `e.velocidade(...)` | câmera lenta (0 a 4; 2 = segundos reais; sem duração fica até outro pedido; 0 exige duração) |
| `e.hit_stop(0.06)` | igual | congela o jogo um instante (até 2 s; pedidos repetidos em 0,3 s são ignorados) |
| `e.interpolar(prop, para, s)` / `e.interpolar(prop, para, s, #{...})` | — | muda uma propriedade aos poucos (`"Sprite.alfa"`, `"Sprite.cor"`, `"Sprite.escala"`, `"Sprite.rot"`, `"Componente.campo"`, `"estado.a.b"` ou uma variável). Opções: `de`, `curva`, `repetir`, `vai_e_volta`, `ao_terminar`, `alvo` (outro objeto). Ver GUIA-RAPIDO, "Propriedades e transições" |
| `e.tingir(r, g, b, s)` | — | multiplica a cor do desenho do objeto e volta ao normal em `s` segundos |
| `e.piscar(s)` | — | o objeto pisca por `s` segundos |
| `e.set_sprite("arq.png")` | `e.trocar_sprite(...)` | troca o desenho do próprio objeto (imagem na cena ou em `estado.sprites_extra`) |
| `e.colorize([r,g,b], 0.5)` | `e.colorir(...)` | muda a cor do objeto (o tempo é opcional) |
| `e.cover([r,g,b], 0.1)` | `e.cobrir(...)` | cobre o desenho inteiro com a cor |
| `e.rainbow(3)` | `e.arco_iris(3)` | uma volta em todas as cores a cada 3 s; 0 desliga |
| `e.disable("aparencia")` / `e.enable(...)` | `e.desligar(...)` / `e.ligar(...)` | desliga sem perder os valores; com um 2º texto, um elemento da interface: `e.desligar("sombra", "botao")` (sombra, borda, imagem) |
| `e.set_ui("id", "estilo.cor", v, 0.3)` | `e.mudar_ui(...)` | muda um campo de um elemento da interface (o tempo só vale para números e cores) |
| `e.save("k", v)` / `e.load("k")` | `e.salvar` / `e.obter` | memória da própria entidade entre passos (até 64 chaves) |
| `e.parent()`, `e.children()`, `e.child("nome")` / `e.child(0)` | `e.pai()`, `e.filhos()`, `e.filho(..)` | pai e filhos (componente `Pai`); o objeto devolvido tem `id`, `nome`, `x`, `y`, `attr`, `interpolar`, `destruir`, `chamar`, `pai`, `filhos`, `filho`. `()` = não existe |
| `e.destroy()` | `e.destruir()` | remove a entidade |
| `e.stop()` | `e.parar()` | fim de partida |
| `e.open_interface("loja")` | `e.abrir_interface(..)` | abre uma interface de `estado.interfaces`; 2º argumento opcional = efeito, 3º = duração em segundos (só naquela vez) |
| `e.close_interface("loja")` | `e.fechar_interface(..)` | fecha (mesmos argumentos) |
| `e.switch_interface("loja")` | `e.trocar_interface(..)` | fecha as outras nomeadas e abre esta (mesmos argumentos) |
| `e.is_interface_open("loja")` | `e.interface_aberta(..)` | `true`/`false`, como estava no começo do passo |
| `e.clone("modelo", x, y)` / `e.clone("modelo", x, y, vx, vy)` | `e.clonar(...)` | cria cópia da entidade chamada "modelo" |
| `e.attr("Comp", "campo")` | `e.atributo(...)` | atributo de componente próprio |
| `e.attr_of("nome", "Comp", "campo")` | `e.atributo_de(...)` | atributo de outro objeto |
| `e.invoke("alvo", "cmd")` / `e.invoke("alvo", "cmd", #{a: 1})` | `e.chamar(...)` | chama comando de componente |
| — | `e.sortear(a, b)` | número aleatório (sempre a mesma sequência em toda partida) |

Se o seu script definir uma função com o mesmo nome de um apelido (ex.: `fn add(n, v) {...}`), a sua vence.
Palavras reservadas do Rhai não servem de nome (`spawn`, `call`...), por isso `clone` e `invoke`.

## `math`

Sempre disponível, também dentro de funções. Se o script declarar `let math = ...`, a variável dele vence.

| Chamada | Resultado |
|---|---|
| `math.random()` | número de 0 a 1 |
| `math.random(max)` / `math.random(a, b)` | de 0 a max / de a até b |
| `math.randomSeed(n)` | fixa a sequência: mesma semente, mesmos números. Sem ela, cada partida sorteia diferente |
| `math.noise(x)` / `(x, y)` / `(x, y, z)` | ruído suave de 0 a 1 (Perlin); mesma entrada e semente dão o mesmo valor |
| `math.noiseSeed(n)` | troca o "mundo" do ruído |
| `math.clamp(v, a, b)`, `math.lerp(a, b, t)` | limitar; interpolar |
| `math.floor`, `ceil`, `round`, `abs`, `sqrt` | arredondar e raiz |
| `math.min(a, b)`, `math.max(a, b)` | menor / maior |
| `math.sin`, `math.cos`, `math.atan2(y, x)`, `math.pi` | trigonometria (radianos) |
| `math.dist(x1, y1, x2, y2)` | distância entre dois pontos |

- Sem `randomSeed`, a sequência parte de um valor fixo: a mesma partida repete igual (bom para testes).
- Para variar a cada partida, chame `math.randomSeed(algum_valor)` com um valor que muda (por exemplo uma variável
  do jogo escolhida pelo jogador).
- `math.noise` com poucos pontos dá a sensação de "relevo": use passos pequenos, como `math.noise(x * 0.05)`.
- Em pontos inteiros da grade, o ruído de Perlin sempre vale 0,5: multiplique por uma escala, não use `x` direto.

Exemplo (altura de terreno): `let h = 300 + math.noise(col * 0.07) * 120;`

## `dados` (listas e tabelas)

Leitura: `dados.placar[0]`, `dados.loja.pocao`, `dados.placar.len()` (`data` é o mesmo). Escrita (vale quando a função termina):
`e.dados_empurrar("placar", 10)`, `e.dados_remover("placar", 0)`, `e.dados_limpar("placar")`,
`e.dados_definir("placar", 1, 5)` (lista) ou `e.dados_definir("loja", "ouro", 9)` (tabela),
`e.dados_apagar("loja", "ouro")`, `e.dados_somar("loja", "pocao", 1)`. Detalhes e limites no GUIA-RAPIDO.

## Funções do Rhai que já existem

Também valem sem `math.`: `sin`, `cos`, `sqrt`, `abs`, `floor`, `to_int`, `to_float`, textos, listas (`[1, 2]`) e mapas
(`#{a: 1}`). Veja a documentação do Rhai para o resto.

## Scripts em Lua (Luau)

Um arquivo `.luau` usa Lua; um `.rhai` continua usando Rhai. Os dois podem existir no mesmo jogo, e a fila de
escritas, os limites e o "erro desliga só aquele script" são os mesmos. Exemplo completo:
`examples/player_nativo/jogos/pulo-das-moedas-lua`.

```lua
function ao_iniciar(e) e:salvar("y0", e.y) end
function a_cada_passo(e, dt) e.y = e:obter("y0") + math.sin(e.tempo * 3) * 4 end
function ao_colidir(e, outro)
    if table.find(outro.etiquetas, "moeda") then e:somar("pontos", 1) end
end
```

Tudo o que está nas tabelas acima vale, com estas diferenças:

| Rhai | Lua |
|---|---|
| `e.somar("v", 1)` (método com ponto) | `e:somar("v", 1)` (método com **dois-pontos**; `e.x`, `e.vy` etc. continuam com ponto) |
| `e.filho(0)`, `dados.placar[0]`, `e.dados_remover("l", 0)` | tudo começa em **1** |
| `()` = não existe | `nil` |
| `#{ alvo: "porta" }` | `{ alvo = "porta" }` |
| `outro.etiquetas.contains("chao")` | `table.find(outro.etiquetas, "chao")` |

### Eventos e espera (só Lua)

Além das três funções acima, o arquivo pode registrar quantos eventos quiser, **fora** das funções. Cada um pode parar no
meio com `esperar` sem parar o jogo; variáveis `local` continuam com o valor.

```lua
quando("botao", "machado", function(e)          -- botão "machado" da interface
    local antes = e.y
    e:interpolar("Transform.y", antes - 30, 0.1)
    esperar(0.1)
    e.y = antes
    jogo.madeira += 1                           -- variável do jogo, já com o valor novo
end)
```

| Evento | Quando roda | 2º argumento da função |
|---|---|---|
| `quando("comecar", f)` | uma vez, quando o objeto começa | — |
| `quando("passo", f)` | todo passo (não pode esperar) | `dt` |
| `a_cada(2, f)` | a cada 2 segundos | — |
| `quando("tocar", f)` / `quando("tocar", "moeda", f)` | começa a encostar em outro objeto (nome ou etiqueta) | `outro` |
| `quando("botao", "id", f)` | botão tocado. Com um 3º texto: `"segurou"`, `"apertou"`, `"soltou"`, `"entrou"`, `"saiu"` | — |
| `quando("acao", "pular", f)` | ação de `estado.acoes` ou botão de toque apertado (3º texto: `"soltou"`) | — |
| `quando("tecla", "E", f)` | tecla apertada (3º texto: `"soltou"`); aceita `espaco`, `esquerda`, `direita`, `cima`, `baixo`, `enter` | — |
| `quando("clicado", f)` | clique ou toque no objeto ou num filho dele | `{x, y}` |
| `quando("aviso", "nome", f)` | alguém chamou `e:avisar("nome", valor)` (chega no passo seguinte, a todos os scripts) | `valor` |
| `quando("evento", "vida.morreu", f)` | evento de componente deste objeto (ou do jogo: `transicao.x`, `interface.abriu.x`...) | id do objeto |

| Espera | O que faz |
|---|---|
| `esperar(s)` (ou `wait(s)`) | para esta função por `s` segundos |
| `esperar_quadro()` | até o próximo passo |
| `esperar_ate(function() return jogo.vida <= 0 end)` | até a resposta ser verdadeira. 2º argumento opcional = segundos no máximo; devolve `false` se acabou o tempo |

- Três tipos de variável: `local x` (só naquela função), `e.vars.x` (só daquele objeto; a mesma memória de
  `e:salvar`/`e:obter`) e `jogo.x` (do jogo inteiro; precisa existir em `estado.vars`). `jogo.x` mostra na hora o que o
  script escreveu; `e:ler("x")` continua com o valor de antes do passo.
- `e:objeto("porta")` (ou pelo id, `e:objeto(outro.id)`) devolve qualquer objeto da cena, com as mesmas funções de um
  filho (`x`, `y`, `interpolar`, `destruir`, `chamar`...), ou `nil` se não existe. Com nomes repetidos, vem o primeiro.
- Laço sem fim precisa de espera dentro: `while true do ... esperar(0.5) end`.
- O mesmo evento pode disparar de novo enquanto a função anterior espera: as duas andam juntas. Para impedir, use uma
  marca (`if e.vars.ocupado then return end`). No máximo 64 funções esperando por objeto.
- Objeto destruído: as funções dele que esperavam não continuam. `objeto.existe` diz se um pai ou filho guardado ainda
  está na cena.
- Com o jogo congelado por uma interface (`congela`), só `botao`, `evento` e `aviso` rodam, e o `esperar` deles usa
  tempo real.
- As teclas que o player já usa (R, P, H, F3, F10, F11) continuam com a função delas.

**Script da cena:** `"scripts": ["scripts/mapa.luau"]` em `estado` roda sem precisar de objeto (até 16). Nele, `e` serve
para `avisar`, `clonar`, interfaces, dados etc.; o que mexe no próprio objeto (`destruir`, `colorir`...) vira aviso em
`erros`. `clicado` nele vale para qualquer ponto do mapa, e `evento` para qualquer objeto.

### Comandar o jogo (só em Luau)

| Chamada | O que faz |
|---|---|
| `falar("Ana", "Oi!")` | abre a caixa de fala e espera ela fechar. Texto longo vira várias caixas |
| `local r = perguntar("Ana", "Vamos?", "Sim", "Não")` | fala com 1 a 6 respostas; espera e devolve o número da escolhida |
| `e:ir_para("caverna", "circulo", 0.5)` | troca de cena (`estado.cenas`, ou `"principal"`); efeito e segundos opcionais (`fade`, `seco`, `cortina_esq/dir/cima/baixo`, `circulo`) |
| `e:reiniciar_cena()` | recomeça a cena |
| `e:pausar()` | abre o menu de pausa |
| `e:mira()` | direção em radianos para onde o jogador mira, a partir deste objeto: o mouse no PC, o joystick no celular. `nil` se ninguém mirou ainda. `e:mira("id", x, y)` escolhe o joystick e o ponto de partida |
| `e:no_celular()` | o jogo está num celular (ou no modo celular do editor)? |
| `lingua()` / `traduzir("Boa!")` | a língua em uso (`"pt"`, `"en"`...) / o texto nessa língua, se `assets/linguas.json` o tiver (`language()`, `translate()`) |
| `na_app()` / `tem_internet()` / `nome_do_jogador()` | se o jogo foi aberto na app da Veyra, se ela tem internet, e quem joga (`in_app()`, `is_online()`, `player_name()`) |
| `enviar_pontos("Recorde", n)` / `mostrar_ranking("Recorde")` | rankings de `assets/rankings.json` (`send_score()`, `show_ranking()`) |
| `guardar_na_nuvem("nível", v)` / `ler_da_nuvem("nível")` | dados de cada jogador, em qualquer aparelho; `nil` se não houver (`cloud_save()`, `cloud_load()`) |
| `e:salvar_jogo()` | grava o progresso (`estado.persistir`, `id_jogo`) |
| `e:carregar_jogo()` | volta ao progresso gravado (cena e variáveis); sem nenhum, não faz nada |
| `e:novo_jogo()` | apaga o progresso e volta à cena principal com as variáveis do começo |
| `e:tem_jogo_salvo()` | há progresso gravado? |
| `e:dialogo("velho")` | abre um diálogo pronto de `estado.dialogos` |
| `e:tremer(8, 0.4)` | treme a câmera (força, segundos) |
| `e:efeito("flash", {cor = {255, 0, 0}, duracao = 0.2})` | efeito de tela: `flash`, `zoom`, `vinheta`, `tom`, `fade_saida`, `fade_entrada` |
| `e:particulas("explosao")` / `e:particulas("explosao", x, y)` | solta partículas no objeto ou num ponto. Prontas: `faisca`, `explosao`, `fumaca`, `poeira`, `brilho`, `folhas`, `confete`; ou as de `estado.particulas` |
| `e:camera_seguir("jogador")` / `e:camera_seguir()` | a câmera segue um objeto / para onde está |
| `e:camera_zoom(2, 0.5)` | zoom de 0.1 a 10, com tempo opcional |
| `e:ritmo(0.3, 2)` | tempo só deste objeto: 0 parado, 1 normal, até 4; volta depois de 2 s (sem o segundo número, fica) |
| `e:animar("andar")` | toca uma animação do objeto (`"auto"` devolve ao automático) |

| `e:tocar("moeda", 0.5)` / `e:musica("tema", 0.6)` / `e:parar_musica()` | som com volume (0 a 1); música em laço, que troca a anterior |

`e:particulas("faisca", x, y, {quantidade = 30, cor = {255, 0, 0}, tamanho = {4, 9}, velocidade = {50, 90}})` muda só aquele disparo.

### Procurar e guardar objetos (só em Luau)

`quem` é o nome ou a etiqueta; `""` vale todos. Os objetos vêm como o de `e:objeto(...)`, ou `nil`.

| Chamada | O que devolve |
|---|---|
| `e:perto(quem, max, x, y)` | o mais perto, nunca o próprio; distância máxima e ponto de partida opcionais |
| `e:sorteado(quem)` | um qualquer |
| `e:todos(quem)` / `e:contar(quem)` | lista / quantos |
| `e:guardar("alvo", objeto)` e `e:guardado("alvo")` | variável de objeto do jogo inteiro; `nil` esvazia; some ao trocar de cena |
| `e:ultima_copia()` | a cópia feita pelo último `e:clonar`, a partir do passo seguinte (`esperar_quadro()`) |

Um objeto guardado que some deixa os **últimos dados**: `local a = e:lembrado("alvo")` (ou `e:lembrado(id)`, depois de
`e:lembrar(objeto)`) devolve o objeto ou, se ele já não existe, como ele era (`a.existe` é `false`; `x`, `y`, `nome` e
`atributo` valem). `e:clonar(a, x, y)` faz uma cópia dele mesmo assim. O jogo lembra até 256 objetos.

### Criar objetos e pintar tiles (só em Luau)

| Chamada | O que faz |
|---|---|
| `e:criar{forma = "circulo", x = 10, y = 20, w = 16, h = 16, cor = {255, 0, 0}}` | objeto novo, sem original. Opções: `nome`, `x`, `y`, `w`, `h`, `cor`, `forma` (`retangulo`, `circulo`, `arredondado`) ou `imagem = "sprites/a.png"`, `vx`, `vy`, `etiqueta`, `corpo` (`true`/`"solido"`, `"parado"`, `"sensor"`), `script`, `vida`, `texto` |
| `e:escrever("Pontos: " .. n)` ou `objeto:escrever(n)` | muda o texto do objeto no mapa (componente `Texto`; se ele não tem, ganha um). Na interface: `e:mudar_ui("id", "texto", n)` |
| `e:mudar_camada("frente")` ou `objeto:mudar_camada("frente")` | passa o objeto (e os filhos) para outra camada de `estado.camadas`; sem nome, volta ao mundo |
| `e:escurecer(0.9, 2)` | a cena escurece até 90% em 2 segundos (0 = dia) |
| `objeto:mudar_luz{raio = 200, cor = {255, 200, 120}}`, `objeto:mudar_brilho{tamanho = 20}` | muda só os campos escritos; se o objeto não tem, passa a ter. Apagar: `{ligada = false}` / `{ligado = false}` |
| `e.opacidade`, `e.tamanho`, `e.giro`, `e.largura`, `e.altura` (e em qualquer objeto) | como o objeto está desenhado: 0 a 1, 1 = normal, radianos, pixels (sem contar o `tamanho`). Para mudar: `e:interpolar("Sprite.alfa", 0.5, 0.3)`, `"Sprite.escala"`, `"Sprite.rot"`, `"Sprite.largura"`, `"Sprite.altura"` |
| `e:ler_ui("id", "opacidade")` | um campo de um elemento da interface; `nil` se o elemento não existe |
| `e:abreviar(1540)` | texto curto: `1.5K`, `2M`, `3B`, `5T` |
| `quando("criado", "moeda", function(e, outro) ... end)`, `quando("sumiu", ...)`, `quando("clicado", "moeda", ...)` | um objeto com esse nome ou etiqueta apareceu (também no começo da cena), sumiu ou foi clicado; sem nome, `criado`/`sumiu` valem para todos e `clicado` é o próprio objeto |
| `quando("destruido", function(e) ... end)` | o próprio objeto acabou de ser destruído. `e.x` e `e.y` dizem onde ele estava; já não dá para mudá-lo, e um `esperar` corta o resto |
| `quando("fim_da_cena", function(e) ... end)` | uma vez, antes de o jogo sair desta cena ou quando a partida acaba (recomeçar a cena não conta). Serve para variáveis, listas e sons; `ir_para` não faz nada aqui |
| `e:clonar("arvore", x, y)` | com um modelo em `estado.modelos`, nasce do modelo (com os filhos); senão, copia o objeto do mapa; se o último já foi destruído, copia como ele era no começo da cena |
| `e:pintar("chao", x, y, tile)` | tile no ponto do mundo; 0 apaga |
| `e:pintar_celula("chao", coluna, linha, tile)` | o mesmo por coluna e linha, a partir de 1 |
| `local c, l, lado, x, y = e:tamanho_do_mapa("chao")` | colunas, linhas, tamanho do tile e o canto de cima do mapa |
| `e:tile_em("chao", x, y)` | o tile no ponto do mundo no começo do passo (0 = vazio) |

Escreva o caminho das imagens e dos scripts inteiro, entre aspas: é assim que o jogo sabe que precisa carregá-los. Até 64
objetos novos por passo. Mundo gerado por semente: `jogos/exemplo-mundo` (`math.noise` + `pintar_celula`).

Para guardar numa variável comum, guarde o `id` e use `e:objeto(id)`: volta `nil` se o objeto sumiu. Nos objetos dos
outros valem também `animar`, `ritmo`, `trocar_sprite`, `piscar`, `ligar` e `desligar`.

Teclas e toque: `quando("tela", function(e) ... end)` (ou `"tela", "soltou"`) vale em qualquer ponto fora da interface,
sem precisar de botão; `e.toque_x`/`e.toque_y` = dedo ou mouse no mundo; `e:tela_apertada()` e `e:tecla("espaco")` = está
apertada agora.

`falar` e `perguntar` esperam: só funcionam dentro de `quando`, `a_cada` ou `ao_iniciar`. Se o jogo não tem
`estado.dialogos`, a caixa padrão entra sozinha. Apelidos em inglês: `say`, `ask`, `go_to_scene`, `restart_scene`,
`pause`, `save_game`, `dialogue`, `shake`, `effect`, `particles`, `camera_follow`, `animate`.

Exemplos completos: `examples/player_nativo/jogos/exemplo-lua-eventos` e `jogos/exemplo-lua-jogo` (conversa, lista,
câmera e duas cenas).

### Diferenças e limites

- `dados` e `data` são somente leitura; para escrever use `e:dados_empurrar(...)` e as outras.
- `math` tem as funções do Lua mais `randomSeed`, `noise`, `noiseSeed`, `clamp`, `lerp` e `dist`. `math.random()` dá
  0 a 1; com inteiros, como no Lua, `math.random(n)` sorteia de 1 a n e `math.random(a, b)` de a até b (inteiros). Com a
  mesma semente, `random()` e `noise` dão os mesmos números dos scripts Rhai.
- Variável global do arquivo é do **script**, não do objeto: objetos que usam o mesmo arquivo a compartilham. Para
  guardar algo por objeto use `e:salvar` / `e:obter`. `e` e os objetos de pai/filho só valem durante a função em que
  foram recebidos (contando as esperas dela).
- O código fora das funções roda uma vez, ao carregar o jogo; um erro nele impede o jogo de abrir.
- Não existem `os`, `io`, `require`, `loadstring`, `getfenv`, `setfenv`, `collectgarbage`, `gcinfo`, `newproxy` e
  `buffer`. `print` sai no console. Não dependa da ordem de `pairs` nem do texto de `tostring(tabela)`.
- Limites por chamada: número de voltas de laço e chamadas, meio segundo, 4096 pedidos, textos de até 4096 bytes,
  listas de até 4096 itens, `table.move` de até 10 mil itens e `string.rep` de até 1 MB. Cada arquivo Lua tem 4 MB de
  memória. Os pedidos de uma chamada somam no máximo 256 KB. O meio segundo não interrompe uma função nativa no
  meio (ex.: `string.find` num texto enorme): o script é desligado assim que ela termina.
