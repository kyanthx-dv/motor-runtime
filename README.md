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
