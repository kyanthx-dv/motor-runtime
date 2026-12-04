# ABI nativa (`runtime-ffi`) — protótipo limitado

Status: **protótipo**. Mesma semântica da ponte WebAssembly (`runtime-wasm`; ver `CONTRATO.md`), **ABI própria e
documentada à parte**. Não assuma compatibilidade binária com a ponte wasm: a nativa usa handle opaco, ponteiro e
tamanho explícitos e copia a saída para um buffer de quem chama.

## Funções (versão da ABI: 2, `motor_abi_versao`; a v2 só acrescenta funções, as da v1 não mudaram)

| Função | Faz |
|---|---|
| `motor_novo() -> *mut Motor` | cria um motor vazio (várias instâncias independentes) |
| `motor_liberar(m)` | libera (aceita nulo) |
| `motor_iniciar(m, p, n) -> i32` | cria a cena a partir de uma lista JSON de entidades |
| `motor_eixos(m, x, y) -> i32` | eixos de entrada (joystick/teclado) |
| `motor_avancar(m, delta) -> i32` | roda os passos fixos que couberem; devolve nº de passos ou código negativo |
| `motor_eventos(m) -> i32` | esvazia eventos para a saída: `[[nome, dados], ...]` |
| `motor_aplicar(m, p, n) -> i32` | lote de comandos, atômico (tudo ou nada) |
| `motor_consultar(m, p, n) -> i32` | lê um campo numérico: `{"id":..,"comp":..,"campo":..}` → `{"valor":n}` |
| `motor_saida_len(m) -> usize` | tamanho da última saída |
| `motor_copiar_saida(m, dst, cap) -> usize` | copia a saída para `dst`; devolve o tamanho; se `cap` < tamanho, não copia nada |
| `motor_instancias_stride() -> u32` | floats por instância no buffer de instâncias (hoje 4) |
| `motor_instancias_obter(m, *out_dados, *out_n, *out_geracao) -> i32` | empacota as posições e devolve um ponteiro de **leitura** para um buffer do `Motor` (ver abaixo) |
| `motor_instancias_geracao(m) -> u64` | geração atual; o ponteiro obtido vale só enquanto for igual à devolvida em `out_geracao` |
| `motor_ultimo_tempo_ns(m, qual) -> u64` | duração interna da última chamada: `qual` 0 = `motor_avancar`, 1 = `motor_instancias_obter` |

Retornos: `0` ok, `1` JSON inválido, `2` recusado pelo núcleo (detalhe e código estável na saída), `3` sem cena,
`4` argumento inválido (ponteiro nulo), `5` pânico interno. `motor_avancar`: passos (>= 0), `-1` sem cena, `-2` delta
inválido, `-3` argumento inválido, `-5` pânico.

## Buffer de instâncias (ABI v2): propriedade e validade

Só tipos simples cruzam a fronteira (ponteiros, inteiros, `f32`); nenhum tipo Rust (`String`, `Vec`, `Value`).

- **Propriedade:** o buffer pertence ao `Motor`. Quem chama só lê; nunca grava nem libera.
- **Ciclo:** `motor_avancar` → `motor_instancias_obter` → ler. O ponteiro e `*out_n` valem **somente até a próxima**
  chamada de `motor_avancar`, `motor_aplicar`, `motor_iniciar`, outra `motor_instancias_obter` ou `motor_liberar`. Depois
  disso o conteúdo muda ou a memória é reaproveitada; obtenha de novo. `motor_instancias_geracao(m)` confirma: o ponteiro
  só vale enquanto devolver o mesmo número de `out_geracao`.
- **Layout:** `n` instâncias de `motor_instancias_stride()` floats `[scos, ssin, tx, ty]` (hoje sem rotação: `1, 0, x, y`),
  na ordem de criação das entidades que têm `Transform`. `out_n` conta instâncias, não floats. Posições em `f32`.
- **Erros:** `OK`, `SEM_CENA`, `ARGUMENTO` (ponteiro de saída ou motor nulo), `PANICO`; em erro `out_n` = 0 e `out_dados` nulo.
- **Não se afirma "zero-copy" ponta a ponta.** O lado Rust não copia ao entregar o ponteiro, mas o empacotamento é uma
  cópia (leitura da cena para o buffer) e o que Dart/Flutter faz depois (visão, desenho) só vale depois de medido.

## Regras

- **Cópias, sem ponteiros do núcleo.** A entrada é interpretada dentro da chamada e nunca guardada; a saída fica num
  buffer interno e é lida por cópia. Nenhum ponteiro para cena, entidade ou heap do núcleo é exposto.
- **Pânico não atravessa a fronteira C.** Vira código `5`/`-5`, o motor fica marcado como quebrado (toda chamada
  seguinte devolve o mesmo código; só `motor_liberar` é aceito). Quem chama deve liberar e recriar.
- **Threads:** não chame o mesmo `Motor` de duas threads ao mesmo tempo. Motores diferentes são independentes.
- **Atomicidade:** um lote recusado não deixa efeito parcial (igual à ponte wasm).

## Como medir (harness `crates/runtime-ffi/examples/medir.rs`)

A CI compila o alvo real `aarch64-linux-android` (NDK do runner, API 24), confere que o ELF é AArch64 e que os
símbolos `motor_*` são exportados em `libruntime_ffi.so`, e publica o executável `medir` como artefato
(`medir-aarch64-android`). **A CI não executa o binário**: quem executa é o celular.

No Redmi, com Termux: copie o `medir` para a pasta do Termux (execução não é permitida em armazenamento
compartilhado), `chmod +x medir`, `./medir` (ou `./medir --ritmo` para quadros a cada 16,67 ms). Sem Termux:
`adb push medir /data/local/tmp && adb shell chmod +x /data/local/tmp/medir && adb shell /data/local/tmp/medir`.

O par em WebAssembly (`examples/ffi/medir.mjs`) usa a **mesma cena** (`examples/ffi/cena.json`: 4 corpos fixos + 200
corpos móveis) e a mesma sequência: por passo, `avançar` 1 passo, `eventos` (com cópia) e um lote de comandos; um
quadro = 5 passos. Mede: chamada vazia, consulta pequena, um passo, quadro com 2 e 20 comandos por passo (p50, p95,
p99, máximo, aquecimento separado, quadros acima de 16,7/20/33 ms; com `--ritmo`, também o atraso para acordar).

### Limites desta medição (declarados)

- Não inclui a serialização do lado de quem chama (o convidado ou o Dart), o desenho, nem a chamada Dart→C.
- O quadro é só núcleo mais ponte; a física tem 200 corpos e muitos eventos de colisão (dezenas de KB por quadro).
- `medir.mjs` roda no V8 do Node, chamada direta ao wasm: **não é** o WebView nem inclui o Worker. É a comparação
  mais justa com a chamada nativa, não com o que foi medido na página.
- Números de runner de CI não são resultado; o resultado é o do aparelho.

## Limite rígido dos scripts no nativo — achados (ainda a confirmar no alvo)

Pesquisa (fontes públicas, dezembro de 2026), sem escolha final:

- **wasmtime:** suporta `aarch64` com Cranelift e tem interrupção por *epoch*, mas a documentação só cita Android como
  "suportado, porém menos testado" e sem nível no `aarch64-linux-android`; em 2024 mantenedores diziam que Android
  não estava na CI deles. Além disso, o compilador JIT precisa criar memória executável em tempo de execução. Há o
  modo interpretador *Pulley*, que roda em qualquer alvo Rust compilável. Status no Android: **não confirmado**.
- **wasmi** (interpretador em Rust puro, sem JIT): tem medição de *fuel* embutida e chamadas retomáveis após falta de
  fuel (`ResumableCall::OutOfFuel`). Por ser Rust puro, deve compilar para qualquer alvo Rust, mas a documentação não
  cita Android. Status no Android: **candidato, não confirmado**.
- O *fuel* é uma contagem de instruções, **determinística** (não depende do relógio), o que favorece replays.
  Em contrapartida limita instruções, não tempo de parede: uma chamada de host lenta não gasta fuel.

Decisão adiada para o próximo passo, que só avança com prova no alvo: compilar o runtime candidato para
`aarch64-linux-android` na CI e, no Redmi, rodar um convidado com laço infinito, confirmar que a execução é
interrompida, que os comandos dessa execução são descartados atomicamente e que a política de reinício/desativação
(3 falhas em 10 s, ver `CONTRATO.md`) se aplica. No navegador o Worker com `terminate` continua sendo o mecanismo.

## Resultado no Redmi 13C (1 de dezembro de 2026) — provisório

Executável `medir` da CI (PR #22), Termux, 8 núcleos, 600 quadros por caso, duas rodadas (`./medir` e `./medir --ritmo`).
Tempos em ms, exceto onde indicado. O quadro tem sempre 5 passos (teto de recuperação), com a cena de 200 corpos.

| Medida | p50 | p95 | p99 | máx | aquecimento (máx) |
|---|---|---|---|---|---|
| chamada FFI vazia (ns/chamada) | 4,0 | 4,2 | 4,2 | 42 (lote) | 4,6 |
| consulta pequena, ida e volta de JSON (µs) | 2,8 / 5,0 | 5,2 | 5,2 / 5,3 | 403 / 89 | 21 / 31 |
| um passo (`motor_avancar`) | 2,00 | 2,29 / 2,38 | 2,62 / 3,63 | 59 / 47 | 3,8 / 3,6 |
| quadro de 5 passos, 2 comandos, sem ritmo | 10,22 | 11,10 | 12,22 | 12,90 | 84,0 |
| quadro de 5 passos, 20 comandos, sem ritmo | 10,56 | 12,30 | 13,87 | 17,00 | 12,0 |
| quadro de 5 passos, 2 comandos, 60 Hz | 11,14 | **24,32** | **35,40** | **65,25** | 84,0 |
| quadro de 5 passos, 20 comandos, 60 Hz | 11,49 | 13,48 | 14,38 | 16,97 | 12,3 |

Quadros acima de 16,7 ms (de 600): 0 e 1 sem ritmo; **50** (48 acima de 20 ms, 8 acima de 33 ms) e 1 a 60 Hz.
Atraso para acordar a 60 Hz: caso de 2 comandos p50 0,31, **p95 506, máx 581**; caso de 20 comandos p95 1,04, máx 1,19.
Eventos lidos: cerca de 46 a 48 KB por quadro (cena densa, muitas colisões).

Leitura, sem concluir além do que os números sustentam:

- **A fronteira FFI não é o gargalo.** Chamada vazia em ~4 ns; ida e volta de JSON em poucos µs. Um passo custa 2,0 ms e um
  quadro de 5 passos 10,2 ms (5 × 2,0 = 10,0), ou seja, eventos, cópia e comandos somam cerca de 2 % do quadro.
- **O custo está no passo da física** (200 corpos, cena densa): 2,0 ms no Redmi contra ~0,4 ms no runner da CI.
- **O quadro de 5 passos é o pior caso** (recuperação), não o normal: a 60 Hz estáveis é 1 passo por quadro (~2 ms).
  Ainda assim, o pior caso usa 61 a 69 % dos 16,7 ms e sobra pouco para scripts e desenho.
- **Uma das quatro rodadas está perturbada:** o caso de 60 Hz com 2 comandos teve um travamento de cerca de 0,5 s
  (atraso p95 de 506 ms; depois os quadros correm sem dormir para recuperar), e o mesmo caso sem ritmo foi limpo.
  Causa **não identificada** (suspeita: o sistema suspendeu ou reduziu o processo; não foi testado com a tela ligada e
  `termux-wake-lock`). Precisa ser repetido antes de qualquer conclusão sobre jitter.
- O aquecimento de 84 ms no primeiro caso de quadros apareceu nas duas rodadas com valor quase igual; não investigado.
- **Sem comparação com WebAssembly no Redmi ainda** (o `medir.mjs` não rodou no aparelho): não há afirmação de que o
  nativo seja mais rápido que o wasm neste cenário.

## Spike do wasmi (fuel) — resultados

Spike descartável em `spikes/wasmi` (wasmi 1.1.0, wat 1.263.0 fixados; dependências indiretas **sem lockfile**).
Os dois conjuntos abaixo são de máquinas diferentes e **não se misturam**: o do Android é a medida que vale; o da CI
x86 só mostra que a lógica funciona e serve de referência de ordem de grandeza.

Afirmações verificadas nos dois alvos (o programa aborta se alguma falhar): convidado normal aplica 20 comandos no
núcleo (fuel 367); laço infinito é interrompido por fuel (orçamento 100000, consumido 100000) e o comando que ele
emitiu antes é descartado (o núcleo não muda); 50 execuções com motores e instâncias novos param todas no mesmo ponto
(1625 comandos, fuel 9997 de 10000: a interrupção ocorre na fronteira de bloco, sobram poucos fuel); política de 3
falhas em 10 s desativa (relógio simulado).

### Android — Redmi 13C (Termux, `aarch64-android`, 1000 amostras; 100 de aquecimento descartadas)

Condições: tela ligada e `termux-wake-lock` **não informados** para esta rodada; bateria, carga e temperatura não registradas.

| Medida (µs) | p50 | p95 | p99 | máx |
|---|---|---|---|---|
| instanciar (reinício do zero) | 3,2 | 5,8 | 5,8 | 7,3 |
| chamada vazia (set_fuel + chamar + ler fuel) | 0,3 | 0,5 | 0,5 | 0,5 |
| `soma(1000)` (4003 de fuel) | 23,1 | 24,9 | 25,5 | 268,3 |
| 20 comandos (convidado + JSON + aplicar no núcleo) | 89,5 | 95,8 | 132,8 | 1265,0 |
| interromper laço infinito, fuel 100000 (300 amostras) | 718,8 | 740,9 | 1072,8 | 1138,2 |
| interromper laço infinito, fuel 1000000 (300 amostras) | 7180,8 | 7291,9 | 7299,5 | 7301,2 |

Taxa de execução do convidado: cerca de 139 milhões de fuel por segundo (p50), nas duas medidas de interrupção.

### CI x86_64 (runner compartilhado, 200 amostras) — referência, não resultado do aparelho

instanciar 0,6 µs; chamada vazia 0,1 µs; `soma(1000)` 3,7 µs; 20 comandos 14,3 µs; interromper com fuel 100000 em
111,7 µs (~895 milhões de fuel/s). O Redmi ficou cerca de 5 a 6 vezes mais lento que o runner nas medidas de execução.

### Leitura (provisória)

- Um orçamento de 100000 de fuel por execução equivale a cerca de 0,7 ms no Redmi; interromper custa o mesmo tempo
  do orçamento gasto (a execução roda até acabar o fuel).
- Cinco execuções por quadro nesse limite somariam cerca de 3,6 ms no pior caso, além da física (2,0 ms por passo).
  Isso não prova que 60 Hz esteja garantido: falta a rodada repetida a 60 Hz e a medição de quadro completo com scripts.
- O custo de reinício (3 a 7 µs) é irrelevante frente ao quadro.

### Limites conhecidos e plano antes de recomendar o wasmi

1. **Memória do convidado (não testada).** Usar `StoreLimits`/`ResourceLimiter` do wasmi: teto de memória linear
   (por exemplo 16 páginas = 1 MiB), de tabelas e de instâncias; teste com um convidado que chama `memory.grow` em
   laço e confere que o crescimento é negado de forma determinística e que a execução é descartada como falha.
2. **Chamadas ao hospedeiro (fuel não as cobre).** Cobrar fuel por chamada de importação (`Caller::consume_fuel`) e
   impor um teto de chamadas e de comandos por execução (já existe `MAX_COMANDOS`); teste com um convidado que só
   chama o hospedeiro em laço e confere que o teto interrompe antes do fuel zerar.
3. **Fuel não é tempo de parede.** Manter um teto de tempo por quadro medido pelo hospedeiro (descartar e contar
   falha se estourar) como segunda barreira, e continuar medindo a taxa de fuel por segundo no aparelho.
4. **Lockfile.** Gerar o `Cargo.lock` do spike com acesso à rede (CI ou máquina com rede), commitar e passar a
   compilar com `--locked`; sem isso as dependências indiretas podem mudar entre execuções.
5. **Medição.** Repetir no Redmi com tela ligada, `termux-wake-lock`, bateria e carga anotadas, mesmos cenários.

Nada aqui escolhe o wasmi como runtime definitivo nem integra scripts.

## Rodada repetida do `medir --ritmo` no Redmi 13C (1 de dezembro de 2026, 09:13) — provisório

**Medição do aparelho (Android), não da CI.** Condições informadas: tela ligada, `termux-wake-lock` ativo (comando
executado), bateria 89 %, sem carregar, economia de bateria desligada. Temperatura do aparelho **não medida**
(aquecimento só observado indiretamente pelo aquecimento de software abaixo). Rodadas de `medir --ritmo` até agora:
duas (a primeira sem condições registradas, com uma perturbação; esta segunda com as condições acima). 600 quadros por
caso, 60 quadros de aquecimento descartados do resumo e reportados à parte.

| Medida (60 Hz, quadro de 5 passos) | p50 | p95 | p99 | máx | aquecimento (máx) |
|---|---|---|---|---|---|
| 2 comandos por passo (ms) | 13,23 | 15,10 | 16,16 | 21,29 | 76,5 |
| 20 comandos por passo (ms) | 11,69 | 13,09 | 14,06 | 14,43 | 11,4 |
| um passo, 2000 amostras (ms) | 1,98 | 2,16 | 2,30 | 63,5 | 3,9 |
| chamada FFI vazia (ns) | 4,0 | 4,2 | 4,2 | 96,6 | 44,3 |

Quadros acima de 16,7 ms: **3 de 600** (2 acima de 20 ms, 0 acima de 33 ms) no caso de 2 comandos; 0 de 600 no de 20.
Atraso para acordar: p95 1,0 ms e máx 4,9 ms (2 comandos); p95 1,1 ms e máx 1,2 ms (20 comandos). A perturbação de
~0,5 s da primeira rodada **não se repetiu**, mas uma rodada contra uma não prova a causa.

Leitura (provisória): o pior caso (5 passos por quadro) fica por volta de 12 a 16 ms, com o p99 a menos de 1 ms do
orçamento de 16,7 ms; sobra quase nada para scripts e desenho nesse caso. O caso de 2 comandos ficou mais lento que o de
20 (13,2 contra 11,7 ms no p50), o que não tem explicação por carga de comandos e não foi investigado (ordem dos casos,
frequência da CPU?). **60 Hz não está garantido**: 3 quadros de 600 estouraram o orçamento no pior caso.

## Spike do wasmi — limites implementados e testados

Implementados em `spikes/wasmi` (os testes abortam o programa se falharem); resultados da **CI x86_64** abaixo, a
**execução no Redmi ainda não foi feita** para esta versão:

- **Memória:** `StoreLimits` com 16 páginas (1 MiB), 1 instância, 1 memória, 1 tabela. `memory.grow` em laço: o
  crescimento é negado com -1, o laço é encerrado pelo fuel e a memória para em exatamente 16 páginas (20 repetições
  iguais). Variante com `trap_on_grow_failure`: o crescimento negado vira erro ("growth operation limited"), a execução
  é descartada como falha e a memória segue em 16 páginas.
- **Chamadas ao hospedeiro:** toda chamada conta, aplica teto (2000 por execução) e cobra 50 de fuel. Convidado que só
  chama o hospedeiro em laço: interrompido na chamada 2001, com 106088 de fuel gastos de 10000000, ou seja, o teto
  parou a execução muito antes do fuel (20 repetições iguais).
- **Comandos:** teto de 1000 por execução (igual ao do núcleo): o 1001º é recusado e os 1000 anteriores são descartados;
  nada chega ao núcleo (20 repetições iguais).
- **Prazo de tempo de parede:** checagem posterior à execução. Uma execução que termina mas passa do prazo é descartada
  e contada como falha. **Não interrompe**: quem interrompe é o fuel. Uma chamada lenta ao hospedeiro não gasta fuel.
- Convidado normal agora gasta 1367 de fuel para 20 comandos (antes 367): o custo extra é a cobrança por chamada.
- Fuel e tetos são determinísticos; o prazo depende do relógio e portanto **não é determinístico** (em replay,
  registrar os comandos, como já previsto).

Pendente: lockfile (precisa de rede), execução desta versão no Redmi e nenhuma integração de scripts. O wasmi continua
**candidato**, não escolhido.

## Spike do wasmi com limites — execução no Redmi 13C (1 de dezembro de 2026, 19:57)

**Medição do aparelho (Android), não da CI.** Condições: tela ligada, `termux-wake-lock` ativo, bateria 37 %, sem
carregar, economia desligada; temperatura não medida. Versão do PR #26, 1000 amostras (100 de aquecimento descartadas),
uma rodada com a versão correta (uma rodada anterior rodou o binário antigo por engano e foi descartada para os limites).

Verificações (todas passaram no aparelho): convidado normal aplica 20 comandos (fuel 1367); laço infinito interrompido
por fuel e comando descartado (vx(1) continua 10); 50 execuções param no mesmo ponto (67 comandos, fuel 3999); política
de 3 falhas em 10 s; teto de comandos (1000 descartados); chamadas ao hospedeiro em laço interrompidas na chamada 2001
com 106088 de fuel de 10000000; `memory.grow` em laço negado em 16 páginas (1024 KiB), laço encerrado por fuel;
`memory.grow` negado com trap descartado como falha; prazo de 1 ms descarta a execução longa depois de terminar.
Os dois tetos e o `memory.grow` repetiram 20 vezes com resultado igual.

Os números de fuel e de pontos de interrupção do Android (1367, 3999, 106088, 2000 chamadas, 16 páginas) são
**idênticos aos da CI x86_64** nas mesmas verificações, ou seja, o comportamento do fuel e dos tetos não variou entre as
duas arquiteturas nesses testes. Só os tempos mudam.

| Medida Android (µs) | p50 | p95 | p99 | máx |
|---|---|---|---|---|
| instanciar (reinício do zero, agora com limites) | 9,5 | 9,8 | 10,1 | 39,7 |
| chamada vazia | 0,5 | 0,6 | 0,6 | 16,5 |
| `soma(1000)` (4003 de fuel) | 24,9 | 25,2 | 25,5 | 45,9 |
| 20 comandos até o núcleo | 89,5 | 94,4 | 104,4 | 113,9 |
| interromper laço infinito, fuel 100000 | 698,2 | 721,8 | 731,4 | 732,5 |
| interromper laço infinito, fuel 1000000 | 6992,6 | 7109,9 | 7214,8 | 7216,0 |

Taxa de execução do convidado: cerca de 143 milhões de fuel por segundo (p50). Com os limites instalados, o reinício
subiu de ~3 para ~9,5 µs e a chamada vazia de 0,3 para 0,5 µs: custo do `StoreLimits`, irrelevante frente a um quadro.

Limites desta prova: uma rodada no aparelho com a versão certa; o prazo de tempo de parede não interrompe e não é
determinístico; fuel não cobre chamadas lentas ao hospedeiro (o teto de chamadas e o prazo são as barreiras); falta o
lockfile; nenhum script foi integrado; o wasmi segue como **candidato**, não escolhido.

## Prova Flutter + runtime Rust nativo no Redmi 13C (3 de dezembro de 2026, ~08:00) — provisório

App `examples/flutter_prova` (release, arm64), runtime por FFI, **sem WebView**, sem física, áudio, scripts ou WASM. `CustomPainter`
(`drawRawAtlas`) é só prova inicial, **não** o renderer final. Uma rodada, 10 s por cenário (+2 s de aquecimento), tela 360x800
lógicos, taxa informada 90 Hz. **Condições:** bateria 11% (baixa), 36 °C, descarregando (sem carregar), temperatura 36 → 35 °C ao
longo da rodada. Efeitos não separados: bateria baixa pode ter ativado economia de energia do sistema; mesmo a tela vazia entregou
só ~62 quadros/s (624 em 10 s), então o aparelho rodou o app perto de 60 Hz, não 90. Resultado do aparelho; não é garantia.

**Quadro total (FrameTiming, ms) e componentes (p50)**

| Cenário | p50 / p95 / p99 / máx (ms) | Quadros >16,7 ms | Quadros em 10 s | Rust `avancar` (µs) | Empacotar (µs) | `paint` (µs) |
|---|---|---|---|---|---|---|
| A tela vazia | 5,79 / 8,13 / 11,31 / 25,18 | 5 de 624 | 624 | — | — | 2 |
| B motor, cena vazia | 6,26 / 7,78 / 8,11 / 13,23 | 0 de 600 | 600 | 17 | 0 | 2 |
| C 1.000 paradas | 11,72 / 13,34 / 14,10 / 16,23 | 0 de 600 | 600 | 4449 | 35 | 235 |
| D 5.000 paradas | 13,46 / 15,28 / 19,20 / 35,38 | 12 de 600 | 600 | 8940 | 66 | 272 |
| E 10.000 paradas | 23,56 / 25,01 / 26,12 / 30,67 | 300 de 300 | 300 | 17139 | 145 | 500 |
| **F 1.000 movendo (típico)** | **12,97 / 14,64 / 15,32 / 16,50** | **0 de 600** | 600 | 6281 | 23 | 170 |
| G 5.000 movendo | 19,86 / 21,29 / 23,74 / 26,95 | 535 de 536 | 536 | 14836 | 64 | 239 |
| H 10.000 movendo | 38,15 / 39,66 / 40,71 / 47,71 | 203 de 203 | 203 | 31785 | 122 | 481 |

**Travessia e leitura (p50, todos os cenários com motor):** chamada FFI de `avancar` (Dart menos Rust) 6 a 16 µs; de `obter` 3 a 5 µs;
criar a visão do buffer 1 a 2 µs (não cresce com o tamanho); ler o buffer inteiro no Dart 70 a 141 µs; rasterização 2,1 a 3,8 ms.
Memória (RSS): 210 MB no início, máximo do processo 254 MB, sem crescimento ao longo dos cenários.

**Teste de cópia:** a visão `asTypedList` aponta para a memória do Rust (mesmo endereço nas duas obtenções e a visão antiga viu o conteúdo
novo); criar a visão de 40.000 floats custou 0,23 µs contra 69,5 µs de `Float32List.fromList` (essa sim copia). O desenho
(`drawRawAtlas`, 170 a 500 µs de 1.000 a 10.000 entidades) cresce com o número de entidades: o engine grava os dados; não se chama de
"zero-copy" ponta a ponta.

**Leitura**
- **Critério inicial (cenário típico, p95 < 16,7 ms):** atendido em F (p95 14,64 ms; 0 quadros acima de 16,7 ms; p99 15,32 ms). Mas
  em 90 Hz informados o orçamento seria 11,1 ms e 536 de 600 quadros ficaram acima dele; o sistema entregou ~60 quadros/s.
- **Gargalo identificado: o passo do núcleo Rust (`avancar`), não a FFI, não a leitura do buffer, não o desenho.** Em F ele é cerca de
  6,3 ms dos ~7,7 ms de construção do quadro (≈ 6 µs por entidade por passo; 4,4 µs mesmo com entidades paradas, só `Transform`).
  Travessia (< 20 µs), empacotamento (23 a 145 µs), leitura (≤ 141 µs) e gravação do desenho (≤ 0,5 ms em 10.000) são pequenos.
  Hipótese não medida por sistema: custo fixo por entidade dentro de `Cena::passo` (ex.: gravar `Transform.px/py` como `Value` a cada
  passo, consultas e alocações por entidade); falta medir por sistema.
- 5.000 e 10.000 entidades **não** cabem no quadro com o núcleo atual (D/G/E/H). O p99 e o máximo estão documentados, não escondidos.
- Rodada única, bateria baixa, CustomPainter provisório; nenhuma garantia de 60 Hz. Não foram integrados física, áudio, scripts nem o motor-app.

## Otimização de `Cena::passo` no Redmi 13C (3 de dezembro de 2026, ~20:00) — provisório

Binário do PR #39 (posição anterior `px/py` tipada, `corpo_de` sem alocação e com caminho curto sem `Body`, buffers da física pré-alocados).
Contrato e os 33 vetores preservados; o save não mudou (já descartava `px/py`). **Condições (limitações):** uma rodada; bateria 37 a 39%,
descarregando; temperatura 37 a 38 °C no app (31 °C digitada pelo usuário no Termux); **música tocando em segundo plano e outro app
aberto** durante as rodadas, o que piora caudas (p99/máx); aparelho entregando ~60 quadros/s. Resultado do aparelho; não é garantia de
60/90 Hz nem vale para outros aparelhos.

**Núcleo, `passo` (Termux, em sequência, sem ritmo), p50 / p95 µs por passo**

| Cenário | Total (passo + empacotar) | maior fase |
|---|---|---|
| 1.000 paradas | 21 / 58 | `px/py` 8,4 |
| 1.000 movendo | 490 / 1483 | ler Transform/Velocity (`corpo_de`) 288 |
| 5.000 paradas | 156 / 414 | `px/py` 74 e empacotar 78 |
| 5.000 movendo | 5177 / 8394 | `corpo_de` 2620; escrever 783; 2a hierarquia (inclui liberar a memória do corpo) 471; empacotar 298 |

Alocações por passo: 0 a 15 (antes, na CI x86: 2 a 3 por entidade). Movimento puro e consultas ficam pequenos (5.000 movendo: 209 e 212 µs).

**App Flutter (mesmo cenário da primeira rodada), antes → depois** (quadro total, ms; quadros acima de 16,7 ms)

| Cenário | p50 | p95 | p99 | máx | >16,7 ms | Rust `avancar` p50 (µs) |
|---|---|---|---|---|---|---|
| F 1.000 movendo (típico) | 12,97 → 7,73 | 14,64 → 13,52 | 15,32 → 20,08 | 16,50 → 24,46 | 0 → 14 de 600 | 6281 → 1701 |
| G 5.000 movendo | 19,86 → 9,84 | 21,29 → 12,88 | 23,74 → 18,74 | 26,95 → 26,25 | 535 de 536 → 21 de 599 | 14836 → 4012 |
| H 10.000 movendo | 38,15 → 13,17 | 39,66 → 14,39 | 40,71 → 16,50 | 47,71 → 33,63 | 203 de 203 → 4 de 598 | 31785 → 7655 |
| E 10.000 paradas | 23,56 → 9,17 | 25,01 → 12,37 | 26,12 → 16,07 | 30,67 → 22,39 | 300 de 300 → 3 de 600 | 17139 → 780 |

Quadros em 10 s: de 203 (H) a 598; a tela vazia continuou em ~616 (≈ 60 quadros/s). Travessia FFI (`avancar` 9 a 14 µs, `obter` 5 a 9 µs),
visão do buffer (0,6 a 2 µs) e desenho (131 a 1001 µs) continuam pequenos; a visão continua apontando para a memória do Rust
(`Float32List.fromList` custou 123,5 µs contra 0,58 µs de criar a visão).

**Leitura**
- O tempo do `avancar` caiu 3,7 a 4,2 vezes em movimento (6,3 → 1,7 ms em 1.000; 14,8 → 4,0 ms em 5.000; 31,8 → 7,7 ms em 10.000) e 22 vezes
  para entidades paradas (17,1 → 0,8 ms em 10.000). A mediana e o p95 caem em todos os cenários.
- **p99 e máximo do cenário típico (F) pioraram** (p99 15,32 → 20,08 ms; 14 quadros acima de 16,7 ms contra 0): as caudas são do app de música e do
  Termux em segundo plano, mas isto **não foi isolado**; o gargalo restante nas caudas pode ser o escalonamento do aparelho. Documentado, não escondido.
- O custo que sobra no núcleo é montar o corpo da física por entidade (`corpo_de`, ~50% de 5.000 movendo) e gravar de volta; os quadros de 10.000
  movendo ainda ficam em 13 ms (p50) com orçamento de 16,7 ms apenas se nada mais rodar.
- O movimento fica "mais lento" no app quando os quadros demoram porque a prova avança **1 passo por quadro**, sem acumulador de tempo; é uma
  simplificação da prova, não do núcleo (o núcleo já tem acumulador em `avancar`).
- Nenhuma garantia de 60/90 Hz; nenhum outro aparelho foi medido. Não foram integrados física de colisão, áudio, scripts nem o motor-app.

## Encerramento da medição no Redmi, orçamento provisório e matriz de builds (3 de dezembro de 2026)

**Decisão (Manus):** fase de medição repetitiva no Redmi 13C encerrada; os PRs #39 e #40 bastam para validar a otimização do `Cena::passo`.
Limitações da rodada (uma rodada; bateria 37 a 39%; música e outro app em segundo plano; ~60 quadros/s; p99/máx do cenário F
pioraram e não foram isolados) ficam registradas acima. Sem novas rodadas numéricas agora.

**Orçamento provisório** (frame de 16,67 ms a 60 Hz; o runtime não pode gastar tudo: ainda há renderização, input, Flutter, áudio):

| Cenário | Objetivo |
|---|---|
| Típico: 1.000 entidades móveis | p95 do quadro < 10 ms; p99 < 14 ms; nenhum quadro > 16,67 ms numa rodada controlada. Hoje: p50 7,7 ms e p95 13,5 ms, margem **curta** |
| Aparelho fraco: 500 entidades móveis | p95 < 16,67 ms; p99 documentado. Se 1.000 não couberem, o jogo degrada com elegância (menos efeitos, entidades ativas ou frequência de atualização) |
| 5.000 e 10.000 | só testes de estresse, não critério de aceitação |

Não se promete 60 FPS para qualquer jogo ou aparelho: o critério aprova apenas a demo e o cenário medido.

**Matriz de builds** (o CI só comprova que biblioteca e exemplo compilam; não é suporte completo antes de uma API estável):

| Alvo | Situação | CI |
|---|---|---|
| Android arm64 | alvo principal | job `android` e `flutter-prova` (APK) |
| Android armv7 | só se o Samsung J7 Prime (ou outro alvo) exigir; arquitetura do J7 Prime **não verificada** | `alvo-android-armv7` (informativo, não bloqueia) |
| Windows x64 | computadores comuns | `alvos-windows`: `runtime_ffi.dll` + exemplos `medir` e `passo`; testes da ABI informativos |
| Acer Veriton N260G | arquitetura real **não verificada** (não assumir x64). Se for 32 bits ou tiver gráfico antigo: alvo de compatibilidade, não referência de desempenho | nenhum |

Flutter para Windows ainda não é compilado no CI.

**Demo jogável** em `examples/flutter_prova/` (separada do motor-app): acumulador de tempo, dt fixo 1/60 s, limite de 4 passos por quadro com
aviso de saturação, HUD (entidades, FPS, tempo de quadro), botão 1.000/5.000/10.000. Sem física, áudio, scripts, WebView, WASM, editor ou motor-app.

## Player nativo (SDL2): resultado funcional no Redmi 13C (4 de dezembro de 2026)

Spike isolado em `examples/player_nativo/` (SDL2 + `runtime-core`, sem Flutter; SDL2 aprovado como backend atual, com o desenho a ser isolado depois atrás de uma interface pequena).
Só resultado funcional, relatado pelo usuário e por capturas de tela; **sem benchmark, sem números medidos pelo app além do HUD**.

| Item (APK arm64 do PR #44, Redmi 13C) | Resultado |
|---|---|
| Janela abre; retângulos e HUD desenhados | sim (APK do PR #43: já abria e desenhava; o do PR #42 não abria: faltava `libhidapi.so`) |
| Orientação horizontal travada | sim |
| 1.000 entidades | funciona (capturas: 60 FPS, 1 passo por quadro) |
| 10.000 entidades | funciona, mas não sustenta 60 FPS (capturas do APK #43: 32 FPS com 2 passos por quadro; 17 FPS com 4 passos e `SATURADO`) |
| Pausa e retomada por toque | funciona |
| Troca de carga por toque | funciona |
| Acumulador, limite de 4 passos, descarte e `SATURADO` | funcionam; o aviso some cerca de 2 s depois (confirmado pelo usuário) |
| Botão Voltar encerra sem travar | **não confirmado**: o usuário não encontrou o botão (navegação por gesto); fica pendente |
| Problemas visuais | nenhum relatado |

Observações: o usuário notou que o FPS só cai quando as entidades se aglomeram no centro (a cena de teste converge para o centro); a causa **não foi isolada**
(desenho, GPU ou simulação). Windows: o `player.exe` foi usado com janela real antes das correções (relato de 60 FPS, sem números e sem captura); **não** foi repetido
depois das correções, então a renderização no Windows **não** é declarada validada. Android **não** é declarado totalmente validado enquanto o encerramento pelo Voltar não for confirmado.
Nada de física, áudio, scripts, assets, `motor-app`, wgpu ou exportador.
