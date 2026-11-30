let n = 0;
export function iniciar() {
  n = 0;
}
export function passo(eventos) {
  if (eventos.trava) for (;;);
  n++;
  return [{ op: 'emitir', nome: 'contagem', dados: { n } }];
}
