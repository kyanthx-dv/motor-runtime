//! Saída para o desenho sem JSON: um vetor plano de `f64`, três números por entidade com `Transform`
//! (`id`, `x`, `y`), na ordem de criação e com a mesma regra do `query` (durante o jogo, `Modelo` fica de fora).
//! O hospedeiro (wasm) entrega o ponteiro desse vetor e a página lê direto como `Float64Array`, sem copiar texto.

use crate::cena::Cena;

/// Números por entidade no vetor de posições.
pub const CAMPOS_POSICAO: usize = 3;

impl Cena {
    /// Reescreve `saida` com `[id, x, y, id, x, y, ...]`. Reaproveita a capacidade (sem alocar depois do aquecimento).
    pub fn quadro_posicoes(&self, saida: &mut Vec<f64>) {
        saida.clear();
        if self.sem_indice {
            for id in self.query(&["Transform"]) {
                if let Some((x, y)) = self.get(id).and_then(|e| e.transform) {
                    saida.extend_from_slice(&[id as f64, x, y]);
                }
            }
            return;
        }
        // Caminho rápido: uma passada pelas entidades com as máscaras do índice (mesma regra do `query`).
        let Some(&exigida) = self.nomes.get("Transform") else {
            return;
        };
        let exigida = 1u128 << exigida;
        let ocultar = if self.jogando {
            self.nomes.get("Modelo").map_or(0, |&b| 1u128 << b)
        } else {
            0
        };
        for e in self.entidades.values() {
            if e.mascara & ocultar == 0 && e.mascara & exigida == exigida {
                if let Some((x, y)) = e.transform {
                    saida.extend_from_slice(&[e.id as f64, x, y]);
                }
            }
        }
    }
}
