;; Primeiro script de teste: a cada passo recebe n colisões e zera a velocidade horizontal do corpo "para",
;; ignorando corpos sem velocidade (ler_numero devolve NaN para eles, ex.: paredes).
;; Eventos: n pares (para, outro) de i32 little-endian a partir do deslocamento 1024 da memória linear.
(module
  (import "env" "cmd" (func $cmd (param i32 i32 i32)))
  (import "env" "ler_numero" (func $ler (param i32 i32) (result f64)))
  (memory (export "mem") 1)
  (func (export "por_passo") (param $n i32)
    (local $i i32) (local $id i32) (local $v f64)
    (block $fim
      (loop $l
        (br_if $fim (i32.ge_u (local.get $i) (local.get $n)))
        (local.set $id
          (i32.load (i32.add (i32.const 1024) (i32.shl (local.get $i) (i32.const 3)))))
        (local.set $v (call $ler (local.get $id) (i32.const 2)))
        (if (f64.eq (local.get $v) (local.get $v))
          (then (call $cmd (i32.const 1) (local.get $id) (i32.const 0))))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $l)))))
