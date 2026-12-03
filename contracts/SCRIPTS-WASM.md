# Scripts WASM no nativo — hospedeiro, prazo e primeiro script (rascunho)

> **Estado (3 de dezembro de 2026): investigação exploratória, pausada.** A decisão de arquitetura mudou: o runtime do jogo é
> Rust nativo integrado ao Flutter por FFI, sem WebView. Este documento (WASM, wasmi, fuel, lote de comandos) **não é requisito**
> e não orienta a arquitetura; fica registrado como medição. A execução de scripts do jogo é uma decisão separada (comandos
> compilados, JavaScript nativo embutido ou outra solução; não assumir WASM). Nada abaixo é apagado.

Status: **candidato, não decidido.** O hospedeiro vive em `crates/runtime-scripts` (P2, mesclado); `spikes/wasmi` está congelado. O wasmi (1.1.0, fixado em `spikes/wasmi/Cargo.lock`) passou nas verificações do spike
na CI x86 e no Redmi 13C (ver `ABI-NATIVA.md`). Nenhum script está integrado ao runtime. Nenhum 60 Hz é garantido.

## 1. Funções do hospedeiro que um script pode chamar (v0)

Regra para uma função entrar na lista: trabalho **limitado por construção** (sem E/S, sem espera, sem laço sem teto,
sem alocação proporcional ao que o convidado manda), argumentos validados, resultado copiado (nunca ponteiro do núcleo),
e nenhuma escrita direta na cena (só comandos atômicos). O fuel não mede o tempo de uma chamada ao hospedeiro, então a
barreira é esta regra mais o teto de chamadas e o custo fixo de fuel por chamada.

| Função | O que faz | Limites |
|---|---|---|
| `cmd(op, id, valor)` | empilha um comando (v0: só `op=1`, definir `Velocity.vx`; no spike) | 1 chamada; no máx. 1000 comandos por execução (o 1001º é erro e descarta tudo); conta como chamada; custa 50 de fuel; O(1); o lote só chega ao núcleo se a execução terminar bem, e o núcleo o valida inteiro antes de aplicar (atômico) |
| `ler_numero(id, campo) -> f64` (implementada em `runtime-scripts`; substituiu o `ler(x)` do spike) | lê um número de um **instantâneo imutável** tirado no início do passo | O(1); `campo` de uma lista fechada de índices; `id` inexistente devolve NaN (não é erro); `campo` fora da lista é erro (a execução falha e é descartada); conta como chamada; custa 50 de fuel |

Tetos por execução (valem para todas as funções somadas): **2000 chamadas** ao hospedeiro (a 2001ª é erro), **1000
comandos**, fuel total do orçamento, **16 páginas (1 MiB)** de memória linear, 1 instância, 1 memória, 1 tabela.

**Não permitidas:** relógio, aleatório não semeado, rede, arquivos, criação de threads, qualquer função que bloqueie, e
qualquer função cujo tempo de trabalho dependa de dados que o convidado controla sem teto. Para entrar na lista, uma nova
função precisa de: trabalho máximo documentado, teto próprio, custo de fuel proporcional ao trabalho e um teste de
"chamada em laço" como o `chamadas_laco` do spike.

Medido no Redmi (spike): 20 comandos (convidado + JSON + `aplicar_comandos` no núcleo) levam 89,5 µs no p50. O tempo de
**uma** chamada ao hospedeiro isolada não foi medido; as funções v0 são O(1).

## 2. Como o prazo é aplicado e que garantia dá

No spike (`chamar_prazo`): o hospedeiro lê o relógio (`Instant`) antes de chamar o convidado e de novo **depois** que
ele retorna. Se passou do prazo, os comandos da execução são descartados e conta como falha.

| Garante | Não garante |
|---|---|
| uma execução tardia **nunca altera o núcleo** (é descartada por inteiro) | um limite de latência: a execução já gastou o tempo, até o fim do orçamento de fuel |
| a decisão fica registrada como falha (conta para a política de 3 falhas em 10 s) | determinismo: o mesmo script pode ser aplicado num aparelho rápido e descartado num lento |

- O **limite superior real de latência** vem do fuel: tempo máximo ≈ orçamento ÷ taxa medida. No Redmi, 100 000 de fuel
  levaram 0,70 ms (p50 698 µs, máx 733 µs) a ~143 milhões de fuel/s; 1 000 000 levaram ~7,0 ms. Mais o tempo das
  chamadas ao hospedeiro, que o fuel não vê (por isso o teto de chamadas).
- O prazo de **1 ms do teste foi só para forçar o caminho** (a soma de 5 milhões leva ~140 ms no aparelho). Não é um
  valor de produção. Em produção o prazo deve ser **maior que o tempo previsto do orçamento** (por exemplo, o dobro),
  senão descarta por jitter e não por abuso. Para 100 000 de fuel, um prazo ≥ 1,5 ms.
- **Determinismo e replays:** fuel, tetos e pontos de interrupção são determinísticos (iguais em x86 e Android nos
  testes). O prazo não é. Um replay deve gravar os lotes de comandos efetivamente aplicados (ou a decisão aplicar/descartar
  de cada execução) e **não** recalcular o prazo pelo relógio.
- **Não implementado (opção a testar):** interromper por tempo real executando em fatias com `call_resumable`, checando o
  relógio entre as fatias (resolução = tamanho da fatia, por exemplo 10 000 de fuel ≈ 70 µs). Só adotar depois de medir.

## 3. Plano pequeno: primeiro script de teste (sem ampliar o escopo)

Objetivo: um convidado WASM de poucas linhas que, a cada passo, reage a eventos de colisão da cena de 200 corpos zerando
a velocidade horizontal de um corpo, integrado ao laço nativo, com resultado reprodutível.

1. **P1 (este PR):** lockfile do spike (`--locked` na CI) e este contrato.
2. **P2:** mover o hospedeiro do spike para `crates/runtime-scripts` (workspace; lockfile gerado e travado pela CI).
   Só as funções v0 acima. Os testes do spike (laço infinito, memória, chamadas, comandos, determinismo, prazo) passam a
   rodar contra o crate, na CI x86 e compilados para Android.
3. **P3:** o harness `medir` ganha `--script`: por passo, avançar, copiar até 256 eventos para a memória do convidado,
   chamar `por_passo`, aplicar o lote de forma atômica.
4. **P4 (Redmi):** quadro completo (5 passos, um script por passo) com condições registradas, p50/p95/p99/máximo e
   aquecimento; script normal e script hostil (laço infinito) na mesma cena; comparação com `medir` sem script. Resultado
   do aparelho separado do da CI.

Critérios de aceite: (1) fuel e comandos idênticos em x86 e Android; (2) o script hostil é descartado sem alterar o
estado e sem estender o quadro além do orçamento; (3) o custo extra por quadro é medido e reportado; (4) nenhuma
afirmação de 60 Hz. Saída: manter o wasmi como candidato só se o custo por script for aceitável; senão reavaliar.

Fora de escopo: JS ou outras linguagens, interpretador no núcleo, UI/efeitos/matter, vários scripts por entidade, editor,
Flutter/Dart, scripts em disco, recarga a quente, qualquer integração com o motor-app.

## 4. Achado do P2: compilação antecipada é necessária para o fuel ser determinístico

Com a compilação preguiçosa (padrão do wasmi), o fuel da **primeira** chamada de uma função inclui o custo de traduzi-la.
O mesmo script gastou 106004 de fuel na primeira instância de um motor e 106102 nas seguintes, ou seja, o consumo dependia do
histórico do motor. O hospedeiro agora usa `CompilationMode::Eager`, e há um teste (`fuel_independe_do_historico_do_motor`).
Consequência: os valores de fuel medidos no spike (1367, 3999, 106088) são do modo preguiçoso e **não** são comparáveis com
os do crate (CI x86 com compilação antecipada: 20 comandos = 1122; interrupção em 71 comandos com 3984; chamadas em laço
= 106004). A comparação x86 contra Android desses valores novos ainda **não foi feita** (precisa do P3/P4).
Também: fuel esgotado dentro de uma chamada ao hospedeiro (pagando o custo da chamada) conta como `SemFuel`.

## 5. P3: `medir --script` — resultado da CI x86_64 (referência; o Android fica para o P4)

**Plataforma:** runner de CI GitHub, `x86_64-linux`, 2 núcleos, compartilhado. **Não é resultado do aparelho** e não deve ser
comparado com os números antigos do spike (compilação preguiçosa). Hospedeiro com compilação antecipada, sem camada FFI
(núcleo direto + hospedeiro). Cena de 200 corpos, 5 passos por quadro, 100 amostras (60 quadros de aquecimento descartados),
sem ritmo, orçamento de 100000 de fuel por passo. Script: `crates/runtime-scripts/scripts/zerar_vx.wat` (zera `vx` do corpo
que colidiu, ignorando corpos sem velocidade; usa `ler_numero` e `cmd`).

| Quadro de 5 passos (ms) | p50 | p95 | p99 | máx |
|---|---|---|---|---|
| SEM script | 1,267 | 1,564 | 1,688 | 1,688 |
| COM script | 2,387 | 2,506 | 3,173 | 3,173 |
| parte do script (instantâneo + eventos + chamar + aplicar) | 1,016 | 1,078 | 1,364 | 1,364 |

Fuel por chamada: mín 26763, p50 26919, p95 27179, máx 27283; eventos entregues por passo 256,0 (o teto: a cena densa gera mais
colisões que isso a cada passo, e os excedentes são ignorados sem erro); comandos por passo 228,3.
Nos testes (cena de 2 bolas, 120 passos): fuel por chamada de 11 a 233, 204 eventos; execuções repetidas deram fuel e estado final
**iguais**. As cenas COM e SEM script divergem (o script zera velocidades), então a diferença de tempo mistura o custo do script
com a mudança de dinâmica.

Lições do P3: (1) o núcleo envia colisões também para corpos sem `Velocity` (paredes); um script que comandasse `Velocity.vx`
neles teria o lote inteiro recusado pelo núcleo, por isso o primeiro script consulta `ler_numero` antes; (2) a CI escondia a falha
do harness por causa do `| tail` sem `pipefail`; os passos do harness agora usam `shell: bash` (com `pipefail`).

Para o P4, no Redmi (Termux), com tela ligada e `termux-wake-lock`:
`./medir --script --condicoes "tela ligada, bateria __%, carregando sim/nao, economia desligada" | tee script1.txt` e a mesma linha
com `--ritmo`. Wasmi continua **candidato**; nenhuma garantia de 60 Hz.

## 6. P4: `medir --script` no Redmi 13C — resultado do aparelho (2 de dezembro de 2026, 09:08) — provisório

**Plataforma:** Redmi 13C, `aarch64-android`, 8 núcleos, Termux, executável do PR #30 (hospedeiro wasmi com compilação
antecipada, sem camada FFI). **Condições:** tela ligada, `termux-wake-lock`, bateria 96 %, sem carregar, economia desligada;
temperatura não medida. Uma rodada sem ritmo e uma a 60 Hz, 600 amostras cada (60 quadros de aquecimento descartados e
reportados). Mesma cena de 200 corpos, 5 passos por quadro, script `zerar_vx`, orçamento de 100000 de fuel por passo.
**Não comparado com os números do spike antigo.** Os números da CI x86 estão na seção 5 (outra máquina).

| Quadro de 5 passos (ms) | p50 | p95 | p99 | máx | aquecimento (máx) | quadros >16,7 / >20 / >33 ms |
|---|---|---|---|---|---|---|
| SEM script, sem ritmo | 10,77 | 14,16 | 15,99 | 20,10 | 10,5 | 4 / 1 / 0 |
| COM script, sem ritmo | 18,99 | 20,90 | 22,04 | 23,71 | 23,6 | **600** / 72 / 0 |
| SEM script, 60 Hz | 10,41 | 11,88 | 12,55 | 13,12 | 11,1 | 0 / 0 / 0 |
| COM script, 60 Hz | 19,03 | 20,71 | 22,72 | 25,73 | 29,2 | **600** / 68 / 0 |

Parte do script por quadro (instantâneo + eventos + chamar + aplicar): p50 7,83 / 7,72 ms, p95 8,47 / 8,65, p99 9,15 / 9,53,
máx 11,83 / 10,70 (sem ritmo / 60 Hz), ou seja, cerca de 1,5 ms por passo. Fuel por chamada: mín 26347, p50 26503, p95 27075,
máx 27283 (na CI x86 foi de 26763 a 27283); eventos entregues por passo 256,0 (no teto); comandos por passo cerca de 221.
O "atraso para acordar" do caso COM script a 60 Hz (p50 895 ms) **não é jitter do sistema**: com quadros mais longos que 16,7 ms o
laço fica cada vez mais atrasado em relação à agenda absoluta; o número só indica o acúmulo.

Leitura (provisória):

- **Neste cenário o script não cabe no quadro de 5 passos:** 600 de 600 quadros passaram de 16,7 ms (p50 19,0 ms). O mesmo
  quadro sem script ficou em 10,4 a 10,8 ms (p50) e, a 60 Hz, sem nenhum quadro acima do limite.
- **O cenário é um caso extremo, não típico:** 256 eventos por passo (o teto, a cada passo), cerca de 221 comandos por passo, 256
  chamadas a `ler_numero` por passo e uma cópia do instantâneo de 204 entidades por passo, em 5 passos por quadro (o teto de
  recuperação). No regime estável de 1 passo por quadro o mesmo script custaria cerca de 1,5 ms por passo (não medido assim).
- **O Redmi ficou cerca de 8 vezes mais lento que a CI** nesta carga (quadro COM script: 19,0 contra 2,39 ms; SEM script: 10,8
  contra 1,27 ms). Uma estimativa anterior de 12 a 14 ms por escalonamento estava otimista; vale o número medido.
- **Onde está o custo não foi medido por fase.** Pelo fuel (cerca de 27 mil por chamada a ~143 milhões de fuel/s), o convidado em
  si gasta cerca de 0,2 ms por passo; a maior parte dos ~1,5 ms por passo parece ser do lado do hospedeiro (instantâneo,
  entrega de eventos, lote de comandos em JSON e aplicação no núcleo). Isto é uma **hipótese**, não uma medida.

Próximo passo possível (decisão do Manus): medir por fase (instantâneo, eventos, chamar, aplicar), medir com carga típica (menos
eventos e comandos, 1 passo por quadro) e reduzir o custo do hospedeiro (lote binário de comandos, instantâneo incremental).
Wasmi continua **candidato**; **nenhuma garantia de 60 Hz**, e neste cenário extremo o quadro estoura.

## 7. P4b: `medir --tudo` no Redmi 13C — por fase, carga típica x stress (2 de dezembro de 2026, ~22:00) — provisório

Aparelho: Redmi 13C (aarch64-android, 8 núcleos), tela ligada, wake-lock, 600 amostras de quadro (+60 de aquecimento), **uma única
rodada**. **Condições reais: bateria 21%, carregando SIM** (o texto impresso pelo harness dizia "bateria n/d, carregando nao":
a bateria não foi lida e o "nao" estava fixo no script de execução; vale o que está aqui). Carregar com bateria baixa pode
alterar frequência e temperatura. Resultado do aparelho; não comparar diretamente com a CI x86 nem com os números do P4.
Com 1 passo por quadro a rodada é a 60 Hz (dorme entre quadros); com 5 passos é sem ritmo. Scripts/cenas descritos em
`medir --tudo` (típica: 40 corpos + até 32 leituras e 4 comandos por passo; densa: 200 corpos; stress: `zerar_vx`).

**Quadro (ms), p50 / p95 / p99 / máx; quadros acima de 16,7 ms**

| Cenário | passos | SEM script | COM script |
|---|---|---|---|
| típica 40 corpos + script típico | 1 (60 Hz) | 1,62 / 1,90 / 1,99 / 2,15; 0 de 600 | 2,11 / 2,37 / 2,49 / 2,96; 0 de 600 |
| densa 200 corpos + script típico | 1 (60 Hz) | 7,55 / 8,27 / 8,70 / 9,21; 0 | 7,62 / 8,36 / 9,08 / 9,79; 0 |
| densa 200 corpos + script STRESS | 1 (60 Hz) | (mesma linha acima) | 8,14 / 8,63 / 8,90 / 10,21; 0 |
| típica 40 corpos + script típico | 5 | 1,37 / 1,49 / 1,53 / 1,63; 0 | 1,74 / 1,93 / 2,04 / 2,60; 0 |
| densa 200 corpos + script típico | 5 | 9,54 / 11,05 / 11,63 / 12,59; 0 | 10,63 / 11,96 / 13,42 / 14,20; 0 |
| densa 200 corpos + script STRESS | 5 | (mesma linha acima) | 20,76 / 22,92 / 24,47 / 31,13; **600 de 600** |

**Por fase, p50 (µs por passo) — COM script**

| Fase | típica, 1 passo | densa+típico, 1 passo | densa+STRESS, 1 passo | densa+STRESS, 5 passos |
|---|---|---|---|---|
| física | 1569 | 6634 | 4158 | 2157 |
| instantâneo (cópia) | 81 | 154 | 118 | 59 |
| entregar eventos (cópia) | 48 | 232 | 156 | 78 |
| convidado Wasm (puro) | 87 | 56 | 251 | 122 |
| hospedeiro (cmd + ler_numero) | 26 | 15 | 153 | 76 |
| JSON do lote | 128 | 77 | 1496 | 735 |
| aplicar (atômico) | 47 | 29 | 980 | 483 |

**Tamanhos por passo (p50)**: típica: 28 eventos entregues, 36 chamadas ao hospedeiro, 4 comandos, 263 bytes de JSON, 44
entidades no instantâneo, fuel 1971. Densa+típico: 236 eventos (teto 256), 36 chamadas, 4 comandos, 262 bytes, 204 entidades.
STRESS: 256 eventos, 475 a 484 chamadas, 219 a 229 comandos, 14,5 a 15,2 KB de JSON, fuel 26,5 a 27 mil.

**Leitura (provisória)**
- **Carga típica cabe com folga:** com 1 passo por quadro o script típico soma cerca de 0,5 ms por passo (1,62 para 2,11 ms na
  cena de 40 corpos; ~0,1 ms na cena densa, onde a física domina). Nenhum quadro acima de 16,7 ms em nenhum cenário típico.
- **O stress só estoura com 5 passos por quadro:** 20,8 ms, 600 de 600 acima de 16,7. Com 1 passo por quadro o mesmo script
  fica em 8,1 ms.
- **A hipótese do P4 se confirma neste cenário:** no stress, JSON do lote (735 µs) + aplicação (483 µs) são cerca de 2/3 do
  custo do script por passo; o convidado Wasm puro (122 µs) e as funções do hospedeiro (76 µs) somam cerca de 1/6. O custo está
  no formato do lote (JSON) e na validação/aplicação, não na execução do Wasm. Candidatos a reduzir (não implementados): lote
  binário de comandos, instantâneo incremental.
- **Achado a investigar:** a 60 Hz (com sono entre quadros) cada fase foi **4 a 7 vezes mais lenta** que sem ritmo (física
  densa: 7059 contra 1772 µs; instantâneo 81 contra 12 µs; todas as fases na mesma proporção). Isso aponta para frequência/estado
  de energia da CPU, não para o código, mas é **hipótese não testada** (a bateria carregando em 21% pode influir). Consequência:
  os números sem ritmo são otimistas para o uso real; as proporções entre fases são mais confiáveis que os valores absolutos.
- As cenas de 1 e de 5 passos por quadro simulam durações diferentes (600 contra 3000 passos), então não são comparáveis
  entre si em número de colisões.
- Ressalvas: uma rodada, sem repetição; cena e scripts sintéticos; os cronômetros por chamada inflam um pouco a fase
  "hospedeiro". Wasmi continua **candidato**; **nenhuma garantia de 60 Hz**.

### 7.1. Repetição da rodada (2 de dezembro de 2026, ~22:20): bateria 26%, carregando SIM

Mesmo aparelho, mesmo binário, mesmas condições de energia (ainda carregando; só a bateria subiu de 21% para 26%). Os números
**reproduzem a primeira rodada** (diferença de poucos por cento nos p50):

| Medida (p50) | Rodada 1 | Rodada 2 |
|---|---|---|
| típica 1 passo, quadro SEM / COM script (ms) | 1,62 / 2,11 | 1,59 / 2,08 |
| densa + script típico, 1 passo, COM (ms) | 7,62 | 7,62 |
| densa + STRESS, 1 passo, COM (ms) | 8,14 | 8,12 |
| densa + STRESS, 5 passos, COM (ms); quadros >16,7 ms | 20,76; 600 de 600 | 21,33; 600 de 600 |
| STRESS, 5 passos: JSON do lote / aplicar (µs por passo) | 735 / 483 | 765 / 491 |
| típica, 1 passo: física a 60 Hz contra sem ritmo (µs) | 1536 contra 237 | 1523 contra 243 |

- Nenhum quadro acima de 16,7 ms em nenhum cenário típico nas duas rodadas. Único valor isolado fora da curva: típica COM 1 passo,
  máx 5,07 ms (um passo com física 4,7 ms e JSON 1,0 ms); na rodada 1 o máximo foi 2,96 ms. Pico esporádico, causa desconhecida.
- A lentidão a 60 Hz (4 a 7 vezes por fase) **se repetiu**, mesmo com carga de bateria diferente. Continua sendo hipótese
  (frequência/estado de energia da CPU); ainda **não foi separada do efeito de carregar**, pois as duas rodadas foram carregando.
- Duas rodadas, mesmas condições: reprodutível, mas não cobre bateria cheia, aparelho frio/quente nem sem carregar.
  Wasmi continua **candidato**; **nenhuma garantia de 60 Hz**.


## 8. P4c e rodada fria no Redmi 13C (3 de dezembro de 2026, ~07:00) — provisório, encerra a linha

Binário novo (`001d09496eb1`): `--tudo` (código de medição igual ao P4b; o núcleo agora aplica comandos sem alocar texto por comando) e
`--ab` (lote por TEXTO contra DIRETO, `lote_valor`). Condições: tela ligada, wake-lock, brilho fixo, apps fechados, bateria 28%,
temperatura informada pelo usuário 31 °C (os sensores não eram legíveis do Termux: "n/d" antes e depois; o estado de carga não foi
registrado). Uma rodada, pós-instrução de rodar sem carregar e com o aparelho frio. Resultado do aparelho; não é garantia.

**Aparelho frio contra as rodadas 1 e 2 (quente, carregando), p50 do quadro a 60 Hz, 1 passo:** típica SEM script 0,59 contra
1,59 a 1,62 ms; densa SEM 4,80 contra 7,28 a 7,55 ms. A física por passo a 60 Hz caiu na mesma proporção. Isso **sustenta** a
hipótese de que a lentidão a 60 Hz das rodadas 1 e 2 vinha de frequência/temperatura da CPU (carregando e em uso), não do código.
Os números de 7 e 7.1 valem só para "aparelho quente e carregando".

**A/B do lote (custo do script por quadro = instantâneo + eventos + convidado/hospedeiro + conversão + aplicar), p50 / p95 (ms):**

| Cenário | TEXTO | DIRETO | Quadros >16,7 ms (texto → direto) |
|---|---|---|---|
| 1 script vazio, 40 corpos, 1 passo | 0,10 / 0,15 | 0,09 / 0,10 | 0 → 0 de 600 |
| 2 script típico, 40 corpos, 1 passo | 0,21 / 0,30 | 0,17 / 0,20 | 0 → 0 de 600 |
| 3 stress, 200 corpos, 1 passo (60 Hz) | 2,54 / 3,00 | 1,72 / 2,25 | 0 → 0 de 600 |
| 4 stress, 200 corpos, 5 passos (sem ritmo) | 5,85 / 6,31 | 3,91 / 4,38 | 596 → 41 de 600 |

Conversão do lote (µs por passo, p50): típico 71 → 23; stress 1 passo 1450 → 703; stress 5 passos 692 → 310. Quadro p50 do cenário 4:
18,07 → 15,71 ms. Aplicar (núcleo) no stress a 5 passos: 233 µs (texto) e 227 µs (direto); nas rodadas quentes eram ~490 µs
(confunde mudança de núcleo com aparelho frio; não separado).

**Critérios do Manus para o cenário típico (script ≤ 2 ms por quadro; nenhum quadro > 16,7 ms; p50 e p95 registrados;
≥ 80% do orçamento livre):** atendidos nesta rodada (custo 0,17 a 0,21 ms, cerca de 1% do orçamento; 0 de 600 quadros acima).
**Stress a 5 passos:** não atende (cada passo gasta ~0,8 ms de script, 3,9 ms por quadro); a fatia por `call_resumable` não foi
implementada, a linha foi pausada antes.

**Ocorrência isolada:** na `--tudo`, o stress a 5 passos teve p99 59,6 ms e máx 85,9 ms, com **todas** as fases do script
e a física picando juntas (instantâneo até 6,1 ms; física até 19,4 ms); parece interferência do sistema (outro processo ou
escalonamento), não custo do script; não se repetiu no `--ab` do mesmo cenário (p99 18,3 ms). Causa não confirmada.

Wasmi **não** foi escolhido; **nenhuma garantia de 60 Hz**; nada foi integrado ao jogo nem ao motor-app.
