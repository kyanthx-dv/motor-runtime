#!/usr/bin/env python3
"""Junta as linhas JSON do bench JS e do Rust e imprime uma tabela markdown (mediana em ms e razão JS/Rust)."""
import json, sys

def ler(caminho):
    with open(caminho) as f:
        return {l["op"]: l for l in map(json.loads, (x for x in f if x.startswith("{")))}

js, rs = ler(sys.argv[1]), ler(sys.argv[2])
print("| operação | JS (ms, mediana) | Rust (ms, mediana) | JS ÷ Rust |")
print("|---|---:|---:|---:|")
for op, a in js.items():
    b = rs.get(op)
    if b:
        razao = a["mediana_ms"] / b["mediana_ms"] if b["mediana_ms"] else float("inf")
        print(f"| {op} | {a['mediana_ms']:.3f} | {b['mediana_ms']:.3f} | {razao:.1f}× |")
