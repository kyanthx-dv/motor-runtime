# Scripts WASM no nativo — hospedeiro, prazo e primeiro script (rascunho)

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
