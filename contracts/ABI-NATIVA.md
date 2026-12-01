# ABI nativa (`runtime-ffi`) — protótipo limitado

Status: **protótipo**. Mesma semântica da ponte WebAssembly (`runtime-wasm`; ver `CONTRATO.md`), **ABI própria e
documentada à parte**. Não assuma compatibilidade binária com a ponte wasm: a nativa usa handle opaco, ponteiro e
tamanho explícitos e copia a saída para um buffer de quem chama.

## Funções (versão da ABI: 1, `motor_abi_versao`)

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

Retornos: `0` ok, `1` JSON inválido, `2` recusado pelo núcleo (detalhe e código estável na saída), `3` sem cena,
`4` argumento inválido (ponteiro nulo), `5` pânico interno. `motor_avancar`: passos (>= 0), `-1` sem cena, `-2` delta
inválido, `-3` argumento inválido, `-5` pânico.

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
