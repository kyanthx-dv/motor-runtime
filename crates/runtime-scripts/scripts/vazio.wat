;; Script vazio: não lê nada e não emite comandos. Mede só o custo fixo de ter um script por passo
;; (instantâneo, entrega de eventos, chamada ao convidado, lote vazio).
(module
  (import "env" "cmd" (func $cmd (param i32 i32 i32)))
  (import "env" "ler_numero" (func $ler (param i32 i32) (result f64)))
  (memory (export "mem") 1)
  (func (export "por_passo") (param $n i32)))
