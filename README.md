# motor-runtime

Runtime Rust do motor (privado por enquanto). Contém **só**: runtime, contratos JSON, testes, benchmarks e exemplos mínimos.
Não contém editor, rede social, credenciais nem lógica privada do produto.

- `contracts/` — `CONTRATO.md`, `cena-v1.schema.json` e `vetores/` (casos dourados gerados pelo motor JS legado).
- `crates/runtime-core` — `Cena`, `Entidade`, validação e serializer. Teste: `cargo test`.
- `examples/` — cena mínima. `benches/` — vazio até o 2º passo.

O repositório `motor` (JS) continua sendo a versão estável, o fallback e o oráculo dos vetores. Este aqui coexiste com ele.
Commite o `Cargo.lock` depois da primeira execução do CI.
