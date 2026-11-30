let n = 0;
export function iniciar() {
  n = 0;
}
export function passo(eventos) {
  n++;
  eventos.alterado = 99; // mexer na cópia não afeta o hospedeiro
  return [{ op: 'emitir', nome: 'contagem', dados: { n } }];
}
