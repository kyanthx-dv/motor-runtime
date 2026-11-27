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
