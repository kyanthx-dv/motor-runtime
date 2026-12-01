// Par WebAssembly de `crates/runtime-ffi/examples/medir.rs`: MESMA cena (examples/ffi/cena.json), mesma sequência
// (avançar 1 passo + eventos + lote de comandos, 5 passos por quadro), mesmo formato de saída.
//   node examples/ffi/medir.mjs [caminho/runtime_wasm.wasm] [--ritmo] [--amostras N]
// Roda no V8 do Node (computador, ou Termux no celular). NÃO é o WebView do aparelho e não inclui o Worker:
// é a chamada direta ao módulo wasm, a comparação mais justa com a chamada FFI nativa.
import { readFileSync } from 'node:fs';
import { performance } from 'node:perf_hooks';
import { setTimeout as dormir } from 'node:timers/promises';

const args = process.argv.slice(2);
const ritmo = args.includes('--ritmo');
const iN = args.indexOf('--amostras');
const N = iN >= 0 ? Number(args[iN + 1]) : 600;
const caminho = args.find((a) => a.endsWith('.wasm')) ?? 'target/wasm32-unknown-unknown/release/runtime_wasm.wasm';
const cena = readFileSync(new URL('./cena.json', import.meta.url), 'utf8');

const mod = await WebAssembly.compile(readFileSync(caminho));
const imports = {};
for (const i of WebAssembly.Module.imports(mod)) (imports[i.module] ??= {})[i.name] = () => 0;
const { exports: W } = await WebAssembly.instantiate(mod, imports);
const enc = new TextEncoder();
const DT = 1 / 60;
const QUADRO = 1000 / 60;

function enviar(json) {
  const b = enc.encode(json);
  const p = W.reservar(b.length);
  new Uint8Array(W.memory.buffer, p, b.length).set(b); // vista recriada a cada chamada
}
const copiarSaida = () => new Uint8Array(W.memory.buffer, W.saida_ptr(), W.saida_len()).slice();

const pct = (v, p) => [...v].sort((a, b) => a - b)[Math.min(v.length - 1, Math.floor(p * v.length))];
const f = (x) => x.toFixed(3);
function linha(nome, v, un, aq) {
  return `${nome}: n ${v.length} p50 ${f(pct(v, 0.5))} p95 ${f(pct(v, 0.95))} p99 ${f(pct(v, 0.99))} max ${f(Math.max(...v))} ${un} (aquecimento max ${f(aq)} ${un})\n`;
}
function lote(k) {
  const ops = [];
  for (let i = 0; i < k; i++) {
    ops.push(`{"op":"definir","id":${5 + ((i * 7) % 200)},"comp":"Velocity","campo":"vx","valor":${(i % 7) - 3}.0}`);
  }
  return `[${ops.join(',')}]`;
}
function novo() {
  enviar(cena);
  if (W.iniciar() !== 0) throw new Error('iniciar falhou');
}
function passo(l, acc) {
  if (W.avancar(DT + 1e-9) !== 1) throw new Error('esperava 1 passo');
  if (W.eventos() !== 0) throw new Error('eventos falhou');
  acc.bytes += copiarSaida().length;
  enviar(l);
  if (W.aplicar() !== 0) throw new Error('aplicar falhou');
}

async function quadros(k) {
  novo();
  const l = lote(k);
  const acc = { bytes: 0 };
  const aquec = 60;
  const trab = [];
  const atraso = [];
  let aq = 0;
  const t0 = performance.now();
  for (let i = 0; i < aquec + N; i++) {
    if (ritmo) {
      const espera = t0 + QUADRO * i - performance.now();
      if (espera > 0) await dormir(espera);
    }
    const ini = performance.now();
    for (let s = 0; s < 5; s++) passo(l, acc);
    const dur = performance.now() - ini;
    if (i < aquec) aq = Math.max(aq, dur);
    else {
      trab.push(dur);
      if (ritmo) atraso.push(Math.max(0, ini - (t0 + QUADRO * i)));
    }
  }
  const acima = (lim) => trab.filter((x) => x > lim).length;
  let s = linha(`quadro de 5 passos${ritmo ? ' a 60 Hz' : ' sem ritmo'}, ${k} comandos por passo`, trab, 'ms', aq);
  s += `    quadros >16,7 ms: ${acima(16.7)}, >20 ms: ${acima(20)}, >33 ms: ${acima(33.4)} de ${trab.length}; eventos lidos (bytes/quadro): ${Math.floor(acc.bytes / (aquec + N))}\n`;
  if (ritmo) s += linha('    atraso para acordar (início real - agendado)', atraso, 'ms', 0);
  return s;
}

let out = `Medição WebAssembly direta (runtime-wasm, sem Worker), ${N} amostras de quadro\nAlvo: ${process.arch}-${process.platform} | Node ${process.version}\nCena: ${cena.length} bytes de JSON\n`;

novo();
let v = [];
let aq = 0;
for (let i = 0; i < 1200; i++) {
  const a = performance.now();
  for (let j = 0; j < 1000; j++) W.eixos(0, 0);
  const ns = ((performance.now() - a) * 1e6) / 1000;
  if (i < 200) aq = Math.max(aq, ns);
  else v.push(ns);
}
out += linha('chamada FFI vazia (eixos), média por chamada em lotes de 1000', v, 'ns', aq);

const q = '{"id":5,"comp":"Transform","campo":"x"}';
v = [];
aq = 0;
for (let i = 0; i < 20200; i++) {
  const a = performance.now();
  enviar(q);
  W.consultar();
  copiarSaida();
  const us = (performance.now() - a) * 1000;
  if (i < 200) aq = Math.max(aq, us);
  else v.push(us);
}
out += linha('consulta pequena (consultar + cópia da saída)', v, 'µs', aq);

v = [];
aq = 0;
for (let i = 0; i < 2200; i++) {
  const a = performance.now();
  const r = W.avancar(DT + 1e-9);
  const d = performance.now() - a;
  if (r !== 1) throw new Error('esperava 1 passo');
  if (i < 200) aq = Math.max(aq, d);
  else v.push(d);
}
out += linha('um passo (avancar, cena de 200 corpos)', v, 'ms', aq);

out += await quadros(2);
out += await quadros(20);
out += 'Referência: quadro a 60 fps = 16,7 ms.';
console.log(out);
