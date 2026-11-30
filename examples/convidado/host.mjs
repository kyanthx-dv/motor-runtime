// Protótipo do limite rígido de execução: o convidado roda num Worker e o hospedeiro o encerra (terminate)
// se ele não responder dentro do prazo. As mensagens são cópias (structured clone): o convidado nunca vê a
// memória do núcleo, e os comandos só existem se a resposta chegar inteira (saída atômica).
// Em Node usa worker_threads; no navegador é o mesmo desenho com `new Worker(url, { type: 'module' })`.
import { Worker } from 'node:worker_threads';

export class Convidado {
  constructor({ arquivo, limiteMs = 50, maxFalhas = 3, janelaMs = 10000 }) {
    this.arquivo = arquivo;
    this.limiteMs = limiteMs;
    this.maxFalhas = maxFalhas;
    this.janelaMs = janelaMs;
    this.falhas = [];
    this.reinicios = 0;
    this.desativado = false;
    this.w = null;
  }

  _criar() {
    this.w = new Worker(new URL('./worker.mjs', import.meta.url), { workerData: { arquivo: this.arquivo } });
    this.w.on('error', () => {});
  }

  _perguntar(msg, limiteMs) {
    return new Promise((resolve) => {
      const w = this.w;
      const fim = (r) => {
        clearTimeout(t);
        w.off('message', aoReceber);
        w.off('error', aoErro);
        resolve(r);
      };
      const aoReceber = (m) => fim({ ok: true, m });
      const aoErro = (e) => fim({ ok: false, motivo: 'erro', detalhe: String(e && e.message) });
      const t = setTimeout(() => fim({ ok: false, motivo: 'tempo' }), limiteMs);
      w.on('message', aoReceber);
      w.on('error', aoErro);
      w.postMessage(msg);
    });
  }

  async _garantir() {
    if (this.w) return true;
    this._criar();
    const r = await this._perguntar({ tipo: 'iniciar' }, Math.max(this.limiteMs, 1000));
    if (!r.ok) {
      await this._matar();
      return false;
    }
    return true;
  }

  async _matar() {
    if (this.w) {
      const w = this.w;
      this.w = null;
      await w.terminate();
    }
  }

  _falha(motivo) {
    const agora = Date.now();
    this.falhas = this.falhas.filter((t) => agora - t < this.janelaMs);
    this.falhas.push(agora);
    if (this.falhas.length >= this.maxFalhas) this.desativado = true;
    return { ok: false, motivo, desativado: this.desativado };
  }

  // Entrega um lote de eventos; devolve { ok: true, comandos } ou { ok: false, motivo } (nunca comandos parciais).
  async eventos(lote) {
    if (this.desativado) return { ok: false, motivo: 'desativado', desativado: true };
    if (!(await this._garantir())) return this._falha('erro');
    const r = await this._perguntar({ tipo: 'eventos', lote }, this.limiteMs);
    if (r.ok && r.m.tipo === 'comandos') return { ok: true, comandos: r.m.comandos };
    // Falhou (prazo ou exceção): descarta tudo, encerra o worker e o próximo uso recomeça do zero.
    const motivo = r.ok ? 'erro' : r.motivo;
    await this._matar();
    this.reinicios++;
    return this._falha(motivo);
  }

  async fechar() {
    await this._matar();
  }
}
