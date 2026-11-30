import assert from 'node:assert/strict';
import { Convidado } from './host.mjs';

const n = (r) => r.comandos[0].dados.n;

// 1) convidado normal: estado do script persiste entre chamadas e a entrada é copiada
{
  const c = new Convidado({ arquivo: './guest-contador.mjs' });
  const lote = { x: 1 };
  assert.equal(n(await c.eventos(lote)), 1);
  assert.equal(n(await c.eventos(lote)), 2);
  assert.equal(lote.alterado, undefined, 'o convidado só mexe numa cópia');
  await c.fechar();
}

// 2) laço infinito: encerrado no prazo, sem comandos parciais; o estado do script é perdido e ele recomeça
{
  const c = new Convidado({ arquivo: './guest-trava.mjs', limiteMs: 100 });
  assert.equal(n(await c.eventos({})), 1);
  assert.equal(n(await c.eventos({})), 2);
  const t0 = Date.now();
  const r = await c.eventos({ trava: true });
  const gasto = Date.now() - t0;
  assert.equal(r.ok, false);
  assert.equal(r.motivo, 'tempo');
  assert.equal(r.comandos, undefined, 'saída atômica: nada parcial');
  assert.ok(gasto < 1500, `encerrou em ${gasto} ms`);
  assert.equal(n(await c.eventos({})), 1, 'estado do script recomeça do zero');
  assert.equal(c.reinicios, 1);
  await c.fechar();
}

// 3) reincidência: após 3 falhas na janela o script é desativado
{
  const c = new Convidado({ arquivo: './guest-trava.mjs', limiteMs: 60, maxFalhas: 3 });
  for (let i = 0; i < 3; i++) await c.eventos({ trava: true });
  assert.equal(c.desativado, true);
  const r = await c.eventos({});
  assert.deepEqual([r.ok, r.motivo], [false, 'desativado']);
  await c.fechar();
}
console.log('convidado: ok');
