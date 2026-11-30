import { parentPort, workerData } from 'node:worker_threads';

const guest = await import(new URL(workerData.arquivo, import.meta.url));
parentPort.on('message', (msg) => {
  if (msg.tipo === 'iniciar') {
    if (guest.iniciar) guest.iniciar();
    parentPort.postMessage({ tipo: 'pronto' });
  } else if (msg.tipo === 'eventos') {
    try {
      parentPort.postMessage({ tipo: 'comandos', comandos: guest.passo(msg.lote) });
    } catch (e) {
      parentPort.postMessage({ tipo: 'erro', detalhe: String(e && e.message) });
    }
  }
});
