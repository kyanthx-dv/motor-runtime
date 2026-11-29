#!/usr/bin/env python3
"""Compara o benchmark de física JS x Rust. Falha (exit 1) SÓ se as posições da cena de equivalência (60 corpos, 300 passos)
diferirem mais que 1e-9. Velocidade nunca falha o CI (runner compartilhado é ruidoso). A divergência com 300 corpos é informativa."""
import json, sys

def ler(caminho):
    with open(caminho) as f:
        return {l["op"]: l for l in map(json.loads, (x for x in f if x.startswith("{")))}

def maior_diferenca(a, b):
    if len(a) != len(b):
        return float("inf")
    m = 0.0
    for (ia, xa, ya), (ib, xb, yb) in zip(a, b):
        if ia != ib:
            return float("inf")
        m = max(m, abs(xa - xb), abs(ya - yb))
    return m

js, rs = ler(sys.argv[1]), ler(sys.argv[2])

# Toda medição esperada precisa existir nos DOIS lados; senão a linha de base ficaria incompleta sem ninguém notar.
ESPERADAS = ["equivalencia", "divergencia"] + ["fisica_%d" % n for n in (60, 150, 300, 600)]
EXTRAS_RUST = ["%s_%d_%s" % (f, n, m) for f, ns in (("densa", (300, 600)), ("esparsa", (600, 2000))) for n in ns for m in ("auto", "bruta")]
faltam = [("JS", op) for op in ESPERADAS if op not in js] + [("Rust", op) for op in ESPERADAS + EXTRAS_RUST if op not in rs]
for op in ESPERADAS:
    for lado, d in (("JS", js), ("Rust", rs)):
        if op.startswith("fisica_") and op in d and "mediana_ms" not in d[op]:
            faltam.append((lado, op + " (sem mediana_ms)"))
if faltam:
    print("**FALHOU:** medições ausentes: " + ", ".join("%s:%s" % f for f in faltam))
    sys.exit(1)
eq = maior_diferenca(js["equivalencia"]["posicoes"], rs["equivalencia"]["posicoes"])
dv = maior_diferenca(js["divergencia"]["posicoes"], rs["divergencia"]["posicoes"])
print("**Equivalência** (60 corpos, 300 passos): maior diferença de posição = %.3g px (limite 1e-9) → %s" % (eq, "OK" if eq <= 1e-9 else "FALHOU"))
print("**Divergência informativa** (300 corpos, 600 passos): %.3g px (colisões em cadeia amplificam arredondamentos; não é critério)" % dv)
print()
print("Tempo de 120 passos completos (mediana de repetições, ms; menor é melhor):")
print()
print("| corpos | JS (ms) | Rust (ms) | JS ÷ Rust |")
print("|---:|---:|---:|---:|")
for op, a in js.items():
    if op.startswith("fisica_") and op in rs:
        b = rs[op]
        print(f"| {a['n']} | {a['mediana_ms']:.1f} | {b['mediana_ms']:.1f} | {a['mediana_ms'] / b['mediana_ms']:.1f}× |")
print()
print("Física em Rust: modo automático (usa grade espacial só em cena esparsa) x varredura de todos os pares (resultados idênticos; menor é melhor):")
print()
print("| cena | corpos | varredura completa (ms) | automático (ms) | ganho |")
print("|---|---:|---:|---:|---:|")
for fam, ns in (("densa", (300, 600)), ("esparsa", (600, 2000))):
    for n in ns:
        b, g = rs["%s_%d_bruta" % (fam, n)]["mediana_ms"], rs["%s_%d_auto" % (fam, n)]["mediana_ms"]
        print(f"| {fam} ({'120' if fam == 'densa' else '60'} passos) | {n} | {b:.1f} | {g:.1f} | {b / g:.1f}× |")
print()
print("Medido em Node (JS) e em Rust nativo no mesmo runner. WebAssembly e aparelho real são medidos à parte e não entram aqui.")
sys.exit(0 if eq <= 1e-9 else 1)
