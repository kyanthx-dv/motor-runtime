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
