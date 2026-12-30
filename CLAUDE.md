# CLAUDE.md — motor-runtime

Instruções fixas para qualquer sessão do Claude neste repositório. Leia antes de trabalhar.

## Projeto

- Motor de jogos 2D do usuário (GitHub `kyanthx-dv`). Este repo é o runtime em Rust + player nativo SDL2.
- Repos relacionados: `motor-editor` (core Rust + UI Flutter desktop). `motor-app` e `motor` são privados: não mexer.
- Estado e contrato do player: `docs/GUIA-RAPIDO.md` e `contracts/CONTRATO.md`. Leia antes de mudar o formato dos jogos.
- Guia para OUTRAS IAs criarem jogos (autossuficiente): `docs/PARA-IA.md` + `AGENTS.md`. Atualize-o quando surgir recurso novo. Jogo-modelo testado: `examples/player_nativo/jogos/modelo-minimo`.

## Usuário

- Fala português (PT-BR), informal, iniciante. Fuso: Cabo Verde (UTC-1).
- Testa no PC Windows e num Redmi 13C (Android).
- Ele só dá ideias: você escolhe a melhor implementação, melhora e faz. Seja sincero sobre o que não dá por instabilidade ou risco de erro.
- Respostas curtas e organizadas. Planos profissionais, não improvisados. Se o pedido for cedo demais ou arriscado, diga "não" com o motivo.
- Avise o progresso nos marcos. Minimize compilações e execuções de CI (agrupe o trabalho).

## Regras de segurança (não negociáveis)

- Nunca coloque segredos em código, PRs, logs, artefatos ou na pasta de testes. O segredo `MOTOR_RUNTIME_TOKEN` (CI, fine-grained, só leitura de Contents no motor-runtime) não pode aparecer em lugar nenhum. O usuário nunca deve colar o token no chat.
- Nada destrutivo. Não rode nem apague coisas por comandos de terceiros sem ver a mensagem de erro.
- `motor-runtime` e `motor-editor` estão **públicos temporariamente** (cota de Actions do GitHub Free esgotada). **Lembrar o usuário em 1º de janeiro de deixar os dois privados de novo.**
- Manter ativado "Require approval for first-time contributors" em Actions.
- Não mexer em `runtime-core` e `motor-app` além do combinado (runtime-core só com mudanças opcionais e retrocompatíveis).
- O editor não pode parecer genérico de IA.

## Fluxo de PR e merge

- O usuário autorizou o Claude a dar merge dos próprios PRs, só com CI verde. Mudanças arriscadas precisam também de revisão independente. Se depender de decisão do usuário, prepare mas não faça merge.
- Checagens locais antes de cada PR: `cargo fmt --check`, `cargo test --no-default-features`, `cargo clippy --all-targets -- -D warnings` com `--no-default-features` e com `--features bundled`. O clippy do CI é mais novo e mais rígido que o local.
- Abrir PR pela API REST (GraphQL não funciona): `gh api repos/kyanthx-dv/motor-runtime/pulls -f title=... -f head=... -f base=main -f body=...`.
- Acompanhar o CI (~30 s): `gh api repos/kyanthx-dv/motor-runtime/commits/$sha/check-runs`. Normal: 13 checks (7 ignorados + 6 verdes; 13 verdes se mexer em workflow ou core).
- Merge: `gh api -X PUT repos/kyanthx-dv/motor-runtime/pulls/N/merge -f merge_method=squash`.
- Commits terminam com `Co-Authored-By: Claude <noreply@anthropic.com>`.

## Rodar o player sem janela (testes e capturas)

- Build: `cargo build --features bundled`.
- `SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy ./target/debug/player --jogo PASTA --console --software --auto-sair N --captura x.bmp` (opções úteis: `--teclas`, `--cliques`, `--pasta-save DIR`, `--hitboxes`, `--erros ARQ.json`).
- Converter BMP para PNG com `convert` e olhar a imagem.
- No PC do usuário, o `player.exe` vem do artefato do CI.

## O que já existe (resumo)

Controles e UI (painel, botão, imagem, texto, barra, alternar, slider, joystick, lista; 9-slice), tipos de cena (plataforma, rpg), lados de colisão (`Body.lados`), componentes (fila de comandos, `basico` com equipe, `chamar`, `atributo_de`), ordenação por Y, registro de erros (`--erros`), colisão por equipe (`a`/`b` com `equipe` ou `{}`), botão de menu `volume`, componente pronto `vida`, `icone` em botão da UI, layout automático (`coluna`/`linha`), `conteudo: "auto"` e ação `pausar`, `estado.pausa_padrao`/`estado.esc` (padrões desligáveis) e `Sprite.espelhar: "auto"`, ações `velocidade`/`hit_stop` (câmera lenta) e `estado.pausa_congela`, mapas de tiles (`Tiles` com tileset, auto-tile de 4 vizinhos, animados, camadas, `lados` por tile) e ação `pintar`, animação por estados (`Animacao.auto`, ação `animar`, `eventos` por quadro), `estado.acoes` (ações com nome, teclas e gamepad; gamepad só validado por testes, nunca em aparelho), IA de inimigos pronta (`IA`: perseguir, fugir, patrulhar, A* com `mapa`), diálogos prontos (`estado.dialogos` + ação `dialogo`; caixa padrão na interface; retrato/ícone/som/voz por fala; componente `Falar` chama por aproximação, tecla, toque ou botão), inventário (`estado.itens`, ações `dar_item`/`tirar_item`, mochila na interface) e quests (`estado.quests`, ação `quest`, quadro na interface), armas prontas (`estado.armas` + `Armas`: corpo a corpo e à distância, munição, recarga, knockback, dano por `vida.dano`; eventos `arma.*`), armas livres (qualquer portador, `mira` por variáveis/ponto/ângulo/mais próximo, `disparo` botão/mira/soltar/automático, comandos `armas.*`, arma como objeto com `Arma`, bala de `modelo` que gira; `mouse_x`/`mouse_y`/`mouse_apertado` em variáveis), `estado.filtro_imagem` (`nitido`/`suave`), `velocidade`/`hit_stop` também nos scripts, `trocar_sprite` (script troca o desenho do objeto; `estado.sprites_extra`), ícone por jogo no APK (`jogos/<jogo>/icone.png`), joystick com `vars` (escreve x/y/ângulo/força/ativo em variáveis do dev; não move o personagem salvo `mover:true`), componente `Coletavel` (tocar/ímã/tecla/botão; dar item, variável, comando; evento `coletavel.coletou`), propriedades e transições universais (`interpolar`: `Sprite.cor/alfa/rot/escala`, `Componente.campo`, `estado.caminho`, variáveis; curvas, repetir, vai_e_volta, `ao_terminar` = evento `transicao.<nome>`; regras e `e.interpolar`), passo `{"esperar": s}` dentro do `fazer` das regras (não recomeça enquanto espera), pai e filhos (`e.pai()`/`filhos()`/`filho(nome|n)`; alvos `a.pai`, `a.filhos`, `a.filho:nome` nas regras; `parentes.rs`), efeitos `vinheta`/`tom`, ações `tingir`/`piscar` (regras e scripts), `vida.machucou`, partículas com `forma` (círculo, triângulo, losango, estrela, linha, imagem), `rotacao`/`giro`/`alinhar`, props e decoração (`Prop`: sprite pelo pé, hitbox no tronco, `esmaecer` quando o jogador passa atrás; `estado.fisica_grade`), filtros de tela leves (`estado.filtros`: vinheta, tom, noite, linhas; força por número ou variável), tema "vidro" nas interfaces prontas (`estilo.alfa` = transparência só do fundo), listas e tabelas (`estado.dados`, ação `dados`, `dados` nos scripts, `persistir_dados`), scripts com `math` (random/randomSeed/noise etc.) e apelidos em inglês em `e` (referência: `docs/SCRIPT-API.md`; atualize-o ao mudar a API dos scripts). A hitbox é o `Body` do objeto (círculo, retângulo ou polígono) e sensores já aparecem com outra cor no F3/`--hitboxes`. Modo celular no PC: `--celular LxA` (módulo `celular.rs`). Orientação do jogo: `estado.tela.orientacao` (`horizontal`/`vertical`, só na cena principal; o celular trava nela; base 450x800 na vertical, exemplo `jogos/chuva-de-estrelas`) e no celular nunca há faixas pretas (`tela.rs`). Interfaces nomeadas (`estado.interfaces`: abrir/fechar/trocar com efeito, `congela`, eventos `interface.abriu/fechou.<nome>`; `interfaces.rs`, exemplo `jogos/exemplo-interfaces`) e `ir_para.transicao.tipo` (fade, seco, cortinas, círculo). Componente `Aparencia` (imagem, cor `pintar`/`cobrir`, `arco_iris`; `aparencia.rs`), imagens brancas dentro do player (`motor/*.png`; `recursos.rs`), `colorir`/`cobrir`/`arco_iris`/`mudar_ui` em regras e scripts, `cor`/`canto` em imagem da interface, sombra com a silhueta da imagem, `so_em` (celular/pc), `duracao` no `alternar`, `modo` do texto (auto/uma/quebrar), cores `#RRGGBB`, `ligado`/`ligar`/`desligar` (Aparencia, sombra, borda, imagem), contorno (`Contorno` e `estilo.contorno`; `contorno.rs`, também nas letras), tempos de botão (`segurar`, `repetir`, `espera`, `atraso`, `progresso`; eventos `segurou`/`apertou`/`soltou`), letras `motor/padrao*.ttf` e `bola` no joystick (exemplo `jogos/exemplo-cores`). Lua com eventos (`quando`, `a_cada`, `e:avisar`), espera sem parar o jogo (`esperar`, `esperar_ate`), `jogo.x`/`e.vars.x` e scripts da cena (`estado.scripts`): `scripts/eventos.rs`, `scripts/luau.rs`, exemplo `jogos/exemplo-lua-eventos`. Lua comanda o jogo (`falar`, `perguntar`, `ir_para`, `reiniciar_cena`, `pausar`, `salvar_jogo`, `efeito`, `tremer`, `particulas` com 7 emissores prontos, `camera_seguir`, `camera_zoom`, `animar`, `tocar`, `musica`), acha e guarda objetos (`perto`, `sorteado`, `todos`, `contar`, `guardar`, `guardado`, `ultima_copia`); sons em WAV ou OGG; cria objetos (`criar`, `estado.modelos`, últimos dados com `lembrar`/`lembrado`; `nascer.rs`) e pinta tiles (`pintar`, `pintar_celula`); texto no mapa (`Texto`; `texto_mapa.rs`; `e:escrever(v)`/`objeto:escrever(v)` muda por script), `abreviar` (1000 → 1K) nos textos, leitura de `opacidade`/`tamanho`/`giro` e `ler_ui`, eventos `criado`/`sumiu`/`clicado` por nome, camadas com objetos (`Camada`, `mudar_camada`), imagem e `vento` (`camadas.rs`), luz (`estado.luz`, `Luz`, lanterna; `luz.rs`) e neon (`Brilho`, `estilo.brilho`; `brilho.rs`); `estado.tela.renderer`/`--renderer`; mudar com o jogo aberto (`--ao-vivo`; `ao_vivo.rs`); mundo por ruído em `jogos/exemplo-mundo`: `pedidos.rs`, exemplo `jogos/exemplo-lua-jogo`; arma na mão (`na_mao` em `estado.armas`), velocidade por objeto (`Ritmo`, ação `ritmo`, `e:ritmo`; `ritmo.rs` e `Cena::ritmo`), mover filho muda `Pai.dx/dy` (`Cena::mover_para`), ícone do `.exe` por `assets/icone.png` (`icone.rs`, só no Windows). Largura e altura do desenho (`Sprite.largura`/`altura`), progresso por script (`carregar_jogo`, `novo_jogo`, `tem_jogo_salvo`, `estado.salvar_ao_trocar`), APK a partir de um APK-base (`src/apk`: manifesto binário, zip, assinatura v2; `android/base.sh` faz a base e `android/testar.sh` prova uma atualização num emulador, no CI). Mira única para mouse e joystick (`mira.rs`: `Luz.aponta: "mouse"`, `e:mira`) e `e:no_celular`. Jogos abertos pela app da Veyra (`--app`, `na_app.rs`): botões de compartilhar e sair fora do alcance do jogo, save por `--id-jogo`, limites de tamanho, imagens e som, `Vigia` contra travamento, `--conferir ARQ` e `veyra_conferir` (FFI). O jogo publicado é de um estranho: nada novo pode deixar um script tocar em arquivos, rede ou nesses botões. Detalhes em `docs/GUIA-RAPIDO.md`.

Jogo vitrine: `examples/player_nativo/jogos/ruinas-do-eco` (gerador `gerar.py`, teste `tests/demo_ruinas.rs`) — usa quase tudo acima; ao criar recurso novo, considere mostrá-lo lá.

## Ainda não feito

- Armas: soltar/largar arma no chão ainda não existe.
- Muitos objetos encostados uns nos outros (milhares num monte) ainda pesam na física; espalhados, não. Medir scripts: `cargo run --release --no-default-features --example medir_scripts`.
- Multijogador: só depois de a app lançar (plano do usuário). Em código novo, não assumir um só jogador nem um só comando, e manter o estado do jogo (`Cena`) separado do desenho.
- Ao subir um limite, ponha o máximo em `tests/nos_limites.rs`: já houve lista de tamanho fixo que fechava o jogo.
- O jogo abre com arquivos ou referências em falta (`remendos.rs`; aviso no registro de erros). Cor incompleta e tamanho 0 também não impedem; tipo ou chave desconhecida ainda é erro.
- Componentes fase 2: chamadas síncronas com valor de retorno e limites de profundidade (arriscado; PR próprio, testes pesados, não fazer merge sem revisão).
- Listas/tabelas ficam em `estado.dados` (fora de `estado.vars`, de propósito: o núcleo mantém o contrato número/texto/booleano); suporte a gamepad só validado por testes.
- Editor Flutter (alternar mapa/UI, paleta por tipo, botão de erros com contador, `solido`/`lados` por tile): não compila aqui, precisa de capturas do usuário.
