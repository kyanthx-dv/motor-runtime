;; Script de carga TÍPICA (forma do custo, não um jogo real). Por passo:
;;  - lê a posição x dos corpos de até 4 colisões entregues (n pares (para, outro) de i32 a partir de 1024);
;;  - lê x, y e vx de 8 corpos fixos (ids 5..12) e reescreve o vx truncado em 4 deles (4 comandos).
;; Total: no máximo 8 + 24 = 32 leituras e 4 comandos (36 chamadas ao hospedeiro) por passo. Não zera nada: mexe pouco na dinâmica.
(module
  (import "env" "cmd" (func $cmd (param i32 i32 i32)))
  (import "env" "ler_numero" (func $ler (param i32 i32) (result f64)))
  (memory (export "mem") 1)
  (func (export "por_passo") (param $n i32)
    (local $i i32) (local $e i32) (local $id i32)
    (local.set $e (select (local.get $n) (i32.const 4) (i32.lt_u (local.get $n) (i32.const 4))))
    (block $fe
      (loop $le
        (br_if $fe (i32.ge_u (local.get $i) (local.get $e)))
        (drop (call $ler
          (i32.load (i32.add (i32.const 1024) (i32.shl (local.get $i) (i32.const 3)))) (i32.const 0)))
        (drop (call $ler
          (i32.load (i32.add (i32.const 1028) (i32.shl (local.get $i) (i32.const 3)))) (i32.const 0)))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $le)))
    (local.set $i (i32.const 0))
    (block $fl
      (loop $ll
        (br_if $fl (i32.ge_u (local.get $i) (i32.const 8)))
        (local.set $id (i32.add (local.get $i) (i32.const 5)))
        (drop (call $ler (local.get $id) (i32.const 0)))
        (drop (call $ler (local.get $id) (i32.const 1)))
        (if (i32.lt_u (local.get $i) (i32.const 4))
          (then (call $cmd (i32.const 1) (local.get $id)
                  (i32.trunc_sat_f64_s (call $ler (local.get $id) (i32.const 2)))))
          (else (drop (call $ler (local.get $id) (i32.const 2)))))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $ll)))))
