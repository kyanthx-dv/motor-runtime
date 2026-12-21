# Contrato do runtime (Scene, Entity, Serializer) — v1

O motor JS atual (`motor/core/scene.js`, `core/serializer.js`) é o **oráculo**. Este contrato descreve o que ele faz hoje;
o Rust só substitui um módulo depois de passar nestes vetores, nos benchmarks, no CI e em testes reais no Android.

- **Estrutura** do save: `cena-v1.schema.json`. **Regras**: este arquivo + `vetores/*.json`.
- **Comparação**: código de erro + retorno + estado observável. Nunca a mensagem em texto.
- O JSON é o formato de projeto e de compatibilidade. **Não** é usado no loop de cada frame: carrega-se e valida-se uma vez,
  depois vira estruturas Rust tipadas (`serde_json::Value` é só a camada inicial).

## Regras

1. **Entidade** = `id` inteiro + `nome` + componentes abertos (dados puros). Ordem de criação é preservada em tudo.
2. **create(dados)**
   - `dados` precisa ser objeto (`create_dados_invalidos`).
   - `id` ausente ou nulo → usa o próximo. Explícito: inteiro >= 0 (`id_invalido`); repetido → `id_duplicado`.
   - Id explícito >= próximo move o próximo para `id + 1`. Id menor não mexe.
   - **O contador avança antes da validação dos componentes**: um `create` recusado por validação consome um id.
   - `nome` ausente ou "falso" vira `""`. Componentes são copiados (clone profundo).
3. **Validação** (ordem fixa; primeiro erro vence): `Transform` (`x`,`y` números; `escala` em (0,100]) → `transform_invalido`;
   `Velocity` (`vx`,`vy`) → `velocity_invalido`; `Attr` (objeto, ≤50 chaves `^[A-Za-z_][A-Za-z0-9_]*$`, valor número/booleano/texto ≤200)
   → `attr_invalido`; `Etiquetas` (≤20 textos de 1–30) → `etiquetas_invalido`; `Pai` (objeto, `id` inteiro >= 0 e ≠ da própria
   entidade, `girar` booleano, `dx/dy/rot` números) → `pai_invalido`; `Modelo` (objeto ou lista, nunca nulo/primitivo) → `modelo_invalido`.
   Componente "falso" (`null`, `0`, `""`, `false`) em `Transform`/`Velocity` é ignorado, como no JS. Tamanhos de texto contam unidades UTF-16.
4. **destroy(id)** só marca. **flush()** remove as marcadas, mantendo a ordem das restantes; o contador não volta.
   Marcar um pai marca todos os descendentes (via `Pai`), em qualquer profundidade, no momento do `destroy`.
5. **query(componentes…)**: ids, em ordem de criação, das entidades que têm todos os componentes (valor `null` conta como presente).
   Com `jogando = true`, entidades com `Modelo` ficam de fora.
6. **find(nome)** = primeira por ordem de criação (ou nulo); **find_all** = todas.
7. **clonar(origem, ajustes)**: cópia sem `id` e sem `Modelo`, id novo, `ajustes.x/y` substituem `Transform.x/y` (se houver `Transform`).
   Origem inexistente → `origem_inexistente`. A cópia passa pela validação do `create` (e consome id se recusada).
8. **clear()**: zera entidades, marcações, próximo id (= 1), `estado` (= `{}`) e `jogando` (= falso).
9. **Serializer** (`formato: 1`)
   - `paraJSON`: `{ formato, estado, entidades }`, sem `Transform.px/py` e sem `estado.camera.px/py`.
   - `deJSON`: raiz objeto com `entidades` lista (`save_invalido`); `formato` ausente = 1, senão inteiro >= 1 (`formato_invalido`),
     maior que 1 → `formato_futuro`; `estado` ausente ou objeto (`estado_invalido`); cada entidade objeto (`entidade_invalida`)
     e válida como no `create`; `Pai` precisa existir (`pai_inexistente`) e não formar ciclo (`pai_ciclo`).
   - **Transacional**: se algo falha, a cena atual fica intacta. Se der certo: entidades, próximo id e `estado` são trocados,
     marcações de remoção zeradas, `jogando` não muda.
   - Migrações precisam avançar exatamente +1 (ainda não existem).

## Fora do escopo v1 (o Rust ainda aceita sem validar)
Validação dos componentes `Tiles`, `Corpo`, `Body`, `Junta`, `Campo`, `Lista`, `Barra`, `Alternar`, `Controller` (os sistemas `tiles`, `fisica`, `controles` e `animacao` já estão portados e nos vetores; só a validação de entrada fora do uso normal fica de fora); e as validações de `estado`
(scripts, matter, exportar, camadas, scriptsCena, tamanho, imagens, sons, joystick, camera.zoom; `vars` e `listas` já são validados). Os vetores **não** os exercitam.
Também fora: `filhos`, `animar`, `adotar`, `soltar`, `efeitos`.
Portados no lote 1: `Variaveis`, `Listas` e o sistema `hierarquia`. Lote 2: sistemas `animacao`, `camera`, `tiles` e `caminho` (A*). Lote 3: sistema `fisica` (círculo, retângulo, polígono SAT, sensores, camadas, gravidade, subpassos). Lote 4: `Cena::passo` (loop do jogo, mesma ordem do `Engine.passo`: px/py, controles, tempo, tiles, caminho, hierarquia, física, hierarquia, animação, câmera, flush). Lote 5: `controles`. Lote 6: `tempo` (por token). Lote 7: `quadro_posicoes`. Ainda fora: `matter` (adaptador do Matter.js), scripts, efeitos, UI.

## Divergências assumidas (Rust mais estrito que o JS; cobertas por `tests/extras.rs`)
- Id acima de 2^53 − 1 → `id_invalido`. `nome` truthy e não textual → `nome_invalido`. `dados` do `create` em forma de lista → `create_dados_invalidos`.
- Chaves de componente como `constructor`/`toString` (que no JS "existem" via protótipo) e chaves numéricas (que o JS reordena) não são suportadas.

## Comportamentos atuais preservados (auditados; cada um fixado por vetor)
Parecem defeitos, mas o contrato v1 **preserva** o JS. Qualquer correção é uma mudança de contrato: muda o JS e o gerador primeiro.
- `destroy` de id inexistente fica marcado e remove quem nascer com esse id antes do `flush` (`destroy_id_inexistente_marca_futuro`).
- Filho criado depois do `destroy` do pai não entra na cascata e sobra com `Pai` apontando para o vazio; esse save não recarrega (`destroy_filho_criado_depois_fica_orfao`).
- `Pai.id` é qualquer inteiro >= 0, até acima de 2^53; no create passa, no carregar vira `pai_inexistente` (`pai_id_muito_grande`). Já o `id` da entidade é limitado a 2^53 − 1.
- `jogando` só afeta `query` (`find`/`get`/`find_all` ainda veem `Modelo`); `carregar` não muda `jogando`; `clear` zera (`jogando_so_afeta_query`).
- O contador de ids avança mesmo quando a validação recusa, inclusive no `clonar` com ajuste inválido (`clonar_ajuste_invalido_consome_id`).
- `query(["id"])` e `query(["nome"])` casam com tudo (`query_id_e_nome_sempre_presentes`).
- `id: null` e `nome` "falso" (0, false, null, "") valem como ausentes; `Transform`/`Velocity` "falsos" são ignorados (`create_id_nulo_e_nome_falso`, `validacao_componente_falso_ignorado`).

- Ler uma variável ou lista cria `estado.vars`/`estado.listas` vazio, então a leitura aparece no save (`variaveis_ler_cria_o_mapa`).
- `var_somar` sem `n` soma 1; resultado não finito (overflow) vira `variavel_tipo_incompativel`; `definir` só emite `variavel-mudou` se o valor mudou.
- Hierarquia: pai marcado para remoção ainda conduz o filho até o `flush`; filho com `Modelo` não segue o pai enquanto `jogando` (`hierarquia_casos_limite`).

Divergência assumida do lote 1: `Pai` em entidade com `Transform` nulo (o JS lança erro) e `Transform.rot/px/py` não numéricos são ignorados no Rust.

Lote 2 (divergências assumidas, só para entrada fora do uso normal): `Animacao.atual` precisa ser texto; `camera.x/y` precisam ser números; `Tiles` precisa ter `tamanho/colunas/linhas/dados/paleta` bem formados; ponto não numérico em `caminho_achar` (o JS coagiria `null` para 0) vira `null`. A validação de `Animacao` (`quadros` inteiro >= 1, `fps` > 0) está no `create`.
Comportamentos preservados: `Tiles.definir` fora do mapa devolve `false` ANTES de validar o tile; pintar refaz colisores marcando os antigos para remoção (só saem no `flush`); `caminho_ir` mantém a `Velocity` existente e só cria `{0,0}` se faltar; o desempate do heap do A* é idêntico ao JS (mesma rota).

Física: `Body.raio`/`w`/`h`/`pontos` ausentes ou malformados não são suportados (o JS daria NaN ou erro); `estado.gravidade.x/y` ausentes valem 0. Comportamentos preservados: `massa` ausente ou 0 = corpo fixo; `colide: []` não colide com ninguém; elasticidade entre dois corpos = a menor (padrão 0.3), e zero abaixo de 25 px/s; eventos `colisao`/`gatilho` saem uma vez por par a cada chamada (mesmo com subpassos); entidade com `Velocity` sem `Body` só anda (sem gravidade). Posições comparadas com tolerância 1e-9 (hypot/sqrt).

Passo: os vetores `passo_*` comparam com o `Engine` real do JS (sem scripts, tempo, efeitos nem matter). `dt` precisa ser finito e > 0 (`passo_dt_invalido`, nada muda). Os eventos do passo ficam em `eventos_pendentes()`; quem hospeda o loop os entrega. A câmera usa a tela passada ao passo (o JS usa 800x450 sem renderizador).

Grade espacial na física (`Cena::fisica_grade`: `Auto` padrão, `Sempre`, `Nunca`): só poda pares; o resultado é BIT A BIT o da varredura de todos os pares do JS (mesma ordem de pares, margem de segurança e corpos "sujos" que andaram além da margem voltam a ser candidatos de todos). Garantido pelo teste `grade_da_fisica_e_identica_a_varredura_completa` (cenas aleatórias com corpos grandes, sensores, polígonos e camadas). `Auto` só usa a grade com 48 corpos ou mais e vizinhança média abaixo de 5% (reavaliado a cada 20 passos).

## Vetores
Cada arquivo: `{ nome, descricao, passos: [{ op, ...args, espera: { ok | erro, estado } }] }`.
Ops: `create get find find_all query destroy flush clonar clear jogar estado serializar carregar hierarquia var_*` (declarar ler definir somar remover todas tipo existe) `animacao camera tiles tile_em tile_definir tile_mascara caminho_achar caminho_ir caminho_parar caminho pos ler_estado` e `lista_*` (garantir nomes tamanho item todos contem adicionar definir remover limpar).
Passos que emitem eventos trazem `espera.eventos: [[nome, dados]]`; sem a chave, o esperado é nenhum evento.
`estado` (observável) = `{ proximo_id, ids (ordem de criação), remover (crescente), jogando }`. `1` e `1.0` são o mesmo número; números têm tolerância de 1e-9 (seno/cosseno da hierarquia).

Regenerar (a partir do repositório `motor`, que é o oráculo):

    node tests/gerar-vetores.js ../motor-runtime/contracts/vetores
    node tests/gerar-vetores.js --verificar ../motor-runtime/contracts/vetores

Mudou uma regra? Altere o JS e o gerador primeiro, regenere, e só então ajuste o Rust.

## Lote 5: controles

`Cena::entrada` (eixos x,y em [-1,1], definidos por quem hospeda o loop) alimenta `controles`, o primeiro sistema do `passo`: `Controller`+`Velocity` aceleram (`aceleracao` padrão 1500, `velMax` padrão 300; 0/ausente usa o padrão) e a velocidade é limitada sem mudar a direção. No gerador, o op `eixos` injeta o input do `Engine` real. Vetores: `passo_controles`, `passo_jogo_top_down`.

## Lote 6: tempo (`depois` e `tween`)

Rust não guarda funções: `Cena::depois(seg, token)` e `Cena::tween(id, comp, campo, valor, dur, curva, fim_token)` recebem um **token** do hospedeiro. Quando o tempo chega, o passo emite o evento `tempo` com `{ "token": n }`, na ordem do JS (esperas primeiro, depois o `fim` dos tweens) e o hospedeiro executa o que estiver ligado ao token. Posição na ordem do passo: depois de `controles`, antes de `tiles`. No gerador, `depois`/`tween` usam o `ctx` do `Engine` real com callbacks que emitem `tempo { token }`.

Divergência assumida: tween só age em campo numérico de entidade; `Transform.escala` e `Pai.id` são recusados (`tween_campo_invalido`). Tween de objetos que não são entidades continua no JS. Limite de 5000 temporizadores/animações (testado em `extras.rs`). `limpar_tempo()` equivale ao `_limparTempo` do motor (reiniciar, trocar de cena, carregar partida). Vetores: `passo_tempo_depois`, `passo_tempo_tween`.

## Lote 7: saída plana para o desenho

`Cena::quadro_posicoes(&mut Vec<f64>)` escreve `[id, x, y]` por entidade com `Transform` (ordem de criação; durante o jogo `Modelo` fica de fora, como no `query`), reaproveitando a capacidade. O wasm entrega o ponteiro do vetor e a página lê como `Float64Array`, sem texto. Eventos continuam pequenos e vão separados. Só leitura: não altera a cena.

## Lote 8: loop de passo fixo

`Cena::avancar(delta, tela)` é o quadro do hospedeiro: soma `delta` (cortado em `max_delta`, padrão 0,25 s), roda até `max_passos` (padrão 5) passos de `DT = 1/60` e descarta o excedente em `tempo_perdido()`; devolve `{ passos, fracao }` (sobra do acumulador / DT, para interpolar o desenho). Mesma política do `Engine` JS (`acum`, `maxDelta`, `maxPassos`, `tempoPerdido`). `delta` inválido (NaN, infinito, negativo) devolve `passo_dt_invalido`. Testado em `extras.rs`; não entra nos vetores porque o relógio é do hospedeiro.

Cadência por passo (padrão para scripts, igual ao JS): `preparar_quadro(delta)` decide quantos passos cabem e devolve o número; o hospedeiro chama `passo_pendente(tela)` uma vez por passo e roda os scripts (em lote) entre eles; `fracao()` dá a interpolação. `avancar` = `preparar_quadro` + todos os passos de uma vez (opção por quadro, semântica diferente: scripts só depois dos passos). Teste de equivalência entre os dois caminhos em `extras.rs`.

## Lote 9: contrato dos scripts (convidados)

**Comandos.** `Cena::aplicar_comandos(lote)` recebe uma lista JSON (máx. 1000 comandos) e é **atômica**: o lote inteiro é validado contra o estado de antes dele (formato, ids, campo numérico existente e alterável, números finitos, `criar` validado numa cena descartável, ids duplicados, folga dos limites de `depois`/`tween`) e só então aplicado. Qualquer erro recusa tudo, com o código estável do erro e `comando N:` no detalhe. Ops: `definir`, `destruir`, `criar` (devolve os ids criados, na ordem), `depois`, `tween`, `emitir`. Um comando só enxerga o estado de antes do lote (ids criados no lote só valem no lote seguinte). Códigos novos: `lote_invalido`, `comando_invalido`, `comando_desconhecido`. Testes em `extras.rs`.

**Isolamento.** O convidado nunca recebe a memória do núcleo nem ponteiros para o heap Rust: eventos e colunas chegam como cópias e a saída volta como lote de comandos.

**Limite rígido de execução (decisão).** No navegador não existe contador universal de instruções wasm, então o mecanismo escolhido é **Worker com prazo e `terminate()`**, que serve a qualquer convidado (JS ou wasm de qualquer linguagem):
- Cada convidado roda num Worker; o hospedeiro manda o lote de eventos (cópia) e espera a resposta com um prazo (`limiteMs`). O temporizador roda na thread principal, que não fica presa pelo convidado.
- Estourou o prazo (ou o convidado lançou exceção): `terminate()`, descarte total da invocação (os comandos só existem se a resposta chegar inteira), Worker recriado.
- **Estado do script ao ser terminado:** o estado interno do script vive no Worker e é descartável; ao recriar, o script recomeça do zero (`iniciar`). O estado que importa fica no núcleo (variáveis e componentes), que o convidado nunca toca diretamente. Scripts que precisam sobreviver a um reinício guardam o estado no núcleo por comandos.
- **Reincidência:** 3 falhas em 10 s (configurável) desativam o script.
- O prazo é por tempo real, portanto não é determinístico: replays gravam os comandos, não reexecutam o script. Contagem de instruções (fuel) fica reservada para o interpretador/bytecode dentro do núcleo, onde dá para contar de forma nativa e determinística; instrumentar módulos wasm é uma opção futura, não uma premissa.
- Limites de três níveis (script por passo, passo, quadro visual), de memória, de eventos recebidos, de bytes lidos das colunas, de comandos e de tamanho da saída continuam como no desenho; os de tempo ficam no hospedeiro, os de comandos e saída já valem em `aplicar_comandos`.
- O protótipo do Worker com prazo está em `examples/convidado/` (Node `worker_threads`; no navegador é o mesmo desenho com `Worker`) e roda no CI. O custo das mensagens por passo ainda será medido no Redmi.


## Sprite v1 (aprovado)

O componente `Sprite` descreve uma imagem real e é opcional. `arquivo` é obrigatório no descritor v1 e aponta para um caminho relativo dentro de `assets/`. O caminho recusa absoluto, `..`, `\`, `:`, NUL e qualquer forma equivalente de sair da raiz; a resolução é exata e diferencia maiúsculas de minúsculas.

O ponto `Sprite.origem.x/y` é a origem do desenho, normalizado entre 0 e 1, com padrão `(0.5, 0.5)`. `Transform.escala` é uniforme, padrão `1`, não é herdada e não altera `Pai.dx/dy`; rotação continua em `Transform.rot`. `flip_x` e `flip_y` são booleanos opcionais, ambos falsos por padrão.

O primeiro player aceita PNG RGB ou RGBA de 8 bits por canal, até 4096×4096 e até 16 MiB por arquivo. O core lê somente a assinatura e o IHDR para validar dimensões/formato; a decodificação de pixels e a textura pertencem ao player. O player carrega cada asset uma vez, compartilha texturas por caminho exato e não acessa arquivos no laço por quadro.

`Sprite.quadro {w, h}` (opcional, inteiros de 1 a 4096) transforma a imagem numa folha de sprites animada: `w`×`h` é o tamanho de UM quadro em pixels da imagem (sobras na borda são ignoradas) e o tamanho de desenho é o do quadro × `Transform.escala`. O quadro mostrado vem do componente `Animacao` da mesma entidade: coluna = `Animacao.quadro`, linha = `Animacao.linha` (ambos calculados por `Cena::animacao`). Sem `Animacao`, mostra o quadro `(0, 0)`. Valores fora da folha ficam presos no último quadro. Sem `quadro`, a imagem inteira é desenhada, como antes.

A ordem das entidades no array continua sendo a ordem de desenho. `Retangulo` continua funcionando sem `Sprite`; se ambos existirem, o player usa `Sprite`. Um player sem suporte a `Sprite` deve falhar explicitamente, identificando entidade e asset, e não ignorar silenciosamente o componente.

O core preserva componentes abertos legados do motor JS. A validação estrita do descritor e a falha por ausência de asset são obrigatórias no carregador de pacote do player.

`Body.lados` (opcional): `"todos"`, `"nenhum"`, um lado ou lista de `cima`/`baixo`/`esq`/`dir`; só os lados listados bloqueiam o contato (o lado é o do corpo que tem o campo, visto de quem encosta). Ausente ou inválido = todos (comportamento anterior). Não vale para sensores.
