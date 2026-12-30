# PARA IA: como criar um jogo com o motor-runtime

Leia isto ANTES de escrever qualquer coisa. Se algo aqui contradiz o que você "sabe" de outras engines, vale o que está aqui.

## 1. O que é (e o que NÃO é)

- É um **player nativo em Rust + SDL2** (repo `kyanthx-dv/motor-runtime`, crate `examples/player_nativo`). Ele **existe**, roda no Windows (`player.exe`) e no Android (APK).
- Um jogo é uma **pasta** com `cena.json` + `assets/`. O player lê o JSON e roda. **Não há código-fonte do jogo para compilar.**
- **NÃO é** JavaScript, HTML5, canvas, Phaser, Unity, Godot, Flutter, Electron ou navegador.
- **Ignore** os repositórios `motor` (engine JavaScript antiga) e `motor-app`. Não use nada deles, nem APIs, nem formato, nem exemplos.
- Não invente campos. Se não está neste arquivo nem em `docs/GUIA-RAPIDO.md`, **não existe**: diga ao usuário em vez de chutar.
- Comportamento extra = scripts **Lua (Luau)** (`assets/scripts/*.luau`, ver `docs/SCRIPT-API.md`, seção Lua) ou **Rhai** (`assets/scripts/*.rhai`, sintaxe parecida com JavaScript, mas sem `document`, `window` ou `import`). Quase tudo se resolve com **regras em JSON** sem script.

## 2. Onde está o player

Você (IA) normalmente **não consegue baixar nem rodar** o player. Então:
1. Escreva a pasta do jogo.
2. Diga ao usuário para rodar: `player.exe --jogo PASTA --console` (o `--console` mostra erros).
3. O player vem do GitHub: repo `kyanthx-dv/motor-runtime` → aba Actions → última execução verde em `main` → artefato `player-nativo-windows-x64` (Windows) ou `player-nativo-android-arm64-v8a` (Android). Baixar artefato exige login no GitHub.

Se você tiver shell com Rust: em `examples/player_nativo`, `cargo build --features bundled` e rode sem janela:
`SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy ./target/debug/player --jogo PASTA --console --software --auto-sair 2 --captura x.bmp --erros erros.json`
(`--teclas "0.3:Return"`, `--cliques "SEG:X:Y"`, `--hitboxes`, `--pasta-save DIR` também existem). O `--erros` grava um JSON com os erros do jogo.

## 3. Jogo mínimo que funciona

Cópia testada: `examples/player_nativo/jogos/modelo-minimo/` (comece sempre copiando um exemplo, nunca do zero).

```
meu-jogo/
├── cena.json
└── assets/ (sprites/ sons/ fontes/ scripts/, tudo opcional)
```

```json
{
 "formato": 1,
 "estado": {
  "tipo": "rpg",
  "vars": {"pontos": 0},
  "regras": [
   {"quando": {"evento": "gatilho", "a": {"etiqueta": "jogador"}, "b": {"etiqueta": "moeda"}},
    "fazer": [{"somar": {"variavel": "pontos", "valor": 1}}, {"destruir": {"alvo": "b"}}]}
  ],
  "hud": [{"id": "placar", "tipo": "texto", "texto": "Moedas: {pontos}", "x": 16, "y": 10, "cor": [255,255,255], "escala": 3}]
 },
 "entidades": [
  {"id": 1, "nome": "jogador", "Transform": {"x": 120, "y": 225}, "Retangulo": {"w": 24, "h": 24, "cor": [80,200,255]},
   "Body": {"w": 24, "h": 24, "massa": 1}, "Etiquetas": ["jogador"]},
  {"id": 2, "nome": "moeda", "Transform": {"x": 300, "y": 225}, "Retangulo": {"w": 14, "h": 14, "cor": [255,214,64]},
   "Body": {"raio": 7, "massa": 0, "sensor": true}, "Etiquetas": ["moeda"]}
 ]
}
```

Fatos que importam:
- Tela lógica **800 × 450**. Posição = **centro** da entidade. Ordem das entidades = ordem de desenho (primeira fica atrás).
- `estado.tipo`: `"rpg"` (4 direções, sem gravidade) ou `"plataforma"` (gravidade, andar e pular nativos). O movimento nativo vale para a entidade com etiqueta/nome `jogador` **sem** `Script`.
- `Body.massa: 0` = parado/sólido fixo. `sensor: true` só avisa (evento `gatilho`), não empurra. Colisão entre dois sólidos = evento `colisao`.
- Formas sem arquivo: `"Aparencia": {"imagem": "motor/circulo.png", "cor": [r,g,b]}` junto de um `Retangulo` branco. Cor em jogo: `colorir`, `cobrir`, `arco_iris`; interface em jogo: `mudar_ui`. Exemplo: `jogos/exemplo-cores`.
- Lógica que reage e espera: script `.luau` com `quando("botao"|"tocar"|"clicado"|"tecla"|"aviso"..., nome, function(e) ... end)`, `a_cada(s, f)` e `esperar(s)`; variáveis `jogo.x`, `e.vars.x`, `local`. Script sem objeto: `estado.scripts: ["scripts/mapa.luau"]`. Tabela em `docs/SCRIPT-API.md`; exemplo: `jogos/exemplo-lua-eventos`. Comandar o jogo: `falar`, `perguntar`, `e:ir_para`, `e:particulas` (prontas: faisca, explosao, fumaca, poeira, brilho, folhas, confete), `e:camera_seguir`, `e:camera_zoom`, `e:tremer`, `e:animar`, `e:musica`; achar objetos: `e:perto`, `e:sorteado`, `e:todos`, `e:contar`, `e:guardar`/`e:guardado`; criar: `e:criar{...}`, modelos em `estado.modelos` com `e:clonar`, tiles com `e:pintar_celula` (mundo por ruído: `jogos/exemplo-mundo`); texto no mapa: componente `Texto`; exemplo: `jogos/exemplo-lua-jogo`.
- Contorno: `"Contorno": {"grossura": 3, "cor": "#000000"}` no objeto ou `estilo.contorno` na interface. Botão que se segura: `"segurar": 3` + regra `tipo: "segurou"`; recarga: `"espera": 2`.
- Texto com acentos sem arquivo de fonte: `"fonte": "motor/padrao.ttf"`.
- Texto de um objeto do mapa por script: `e:escrever(v)` ou `objeto:escrever(v)`; de um texto da interface: `e:mudar_ui("id", "texto", v)`.
- Objeto que é só texto: `"Texto": {"texto": "Oi", "so": true}`.
- Números curtos: `"abreviar": true` no texto. Ler o desenho: `objeto.opacidade` (0 a 1); ler a interface: `e:ler_ui("id", "campo")`. Eventos por nome: `quando("criado"|"sumiu"|"clicado", "nome", f)`.
- Camadas: `estado.camadas` (paralaxe com formas ou `"forma": "imagem"`, `vento`, `repetir`) e `"Camada": {"nome": "id"}` num objeto para o pôr nela.
- Traduções: `assets/linguas.json` = `{"base": "pt", "textos": {"Jogar": {"en": "Play"}}}`; a chave é o texto como está no jogo.
- Rankings: `assets/rankings.json` = `{"Recorde": {"ganha": "maior"}}`; nos scripts, `enviar_pontos("Recorde", n)` e `mostrar_ranking("Recorde")`. Nuvem por jogador: `guardar_na_nuvem("nível", n)`, `ler_da_nuvem("nível")`.
- Luz: `estado.luz.escuro` (0 a 1) escurece a cena; `Luz` num objeto ilumina (`raio`, `cor`, `tremor`, `abertura` para lanterna); `Brilho` é neon (também `Texto.brilho` e `estilo.brilho`).
- Jogo em pé (celular na vertical): `"tela": {"orientacao": "vertical"}`; a tela passa a ser 450 x 800. Exemplo: `jogos/chuva-de-estrelas`.
- Para o mundo não ser infinito, cerque a tela com 4 paredes (`massa: 0`), como no modelo.
- `Sprite {arquivo: "sprites/x.png"}` desenha PNG (RGB/RGBA 8 bits); sem imagem use `Retangulo`.
- Sons: WAV PCM 16 bits ou OGG Vorbis, até 240 s, registrados em `estado.sons` e tocados pela ação `emitir`.
- Controles padrão: setas/WASD movem, Espaço é a ação, `R` reinicia, `Esc` fecha. No celular: arrastar à esquerda, tocar à direita (ou joystick/botões da UI).

## 4. O que o runtime já tem (use, não reinvente)

Detalhes e JSON de cada item: **`docs/GUIA-RAPIDO.md`** (leia a seção do item antes de usar).

- Física, sensores, `Body.lados` (plataforma só por cima etc.), ordenação por Y, câmera que segue com limites.
- Regras em JSON (`quando`/`se`/`fazer`): `somar`, `definir`, `destruir`, `emitir`, `parar`, `pausar`, `ui`, seletores por `etiqueta`, por `equipe` (componente `basico`) ou `{}`.
- Várias cenas (`cenas/*.json`), menus, tela de loja, salvar/carregar, volume.
- UI: painel, botão (com `icone`), imagem clicável, texto, barra, alternar, slider, joystick (com `vars` escreve mira/direção em variáveis suas), lista; 9-slice; `layout: "coluna"|"linha"`, `conteudo: "auto"`, rolagem.
- Várias interfaces por cena (`estado.interfaces`): loja, mapa, ajuda; ações `abrir_interface`/`fechar_interface`/`trocar_interface` (e nos scripts), efeitos de entrada e saída, `congela`. Troca de cena com `ir_para.transicao.tipo` (fade, seco, cortinas, círculo). Veja GUIA-RAPIDO, "Várias interfaces", e `jogos/exemplo-interfaces`.
- Componentes prontos (ex.: `vida`) e `chamar`; scripts Rhai com `ao_iniciar`, `a_cada_passo(e, dt)` etc.
- `interpolar` (regras e `e.interpolar`): muda aos poucos cor/alfa/giro/escala do desenho, campos de componentes, `estado.*` e variáveis, com curvas e `ao_terminar`; veja GUIA-RAPIDO, "Propriedades e transições".
- `{"esperar": segundos}` no `fazer` de uma regra faz passos em sequência; veja GUIA-RAPIDO, "Passos com espera".
- Pai e filhos: alvos `a.pai`/`a.filhos`/`a.filho:nome` nas regras e `e.pai()`/`e.filho(..)` nos scripts; veja GUIA-RAPIDO, "Pai e filhos".
- Armas prontas (`estado.armas` + `Armas`): espada, pistola, espingarda, munição, knockback; qualquer objeto porta armas (inimigo, torre), mira por joystick/mouse/ângulo/alvo mais próximo, `disparo` botão/mira/soltar/automático, comandos `armas.*`, arma como objeto (`Arma` + `Coletavel`), bala de `modelo`; variáveis `mouse_x`/`mouse_y`/`mouse_apertado` (veja GUIA-RAPIDO, "Armas livres"); `estado.filtro_imagem` (`nitido`/`suave`); câmera lenta e `hit_stop` em regras e scripts; de um objeto só: `Ritmo`, ação `ritmo`, `e:ritmo(valor, segundos)`; desenho da arma que gira com a mira: `na_mao` (`jogos/exemplo-arma-na-mao`); ícone do `.exe`: `assets/icone.png`.
- Cursor: `estado.cursor` (`jogo: escondido`, `liberar: "Tab"`), `cursor_cena`.
- Erros do jogo: `--erros`.

Para um jogo completo de plataforma com menu, loja, fases, UI e salvar, **copie** `jogos/pulo-das-moedas`. Para tiros/inimigos com script: `jogos/defensor-das-estrelas`. Para câmera/moedas: `jogos/recolhe-e-desvia`.

## 5. Ainda NÃO existe (diga "não dá" ao usuário, não improvise)

- Velocidade por objeto (só a global existe); arma visível na mão.
- Variáveis de lista/tabela; gamepad; cursor travado no centro.
- Chamadas síncronas de componente com valor de retorno.
- Editor visual pronto para uso (o editor Flutter ainda está em construção): o jogo se escreve em JSON.

## 6. Como trabalhar com o usuário

- Ele fala português do Brasil, informal, é iniciante. Respostas curtas e organizadas, um plano claro.
- Entregue a **pasta inteira** (cena.json + assets) e diga o comando exato para rodar. Se o jogo der erro, peça a mensagem do `--console`/`--erros` e corrija; não reescreva tudo.
- Valide o JSON (parse) antes de entregar. Cheque que todo `id` é único e que todo `arquivo` citado existe em `assets/`.
- Não peça nem aceite segredos (tokens, senhas) no chat.
