// Teste da ponte com o .wasm de verdade (compilado para wasm32 no CI), chamado só por cópias de bytes.
// Prova a ABI e a semântica do módulo no motor wasm do Node (V8). NÃO prova o comportamento no navegador do
// aparelho: isso é a medição da página `examples/medicao/index.html` no Redmi.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const caminho = process.argv[2] ?? 'target/wasm32-unknown-unknown/release/runtime_wasm.wasm';
const mod = await WebAssembly.compile(readFileSync(caminho));
const imports = {};
for (const i of WebAssembly.Module.imports(mod)) {
  (imports[i.module] ??= {})[i.name] = () => 0;
}
const { exports: W } = await WebAssembly.instantiate(mod, imports);
const enc = new TextEncoder();
const dec = new TextDecoder();

function enviar(json) {
  const b = enc.encode(json);
  const p = W.reservar(b.length);
  new Uint8Array(W.memory.buffer, p, b.length).set(b); // vista recriada a cada chamada
  return b.length;
}
const saida = () => JSON.parse(dec.decode(new Uint8Array(W.memory.buffer, W.saida_ptr(), W.saida_len()).slice()));
const chamar = (json, f) => (enviar(json), f());
const valor = (id, campo) => {
  assert.equal(chamar(JSON.stringify({ id, comp: 'Transform', campo }), W.consultar), 0);
  return saida().valor;
};
const basica = () =>
  assert.equal(
    chamar(
      '[{"nome":"p","Transform":{"x":1.0,"y":2.0},"Velocity":{"vx":0.0,"vy":0.0},"Controller":{"aceleracao":600.0,"velMax":100.0}}]',
      W.iniciar,
    ),
    0,
  );

// 1) isolamento por cópias: sobrescrever a entrada depois da chamada não muda o estado; saída lida antes segue válida
basica();
const n = enviar('[{"op":"definir","id":1,"comp":"Transform","campo":"x","valor":42.5}]');
assert.equal(W.aplicar(), 0);
enviar('x'.repeat(n));
assert.equal(valor(1, 'x'), 42.5);
const antes = saida();
assert.equal(chamar('[]', W.aplicar), 0);
assert.equal(antes.valor, 42.5);

// 2) atômico: um comando inválido no fim impede o primeiro de ser aplicado
basica();
const lote = '[{"op":"definir","id":1,"comp":"Transform","campo":"x","valor":50.0},{"op":"definir","id":1,"comp":"Transform","campo":"nada","valor":1.0}]';
assert.equal(chamar(lote, W.aplicar), 2);
const r = saida();
assert.equal(r.ok, false);
assert.equal(r.codigo, 'comando_invalido');
assert.match(r.detalhe, /^comando 1:/);
assert.equal(valor(1, 'x'), 1);

// 3) entrada (eixos) move o jogador e um comando do convidado volta como evento
basica();
assert.equal(W.eixos(1, 0), 0);
assert.equal(W.avancar(3 / 60 + 1e-6), 3);
assert.ok(valor(1, 'x') > 1);
assert.equal(chamar('[{"op":"emitir","nome":"ola","dados":{"n":1}}]', W.aplicar), 0);
assert.equal(W.eventos(), 0);
assert.deepEqual(saida(), [['ola', { n: 1 }]]);

// 4) erros têm código estável
assert.equal(chamar('{nao e json', W.aplicar), 1);
console.log('ponte wasm: ok');
