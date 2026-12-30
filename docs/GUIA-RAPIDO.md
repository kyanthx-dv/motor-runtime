# Guia rápido: fazer um jogo com o player nativo

Um jogo é uma **pasta** (ou um arquivo `.motor`, ou um `.exe` só) com um `cena.json` e uma pasta `assets/`.
Dois jogos completos para copiar e mexer: `examples/player_nativo/jogos/recolhe-e-desvia` (câmera, moedas, regras, HUD)
e `examples/player_nativo/jogos/defensor-das-estrelas` (scripts, tiros, inimigos que nascem sozinhos).

```
meu-jogo/
├── cena.json
└── assets/
    ├── sprites/   imagens PNG (e folhas de sprites)
    ├── sons/      WAV (PCM 16 bits) ou OGG (Vorbis), até 240 s
    ├── fontes/    TTF/OTF (a letra do HUD)
    └── scripts/   arquivos .rhai (o comportamento das entidades)
```

## Rodar

| Onde | Como |
| --- | --- |
| Windows | `player.exe --jogo meu-jogo` (ou o `JOGAR.bat` do artefato) |
| Arquivo único | `player --empacotar meu-jogo jogo.motor` e depois `player --jogo jogo.motor` |
| `.exe` único (Windows) | `player --empacotar-exe meu-jogo MeuJogo.exe`: o `.exe` abre o jogo sozinho; o ícone é `assets/icone.png` (quadrado, 256 ou mais) ou o padrão |
| APK (Android 7 ou mais novo) | `player --empacotar-apk meu-jogo MeuJogo.apk --base base.apk --chave assinatura.pem --pacote com.veyra.meu_jogo --nome "Meu jogo" --versao 1.0 --codigo 1`. O `base.apk` sai de `android/base.sh` (CI). A chave é criada na primeira vez: **guarde-a**. Uma atualização instala por cima, sem perder o progresso, se tiver o mesmo `--pacote`, a mesma chave e um `--codigo` maior |
| Ver erros | acrescente `--console` (no Windows o console fica escondido por padrão) |

Controles: setas ou WASD movem; **Espaço** é o botão de ação (no pacote ele não pausa; a pausa é o `P`); `R` reinicia (`R`, `P` e `H` deixam de ter efeito próprio se um script ou uma ação do jogo usar a tecla);
`Esc` fecha. No celular: arrastar na metade esquerda é o direcional; tocar na metade direita é o botão de ação.

## cena.json

```json
{
  "formato": 1,
  "estado": { "...": "variáveis, câmera, regras, HUD, sons" },
  "entidades": [ { "id": 1, "nome": "jogador", "Transform": {"x": 400, "y": 225}, "...": "componentes" } ]
}
```

A tela lógica é **800 × 450** pixels (16:9), ou **450 × 800** num jogo vertical (`estado.tela.orientacao`). A ordem das entidades é a ordem de desenho: a primeira fica atrás.
`id` é único; `nome` serve para achar a entidade (`clonar`, câmera que segue).

### Componentes das entidades

| Componente | Para que serve |
| --- | --- |
| `Transform {x, y, escala, rot}` | posição (centro), escala uniforme e rotação em radianos |
| `Retangulo {w, h, cor:[r,g,b]}` | desenho simples (1 a 10000 px) |
| `Sprite {arquivo, origem:{x,y}, flip_x, flip_y, quadro:{w,h}}` | imagem PNG; `quadro` transforma a imagem numa **folha** de quadros `w × h` |
| `Animacao {atual, animacoes:{nome:{linha, quadros, fps, repetir}}}` | escolhe o quadro da folha: coluna = quadro, linha = `linha` |
| `Body {raio ou w,h, massa, elasticidade, amortecimento, sensor, camada, colide, semGravidade}` | física. `massa: 0` = parado. `sensor` só avisa (`gatilho`), não empurra |
| `Velocity {vx, vy}` | velocidade em px/s |
| `Controller {aceleracao, velMax}` | a entidade anda com as setas/toque |
| `Etiquetas ["moeda"]` | nomes de grupo, usados pelas regras |
| `Script {arquivo}` | comportamento em Rhai (veja abaixo) |

`Retangulo` é obrigatório só para o desenho padrão; com `Sprite` o player desenha a imagem. Folha de sprites: um PNG com os
quadros lado a lado (uma linha por animação). Quadro fora da folha fica preso no último.

### estado

```json
"estado": {
  "gravidade": {"x": 0, "y": 0},
  "vars": {"pontos": 0, "vidas": 3, "fim": false},
  "camera": {"x": 600, "y": 337, "zoom": 1, "seguir": "jogador", "suavizar": 6, "modo": "restrito",
             "limites": {"x0": 0, "y0": 0, "x1": 1200, "y1": 675}},
  "sons": {"moeda": "sons/moeda.wav", "musica": "sons/musica.wav"},
  "musica": "musica",
  "botao_acao": true,
  "regras": [ ],
  "hud": [ ]
}
```

- `musica` é o nome de um som de `sons` que toca em laço (reinicia junto com a partida).
- `botao_acao: true` desenha o botão de ação virtual na tela de toque (depois do primeiro toque).

Sem `camera`, o mundo é a própria tela (800 × 450).

### Regras (sem programar)

```json
{"quando": {"evento": "gatilho", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": "moeda"}},
 "se":    [{"variavel": "pontos", "op": ">=", "valor": 10}],
 "fazer": [{"somar": {"variavel": "pontos", "valor": 1}}, {"destruir": {"alvo": "b"}},
           {"emitir": {"nome": "moeda"}}, {"definir": {"variavel": "fim", "valor": true}}, {"parar": {}}]}
```

- `evento`: `gatilho` (um dos dois é `sensor`) ou `colisao` (os dois sólidos). A ordem de `a` e `b` não importa.
- `se` (opcional): `==, !=, <, <=, >, >=` sobre variáveis.
- `fazer`: `somar`, `definir`, `destruir` (`a` ou `b`), `emitir` (toca o som de mesmo nome em `estado.sons`) e `parar` (fim de
  partida: o jogo congela e `R`/toque reinicia).

### HUD

```json
{"id": "placar", "tipo": "texto", "texto": "Pontos: {pontos}   Vidas: {vidas}", "x": 16, "y": 8,
 "cor": [255,255,255], "fonte": "fontes/MinhaFonte.ttf", "tamanho": 28,
 "se": [{"variavel": "fim", "op": "==", "valor": false}]}
```

`{variavel}` é trocada pelo valor. Sem `fonte`, usa a letra de pixels (`escala` de 1 a 8).

## Scripts

**Lua com eventos e espera** (recomendado para jogos novos): `quando("botao", "atacar", function(e) ... esperar(0.5) ... end)`,
`a_cada`, avisos entre scripts, `jogo.pontos += 1` e scripts da própria cena (`"scripts": ["scripts/mapa.luau"]` em
`estado`, sem precisar de objeto). Tabela completa em `docs/SCRIPT-API.md`; exemplo em `jogos/exemplo-lua-eventos`.
Também falam com o jogador, trocam de cena, mexem na câmera e soltam partículas prontas: `jogos/exemplo-lua-jogo`.

### Rhai

Rhai parece JavaScript. O arquivo só define funções, todas opcionais:

```rust
fn ao_iniciar(e) { }                 // uma vez, antes do primeiro passo
fn a_cada_passo(e, dt) { }           // 60 vezes por segundo (dt em segundos)
fn ao_colidir(e, outro) { }          // outro.id, outro.nome, outro.etiquetas
```

`e` é a entidade do script:

| | |
| --- | --- |
| `e.x e.y e.vx e.vy` | ler e escrever (`e.x += 10 * dt;`) |
| `e.id e.nome e.tempo` | identidade e segundos desde o começo |
| `e.entrada_x e.entrada_y e.acao` | direcional (-1 a 1) e botão de ação |
| `e.ler("v")` `e.definir("v", x)` `e.somar("v", n)` | variáveis do jogo |
| `e.emitir("som")` `e.destruir()` `e.parar()` | som, remover esta entidade, fim de partida |
| `e.salvar("k", v)` `e.obter("k")` | memória da própria entidade (`()` se vazia) |
| `e.sortear(a, b)` | número aleatório entre `a` e `b` (o mesmo em toda partida) |
| `e.clonar("modelo", x, y)` / `e.clonar("modelo", x, y, vx, vy)` | cria uma cópia da entidade chamada "modelo" |

Exemplo (a nave atira com intervalo):

```rust
fn a_cada_passo(e, dt) {
    let espera = e.obter("espera");
    if type_of(espera) == "()" { espera = 0.0; }
    espera -= dt;
    if e.acao && espera <= 0.0 {
        e.clonar("modelo_bala", e.x, e.y - 22.0, 0.0, -480.0);
        e.emitir("tiro");
        espera = 0.2;
    }
    e.salvar("espera", espera);
}
```

Boas práticas:

- Para **criar** coisas, deixe uma entidade-modelo fora da tela (por exemplo em `x: -500`) com as etiquetas, o corpo e o `Script`
  que a cópia deve ter. Um script de modelo não deve agir sobre si mesmo (a bala só some "se está subindo e saiu da tela").
- As mudanças que o script pede (variáveis, destruir, clonar) valem quando a função termina.
- Segurança: sem arquivos, rede nem `eval`/`import`; cada chamada tem limite de operações (laço infinito vira erro). Um script
  com erro é desligado e o jogo continua; veja a mensagem com `--console`.
- Limites: 256 cópias por passo e 20.000 entidades na cena.

## Limites conhecidos

- O jogo vai junto com o player: o `.motor` é ofuscado, não protegido (quem quiser extrair, consegue).
- Uma cena por jogo (ainda sem menus nem troca de fase).


## Tela, janela e tela cheia (`estado.tela`)

```json
"tela": { "modo": "caber", "orientacao": "horizontal", "resolucoes": [[800, 450], [1280, 720], [1920, 1080]], "tela_cheia": false }
```

- `modo`: `caber` (padrão, inteira com faixas pretas), `inteiro` (escala inteira, pixel nítido), `esticar`
  (preenche a janela e deforma), `preencher` (preenche sem deformar e corta as bordas) ou `expandir` (a tela
  cresce para os lados até a proporção da janela, até 21:9: mostra mais mundo em vez de faixas; use com `estado.camera`).
- `orientacao`: `horizontal` (padrão, 800 × 450) ou `vertical` (450 × 800). Quem escolhe é o Dev: o celular fica
  **travado** nela e não gira. Vale para o jogo todo; a que conta é a da cena principal.
- **No celular o jogo enche sempre a tela, sem faixas pretas**: `caber` e `inteiro` valem como `expandir`, e a tela cresce
  no lado que sobrar. Sem `estado.camera`, o mundo fica no meio. Um fundo de `camadas` parado (`fator: 0`) que cobre a
  base cobre também o que a tela ganhou.
- Na vertical, `raio` dos controles e do botão de pausa é fração da **largura** (o lado menor), os botões do menu
  encolhem até caber e a caixa de diálogo fica estreita, com até 7 linhas de 30 letras. Exemplo: `jogos/chuva-de-estrelas`.
- `resolucoes`: tamanhos de janela no computador. A primeira é a inicial; **F10** passa para a próxima.
- `tela_cheia`: abre em tela cheia. **F11** alterna a qualquer momento. No celular o jogo já ocupa a tela toda.


## Controles de toque (`estado.controles`)

Sem `controles`, valem os antigos (direcional flutuante na metade esquerda; com `botao_acao`, ação na direita). Com a
lista, **cada controle responde só ao próprio círculo**:

```json
"controles": [
  { "tipo": "direcional", "x": 0.14, "y": 0.74, "raio": 0.13 },
  { "tipo": "botao", "nome": "acao",  "x": 0.88, "y": 0.76, "raio": 0.11 },
  { "tipo": "botao", "nome": "pular", "x": 0.74, "y": 0.86, "raio": 0.07, "opacidade": 0.4, "cor": [255, 200, 64] }
]
```

- `x`, `y`: centro, em fração da tela (0 a 1). `raio`: fração do **lado menor** da tela, a altura na horizontal (0,02 a 0,5; padrão 0,12).
- `opacidade`: 0 a 1 (padrão 0,55). `cor`: `[r, g, b]` do aro.
- `direcional`: `flutuante: true` faz a base nascer no toque, dentro de `zona: [x0, y0, x1, y1]`. Só um por jogo.
- `botao`: o nome `acao` vira `e.acao` nos scripts; qualquer outro nome vira a variável `botao_<nome>`
  (declare em `estado.vars`, por exemplo `"botao_pular": false`, e leia com `e.ler("botao_pular")` ou em regras).
- No celular os controles ficam sempre na tela; no PC aparecem depois do primeiro toque.

## Menus (`estado.menus`)

Tela de início, menu de pausa e configurações, com botões de verdade (mouse, toque e teclado). O jogo fica parado
enquanto um menu está aberto. Tudo é opcional e configurável:

```json
"menus": {
  "estilo": { "fonte": "fontes/MinhaFonte.ttf", "botao": [30, 58, 110], "destaque": [255, 214, 64],
              "opacidade_fundo": 0.6, "largura_botao": 340, "altura_botao": 52, "tamanho_texto": 24 },
  "inicio": "principal",
  "pausa": "pausa",
  "botao_pausa": { "x": 0.95, "y": 0.10, "raio": 0.07 },
  "telas": {
    "principal": { "titulo": "Meu jogo", "botoes": [
      { "texto": "Jogar", "acao": "jogar" },
      { "texto": "Configurações", "acao": "menu:config" },
      { "texto": "Sair", "acao": "sair" } ] },
    "pausa":  { "titulo": "Pausado", "botoes": [
      { "texto": "Continuar", "acao": "continuar" }, { "texto": "Reiniciar", "acao": "reiniciar" },
      { "texto": "Configurações", "acao": "menu:config" } ] },
    "config": { "titulo": "Configurações", "botoes": [
      { "texto": "Tela cheia: {valor}", "acao": "tela_cheia" },
      { "texto": "Resolução: {valor}", "acao": "resolucao" },
      { "texto": "Voltar", "acao": "voltar" } ] }
  }
}
```

- `telas`: até 16 telas com até 8 botões cada. `inicio` abre antes do jogo começar; `pausa` abre com **Esc** (no
  celular, o botão de voltar), com **P**, com o botão redondo de pausa (`botao_pausa`, só no toque; `false` desliga)
  e quando o jogo perde o foco (celular: ao sair do app). Sem `pausa`, Esc continua fechando o jogo.
- `acao`: `jogar` (ou `continuar`), `reiniciar`, `sair`, `voltar`, `tela_cheia`, `resolucao` (próxima de
  `estado.tela.resolucoes`), `volume` (a cada toque: 100%, 75%, 50%, 25%, 0%, volta a 100%; vale para música e sons) ou
  `menu:<tela>`. Em `tela_cheia`, `resolucao` e `volume`, `{valor}` mostra o estado atual.
  No celular `tela_cheia` e `resolucao` somem (e a tela que ficar só com "Voltar" também); `volume` fica.
- Teclado: setas ou W/S escolhem, Enter ou Espaço confirmam, Esc volta. Mouse: passar por cima escolhe, clicar
  confirma. Toque: a ação acontece ao soltar o dedo sobre o mesmo botão.
- `estilo` (tudo opcional, em pixels lógicos): cores `fundo`, `botao`, `texto`, `destaque`; `opacidade_fundo` e
  `opacidade` (0 a 1); `largura_botao`, `altura_botao`, `espaco`; `tamanho_texto`, `tamanho_titulo`; `fonte`
  (TTF em `assets/`; sem ela vale a fonte de pixels, que não tem acentos: eles viram a letra simples).
- O player confere ao abrir: nomes, ações, se o menu cabe na tela (450 px de altura) e se cada texto cabe no botão.

### Testar sem mão humana

`player --jogo PASTA --software --auto-sair 3 --teclas "0.3:Return,0.8:Escape" --captura quadro.bmp` injeta teclas nos
horários indicados (nomes do SDL: `Return`, `Escape`, `Down`, `Up`...) e salva o último quadro em BMP.

## Cenas e progresso salvo

Um jogo pode ter várias cenas (fases). A primeira é o `cena.json`; as outras ficam em `cenas/<nome>.json`, no mesmo formato.
Para voltar ao `cena.json`, o nome é `principal` (ou o que estiver em `estado.nome_da_cena` dele).

```json
"id_jogo": "meu-jogo",
"cenas": ["fase2", "fase3"],
"persistir": ["pontos", "vidas"]
```

- **`cenas`** (no `cena.json`): os nomes das outras cenas (`a-z`, `0-9`, `_`, `-`, até 40; `principal` é reservado). O player lê e confere todas ao abrir o jogo, então um erro numa fase aparece na hora.
- **Trocar de cena**, numa regra: `{"ir_para":{"cena":"fase2"}}`. Para voltar à primeira, `"cena":"principal"`. Depois do `ir_para` o resto da regra não roda.
- **`persistir`**: variáveis de `estado.vars` que passam de uma cena para a outra (a cena nova começa com as variáveis dela, e essas recebem o valor que tinham). Reiniciar a cena (R ou menu) volta a esses valores de quando a cena começou.
- **Salvar**: com `id_jogo`, o player grava `{cena, variáveis persistidas}` sozinho a cada `ir_para`, e também quando uma regra tem `{"salvar":{}}`. O arquivo fica na pasta de dados do usuário do sistema (no celular, a pasta privada do app). Save ilegível é ignorado; se a cena dele já não existe (uma atualização tirou-a), o jogo volta à principal com as variáveis guardadas. `"salvar_ao_trocar": false` desliga a gravação do `ir_para`: só `salvar` grava.
- **Menus**: `carregar` volta ao progresso salvo (sem save, começa um jogo novo) e `novo_jogo` apaga o save e volta à primeira cena. `reiniciar` recomeça a cena atual.
- **Só o `cena.json` principal** define `tela`, `controles`, `acoes`, `menus`, `sons`, `botao_acao`, `cenas`, `persistir`, `id_jogo`, `salvar_ao_trocar`, `pausa_padrao`, `esc` e `pausa_congela`. As outras cenas trazem entidades, `vars`, `regras`, `hud`, `camera`, `musica` e `gravidade`, e usam os sons e as fontes do jogo (fontes de HUD novas são carregadas com a cena).
- Teste sem mão humana: `--pasta-save PASTA` troca a pasta do save.

Exemplo pronto: o Pulo das Moedas tem duas fases (10 moedas levam à fase 2, e mais 8 vencem), com "Continuar" e "Novo jogo" na tela de início.

## Cursor do mouse (`estado.cursor`, só no computador)

```json
"cursor": {
  "jogo": {"tipo": "escondido"},
  "menu": {"tipo": "sprite", "arquivo": "imagens/cursor.png", "ponto": [2, 2]}
}
```

- `jogo` vale com o jogo rodando e `menu` com um menu aberto. Cada um é opcional; o que faltar fica com a seta normal.
- `tipo`: `sistema` (com `forma`: `seta`, `texto`, `espera`, `cruz`, `mao`, `mover`, `proibido`, `redimensionar_h`, `redimensionar_v`, `redimensionar_d1`, `redimensionar_d2`), `escondido` ou `sprite`.
- `sprite`: PNG em `assets/` de até 128x128 (o ideal é 32x32). `ponto` é o pixel da imagem que clica (padrão `[0, 0]`). É um cursor do próprio sistema: não atrasa e funciona em qualquer modo de tela.
- No celular não há cursor e `estado.cursor` é ignorado. Só o `cena.json` principal define `cursor`.
- `jogo` vale com o jogo rodando, `menu` com um menu aberto e `botao` sobre um clicável. **Cena com o mouse na mão** (uma loja, por exemplo): escreva `"cursor_cena": "menu"` no `estado` dessa cena (pode ser numa cena extra) e ela usa o cursor de `menu` o tempo todo, mesmo com `jogo` escondido no resto do jogo. O padrão é `"jogo"`.
- **Cursor escondido de verdade:** com `"jogo": {"tipo": "escondido"}` o mouse não age sobre a interface (sem hover, sem clique e sem a mãozinha sobre os botões). Para o jogador poder usar o mouse mesmo assim, escreva `"liberar": "Tab"` em `estado.cursor` (qualquer nome de tecla do SDL): essa tecla liga e desliga o cursor livre, que mostra o cursor de `menu` e devolve a interface ao mouse. Toque no celular não é afetado.

## Efeitos de tela e câmera

Numa regra (`fazer`), a ação `efeito`:

```json
{"efeito": {"tipo": "tremer", "forca": 10, "duracao": 0.4}}
{"efeito": {"tipo": "flash", "cor": [255,255,255], "alfa": 0.8, "duracao": 0.25}}
{"efeito": {"tipo": "fade_saida", "cor": [0,0,0], "duracao": 0.5}}
{"efeito": {"tipo": "fade_entrada", "cor": [0,0,0], "duracao": 0.5}}
{"efeito": {"tipo": "zoom", "forca": 0.08, "duracao": 0.3}}
{"efeito": {"tipo": "vinheta", "cor": [200,0,0], "alfa": 0.8, "duracao": 0.5}}
{"efeito": {"tipo": "tom", "cor": [255,120,0], "alfa": 0.4, "duracao": 1.5}}
```

- `tremer`: a câmera balança (`forca` em pixels, até 100) e se acalma até o fim. `zoom`: um pulso de aproximação (`forca` de 0 a 1).
- `vinheta`: as bordas da tela ficam na `cor` (dano: vermelho; cura: verde) e voltam ao normal. `tom`: a tela toda é tingida, sobe até `alfa` no meio e volta (veneno, fogo, poção).
- `flash`: a tela clareia com a `cor` e volta ao normal. `fade_saida` escurece e FICA escuro até a cena mudar (ou um `fade_entrada`); `fade_entrada` começa escuro e clareia.
- `duracao` de 0,05 a 10 segundos. Tremer e zoom mexem só no mundo (o HUD fica parado); flash e fades cobrem a tela toda.
- Troca de cena com transição: `{"ir_para":{"cena":"fase2","transicao":{"cor":[0,0,0],"duracao":0.4}}}`. A tela escurece (o jogo fica parado), a cena troca e a tela clareia sozinha.
- `transicao.tipo`: `fade` (padrão), `seco` (imediata), `cortina_esq`, `cortina_dir`, `cortina_cima`, `cortina_baixo` (um pano da `cor` cobre a tela andando naquele sentido, a cena troca coberta e o pano segue para fora) e `circulo` (a cor fecha em círculo até cobrir e abre depois). `duracao` (0,05 a 10 s, padrão 0,4) vale para cada metade: cobrir e descobrir.
- Até 16 efeitos ao mesmo tempo; ao trocar de cena os efeitos em andamento são cancelados.

### Efeitos no objeto (`tingir`, `piscar`)

```json
{"tingir": {"alvo": "a", "cor": [255,60,60], "duracao": 0.3}}
{"piscar": {"alvo": "a", "duracao": 1.0, "intervalo": 0.08}}
```
- `alvo`: `"a"`, `"b"` (os objetos da regra) ou o nome de um objeto. Vale também para objetos sem imagem.
- `tingir` **multiplica** as cores do desenho pela `cor` e volta ao normal no fim (vermelho tira verde e azul; não clareia). `piscar` alterna entre quase invisível e normal (invencibilidade depois do dano).
- Nos scripts: `e.tingir(255, 60, 60, 0.3)` e `e.piscar(1.0)` valem para o próprio objeto.
- O componente `vida` agora também dispara `vida.machucou` (levou dano e ainda vive), além de `vida.morreu`: use em regras (`{"evento": "componente", "nome": "vida.machucou", "a": {"etiqueta": "lobo"}}`).

## Partículas (`estado.particulas`)

Explosões de formas que mudam de cor, tamanho e opacidade: faíscas, poeira, fumaça, confete, estrelas, sangue. Cada cena define os seus emissores e as regras os disparam.

```json
"particulas": {
  "faisca": {"cor": [255,214,64], "cor_fim": [255,80,0], "tamanho": [4, 7], "tamanho_fim": 0,
             "vida": [0.3, 0.6], "velocidade": [60, 220], "angulo": [0, 360],
             "gravidade": 420, "quantidade": 14, "opacidade": 1, "opacidade_fim": 0}
}
```
```json
{"particulas": {"emissor": "faisca", "em": "b"}}
{"particulas": {"emissor": "faisca", "x": 400, "y": 120}}
```

- `em`: `"a"` ou `"b"` nascem na posição daquela entidade da regra (lida antes de uma eventual `destruir`); ou use `x` e `y` do mundo.
- Número com `[min, max]` sorteia um valor por partícula (`tamanho`, `vida`, `velocidade`, `angulo`); um número só vale sempre. `angulo` em graus (0 = direita, 90 = para baixo).
- `gravidade` em pixels/s² (positivo puxa para baixo). `cor_fim`, `tamanho_fim` e `opacidade_fim` são onde a partícula chega no fim da vida (se faltarem, não mudam).
- `forma`: `"quadrado"` (padrão), `"circulo"`, `"triangulo"`, `"losango"`, `"estrela"`, `"linha"` ou `"imagem"` (com `"imagem": "sprites/x.png"`, na cena ou em `estado.sprites_extra`; o `tamanho` vira a altura). `cor` e `cor_fim` tingem a forma (na imagem, multiplicam: branco = como está).
- `rotacao` (graus, número ou `[min, max]`) é o ângulo de partida, `giro` (graus por segundo) faz girar, e `"alinhar": true` aponta a partícula para onde ela anda (fagulhas, flechas).
- Limites: 32 emissores por cena, 200 partículas por disparo, 3000 vivas ao mesmo tempo. A câmera vale (as partículas ficam no mundo), elas param junto com o jogo e somem ao trocar de cena. A mesma explosão sai igual em qualquer máquina.

## Efeitos nos botões dos menus

Mais chaves em `estado.menus.estilo` (todas opcionais; sem elas o menu fica como era):

```json
"estilo": {
  "escala_selecionado": 0.06, "escala_clique": 0.05,
  "entrada": "deslizar", "duracao_entrada": 0.25,
  "som_mover": "pulo", "som_clique": "moeda"
}
```

- `escala_selecionado`: quanto o botão escolhido (mouse em cima ou teclado) cresce, aos poucos (0,06 = 6%, até 0,3). `escala_clique`: quanto o botão apertado encolhe.
- `entrada`: `"nenhuma"` (padrão), `"fade"` ou `"deslizar"`. Os botões entram um depois do outro, em `duracao_entrada` segundos (0,05 a 2), cada vez que uma tela do menu abre.
- `som_mover` e `som_clique`: nomes de sons de `estado.sons`, tocados quando a seleção muda e quando um botão é ativado. Nome que não existe dá erro na abertura do jogo.


## Interface (`estado.interface`)

Painéis, textos e barras em árvore, por cima do jogo (e dos HUDs antigos, que continuam funcionando). Cada cena tem a sua.

```json
"interface": [
  {"id": "vidas", "tipo": "painel", "ancora": "topo_dir", "x": -12, "y": 10, "w": 190, "h": 44,
   "estilo": {"cor": [44,56,120], "cor2": [20,26,66], "gradiente": "vertical", "raio": 10,
              "borda": {"largura": 2, "cor": [255,214,64]},
              "sombra": {"x": 0, "y": 4, "cor": [0,0,0], "alfa": 0.45}},
   "filhos": [
     {"tipo": "texto", "texto": "VIDAS {vidas}", "fonte": "fontes/X.ttf", "tamanho": 14, "x": 12, "y": 4},
     {"tipo": "barra", "valor": "vidas", "max": 3, "ancora": "base", "y": -8, "w": 166, "h": 14,
      "estilo": {"cor": [14,16,40], "raio": 7},
      "preenchimento": {"cor": [255,120,120], "cor2": [210,40,70], "gradiente": "vertical"}}]}
]
```

- **Posição**: `ancora` (`topo_esq`, `topo`, `topo_dir`, `esq`, `centro`, `dir`, `base_esq`, `base`, `base_dir`) liga o mesmo ponto do elemento ao ponto do pai (a tela, na raiz); `x`/`y` deslocam a partir dali.
- **Estilo**: `cor`, `cor2` + `gradiente` (`vertical`/`horizontal`), `raio` (cantos, até 256), `borda {largura, cor}`, `sombra {x, y, cor, alfa}`, `alfa` (0 a 1: transparência só do preenchimento; a borda e o texto ficam inteiros). As interfaces prontas (caixa de diálogo, mochila, quadro de quests) usam o tema "vidro": preto translúcido (`alfa` 0.6), cantos arredondados e borda branca fina. Jogos que já têm interface própria não mudam; no seu próprio painel use `estilo` com `alfa` para ter o mesmo visual.
- **Visibilidade**: `visivel`, `se` (condições de `vars`, como no HUD) e `opacidade` (vale também para os filhos).
- **Recorte**: `recorta: true` corta tudo o que os filhos desenham fora da caixa do pai (úteis para listas e lojas). O corte é retangular; os filhos desenham por cima da borda do pai.
- **Texto**: sem `w`, a caixa abraça o texto (a âncora posiciona o texto); `{variavel}` vira o valor; `fonte` TTF + `tamanho`, ou a fonte de pixels com `escala`; `alinhar` `esq`/`centro`/`dir`.
- **Fonte padrão**: `"fonte": "motor/padrao.ttf"` é uma letra lisa, com acentos, que já vem dentro do player (HUD, interface e menus); não precisa pôr arquivo em `assets/`.
- **Barra**: `valor` e `max` (variável ou número), `direcao` (`direita`, `esquerda`, `cima`, `baixo`), `preenchimento`.
- Limites: 1024 elementos (somando as interfaces nomeadas), 6 níveis. Chave desconhecida = erro explícito na carga; variável inexistente começa em 0 e gera um aviso.

### Várias interfaces (`estado.interfaces`)

`estado.interface` continua igual e fica sempre na tela. Além dela, cada cena pode ter até 32 interfaces com nome, que você abre, fecha e troca. Exemplo completo: `jogos/exemplo-interfaces`.

```json
"interfaces": {
  "loja": {"elementos": [], "aberta": false, "congela": true,
           "entrada": {"efeito": "deslizar_cima", "duracao": 0.35}, "saida": {"efeito": "fade"}}
},
"regras": [
  {"quando": {"evento": "ui", "nome": "btn_loja"}, "fazer": [{"abrir_interface": {"nome": "loja"}}]}
]
```

- **Nome**: 1 a 24 letras minúsculas, números ou `_`. `elementos` é uma lista no mesmo formato de `estado.interface` (pode ficar vazia). Os `id` são únicos na cena inteira.
- **`aberta`**: já começa aberta, sem efeito. **`congela`**: enquanto aberta, o jogo para (física, scripts, componentes por passo), mas a interface segue clicável e as regras de `ui` e de eventos funcionam (inclusive `esperar` dentro delas). Os scripts dos objetos param junto: para fechar, use um botão com a regra `fechar_interface`, não um script. Joystick e botões com `entrada` também não valem enquanto ela está aberta. A caixa de diálogo aparece sempre por cima. No PC o mouse volta a agir mesmo com o cursor de jogo escondido.
- **`entrada` / `saida`**: `efeito` (`seco`, `fade`, `deslizar_esq`, `deslizar_dir`, `deslizar_cima`, `deslizar_baixo`, `zoom`) e `duracao` (0 a 5 s). Padrão: `fade` de 0,25 s. A direção é para onde o conteúdo anda (`deslizar_cima`: vem de baixo, subindo); na saída segue no mesmo sentido, para fora. O efeito corre em tempo real.
- **Ações**: `{"abrir_interface": {"nome": "loja"}}`, `fechar_interface` e `trocar_interface` (fecha as outras nomeadas e abre esta). `efeito` e `duracao` opcionais valem só naquela vez. Abrir o que já está aberto (ou fechar o fechado) não faz nada.
- **Eventos**: `interface.abriu.<nome>` e `interface.fechou.<nome>`, na hora do pedido (`{"evento": "componente", "nome": "interface.abriu.loja"}`).
- **Ordem**: a fixa fica embaixo; as nomeadas empilham na ordem de abertura (as que começam abertas, em ordem alfabética). O clique vai para a de cima. Só elementos clicáveis seguram o clique: para a janela não deixar clicar no que está atrás, dê `id` e `"clicavel": true` ao painel de fundo dela.
- Durante a saída a interface não recebe clique nem toque, e os botões e joysticks dela soltam. Reiniciar ou trocar de cena volta ao `aberta` da cena.
- A caixa de diálogo, a mochila e o quadro de missões prontos fazem parte de `estado.interface`, então ficam por baixo das nomeadas.

### Interface clicável (hover, clique, cursor)

```json
{"id": "comprar", "tipo": "painel", "ancora": "centro", "w": 160, "h": 40,
 "estilo": {"cor": [70,150,90], "raio": 10},
 "hover": {"cor": [96,190,118], "opacidade": 1},
 "pressionado": {"cor": [34,96,54], "opacidade": 0.9},
 "filhos": [{"tipo": "texto", "texto": "COMPRAR", "ancora": "centro"}]}
```
```json
{"quando": {"evento": "ui", "nome": "comprar", "tipo": "clicou"},
 "se": [{"variavel": "moedas", "op": ">=", "valor": 3}],
 "fazer": [{"somar": {"variavel": "moedas", "valor": -3}}, {"efeito": {"tipo": "flash", "duracao": 0.2}}]}
```
- Com `hover` ou `pressionado` (ou `"clicavel": true`) o elemento reage ao mouse e ao toque; precisa de `id`.
- `hover` e `pressionado` aceitam as chaves de `estilo` e `opacidade`; o que não aparece fica como no estilo normal.
- Evento `ui` nas regras: `tipo` é `clicou` (padrão), `entrou` ou `saiu`. Clique = apertar e soltar sobre o mesmo elemento. `destruir` e partículas `em` a/b não servem aqui (não há entidades); use `x` e `y`.
- Parte de um filho cortada pelo `recorta` do pai não recebe clique.
- Cursor (só no computador): sobre um clicável vira a mãozinha do sistema; troque com `"cursor": {"botao": {"tipo": "sistema", "forma": "mao"}}` (ou sprite).
- Teste sem mão humana: `--cliques "1.5:700:82"` (segundos:x:y em pixels da janela).

## Luz e brilho (neon)

```json
"estado": {"luz": {"escuro": 0.85, "cor": [18, 24, 60]}}
"Luz": {"raio": 150, "cor": [255, 200, 120], "forca": 1, "tremor": 0.2}
"Brilho": {"cor": [255, 60, 200], "tamanho": 18, "forca": 1, "pulsar": 1.5}
```

- `estado.luz.escuro`: 0 (dia) a 1 (só se vê o iluminado), número ou nome de variável (ciclo dia e noite). `cor` é a do escuro.
- `Luz` num objeto: `raio`, `cor`, `forca` (0 a 2), `tremor` (0 a 1, fogo), `dx`/`dy`, `ligada`. Com `abertura` (5 a 180 graus) vira lanterna: `angulo` (0 = direita, 90 = baixo) ou `aponta` `"anda"` (para onde ele ou o pai anda) ou `"mouse"` (para onde o jogador mira: o mouse no PC; no celular, o joystick com `mover: false` ou, sem ele, o que move).
- `Brilho` num objeto: halo que segue a forma; `tamanho` 1 a 64, `forca` 0 a 1, `pulsar` em segundos. No escuro também ilumina à volta. Num `Texto` do mapa: `"brilho": {...}`; na interface: `estilo.brilho` (sem `pulsar`; num texto segue as letras, só com `fonte`).
- A interface e os textos do mapa não escurecem. Não há sombras das paredes. É um mapa pequeno, sem shader: leve no celular.
- Por script: `objeto:mudar_luz{raio = 200}`, `objeto:mudar_brilho{forca = 0.5}`, `e:escurecer(0.9, 2)` e `objeto:interpolar("Luz.raio", 300, 1)`.

## Camadas com paralaxe (`estado.camadas`)

- **Objetos numa camada:** `"Camada": {"nome": "montes"}` no objeto põe-no (com os filhos) na camada de `id` `montes`: mesma paralaxe, opacidade e ordem dela, e some quando ela está com `ativa: false`. Sem o componente, fica no mundo. A paralaxe só muda o **desenho**: a física continua na posição verdadeira, por isso use `fator` 1 em camadas com objetos que colidem. Uma camada só de objetos dispensa `itens`.
- **Imagem:** item `{"forma": "imagem", "arquivo": "sprites/ceu.png", "x": 0, "y": 0, "w": 800, "h": 450}`; com `repetir` igual a `w`, repete sem fim.
- **`vento`:** pixels por segundo que a camada anda sozinha (nuvens). Até 32 camadas.
- Por script: `objeto:mudar_camada("frente")`; sem nome, volta ao mundo.

```json
"camadas": [
  {"id": "ceu", "fator": 0, "itens": [{"x":0,"y":0,"w":800,"h":450,"cor":[20,24,60]}]},
  {"id": "montes", "fator": 0.3, "repetir": 900,
   "itens": [{"forma":"circulo","x":200,"y":470,"raio":160,"cor":[40,50,100]}]},
  {"id": "folhas", "fator": "vel_folhas", "frente": true, "opacidade": 0.5,
   "se": [{"variavel":"chovendo","op":"==","valor":true}], "itens": [ ... ]}
]
```
- Desenham atrás do mundo, na ordem da lista (`frente: true` = por cima do mundo).
- `fator`: número ou `[fx, fy]` (1 acompanha o mundo, 0 fica parado na tela, 0,3 parece longe), ou o **nome de uma variável numérica**: mudar a variável muda a paralaxe na hora.
- Desligar: `ativa: false` esconde a camada; `paralaxe: false` mantém mas sem paralaxe (anda com o mundo); `se` liga/desliga em jogo; `"camadas_ativas": false` em `estado` desliga todas.
- `repetir`: largura depois da qual o desenho se repete sem fim. `opacidade`: da camada inteira.
- Itens: `retangulo` (`x`,`y`,`w`,`h`), `arredondado` (+ `raio`) e `circulo` (`x`,`y` = centro, `raio`); `cor`, `alfa`. Limites: 8 camadas, 64 itens.

## Hitboxes (depuração)

**F3** liga e desliga o desenho das caixas de colisão (`Body`) por cima do mundo; `--hitboxes` já abre ligado. Amarelo = sensor (gatilho), verde = corpo fixo (`massa` 0), rosa = corpo que se move. Círculo, retângulo e polígono; uma cruz marca o centro usado pela física.

## Sensação de plataforma (exemplo `jogador.rhai` do Pulo das Moedas)

O script do jogador mostra como deixar o pulo bom só com script (sem mexer no motor): aceleração e atrito no chão e no ar, **coyote time** (pular até 0,1 s depois de sair da plataforma), **pulo guardado** (apertar um pouco antes de pousar vale), **pulo variável** (soltar o botão cedo corta o pulo) e queda mais pesada que a subida. Os números ficam no começo de `a_cada_passo`; copie o arquivo e ajuste.

### Rolagem e listas (lojas, inventários)

```json
{"id": "lista_loja", "tipo": "lista", "ancora": "topo", "y": 84, "w": 420, "h": 220,
 "item_w": 396, "item_h": 44, "espaco": 8, "margem": 8, "colunas": 1,
 "estilo": {"cor": [14,18,48], "raio": 10},
 "itens": [{"id": "v1", "nome": "+1 vida", "preco": 5}, {"id": "v2", "nome": "+2 vidas", "preco": 9}],
 "modelo": {"id": "item_{id}", "tipo": "painel", "hover": {"cor": [78,96,176]},
            "filhos": [{"tipo": "texto", "texto": "{nome}", "ancora": "esq", "x": 14},
                       {"tipo": "texto", "texto": "{preco} moedas", "ancora": "dir", "x": -14}]}}
```
- `lista` vira um painel que **rola** com um filho por item, copiado de `modelo`. `{chave}` de cada item entra nos textos e nos `id` (aqui `item_v1`, `item_v2`...), então cada item gera os eventos `ui` (`clicou`, `entrou`, `saiu`) e as regras usam esses ids. `{variavel}` do jogo continua funcionando no mesmo texto.
- `colunas` (1 a 8) faz grade; `rolagem: false` desliga a rolagem; até 64 itens.
- Qualquer painel pode rolar com `"recorta": true, "rolagem": true, "conteudo": ALTURA_TOTAL`: roda do mouse sobre ele, ou arrastar com o mouse/dedo (movimento maior que 8 px deixa de ser clique).
- **Layout automático:** `"layout": "coluna"` (de cima para baixo) ou `"linha"` (da esquerda para a direita) num painel, com `espaco` (entre filhos, padrão 8) e `margem` (nas pontas, padrão 0). Os filhos se posicionam sozinhos no eixo da fila; no outro eixo valem a âncora e o `x`/`y` de sempre (ex.: `"ancora": "topo"` centraliza na coluna). Filho invisível não ocupa lugar.
- **Altura automática:** num painel rolável com `layout: "coluna"`, escreva `"conteudo": "auto"` e a altura do conteúdo vem da soma dos filhos (não precisa calcular).
- **Pausar por um elemento:** a ação `{"pausar": {}}` abre o menu de pausa. Ex.: botão `btn_pausa` na interface e a regra `{"quando": {"evento": "ui", "nome": "btn_pausa"}, "fazer": [{"pausar": {}}]}`. O botão de pausa do menu (`botao_pausa`) continua valendo.
- Exemplo completo: a loja do Pulo das Moedas (`cenas/loja.json`), aberta entre as fases: gasta moedas e compra vidas. A vitória passou a contar moedas colhidas (`colhidas`), então gastar não atrapalha.

### Interruptor e slider

```json
{"id": "som", "tipo": "alternar", "variavel": "som_ligado", "w": 64, "h": 32,
 "estilo": {"cor": [70,70,90], "raio": 16}, "ligado": {"cor": [80,200,120]}, "cor_botao": [255,255,255]}
{"id": "volume", "tipo": "slider", "variavel": "volume", "min": 0, "max": 10, "passo": 1, "w": 320, "h": 12,
 "estilo": {"cor": [18,22,56], "raio": 6}, "preenchimento": {"cor": [255,214,64], "raio": 6}}
```
- **alternar** desenha o trilho (`estilo`, e `ligado` por cima quando a variável booleana é `true`) e o botão. Clicar gera o evento `ui`; a regra decide o que fazer, normalmente a nova ação `{"alternar": {"variavel": "som_ligado"}}`, que inverte a variável.
- **slider** escreve direto na variável numérica enquanto se arrasta (mouse ou dedo), de `min` a `max`, em múltiplos de `passo` (0 = contínuo). Ele tem prioridade sobre a rolagem de uma lista que o contenha.
- Os dois precisam de `id`, `w`, `h` e `variavel` existente em `estado.vars` (booleana no alternar, numérica no slider). Scripts e regras leem a variável como qualquer outra.

## Controles feitos por você (nada é obrigatório)

Qualquer elemento de `estado.interface` pode ser um controle de jogo. Sem eles, o motor mostra os controles padrão no celular (direcional + ação); com **um** controle seu na tela, os padrão não aparecem mais. No PC, assim que o jogador usa teclado ou mouse, só os controles **padrão** somem; os seus ficam.

```json
"interface": [
  {"id":"esq","tipo":"botao","x":20,"y":-20,"ancora":"base_esq","w":110,"h":110,"entrada":"esquerda"},
  {"id":"dir","tipo":"botao","x":140,"y":-20,"ancora":"base_esq","w":110,"h":110,"entrada":"direita"},
  {"id":"pula","tipo":"botao","forma":"circulo","x":-30,"y":-30,"ancora":"base_dir","w":120,"h":120,"entrada":"acao","texto":"PULA"},
  {"id":"stick","tipo":"joystick","x":30,"y":-30,"ancora":"base_esq","w":180,"h":180}
]
```

- `entrada`: `esquerda`, `direita`, `cima`, `baixo`, `acao`, ou um nome livre (ex.: `tiro`, que liga a variável `botao_tiro` com true/false).
- Vários dedos ao mesmo tempo (andar + pular). Funciona também com o mouse.
- `botao`: retângulo, ou `"forma":"circulo"`. Aparência padrão cinza transparente, sem texto; troque com `estilo`, `hover`, `pressionado`. `texto` é opcional.
- `joystick`: aparência padrão cinza transparente com bolinha branca; `estilo` muda a base, `cor_botao` muda a bolinha. Zona morta de 20%.
  - **Joystick livre (mira, câmera, o que quiser):** `"vars": {"x": "mira_x", "y": "mira_y", "ativo": "mirando", "angulo": "mira_ang", "forca": "mira_forca"}` (todas opcionais) escreve nessas variáveis a cada passo: `x`/`y` de -1 a 1 (y positivo = para baixo, como a tela), `angulo` em graus (0 = direita, 90 = baixo; guarda a última direção ao soltar), `forca` de 0 a 1, `ativo` verdadeiro enquanto o dedo está fora da zona morta (solto: `x`, `y` e `forca` voltam a 0). Um joystick com `vars` **não** move o personagem, a menos que tenha `"mover": true`; sem `vars` ele move como sempre. `"zona_morta": 0.35` muda a zona morta (0 a 0.99). Dá para ter vários joysticks (andar à esquerda, mirar à direita).
- Botão de pausa: faça um `botao` com uma regra `ui` (ou use o padrão do motor).

## Padrões que o criador pode desligar

Nada aqui é obrigatório: o criador pode fazer a pausa e a saída dele.

- `estado.pausa_padrao: false` desliga a pausa simples do player (`P`, e Espaço fora do pacote). O menu `pausa` e a ação `pausar` continuam valendo.
- `estado.esc`: `"sair"` (padrão) ou `"nada"`. É o que o Esc faz quando **não há menu**; com menu, o Esc segue o menu.
- `Sprite.espelhar: "auto"` faz o sprite virar para o lado em que anda (vale só para quem pedir; o padrão é `"nao"`). A arte deve olhar para a direita; se olhar para a esquerda, acrescente `"olha": "esquerda"`. `flip_x` continua valendo e se combina com o automático.

## Velocidade do jogo (câmera lenta, hit-stop)

Ações de regra (`fazer`):

```json
{"velocidade": {"valor": 0.3, "duracao": 2}}   // 30% da velocidade por 2 s (tempo real); depois volta a 1
{"velocidade": {"valor": 0.5}}                 // fica em 50% até outra regra mudar (1 = normal)
{"hit_stop": {"duracao": 0.08}}                // congela o jogo por um instante (impacto de golpe)
```

- `valor` de 0 a 4. `valor: 0` exige `duracao` (parado para sempre travaria o jogo: nenhuma regra rodaria para desfazer).
- A física segue em passos fixos; só chegam menos (ou mais) passos por segundo e o desenho interpola, então a câmera lenta fica suave. Partículas seguem a velocidade do jogo; efeitos de tela, menus, transições e áudio seguem em tempo real.
- **Um objeto só:** componente `"Ritmo": {"valor": 0.5}`, ação `{"ritmo": {"alvo": "b", "valor": 0.3, "duracao": 2}}` ou, no script, `e:ritmo(0.3, 2)`. De 0 (parado) a 4; sem `duracao`, fica. Vale para movimento, física, animação, IA, armas e o script do objeto (`dt`, `a_cada`, `esperar`); não para `interpolar`, `tingir`, sons e textos. A `Velocity` não muda: o salto tem a mesma altura e dura mais.
- `hit_stop` (até 2 s) vale por cima de `velocidade`. Um novo `hit_stop` durante outro, ou até 0,3 s depois, é ignorado (regra de sensor que repete a cada passo não trava o jogo).
- Reiniciar a partida volta a velocidade para 1.
- `estado.pausa_congela: false`: o menu de **pausa** não congela o jogo (ele segue rodando por trás, ex.: inventário em tempo real). O menu inicial sempre congela. O padrão é `true`.

## Mapas de tiles (`Tiles`)

Um mapa é uma entidade com `Transform` (canto superior esquerdo) e `Tiles`. O player **desenha** o mapa (só o que aparece na tela) e a física cria os colisores sozinha. Exemplo completo: `examples/player_nativo/jogos/exemplo-tilemap`.

```json
{"id": 1, "nome": "chao", "Transform": {"x": 0, "y": 0},
 "Tiles": {"tamanho": 32, "colunas": 25, "linhas": 14, "dados": [0,1,1,2],
   "tileset": {"arquivo": "sprites/tiles.png", "w": 16, "h": 16}, "frente": false,
   "paleta": [
     {"solido": true, "cor": [90, 70, 50]},
     {"solido": true, "quadro": [0, 1], "lados": ["cima"]},
     {"solido": true, "auto": [[0,0],[1,0],[2,0],[3,0],[4,0],[5,0],[6,0],[7,0],[8,0],[9,0],[10,0],[11,0],[12,0],[13,0],[14,0],[15,0]]},
     {"quadros": [[1,1],[2,1]], "fps": 2}
   ]}}
```

- `dados`: `0` = vazio; `k` = `paleta[k-1]`. `tamanho` é o tile no mundo; na imagem cada tile mede `tileset.w` x `tileset.h` (escala sozinho). Mapas de até 512 x 512.
- Aparência de cada item da paleta (vale a primeira que existir): `auto`, `quadros` (+ `fps`, padrão 8), `quadro` `[coluna, linha]`, `cor`. Sem nenhuma, o tile não aparece (colisão invisível). `quadro`, `quadros` e `auto` precisam de `tileset`; o player confere se os quadros cabem na imagem.
- **Auto-tile:** `auto` tem 16 quadros; o player escolhe pelo número de vizinhos IGUAIS: cima = 1, direita = 2, baixo = 4, esquerda = 8 (índice = soma). Fora do mapa conta como vizinho diferente.
- **Camadas:** cada entidade com `Tiles` é uma camada (até 16). Desenham na ordem da lista, atrás dos objetos; `"frente": true` desenha por cima deles.
- **Colisão:** `solido: true` bloqueia. `lados` (como em `Body.lados`: `"cima"`, `["cima","esq"]`...) vale por tile: plataforma que só pisa por cima. Tiles com `lados` diferentes não se juntam no mesmo colisor. Os colisores têm a etiqueta `solido` e o nome `_tile`.
- **Mudar durante o jogo:** `{"pintar": {"mapa": "chao", "em": "b", "valor": 0}}` (ou `"x"` e `"y"` no mundo). `em` a/b usa a posição da entidade da colisão (bala que quebra tijolo). `valor` é o índice da paleta (0 = vazio); valor fora da paleta ou ponto fora do mapa é ignorado. O mapa é achado pelo `nome` da entidade. Não serve em evento `ui` com `em`.

## Animação por estados

Tudo opcional, em cima do `Animacao` de sempre:

```json
"Animacao": {"atual": "parado",
  "auto": {"parado": "parado", "andando": "andar", "subindo": "pulo", "caindo": "queda"},
  "animacoes": {
    "parado": {"linha": 0, "quadros": 4, "fps": 6},
    "andar":  {"linha": 1, "quadros": 6, "fps": 12},
    "ataque": {"linha": 4, "quadros": 6, "fps": 14, "repetir": false, "eventos": {"3": "golpe"}}}}
```

- **`auto`:** a cada passo o player escolhe a animação pela `Velocity`: `subindo` (vy < -30), `caindo` (vy > 60), `andando` (|vx| > 10) ou `parado`. O que faltar no `auto` cai em `parado`. Sem `auto`, nada troca sozinho. Combina com `Sprite.espelhar: "auto"` (vira para o lado em que anda).
- **`{"animar": {"alvo": "a", "nome": "ataque"}}`** (ação de regra; `alvo` = `a`, `b` ou o nome de uma entidade): toca essa animação por cima do `auto`. Com `"repetir": false` o `auto` volta sozinho ao terminar; se ela repete, vale até `{"animar": {"alvo": "a", "nome": "auto"}}`. Chamar de novo recomeça a animação.
- **`eventos`** (dentro de uma animação): `{"3": "golpe"}` dispara, ao entrar no quadro 3, o evento `{"evento": "componente", "nome": "animacao.golpe", "a": {"etiqueta": "heroi"}}` (`a` = quem animou). Use para criar o golpe, o som do passo, o tiro no quadro certo.

## Ações com nome e controle (gamepad)

```json
"acoes": {
  "acao":     {"teclas": ["Space", "Z"], "gamepad": ["a"]},
  "esquerda": {"teclas": ["A", "Left"],  "gamepad": ["esquerda"]},
  "atacar":   {"teclas": ["J"],          "gamepad": ["x", "rb"]}
}
```

- **Embutidas** (`esquerda`, `direita`, `cima`, `baixo`, `acao`): se você declarar uma, ela **substitui** as teclas e os botões padrão daquele controle (as que você não declarar seguem como antes: setas/WASD/Espaço, direcional e botão `a`).
- **Suas ações** (letras minúsculas, números e `_`, até 64): enquanto apertadas, a variável `botao_<nome>` (ex.: `botao_atacar`; declare em `estado.vars`) fica `true`, igual aos botões de toque de mesmo nome. Um botão da interface com `"entrada": "atacar"` e a ação `atacar` (tecla J) valem os dois juntos: tecla ou toque. Um toque rápido vale pelo menos um passo do jogo. Use em regras (`se`) ou em scripts (`e.ler("botao_atacar")`).
- `teclas` são nomes de tecla do SDL (`A`, `Space`, `Left`, `Return`, `Left Shift`...); nome desconhecido dá erro na carga. `gamepad`: `a b x y start voltar lb rb lt rt l3 r3 cima baixo esquerda direita`.
- **Controle (gamepad):** o analógico esquerdo (zona morta de 25%) e o direcional sempre movem o jogador; `start` abre o menu de pausa; nos menus o direcional navega, `a` confirma e `b` volta. Controles ligados depois de abrir o jogo também funcionam.
- Com um menu aberto, nenhuma ação (sua ou embutida) vale. O jogador remapear teclas dentro do jogo ainda não existe: quem define é o `cena.json`.
- Só o `cena.json` principal define `acoes` (como `controles`).
- Detalhe: o jogador do movimento nativo (`estado.tipo`) ganha `Velocity` sozinho se não tiver; sem isso ele não saía do lugar.

## IA de inimigos pronta (componente `IA`)

Sem script: o inimigo persegue, foge ou patrulha sozinho. Exemplo completo: `examples/player_nativo/jogos/exemplo-ia`.

```json
"IA": {"modo": "patrulhar", "velocidade": 70, "esperar": 0.5,
       "pontos": [[500, 200], [700, 200]], "ver": 200, "mapa": "chao", "raio": 10}
```

- `modo`: `"perseguir"`, `"fugir"`, `"patrulhar"` (anda pelos `pontos` em ciclo; obrigatório neste modo) ou `"parado"`.
- `alvo`: nome ou etiqueta da entidade a seguir (padrão `"jogador"`). `velocidade` em px/s (padrão 80, máximo 2000).
- `ver`: distância de visão. Em `perseguir`/`fugir`, sem `ver` ele enxerga sempre. Em `patrulhar`, com `ver`, ao ver o alvo ele persegue e, ao perdê-lo (1,3 x `ver`), volta a patrulhar.
- `parar_a`: distância em que para perto do alvo (padrão 4). `esperar`: segundos parado em cada ponto da patrulha.
- `eixo`: `"xy"` (padrão, visão de cima) ou `"x"` (plataforma: só anda para os lados; a gravidade cuida do resto).
- `mapa`: nome de uma entidade com `Tiles`. Com ele o inimigo contorna paredes sólidas (A*, rota refeita a cada 0,4 s); `raio` é o tamanho do corpo. Sem `mapa` anda em linha reta. Não vale com `eixo: "x"`.
- `Velocity` é acrescentada sozinha se faltar. Campos que começam com `_` são memória interna da IA.
- Erros de escrita (modo desconhecido, `patrulhar` sem `pontos`, etc.) aparecem na carga do jogo.
- Combina com `Animacao.auto` e `Sprite.espelhar: "auto"`: anda, anima e vira sem script.

## Diálogos prontos (`estado.dialogos`)

Caixa de fala com texto que aparece letra por letra, nome de quem fala e até 6 escolhas. Exemplo: `examples/player_nativo/jogos/exemplo-dialogo`.

```json
"dialogos": {
  "fonte": "fontes/X.ttf", "velocidade": 45, "congela": true, "colunas": 56,
  "falas": {"velho": [
    {"quem": "Velho", "texto": "Olá, viajante!"},
    {"quem": "Velho", "texto": "Quer uma missão?", "escolhas": [
      {"texto": "Sim", "ir": "aceitou", "emitir": "aceitou"},
      {"texto": "Não", "ir": "fim"}]},
    {"id": "aceitou", "quem": "Velho", "texto": "Ótimo!", "ir": "fim"}]}}
```
```json
{"quando": {"evento": "gatilho", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": "velho"}},
 "fazer": [{"dialogo": {"nome": "velho"}}]}
{"quando": {"evento": "componente", "nome": "dialogo.aceitou"}, "fazer": [{"definir": {"variavel": "missao", "valor": 1}}]}
```
- As falas seguem em ordem. `id` dá nome a uma fala; `ir` (na fala ou na escolha) pula para esse `id` ou para `"fim"`. Sem `ir`, vai para a próxima; depois da última, fecha.
- `emitir: "x"` (na fala ou na escolha) dispara a regra `componente` com nome `dialogo.x`. Ao fechar sempre sai `dialogo.fim`.
- Teclas: Espaço, Enter ou E avançam (e completam o texto que ainda aparece); setas ou W/S escolhem; 1 a 6 escolhem direto. Clique ou toque na caixa avança; nas opções, escolhe.
- `velocidade`: letras por segundo (padrão 45; 0 = tudo de uma vez). `congela`: o jogo para enquanto a caixa está aberta (padrão `true`). `colunas`: letras por linha (padrão 56). Cada fala cabe em 3 linhas; texto maior dá erro na carga (divida em duas falas).
- **Retrato, ícone e som:** cada fala aceita `retrato` (imagem de `assets/`, desenhada em 96 x 96 à esquerda; o texto se desloca sozinho), `icone` (24 x 24 no canto de cima à direita) e `som` (nome de um som de `estado.sons`, toca quando a fala aparece). Em `estado.dialogos`, `som_letra` toca um som curto a cada poucas letras (a "voz"). Variáveis para caixa própria: `dialogo_retrato` e `dialogo_icone` (0 = sem; senão a posição da imagem em ordem alfabética, começando em 1). Exemplo: `jogos/ruinas-do-eco`.
- **Como o diálogo é chamado (componente `Falar`)**, num NPC, placa ou baú: `"Falar": {"dialogo": "velho", "chamar": ["tecla", "toque", "botao"], "distancia": 70, "texto": "Falar"}`.
  - `chamar` (padrão `["tecla"]`): `aproximacao` (abre ao chegar perto, uma vez até o jogador se afastar), `tecla` (E, Espaço ou Enter perto do objeto), `toque` (clicar ou tocar no próprio objeto, estando perto) e `botao` (aparece um botão na tela; o jeito mais fácil no celular). Pode combinar vários.
  - Com `tecla` ou `botao`, perto do objeto surge a dica "[E] Falar" (painel clicável `falar_dica`; variáveis `falar_perto` e `falar_texto` para desenhar a sua).
  - `dialogo` também aceita lista `[{"dialogo": "a", "se": [...]}, "b"]`: vale o primeiro cujas condições batem (o NPC muda de fala conforme a missão).
  - Por regra, `{"dialogo": {"nome": ...}}` continua valendo, por exemplo ligado a um botão da interface (`evento: "ui"`).
- A fonte de pixels padrão **não tem letras acentuadas**: para português, use `fonte` (TTF da pasta `assets/fontes`) e `tamanho` (padrão 16).
- A caixa padrão entra sozinha na interface. Para desenhar a sua, use `"interface": "propria"` e as variáveis `dialogo_aberto`, `dialogo_quem`, `dialogo_l1`..`dialogo_l3`, `dialogo_op1`..`dialogo_op4`, `dialogo_sel` (opção marcada) e `dialogo_n` (quantas opções). Para receber clique, dê aos elementos os ids `dialogo_caixa` e `dialogo_op1`..`dialogo_op4`.
- Erros (id de `ir` que não existe, texto grande, nome de diálogo errado na regra) aparecem na carga do jogo.

### Filtros de tela (`estado.filtros`)

Efeitos leves e padrões da engine (não são shaders): camadas translúcidas desenhadas **por cima do mundo e por baixo da interface**, baratas no celular. Lista de até 8, aplicada na ordem:

```json
"filtros": [
  {"tipo": "vinheta", "forca": 0.4},
  {"tipo": "noite", "forca": "noite"},
  {"tipo": "tom", "cor": [255, 30, 30], "alfa": "dano_tom"},
  {"tipo": "linhas", "alfa": 0.1}
]
```
- `vinheta`: cantos escurecidos (`forca` 0 a 1, padrão 0,5; `cor` opcional, padrão preto).
- `tom`: cor translúcida em tela cheia (`cor` [r,g,b], `alfa` 0 a 1, padrão 0,2): pôr do sol, fogo, veneno, gelo, dor.
- `noite`: azul escuro + vinheta suave (`forca` 0 a 1, padrão 0,6).
- `linhas`: linhas de TV antiga (`alfa`, padrão 0,1).
- `forca` e `alfa` aceitam número ou **nome de variável numérica** (0 a 1), lida a cada quadro. Um script ou regra muda a variável e o filtro acompanha (ciclo dia/noite, flash de dano). Exemplo completo: `jogos/ruinas-do-eco`.
- Erros na carga (tipo/chave desconhecida, valor fora de 0 a 1, variável que não existe). Não há blur nem bloom: pesados demais para o celular.

## Props e decoração (`Prop`, `Sprite.esmaecer`)

Árvore, pedra, poste, barraca, flor: objetos do mundo que **não são tiles**. `Prop` é um atalho que vira `Sprite` + `Body` na carga:

```json
{"nome": "arvore1", "Transform": {"x": 400, "y": 300},
 "Prop": {"arquivo": "props/arvore.png", "escala": 2, "tronco": {"w": 10, "h": 8}, "esmaecer": true}}
```
- A posição do objeto é o **pé** do desenho (`base`, padrão 0,92 da altura). Com `estado.ordenar_por_y` (ligado nas cenas `rpg`), o jogador passa por trás da copa e por cima do tronco.
- `tronco {w, h}` ou `{raio}`: a hitbox, centrada no pé (corpo parado, `massa: 0`). `tronco.sensor: true` só avisa (item de coletar). **Sem `tronco` o objeto é só decoração** (flor, mato, mancha no chão): não bloqueia ninguém.
- `esmaecer`: `true` (opacidade 0,4) ou a opacidade de 0 a 1. Enquanto o jogador (etiqueta ou nome `jogador`) está atrás do desenho, ele fica transparente, aos poucos. Só vale com ordenação por Y. Quem monta o `Sprite` à mão usa `Sprite.esmaecer`.
- `quadro {w, h}`: o `Prop` é uma folha de sprites (baú que abre com `Animacao` e a ação `animar`). `escala`: tamanho do desenho. Quem já tem `Sprite`/`Body` próprios os mantém.
- **Prop (com hitbox) ou deco?** É o mesmo objeto: com `tronco` bloqueia, sem `tronco` só enfeita. Qualquer prop aceita outros componentes (`Falar`, `Script`, `Etiquetas`, `Animacao`...): placa que se lê, baú que abre, fogueira com script.
- **Desempenho:** cada `Body` entra na conta da física (todos os pares de corpos próximos). Mata densa e pedras grandes: use um tile sólido por baixo (poucos colisores) e props só de desenho; reserve `tronco` para o que o jogador contorna de perto (centenas de troncos pesam no celular). Props sem `Body` são baratos (só desenho).
- `estado.fisica_grade`: `"auto"` (padrão), `"sempre"` ou `"nunca"`: escolhe como a física poda pares de colisão (mesmo resultado, só muda a velocidade). Exemplo completo: `jogos/ruinas-do-eco` (`gerar.py`, `arte_props.py`).

## Armas prontas (`estado.armas`, componente `Armas`)

Espada, pistola, espingarda: você só escolhe os números. O sistema cuida de ataque, balas, munição, recarga, dano, knockback e troca de arma.

```json
"estado": {
  "acoes": {"atacar": {"teclas": ["J"], "gamepad": ["x"]}, "trocar_arma": {"teclas": ["Tab"], "gamepad": ["b"]}},
  "armas": {
    "espada":  {"nome": "Espada", "tipo": "corpo", "dano": 1, "knockback": 320, "cadencia": 0.38, "alcance": 34, "arco": 150,
                "som_disparo": "golpe", "som_acerto": "acerto", "feedback": {"tremer": 2, "hit_stop": 0.04}},
    "pistola": {"tipo": "distancia", "dano": 1, "knockback": 180, "cadencia": 0.28, "municao": 8, "recarga": 1.1,
                "projetil": {"velocidade": 420, "alcance": 300, "tamanho": 6, "cor": [255, 236, 130]}, "som_vazio": "vazio"},
    "espingarda": {"tipo": "distancia", "dano": 1, "cadencia": 0.85, "municao": 4, "recarga": 1.8,
                "projetil": {"quantidade": 5, "espalhamento": 34, "alcance": 170}}}
},
"entidades": [
  {"nome": "jogador", "...": "...", "basico": {"equipe": "herois"}, "Armas": {"tem": ["espada", "pistola", "espingarda"], "atual": "espada"}},
  {"nome": "lobo1", "...": "...", "basico": {"equipe": "monstros"}, "vida": {"max": 3, "atual": 3}}
]
```
- **Campos comuns:** `nome` (texto no HUD), `tipo` (`corpo` ou `distancia`), `dano` (0 a 1000), `knockback` (empurrão em px/s, 0 a 2000), `cadencia` (segundos entre ataques, 0,05 a 10), `som_disparo`/`som_acerto`/`som_vazio` (nomes de `estado.sons`), `feedback` (`tremer` 0 a 30, `hit_stop` até 0,3 s ao acertar).
- **`corpo`:** `alcance` (10 a 300 px) e `arco` (10 a 360 graus). Acerta tudo com `vida` na frente, de uma vez.
- **`distancia`:** `municao` (1 a 999; sem o campo = infinita), `recarga` (recarrega sozinha ao esvaziar) e `projetil`: `velocidade`, `alcance`, `tamanho`, `cor`, `quantidade` (balas por tiro), `espalhamento` (graus do leque), `atravessa` (passa pelos alvos) e `modelo` (nome de um objeto da cena para clonar como bala, ex. com `Sprite`). A bala some ao bater em parede, tile ou corpo parado.
- **Alvo** = objeto com o componente `vida`. O dano é o comando `vida.dano` (não machuca a mesma equipe, respeita `invencivel`); ao chegar a 0 sai `vida.morreu` para as regras (`destruir`, partículas, pontos). Sem `vida`, o objeto não é atingido.
- **Mira (padrão):** a última direção de movimento (teclado, direcional ou joystick); começa para a direita. O knockback vale ~0,18 s e vence a IA nesse tempo. Para mirar de outro jeito, veja "Armas livres" abaixo.
- **Variáveis** (já declaradas): `arma_atual`, `arma_nome`, `arma_municao`, `arma_max`, `arma_infinita`, `arma_recarregando`, `botao_atacar`, `botao_trocar_arma`. Use no HUD (`{arma_nome}`, `{arma_municao}/{arma_max}`) e nas condições. Para celular, botões da interface com `"entrada": "atacar"` e `"entrada": "trocar_arma"`.
- **Eventos** para regras (`{"evento": "componente", "nome": "arma.acertou"}`): `arma.disparou`, `arma.acertou`, `arma.vazia`, `arma.recarregou`, `arma.trocou`.
- **Limites:** até 128 armas e 600 balas ao mesmo tempo. Erros de nome, tipo ou número aparecem na carga com o caminho exato. Exemplo completo: `jogos/ruinas-do-eco`.

### Arma na mão

```json
"espada": {"tipo": "corpo", "arco": 130, "na_mao": {"imagem": "sprites/espada.png", "distancia": 26, "escala": 2, "giro": 90}}
```

- O desenho gira com a mira de quem usa a arma (jogador, inimigo ou torre) e vira sem ficar de cabeça para baixo. A espada varre o arco no golpe; a arma de fogo recua no tiro. Trocar de arma troca o desenho.
- A imagem deve olhar para a direita; se não, acerte com `giro` em graus (espada desenhada em pé: 90). `distancia` (0 a 200, padrão 14) vai do meio do objeto ao meio do desenho; `altura` sobe ou desce (-200 a 200); `escala` 0,05 a 20.
- A mirar para cima, a arma passa para trás do objeto. Só desenho: o golpe e a bala continuam a sair do objeto.
- Exemplo: `jogos/exemplo-arma-na-mao`.

### Armas livres (qualquer objeto, mira e disparo à sua escolha)

Nada aqui é obrigatório; sem estes campos tudo funciona como acima.

- **Qualquer objeto porta armas** (jogador, inimigo, NPC, torre): basta o componente `Armas` (`"tem": []` começa sem arma). Quem lê o botão de atacar é só o portador com `"controle": "jogador"` (padrão: quem tem a etiqueta `jogador`, ou o único portador da cena). Os outros usam `"controle": "nenhum"` e atacam por `disparo` ou por comando. `botoes: {"atacar": "meu_botao", "trocar": "outro"}` troca os nomes das variáveis de botão (declare-as em `estado.vars`).
- **`mira`** (de onde vem a direção; se a fonte estiver inativa vale o movimento):
  - `{"variaveis": {"x": "mira_x", "y": "mira_y", "ativo": "mirando"}}`: um joystick com `vars` (ou um script) escreve a direção.
  - `{"ponto": {"x": "mouse_x", "y": "mouse_y", "ativo": "mouse_apertado"}}`: mira do portador até um ponto do mundo (mouse, toque, ou qualquer posição que seu script guarde). Com `"disparo": "mira"` ou `"automatico"`, use `ativo` (ex. `mouse_apertado`), senão a mira fica sempre ativa e atira sem parar.
  - `{"angulo": {"variavel": "ang", "ativo": "mirando"}}`: ângulo em graus (0 = direita, 90 = baixo).
  - `{"mais_proximo": {"etiqueta": "inimigo", "alcance": 240}}`: o objeto com `vida` mais próximo (de outra equipe; a `etiqueta` é opcional).
- **`disparo`**: `"botao"` (padrão), `"mira"` (atira enquanto a fonte de mira está ativa: joystick de mira estilo Free Fire), `"soltar"` (atira ao soltar a mira) ou `"automatico"` (atira sempre que houver alvo/mira ativa: torres e inimigos). O botão de atacar continua valendo junto.
- **Comandos** (regra `chamar`, script `e.chamar(alvo, "armas.atacar", #{})` ou `Coletavel.chamar`): `armas.atacar`, `armas.trocar`, `armas.recarregar`, `armas.mirar` (`x`+`y` ou `angulo`), `armas.dar` (`arma`, `equipar` = false para não equipar, `municao` = quantidade; se já tem a arma, vira munição), `armas.tirar` (`arma`), `armas.equipar` (`arma`). Valem a partir do passo seguinte. Eventos novos: `arma.pegou`, `arma.perdeu` (com `arma` e `entidade`).
- **Arma como objeto do mapa:** um objeto com o componente `Arma` (mesmos campos de uma arma de `estado.armas`, mais `id` opcional; sem `id` vale o nome do objeto) define a arma. Junte um `Coletavel` com `"chamar": [{"comando": "armas.dar", "args": {"arma": "machado"}}]` e ele vira uma arma no chão que quem passar pega. Vários objetos podem repetir a mesma definição.
- **Bala com visual seu:** `projetil.modelo` é o nome de qualquer objeto da cena (com `Sprite`, corpo, script...). Ele é clonado a cada tiro; `"alinhar": true` (padrão) gira a imagem para onde a bala vai, então desenhe-a apontando para a direita. Deixe o objeto-modelo fora do mapa (ex. `x: -500`).
- **Mouse, toque e joystick em variáveis:** declare em `estado.vars` o que quiser receber: `mouse_x`/`mouse_y` (posição no mundo), `mouse_tela_x`/`mouse_tela_y` (posição na tela lógica), `mouse_apertado` (botão esquerdo ou dedo; não conta se o toque pegou um controle de jogo). Joystick: veja `vars` em "controles de jogo". Scripts leem essas variáveis como qualquer outra.

## Propriedades e transições (`interpolar`)

Uma forma só de mudar, aos poucos ou de uma vez, quase qualquer valor do jogo. Mesma ação nas regras e no script.

```json
{"interpolar": {"alvo": "a", "prop": "Sprite.alfa", "para": 0, "duracao": 0.5, "curva": "suave"}}
{"interpolar": {"alvo": "a", "prop": "Sprite.cor", "para": [255, 60, 60], "duracao": 0.3, "vai_e_volta": true}}
{"interpolar": {"alvo": "a", "prop": "Sprite.escala", "de": 1.3, "para": 1, "duracao": 0.35, "curva": "quica"}}
{"interpolar": {"prop": "estado.camera.zoom", "para": 1.4, "duracao": 0.6, "curva": "sai", "ao_terminar": "zoom_pronto"}}
{"interpolar": {"prop": "pontos_na_tela", "para": 120, "duracao": 1.5, "curva": "linear"}}
```
Script: `e.interpolar("Sprite.alfa", 0.0, 0.5)` ou `e.interpolar("Sprite.cor", [255, 60, 60], 0.3, #{vai_e_volta: true, curva: "quica", alvo: "outro_objeto"})`.

- **`prop` (o que muda):**
  - `Sprite.cor` (`[r, g, b]` 0 a 255, multiplica o desenho, padrão branco), `Sprite.alfa` (0 a 1), `Sprite.rot` (giro extra, em radianos) `Sprite.escala` (multiplicador, 1 = normal), `Sprite.largura` e `Sprite.altura` (tamanho do desenho em pixels, cada um por si; a hitbox não muda). Valem em qualquer objeto; giro e escala só em objetos com imagem. Somam-se ao que `tingir`/`piscar` fazem.
  - `Componente.campo` (ex. `Transform.x`, `vida.atual`, `Body.raio`): um número que o objeto já tem. `Transform.escala` o núcleo não deixa mudar ao vivo: use `Sprite.escala`.
  - `estado.caminho.ate.o.numero` (ex. `estado.camera.zoom`): um número que já existe em `estado`.
  - Qualquer outro nome (com ou sem `vars.` na frente) é uma variável do jogo.
- **Opções:** `para` (obrigatório), `de` (padrão: o valor de agora), `duracao` (segundos, 0 ou sem o campo = muda na hora), `curva` (`linear`, `suave` (padrão), `entra`, `sai`, `entra_sai`, `quica`, `elastico`), `repetir` (número de idas de 1 a 1000, ou `"sempre"`), `vai_e_volta` (volta ao valor de partida; `repetir` e `vai_e_volta` precisam de `duracao`), `ao_terminar` (nome: sai o evento `transicao.<nome>` para as regras, com `a` = o objeto).
- **`alvo`:** `"a"`, `"b"` ou o nome de um objeto; só é obrigatório para `Sprite.*` e `Componente.campo`.
- Pedir de novo a mesma propriedade do mesmo objeto troca a anterior; se o objeto some, a transição some. O tempo anda com o jogo (câmera lenta vale; com o jogo pausado, em diálogo ou em menu as transições congelam). Números vão de -1e9 a 1e9 e `Sprite.escala` fica entre 0 e 100. Transições de variável e de `estado` seguem mesmo se o objeto do script for destruído; as de `Sprite.*` e campos somem com o objeto. Limite: 512 transições ao mesmo tempo. Erros de caminho aparecem em `--erros`.

## Passos com espera (`esperar`)

Dentro do `fazer` de qualquer regra, `{"esperar": segundos}` pausa a lista ali e continua depois:

```json
{"quando": {"evento": "componente", "nome": "vida.morreu"}, "fazer": [
  {"interpolar": {"alvo": "a", "prop": "Sprite.alfa", "para": 0, "duracao": 0.4}},
  {"esperar": 0.4},
  {"destruir": {"alvo": "a"}},
  {"esperar": 1},
  {"somar": {"variavel": "pontos", "valor": 10}}
]}
```
- Enquanto uma regra espera, um novo evento **não** a recomeça para o mesmo par de objetos (uma colisão contínua não empilha cópias).
- `se` é conferido só no começo. Se o objeto sumir durante a espera, o resto continua e as ações nele são ignoradas.
- O tempo é o do jogo (pausa, diálogo e menu congelam; câmera lenta vale). Troca de cena e reinício cancelam as esperas.
- Vai de mais que 0 até 600 segundos; até 128 regras esperando ao mesmo tempo. Vale só para regras, não para scripts.

## Pai e filhos

Um objeto com `"Pai": {"id": N, "dx": 0, "dy": 0}` segue o pai. Para achar os parentes:

- **Regras** (`alvo` de `destruir`, `interpolar`, `tingir`, `piscar`, `animar`, `ritmo`, `chamar`): `"a.pai"`, `"a.filhos"`, `"a.filho:copa"` (pelo nome), `"a.filho:0"` (pelo número, na ordem de criação); vale com `b.` e em cadeia (`"a.pai.filho:copa"`).
- **Scripts:** `e.pai()`, `e.filhos()`, `e.filho("copa")`, `e.filho(0)` (ou `parent`, `children`, `child`). Cada um devolve um objeto (ou `()` se não existe) com `id`, `nome`, `x`, `y`, `attr("Comp","campo")`, `pai()`, `filhos()`, `filho(..)`, `interpolar(..)`, `destruir()` e `chamar("comando")`. Os valores lidos são os do começo do passo.

```js
let copa = e.filho("copa");
if copa != () { copa.interpolar("Sprite.alfa", 0.0, 0.5); }
```
Trocar o pai durante o jogo ainda não é possível.

## Coletáveis (`Coletavel`)

Componente em qualquer objeto (moeda, poção, munição, página de diário). Todos os campos são opcionais.

```json
"Coletavel": {"quem": ["jogador"], "modo": ["tocar", "ima"], "distancia": 24, "ima": {"raio": 120, "velocidade": 240},
              "dar": {"item": "moeda", "quantidade": 1}, "variavel": {"nome": "pontos", "somar": 10},
              "chamar": [{"comando": "vida.curar", "args": {"valor": 20}}],
              "som": "moeda", "particulas": "brilho", "some": true}
```
- `quem`: etiquetas de quem coleta (padrão `["jogador"]`; `"*"` = qualquer objeto com posição, até inimigos).
- `modo`: `tocar` (chegar a `distancia` px; padrão), `ima` (o coletável vai até quem está a `ima.raio` px), `tecla` (E, Espaço ou Enter, perto) e `botao` (`"botao": "pegar"`: vale quando a variável `botao_pegar` está verdadeira, perto; no celular, um botão da interface com `"entrada": "pegar"`).
- Ao coletar, em ordem: `dar` (item de `estado.itens`, respeita o máximo), `variavel` (`somar` ou `definir`), `chamar` (comando de componente em quem coletou; `"alvo": "coletavel"` chama nele mesmo), `som`, `particulas` (emissor que nasce no coletável) e, salvo `"some": false`, o objeto some (`some: false` coleta uma vez só).
- Sempre sai o evento `coletavel.coletou` para as regras: `a` = o coletável, `b` = quem coletou. Para qualquer outra coisa (diálogo, quest, soltar outro objeto, efeito) use uma regra: `{"quando": {"evento": "componente", "nome": "coletavel.coletou", "a": {"etiqueta": "chave"}}, "fazer": [...]}`.
- Não há reaparecimento pronto: use uma regra com `clonar` ou um script. Coletável com chave desconhecida, item ou emissor inexistente dá erro na carga.

## Trocar o sprite ao vivo (`trocar_sprite`, `estado.sprites_extra`)

Um script pode trocar o desenho do próprio objeto (porta aberta/fechada, inimigo ferido, roupa nova):

```json
"estado": {"sprites_extra": ["props/pedra.png"]}
```
```
fn a_cada_passo(e, dt) { if e.get("ferido") { e.trocar_sprite("props/pedra.png"); } }   // inglês: e.set_sprite(...)
```
- A imagem precisa estar **na cena** (algum objeto já a usa) ou listada em `estado.sprites_extra` (até 512 caminhos dentro de `assets/`). Qualquer outra dá erro no console/`--erros`, sem derrubar o jogo.
- Vale só para o objeto do script, que precisa ter `Sprite`. Mantém origem, escala, espelho e o tamanho do quadro de uma folha de sprites (a nova imagem é dividida no mesmo tamanho de quadro). Reiniciar a partida volta ao desenho original.
- Para animação por estados use `Animacao` e a ação `animar`; `trocar_sprite` serve para trocar a imagem inteira.

## Ícone do app (APK)

Cada APK gerado pelo CI usa `jogos/<jogo>/icone.png` (512x512, PNG) como ícone; sem ele, vale `examples/player_nativo/android/icone-padrao.png`. O `player.exe` do Windows ainda não tem ícone próprio (ficaria igual para todos os jogos; ícone por jogo exigiria um .exe por jogo).

### Qualidade da imagem (`estado.filtro_imagem`)
`"nitido"` (padrão) mantém os pixels quadradinhos (pixel art). `"suave"` mistura os pixels vizinhos: use com arte em alta resolução reduzida na tela. Só vale no `cena.json` principal.

## Inventário e quests prontos (`estado.itens`, `estado.quests`)

Exemplo completo: `examples/player_nativo/jogos/exemplo-missoes` (velho dá a missão, moedas viram item, a quest completa sozinha e dá a chave).

```json
"itens": {"chave": {"nome": "Chave", "max": 1, "icone": "sprites/chave.png"}, "moeda": {"nome": "Moeda", "max": 9}},
"quests": {"moedas": {"nome": "Moedas do Velho", "objetivos": [{"texto": "Moedas", "item": "moeda", "alvo": 3}]}}
```
```json
{"quando": {"evento": "gatilho", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": "moeda"}},
 "fazer": [{"dar_item": {"item": "moeda"}}, {"destruir": {"alvo": "b"}}]}
{"quando": {"evento": "componente", "nome": "dialogo.aceitou"}, "fazer": [{"quest": {"iniciar": "moedas"}}]}
{"quando": {"evento": "componente", "nome": "quest.moedas.completa"},
 "fazer": [{"tirar_item": {"item": "moeda", "quantidade": 3}}, {"dar_item": {"item": "chave"}}]}
```
**Itens**
- Cada item é a variável `item_<id>` (inteiro de 0 até `max`, padrão 99); vale em `se` (`item_chave >= 1`) e em objetivos de quest. `dar_item` / `tirar_item` aceitam `quantidade` (padrão 1) e travam no limite (nunca passa de `max` nem fica negativo).
- A mochila aparece sozinha no canto de cima à esquerda, só com os itens que você tem (ícone ou nome, mais a quantidade). `"_mochila": false` dentro de `itens` desliga o desenho. Ids: letras minúsculas sem acento, números e `_`. Até 24 itens.

**Quests**
- Estado em `quest_<id>`: 0 não iniciada, 1 ativa, 2 completa. Ações: `{"quest": {"iniciar": id}}` (só se ainda não começou), `{"quest": {"completar": id}}` (força o fim, também dispara o gatilho) e `{"quest": {"reiniciar": id}}`.
- Objetivo: `variavel` (número de `estado.vars`) **ou** `item`, mais `alvo` (inteiro >= 1) e `texto`. Até 8 quests e 3 objetivos por quest. A quest ativa completa sozinha quando todos os objetivos chegam ao alvo. O progresso é lido da variável (não zera ao iniciar).
- Ao completar sai o gatilho `{"evento": "componente", "nome": "quest.<id>.completa"}`: use para dar a recompensa.
- O quadro de missões (canto de cima à direita) lista as quests ativas com "Texto 2/3". Para fazer o seu: `"_quadro": false` dentro de `quests` e use `quest_<id>` e os textos `quest_<id>_o1`..`_o3`.
- Itens e quests entram sozinhos em `estado.vars` e, na cena principal (com `cenas`) ou numa cena que já tem `persistir`, em `estado.persistir` (vão para o save). Cenas extras precisam repetir as mesmas definições de `itens` e `quests`.
- Erros (id repetido ou inválido, item/quest que não existe numa regra, variável de objetivo inexistente) aparecem na carga do jogo. Limitação: a mochila não tem grade nem arrastar; é só uma fila de itens.

## Listas e tabelas (`estado.dados`)

Para dados que não cabem numa variável (placar, ondas de inimigos, loja, histórico). Ficam em `estado.dados`, fora de `estado.vars` (que continua só com número, texto e booleano).

```json
"dados": {"placar": [], "ondas": [{"inimigo": "slime", "qtd": 3}], "loja": {"pocao": 5}},
"vars": {"placar_tamanho": 0},
"persistir_dados": ["placar"]
```
```json
{"quando": {"evento": "componente", "nome": "quest.moedas.completa"}, "fazer": [{"dados": {"nome": "placar", "empurrar": 120}}]}
```
- Cada entrada é uma **lista** `[]` ou uma **tabela** `{}`, com número, texto, booleano, listas e tabelas dentro (sem `null`).
- Regra `dados`: `empurrar` (fim da lista), `remover` (posição, começa em 0), `limpar: true`, `definir` (`{"indice": 1, "valor": 5}` na lista; `{"chave": "k", "valor": 5}` na tabela), `apagar` (chave) e `somar` (`{"chave": "kills", "valor": 1}`, tabela numérica).
- Com a variável numérica `<nome>_tamanho` em `estado.vars`, o jogo a mantém com o tamanho (serve em `se` e em `{...}` na interface).
- Scripts: leem `dados.placar[0]`, `dados.loja.pocao`, `dados.placar.len()` (também `data`) e escrevem com `e.dados_empurrar("placar", 10)`, `e.dados_remover`, `e.dados_limpar`, `e.dados_definir`, `e.dados_apagar`, `e.dados_somar`. A leitura mostra os dados de quando a função começou (escritas dela mesma só aparecem na próxima chamada); a escrita vale quando a função termina. Valor que não cabe (NaN, posição negativa, chave vazia ou com mais de 40 letras) vai para `--erros`.
- `persistir_dados` grava essas entradas no save (só vale no cena.json principal; cenas extras precisam ter o mesmo dado, com a mesma forma).
- Limites: 64 KB no total, 6 níveis, 4096 itens por lista, 1024 chaves por tabela, texto de até 256 letras. Operação que não cabe (posição que não existe, passar do limite) não muda nada e vai para o registro de erros (`--erros`); o jogo continua.

## Tipo de cena e colisão por lados

`estado.tipo` (por cena): `"plataforma"` ou `"rpg"`. Sem ele, nada muda.

- **plataforma:** gravidade padrão (só se você não declarou `gravidade`) e movimento nativo: andar, pular com coyote time, pulo guardado e pulo variável.
- **rpg:** sem gravidade, 4 direções com a diagonal na mesma velocidade.
- O movimento nativo vale para a entidade com a etiqueta `jogador` (ou chamada `jogador`) **sem** `Script` próprio. Se ela tiver `Script`, vale o seu. `"movimento_nativo": false` em `estado` desliga.
- Uma cena de menu pode ser `plataforma` e a do jogo `rpg`; os mesmos objetos funcionam nas duas, só a física muda.

`Body.lados` escolhe quais lados bloqueiam: `"todos"` (padrão), `"nenhum"`, um lado (`"cima"`) ou lista (`["cima","esq"]`; lados: `cima`, `baixo`, `esq`, `dir`). Plataforma que só vale por cima: `"lados": ["cima"]`. Sensores não usam `lados`.

`some_com_teclado: true` em um controle (`entrada` ou `joystick`) faz ele sumir quando o jogador usa teclado ou mouse; sem isso os seus controles ficam sempre. `estado.controles_lado: "invertido"` troca os controles de jogo de lado da tela (modo canhoto), sem mexer nos elementos.

## Tudo é imagem: `Aparencia` e cores

O desenho de um objeto é uma imagem que o motor pinta. O `Retangulo` é o quadrado branco com a cor dele; o componente `Aparencia` troca a imagem e muda a cor de qualquer objeto (`Retangulo` ou `Sprite`). A colisão (`Body`) não muda.

```json
{"nome": "bola", "Transform": {"x": 100, "y": 80}, "Retangulo": {"w": 40, "h": 40, "cor": [255,255,255]},
 "Aparencia": {"imagem": "motor/circulo.png", "cor": [160, 60, 220]}}
```

- **Imagens de dentro do player** (brancas, não precisam de arquivo): `motor/quadrado.png`, `motor/arredondado.png` (em 9-slice: `"fatias": 24`), `motor/circulo.png`, `motor/bola.png`, `motor/aro.png`. Valem em `Aparencia`, `Sprite` e na interface.
- `imagem` estica no tamanho do `Retangulo` (com `Sprite`, a imagem é a do `Sprite`). `alfa` (0 a 1), `rot` (radianos), `escala`.
- **`modo: "pintar"`** (padrão): num `Sprite` a `cor` **multiplica** (branco não muda nada; um desenho preto continua preto; em desenho branco a cor sai exata). Num `Retangulo` é a cor dele.
- **`modo: "cobrir"`**: a `cor` cobre o desenho todo e só a silhueta fica. `forca` (0 a 1) é quanto. Bom para o brilho branco de dano e para desenhos escuros.
- **`arco_iris`**: segundos de uma volta inteira na roda de cores.
- **Em jogo** (regra e script; sem tempo muda na hora):

```json
{"colorir": {"alvo": "a", "cor": [160, 60, 220], "duracao": 0.5}}
{"cobrir": {"alvo": "a", "cor": [255, 255, 255], "duracao": 0.1}}
{"arco_iris": {"alvo": "a", "segundos": 3}}
```
```lua
e:colorir({160, 60, 220}, 0.5)   e:cobrir({255, 255, 255}, 0.1)   e:arco_iris(3)   -- arco_iris(0) desliga
```
- Para voltar ao normal: `colorir` com branco (`Sprite`) ou com a cor de antes. `tingir` continua valendo para o pisca rápido que volta sozinho. Com `interpolar` há mais opções (curva, repetir): `Aparencia.cor`, `Aparencia.cobrir`, `Aparencia.forca`, `Aparencia.arco_iris`, `Aparencia.alfa`, `Aparencia.rot`, `Aparencia.escala`.
- `trocar_sprite` num objeto sem `Sprite` troca a imagem do `Retangulo`.

### Contorno (stroke)

Segue a forma do desenho, já com o tamanho, o giro e o quadro da animação. Nos objetos é o componente `Contorno`; na interface é `estilo.contorno` (num `texto`, segue **as letras**).

```json
"Contorno": {"grossura": 3, "cor": "#000000", "lado": "externo"}
```

- `grossura` de 0 a 16 pixels, `lado` `externo` (padrão), `centro` ou `interno`, `ligado: false` guarda sem desenhar. Em letras pequenas use `externo`: os outros dois comem a letra. A fonte de pixels só tem `externo`.
- Em jogo: `interpolar` em `Contorno.grossura` e `Contorno.cor`; `e:ligar("contorno")` e `e:desligar("contorno")` (na interface, com o id: `e:ligar("contorno", "botao")`); `e:mudar_ui("botao", "estilo.contorno.cor", {255, 0, 0}, 0.3)`.
- É só visual: a hitbox não cresce. Mapas de tiles ainda não têm contorno.

### Tempos de um botão

```json
{"id": "carregar", "tipo": "botao", "w": 120, "h": 44, "segurar": 3, "progresso": "carga"}
```

- `segurar`: apertado este tempo sai o evento `segurou` (uma vez; ao soltar não há `clicou`). Soltar antes é um `clicou` normal.
- `repetir`: `clicou` ao apertar e de novo a cada intervalo enquanto estiver apertado.
- `espera`: depois de valer, fica este tempo sem responder (e meio apagado). `atraso`: o evento sai este tempo depois.
- `progresso`: variável numérica que vai de 0 a 1 enquanto segura ou, com `espera`, até poder outra vez. Serve para uma `barra`.
- Regras: `{"quando": {"evento": "ui", "nome": "carregar", "tipo": "segurou"}}`; há também `apertou` e `soltou`. Os tempos são em segundos reais e não valem em elementos com `entrada`.

### Mudar a interface em jogo

```json
{"mudar_ui": {"id": "botao", "campo": "estilo.imagem.cor", "valor": [255, 0, 0], "duracao": 0.3}}
```
```lua
e:mudar_ui("titulo", "texto", "Fase 2")   e:mudar_ui("painel", "opacidade", 0, 0.5)
```
- `campo` é o caminho dentro do elemento. Números e cores aceitam tempo; textos e imagens mudam na hora. Não mudam: `id`, `tipo`, `filhos`, `itens` e `modelo`. Se o resultado não for válido, nada muda e o erro vai para `--erros`. Imagem que não aparece na cena precisa estar em `estado.sprites_extra` (as `motor/...` não).
- As mudanças valem até a cena recomeçar. Exemplo de tudo isto: `jogos/exemplo-cores`.

## Imagens e 9-slice na interface

Qualquer elemento pode ter uma imagem PNG (RGB ou RGBA de 8 bits, dentro de `assets/`) no lugar da cor:

```json
{"id":"botao","tipo":"botao","x":20,"y":20,"w":160,"h":56,
 "estilo":{"imagem":{"arquivo":"ui/botao.png","fatias":[8,8,8,8]}},
 "hover":{"imagem":{"arquivo":"ui/botao_hover.png","fatias":[8,8,8,8]}}}
```

- `fatias` = [esquerda, topo, direita, base] em pixels da imagem (ou um número só). Com elas é **9-slice**: os cantos não esticam, só o meio e as bordas; um botão de 24x24 serve para qualquer tamanho. Sem `fatias`, a imagem estica inteira.
- `cor` na imagem a **multiplica** (branca = fica dessa cor), `alfa` é a transparência dela e `canto` é o tamanho do canto na tela (padrão: o da imagem). Ex.: `{"arquivo":"motor/arredondado.png","fatias":24,"canto":12,"cor":[58,96,190]}`. Em `hover` e `pressionado` basta o que muda: `{"imagem":{"cor":[80,120,220]}}`.
- **Sombra com imagem:** `estilo.sombra` desenha a silhueta da imagem (acompanha os cantos e a transparência). `"suave": 10` na sombra (0 a 64, com ou sem imagem) desfaz a borda aos poucos.
- **Modo do texto:** `"modo"` num `texto`: `auto` (padrão, a caixa abraça o texto), `uma` (uma linha; o que não cabe em `w` termina em "…") ou `quebrar` (desce de linha em `w`; sem `h` a caixa cresce, com `h` corta com "…").
- **Cores em hexadecimal:** qualquer chave `cor...` da cena aceita `"#3A60BE"` no lugar de `[58, 96, 190]` (nos scripts também, em `colorir`, `cobrir` e `mudar_ui`).
- **Desligar sem apagar:** `"ligado": false` em `estilo.sombra`, `estilo.borda`, `estilo.imagem` e no componente `Aparencia`. Em jogo: `e:desligar("aparencia")` / `e:ligar("aparencia")` no objeto e `e:desligar("sombra", "botao")` na interface; nas regras `{"desligar": {"alvo": "a", "o_que": "aparencia"}}` ou `{"desligar": {"id": "botao", "o_que": "sombra"}}`. O que está desligado não é desenhado nem calculado, e volta como estava.
- **Só no PC ou no celular:** `"so_em": "celular"` ou `"so_em": "pc"` em qualquer elemento (os filhos vão junto). Sem a chave aparece nos dois. Num PC com ecrã de toque, o primeiro toque passa a contar como celular. Para testar no PC: `--celular 900x405`.
- **Interruptor suave:** `"duracao": 0.15` num `alternar` faz a bolinha deslizar e a cor mudar aos poucos (0 = na hora).
- **Letras de dentro do player:** `motor/padrao.ttf` (negrito), `motor/padrao-normal.ttf`, `motor/padrao-italico.ttf` e `motor/padrao-negrito-italico.ttf`.
- **Filhos:** qualquer elemento aceita `filhos` (menos `lista`). Um botão pode ter o texto e o ícone como filhos, cada um com posição e estilo próprios.
- `estado.editor` é do editor (o que está trancado, por exemplo); o player ignora.
- **A peça que se mexe** (joystick, slider e alternar): `"bola": {"arquivo": "motor/bola.png", "cor": [255,255,255]}` troca o círculo por uma imagem e `"bola_tamanho": 1.5` muda o tamanho (0.2 a 3; o curso do controle não muda).
- **Joystick com imagens:** a base é `estilo.imagem` e a bolinha é `"bola": {"arquivo": "motor/bola.png", "cor": [255,255,255]}`.
- `{"tipo":"imagem","arquivo":"ui/icone.png","w":64,"h":64}` é o atalho para uma imagem solta.
- **Ícone em botão:** `{"tipo":"botao","w":64,"h":64,"icone":"ui/pausa.png"}`. Sozinho, o ícone fica no centro; com `texto`, fica encostado na esquerda e o texto continua no centro. `icone_tamanho` (px) troca o tamanho (padrão: 60% do menor lado do botão). O botão continua clicável.
- **Imagem que clica** (como um ImageButton): `{"tipo":"imagem","arquivo":"ui/x.png","w":32,"h":32,"clicavel":true,"hover":{"opacidade":0.7}}` (aceita `entrada`, `hover` e `pressionado` como qualquer elemento).
- Vale em `estilo`, `hover` e `pressionado`; `opacidade` funciona; a sombra continua atrás.
- A mesma imagem em várias cenas é carregada uma vez.

## Componentes (atributos, comandos e gatilhos)

Um componente é um pacote que você define uma vez em `estado.componentes` e usa em vários objetos.

**Já vem pronto:** o componente `vida` (atributos `max`, `atual`, `invencivel`; comandos `dano`, `curar`, `blindar`, `desblindar`; gatilho `morreu`). Não precisa declarar: escreva `"vida": {"atual": 50}` no objeto e use `vida.dano` nas regras ou `e.chamar(...)` nos scripts. O `dano` não machuca quem é da mesma equipe do atacante (ver `basico`). Se você declarar um componente `vida` em `estado.componentes`, o seu substitui o pronto. O exemplo abaixo mostra um `vida` declarado à mão.

```json
"estado": {
  "componentes": {
    "vida": {
      "atributos": {"max": 100, "atual": 100, "invencivel": false},
      "limites": {"atual": [0, "max"]},
      "gatilhos": ["morreu"],
      "comandos": {
        "dano": {"parametros": ["valor"],
                 "se": [{"atributo": "invencivel", "op": "==", "valor": false}],
                 "fazer": [{"somar": {"atributo": "atual", "valor": "-$valor"}},
                           {"emitir": "ai"},
                           {"se": [{"atributo": "atual", "op": "<=", "valor": 0}], "gatilho": "morreu"}]},
        "curar": {"parametros": ["valor"], "fazer": [{"somar": {"atributo": "atual", "valor": "$valor"}}]}
      }
    }
  },
  "regras": [
    {"quando": {"evento": "gatilho", "a": {"etiqueta": "tiro"}, "b": {"etiqueta": "inimigo"}},
     "fazer": [{"chamar": {"alvo": "b", "comando": "vida.dano", "args": {"valor": 25}}}, {"destruir": {"alvo": "a"}}]},
    {"quando": {"evento": "componente", "nome": "vida.morreu", "a": {"etiqueta": "inimigo"}},
     "fazer": [{"destruir": {"alvo": "a"}}, {"somar": {"variavel": "pontos", "valor": 10}}]}
  ]
}
```

- No objeto, escreva o nome do componente com só o que muda: `"vida": {"atual": 50}`. O resto vem dos padrões. Atributo é número, booleano ou texto (o tipo não muda).
- **Chamar um comando:** na regra, `{"chamar": {"alvo": "a" | "b" | {"nome": "objeto"}, "comando": "vida.dano", "args": {...}}}`; no script, `e.chamar("eu" | "#etiqueta" | "nome", "vida.dano", #{valor: 10})`. Vale em qualquer cena e de qualquer objeto.
- **Quando vale:** a chamada entra numa fila e roda no começo do próximo passo, na ordem em que chegou. Não devolve valor.
- **Ler:** no script, `e.atributo("vida", "atual")` (do próprio objeto, valor do começo da chamada).
- **Gatilhos:** a ação `gatilho` gera o evento `componente`, que as regras recebem (`a` = o objeto).
- Erros (comando que não existe, parâmetro faltando, tipo errado) nunca derrubam o jogo: a chamada é ignorada e o erro aparece uma vez no console. Erros de definição aparecem na carga, com o caminho exato.
- Limites: 32 componentes, 16 atributos e 16 comandos cada, 256 chamadas por passo.
- Cada arquivo de cena (`cena.json`, `cenas/*.json`) declara os componentes que usa.

### Componente `basico` e equipes

Todo objeto tem o componente embutido `basico` (não precisa ser definido, e não pode ser redefinido): atributo `equipe` (texto, vazio = sem equipe) e o comando `basico.mudar_equipe` (parâmetro `nome`). Escreva `"basico": {"equipe": "monstros"}` no objeto.

Um comando com `"entre_equipes": true` é ignorado quando quem chamou e o alvo têm a **mesma equipe** (não vazia): sem dano entre aliados. Quem chamou é o objeto do script, ou o outro objeto da colisão numa regra. Ler no script: `e.atributo("basico", "equipe")`. A hitbox continua sendo o `Body` do objeto.

**Detectar colisão por equipe:** em regras de `colisao` e `gatilho`, `a` e `b` aceitam `{"etiqueta": "x"}`, `{"equipe": "herois"}`, os dois juntos, ou `{}` (qualquer objeto). `{"equipe": ""}` = quem não tem equipe. Exemplo: `{"quando": {"evento": "colisao", "a": {"equipe": "herois"}, "b": {"equipe": "monstros"}}, "fazer": [...]}`. Chave desconhecida (por exemplo `equip`) é erro na carga.

`estado.ordenar_por_y`: quem está mais embaixo na tela (y maior) é desenhado por cima, para o personagem passar atrás de árvore e parede em visão de cima. Padrão: ligado em cenas `rpg`, desligado nas outras; `true` ou `false` troca. Objetos na mesma altura mantêm a ordem da cena.

## Registro de erros (para o editor)

O jogo não cai por erro de script ou de componente: a parte com erro é ignorada e o erro vai para o console. Com `--erros ARQUIVO`, o player também grava um JSON que o editor usa para o botão com contador:

```json
{"total": 12, "erros": [{"cena": "principal", "origem": "script", "mensagem": "script scripts/jogador.rhai (a_cada_passo, entidade 1): ... (line 3, position 5)", "contagem": 12}]}
```

Mensagens iguais da mesma cena e origem viram um item só com `contagem`. Guarda até 64 itens diferentes; o resto entra só no `total`.

Script: `e.atributo_de("inimigo", "vida", "atual")` lê o atributo de **outro** objeto (pelo nome; o primeiro com esse nome) e dá `()` se não existir. O valor é o do começo do passo; não muda nada.

### O jogo abre mesmo com algo em falta

O que está quebrado sai ou ganha um substituto, e cada caso entra no registro com a origem `jogo` (`remendos.rs`):

- Imagem em falta ou estragada: quadrado rosa. Script: o objeto fica sem script. Letra: a padrão. Som: silêncio.
- Variável usada que não existe: começa em 0 (`false` num `alternar`).
- Regra de um botão ou interface que não existe, ação sobre uma interface que não existe e regra sem ações: ignoradas.
- `ir_para` para uma cena fora de `estado.cenas`: o jogo continua na cena atual. Uma cena extra que não abre fica de fora.

- `Falar` de um diálogo que não existe: o objeto não fala. Cor incompleta volta à padrão e tamanho 0 vira o menor que vale.

Um tipo ou uma chave desconhecida continua a ser erro na carga, com o lugar exato.

## Modo celular no computador

`player --jogo PASTA --celular 900x405` (deitado) ou `--celular 405x900` (em pé) abre o jogo numa janela do formato do
aparelho: controles de toque sempre visíveis, o mouse faz o papel do dedo, o teclado continua valendo e o direcional da
tela (e o joystick da interface que anda) acompanha as teclas. É uma simulação: desempenho, tamanho real dos dedos e
vários toques ao mesmo tempo só se testam no aparelho.

## Texto no mapa, modelos e renderer

- **`Texto`** (componente): `{"texto": "Loja de {dono}", "tamanho": 14, "cor": [255,255,255], "contorno": {"grossura": 2, "cor": [0,0,0]}, "dy": -30}`. Fica centrado no objeto, cresce com o zoom e desenha por cima do mundo e por baixo da interface. `fonte` e `dx` opcionais. Sem `Retangulo` nem `Sprite`, aparece só o texto.
- Mudar por script: `e:escrever("Pontos: " .. n)` (o próprio objeto) ou `e:achar("placa"):escrever(n)`. Se o objeto não tem `Texto`, ganha um; corta em 200 letras.
- `"so": true` no `Texto`: o objeto é só o texto, sem a caixa colorida (mantém o tamanho para o clique e a física).
- `"abreviar": true` (no `Texto` e no elemento `texto` da interface): 1000 aparece como 1K, 1540 como 1.5K; a variável não muda. O texto do mapa acompanha a opacidade do objeto (`Sprite.alfa`).
- **`estado.modelos`**: `{"arvore": [{...raiz}, {...filho com "Pai": {"id": id da raiz}}]}`. Não aparecem no mapa; nascem com `e:clonar("arvore", x, y)`. Até 64 objetos por modelo.
- **`estado.tela.renderer`** (ou `player --renderer NOME`): `auto` (padrão), `opengl`, `opengles2`, `direct3d`, `direct3d11`, `direct3d12` ou `software`. O que não existir no aparelho cai no automático, com aviso no console.

## Mudar com o jogo aberto (`--ao-vivo ARQUIVO`)

O editor regrava a cena em ARQUIVO e o player aplica na hora só o que mudou: campos dos objetos que já existem (posição, cor, tamanho, vida, IA, física, texto), `vars`, `armas`, `gravidade` e `camadas`. O que o jogo mexeu sozinho continua. Objeto novo ou apagado, scripts e interface entram no próximo Play.

Atenção: o componente `Modelo` esconde o objeto do jogo (uso antigo do núcleo). As cópias de um modelo do editor usam `CopiaDe`.

## Traduzir um jogo

`assets/linguas.json` vale para todas as cenas:

```json
{"base": "pt", "textos": {
  "Jogar": {"en": "Play", "es": "Jugar"},
  "Moedas: {moedas}": {"en": "Coins: {moedas}"}}}
```

- A chave é o texto como está no jogo, com as `{variáveis}`. O que não tiver tradução fica como está.
- A língua é a da app da Veyra ou a do aparelho (`--lingua en` para testar). Se o jogo não a tiver, usa o inglês; se nem isso, a original.
- Traduzem-se `texto`, `titulo`, `quem`, `descricao` e o `nome` de itens, quests e armas. O nome dos objetos nunca muda.
- Nos scripts, `falar`, `perguntar`, `escrever` e `mudar_ui(id, "texto", v)` traduzem sozinhos. Para um texto guardado numa variável: `jogo.frase = traduzir("Boa!")`. `lingua()` diz a língua em uso (`"pt"`, `"en"`...).
- Uma tradução que não caiba (um botão de menu tem até 40 letras) é ignorada nessa cena, com um aviso, e o jogo abre na mesma. `--conferir` experimenta todas.

## Rankings, nuvem e quem joga (app da Veyra)

`assets/rankings.json` diz que rankings o jogo tem (até 10) e quem ganha:

```json
{"Recorde": {"ganha": "maior"}, "Fase mais rápida": {"ganha": "menor"}}
```

- `enviar_pontos("Recorde", jogo.pontos)`: só fica o melhor de cada jogador. `mostrar_ranking("Recorde")` abre os 5 primeiros e o lugar de quem joga; o jogo espera até fechar.
- `guardar_na_nuvem("nível", 3)` e `ler_da_nuvem("nível")` (`nil` se não houver): de cada jogador, em qualquer aparelho. Número, sim/não ou texto até 1000 letras; 50 nomes e 16 KB por jogador. `guardar_na_nuvem("nível", nil)` apaga.
- `na_app()`, `tem_internet()`, `nome_do_jogador()`.
- Fora da app (editor, .exe, APK) tudo isto funciona só no aparelho, num arquivo ao lado do save.
- O jogo nunca toca na internet: escreve `saida.json` na pasta `--canal`, e a app manda. Detalhes em `src/rede.rs`. Pontos podem ser falsificados por quem mexer no jogo: o ranking nunca pode dar nada que valha.

## Jogos publicados na app da Veyra

- Um jogo publicado é um `.motor` de até 20 MB (`player --empacotar PASTA jogo.motor`). `player --conferir jogo.motor` diz se abre e o que avisar, em JSON.
- Dentro da app aparecem sempre dois botões pequenos, compartilhar e sair, que o jogo não pode esconder nem clicar. Ficam no canto de cima à direita; se o jogo já tiver lá algo clicável, passam para a esquerda. Para escolher: `"estado": {"app": {"botoes": "esquerda"}}` (ou `"direita"`).
- O botão Voltar do celular abre o painel de sair. O `Esc` do computador também, a não ser que o jogo tenha menu de pausa.
- O painel de sair não pausa o jogo: ele continua por baixo, sem receber toques nem teclas. Quem pausa é o menu do próprio jogo.
- No Windows o jogo aparece dentro da janela da app (`--dentro JANELA`): lá não há tela cheia nem resoluções, e o tamanho pode mudar a qualquer momento.
- O save é separado por jogo publicado, seja qual for o `id_jogo`. Juntas, as imagens podem ocupar até 384 MB abertas e os sons de uma cena até 40 minutos.
