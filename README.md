# motor-runtime

Runtime Rust do motor (privado por enquanto). Contém **só**: runtime, contratos JSON, testes, benchmarks e exemplos mínimos.
Não contém editor, rede social, credenciais nem lógica privada do produto.

- `contracts/` — `CONTRATO.md`, `cena-v1.schema.json` e `vetores/` (casos dourados gerados pelo motor JS legado).
- `crates/runtime-core` — `Cena`, `Entidade`, validação e serializer. Teste: `cargo test`.
- `examples/` — cena mínima. `benches/` — vazio até o 2º passo.

O repositório `motor` (JS) continua sendo a versão estável, o fallback e o oráculo dos vetores. Este aqui coexiste com ele.

## Benchmark (JS × Rust)
`motor/tests/bench-cena.js` e `crates/runtime-core/examples/bench_cena.rs` rodam o mesmo cenário (N entidades com Transform, Velocity, Attr e Pai)
e as mesmas operações: `create`, `query`, `find`, `destroy`+`flush` e serialização, separando construção/leitura de JSON das operações quentes.
O job `benchmark` do CI roda os dois no mesmo runner e publica a tabela no resumo da execução (números de runner compartilhado: ordem de grandeza, não precisão).
Localmente: `node ../motor/tests/bench-cena.js 20000 7` e `cargo run --release -p runtime-core --example bench_cena -- 20000 7`.

### Critérios de decisão (antes de tipar componentes)
1. Vetores 100% verdes e `vetores-em-dia` verde (o JS continua sendo o oráculo).
2. Só avançar para componentes tipados (`Transform`, `Velocity`) se o Rust mostrar ganho medido nas operações **quentes** (`query`, `find`, `destroy`+`flush`, `create`) e não só em JSON.
3. Ganho precisa se repetir no Android real (Redmi 13C) antes de trocar qualquer módulo do app. O JS segue como fallback.

### Primeira medição (CI, ubuntu-latest, N=20000, mediana de 7, 2026-11-27)
| operação | JS (ms, mediana) | Rust (ms, mediana) | JS ÷ Rust |
| create | 66.468 | 33.755 | 2.0× |
| query_todos | 14.867 | 35.724 | 0.4× |
| query_rara | 11.722 | 15.892 | 0.7× |
| find_inexistente | 5.975 | 0.946 | 6.3× |
| find_primeiro | 2.663 | 0.687 | 3.9× |
| destroy_flush_20_arvores | 21.153 | 118.068 | 0.2× |
| serializar_objeto | 92.433 | 31.243 | 3.0× |
| stringify_json | 21.408 | 14.384 | 1.5× |
| parse_json | 38.919 | 61.274 | 0.6× |
| carregar_objeto | 193.472 | 45.841 | 4.2× |

Leitura (Rust com `serde_json::Value`, sem tipar nada). O runner é compartilhado e ruidoso: numa execução anterior as perdas apareceram maiores (`query` ≈8× e `destroy`+`flush` ≈25× mais lentos), então vale a ordem de grandeza, não o número exato.
- **Perde** em `query` de todos (≈2,5×), `query_rara` (≈1,4×), `destroy`+`flush` (≈5,6×) e `parse_json` (≈1,6×; o `JSON.parse` do JS é nativo).
- **Ganha** em `create` (≈2×), `find` (≈4–6×), `serializar_objeto` (≈3×), `carregar_objeto` (≈4×) e `stringify_json` (≈1,5×).
- Causa provável das perdas: cada acesso a componente é uma busca em mapa com hash por texto (`Value`), e a cascata do `destroy` repete essa busca em toda passada. É exatamente o que tipar `Transform`/`Pai` e indexar componentes deve resolver.
- Conclusão: **ainda não há ganho geral**; o critério 2 não foi atingido. O próximo passo é um experimento pequeno (índice de componentes e `Pai` tipado) e nova medição, sem mexer no contrato.

### Segunda medição: hasher rápido, `Pai` tipado, índice de filhos, máscara de componentes e `flush` em lote (CI, mesmo cenário)
| operação | JS (ms, mediana) | Rust (ms, mediana) | JS ÷ Rust |
| create | 54.724 | 32.726 | 1.7× |
| query_todos | 15.870 | 0.729 | 21.8× |
| query_rara | 7.399 | 0.707 | 10.5× |
| find_inexistente | 3.703 | 0.349 | 10.6× |
| find_primeiro | 1.159 | 0.504 | 2.3× |
| destroy_flush_20_arvores | 9.878 | 0.768 | 12.9× |
| serializar_objeto | 41.029 | 28.997 | 1.4× |
| stringify_json | 11.533 | 18.036 | 0.6× |
| parse_json | 18.014 | 53.088 | 0.3× |
| carregar_objeto | 88.859 | 41.947 | 2.1× |

- Mesmo contrato: os 33 vetores continuam verdes, sem nenhuma mudança de comportamento.
- O Rust agora ganha em **todas as operações quentes** (`query` ≈10–20×, `find` ≈2–10×, `destroy`+`flush` ≈13×, `create` ≈2×). O critério 2 foi atingido para essas operações.
- Ainda perde só em `parse_json`/`stringify_json` (o `JSON` do JS é nativo). Carregar um save inteiro (parse + `carregar`) ficou parecido nos dois; o ganho viria de ler o JSON direto para estruturas tipadas, sem passar por `Value`.
- Falta o critério 3: repetir no Android real (Redmi 13C) antes de trocar qualquer módulo do app.

### Terceira medição: `Transform`/`Velocity` tipados + `para_cada_movel` (CI, mesmo cenário)
Antes de tipar (acessores sobre `Value`), `mover_60_quadros` levava ≈892 ms no Rust contra ≈57 ms no JS (≈15× mais lento). Isso justificou tipar.
| operação | JS (ms, mediana) | Rust (ms, mediana) | JS ÷ Rust |
| create | 57.502 | 39.142 | 1.5× |
| query_todos | 13.044 | 0.917 | 14.2× |
| query_rara | 7.413 | 0.862 | 8.6× |
| find_inexistente | 3.983 | 0.296 | 13.5× |
| find_primeiro | 1.334 | 0.530 | 2.5× |
| destroy_flush_20_arvores | 12.768 | 0.841 | 15.2× |
| mover_60_quadros | 78.447 | 1.742 | 45.0× |
| serializar_objeto | 87.807 | 31.044 | 2.8× |
| stringify_json | 19.654 | 20.298 | 1.0× |
| parse_json | 40.817 | 55.145 | 0.7× |
| carregar_objeto | 159.596 | 46.258 | 3.5× |

- Mesmo contrato: 33 vetores verdes, JSON idêntico (campos tipados voltam ao objeto em `para_json`). Diferença conhecida: o Rust grava `5.0` onde o JS grava `5`; para o JS é o mesmo número.
- `mover_60_quadros`: ≈45× mais rápido que o JS. Cuidado ao ler: o laço Rust percorre dados contíguos e tipados com uma closure, e o JS faz `query` + acesso a objetos; é o caso de uso real de cada um, mas não é o mesmo código.
- O que ainda perde: só `parse_json` (≈0,7×), porque o `JSON.parse` é nativo. Próxima ideia: ler o save direto para estruturas tipadas, sem passar por `Value`.
- Critério 3 continua aberto: nada disto foi medido no Android real. Para isso é preciso levar o runtime para o celular (wasm no WebView), o que é uma decisão de escopo.

### Medição no aparelho real (WebAssembly, 20000 entidades, mediana de 7, 2026-11-28)
Página de teste privada (fora do repositório) rodando o motor JS e o Rust compilado para wasm no mesmo aparelho. Razão = JS ÷ Rust (acima de 1, o Rust ganha).

| operação | Redmi 13C (WebView) JS / Rust ms | razão | PC (Windows) JS / Rust ms | razão |
|---|---|---:|---|---:|
| criar | 109 / 157 | 0,7× | 42,5 / 53,0 | 0,8× |
| query (todas) | 31,0 / 6,9 | 4,5× | 16,8 / 1,9 | 8,8× |
| query (rara) | 19,6 / 8,4 | 2,3× | 8,9 / 1,8 | 4,9× |
| buscar (não existe) | 7,1 / 9,0 | 0,8× | 2,7 / 0,8 | 3,4× |
| buscar (existe) | 4,0 / 2,4 | 1,7× | 5,1 / 0,8 | 6,4× |
| apagar 20 árvores | 92,1 / 4,9 | 18,8× | 26,9 / 1,5 | 17,9× |
| mover (60 quadros) | 181 / 33,9 | 5,3× | 81,0 / 5,7 | 14,2× |
| serializar | 110 / 116 | 0,95× | 30,4 / 39,2 | 0,8× |
| gerar texto JSON | 26,5 / 68,0 | 0,4× | 8,2 / 18,2 | 0,45× |
| ler texto JSON | 66,9 / 139 | 0,5× | 16,7 / 53,5 | 0,3× |
| carregar save | 236 / 159 | 1,5× | 70,7 / 52,4 | 1,35× |

Leitura:
- Critério 3 **parcialmente atendido**: no celular o Rust continua ganhando nas operações quentes (`query` 2–4×, `mover` ≈5×, `destroy`+`flush` ≈19×), mas bem menos que no CI (`mover` 45×). O wasm no WebView é mais lento que o Rust nativo e que o PC.
- Perde em criar entidades, em texto JSON (`parse`/`stringify`) e, no celular, em `find` de nome inexistente. Carregar um save inteiro ainda ganha (1,5×).
- **Esta medição roda tudo dentro do wasm.** Se o JS do jogo chamar o Rust entidade por entidade, o custo de cruzar a fronteira JS↔wasm pode apagar o ganho. O ganho só existe se o Rust for dono do laço inteiro (cena + sistemas), não só da `Cena`.
- Em cenas pequenas (centenas de entidades) o JS já é rápido; o gargalo medido antes no celular era o desenho (pixels), não a lógica.

### Física/passo (CI, ubuntu-latest, Node × Rust nativo, 120 passos completos, mediana de 5)

Mesma cena nos dois lados (paredes, rampa poligonal, zona sensor e N bolas/caixas determinísticas), `Engine.passo` do JS contra `Cena::passo` do Rust. Antes de comparar tempo, o CI exige que as posições finais de 60 corpos após 300 passos batam em 1e-9 (deu 0 px); isso falha o CI. Velocidade nunca falha o CI.

| corpos | JS (ms) | Rust (ms) | JS ÷ Rust |
|---:|---:|---:|---:|
| 60 | 35,8 | 10,2 | 3,5× |
| 150 | 177,2 | 44,3 | 4,0× |
| 300 | 546,1 | 131,7 | 4,1× |
| 600 | 2157,2 | 542,0 | 4,0× |

Com 300 corpos e 600 passos as posições divergem (23,9 px nesta rodada): colisões em cadeia amplificam diferenças de arredondamento (`hypot`) entre as linguagens. É informativo, não critério. Runner compartilhado é ruidoso: vale a ordem de grandeza (cerca de 4×). WebAssembly e aparelho real não estão nesta tabela. O custo é quadrático nos dois lados (todos os pares); a grade espacial é o próximo passo e será comparada com esta linha de base.

### Grade espacial na física (CI, só Rust: modo automático × varredura de todos os pares)

A grade só poda pares; o resultado é idêntico ao da varredura completa (teste bit a bit em cenas aleatórias). Medido no CI (mediana de 5):

| cena | corpos | varredura completa (ms) | automático (ms) | ganho |
|---|---:|---:|---:|---:|
| densa (120 passos) | 300 | 157,9 | 156,9 | 1,0× |
| densa (120 passos) | 600 | 640,6 | 650,6 | 1,0× |
| esparsa (60 passos) | 600 | 100,0 | 29,3 | 3,4× |
| esparsa (60 passos) | 2000 | 959,5 | 102,5 | 9,4× |

A grade **não ajuda** num monte denso de corpos (a cena do benchmark acima), onde quase todo corpo tem muitos vizinhos; numa primeira versão ela até deixava essa cena cerca de 20% mais lenta, por isso o modo `Auto` só a liga quando a vizinhança média é pequena (menos de 5% dos corpos) e reavalia a cada 20 passos. Com corpos espalhados o ganho é grande e cresce com o número de corpos. "Esparsa" = corpos num quadrado grande sem gravidade; "densa" = a cena do monte no chão. Números de runner compartilhado variam entre execuções (em desenvolvimento local deu 2,8× e 4,2× nas cenas esparsas).

## Ponte WebAssembly e medição de mensagens

- `crates/runtime-wasm`: ponte mínima (`reservar`, `iniciar`, `eixos`, `avancar`, `eventos`, `aplicar`, `consultar`); tudo atravessa por cópias em buffers do módulo.
- Reproduzir: `cargo test --locked --workspace` (inclui a ponte chamada nativamente) e
  `cargo build --locked -p runtime-wasm --target wasm32-unknown-unknown --release && node crates/runtime-wasm/tests/ponte.mjs target/wasm32-unknown-unknown/release/runtime_wasm.wasm` (módulo real no motor wasm do Node; não é prova do navegador do aparelho).
- Protótipo do limite rígido (Worker com prazo): `node examples/convidado/teste.mjs`.
- Medição de mensagens no aparelho: abrir `examples/medicao/index.html` num navegador (ou a versão publicada como página privada), tocar em **Medir** e copiar o resultado.

## ABI nativa (Android/FFI) — protótipo

`crates/runtime-ffi`: ABI C com handle opaco (documentada em `contracts/ABI-NATIVA.md`, separada da ponte wasm). A CI compila
`aarch64-linux-android` e publica o harness `medir`. Medição no aparelho: `./medir` ou `./medir --ritmo` (Termux/adb). Par em
WebAssembly: `node examples/ffi/medir.mjs <runtime_wasm.wasm> [--ritmo]`.
