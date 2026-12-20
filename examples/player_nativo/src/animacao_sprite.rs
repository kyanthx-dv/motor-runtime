//! Folha de sprites animada: o `Sprite` ganha `quadro {w,h}` (tamanho de um quadro, em pixels da imagem) e o
//! quadro mostrado vem do componente `Animacao` da entidade: coluna = `quadro`, linha = `linha`.
//! O runtime só avança esses números (`Cena::animacao`); aqui eles viram o recorte da imagem.

use crate::render::Recorte;
use runtime_core::Entidade;

/// Divisão de uma imagem em quadros iguais.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Folha {
    pub quadro_w: u32,
    pub quadro_h: u32,
    pub colunas: u32,
    pub linhas: u32,
}

impl Folha {
    /// `largura`/`altura` da imagem; `quadro_*` o tamanho de um quadro. Sobras na borda são ignoradas.
    pub fn nova(largura: u32, altura: u32, quadro_w: u32, quadro_h: u32) -> Result<Folha, String> {
        if quadro_w == 0 || quadro_h == 0 {
            return Err("Sprite.quadro precisa ter w e h maiores que 0".into());
        }
        if quadro_w > largura || quadro_h > altura {
            return Err(format!(
                "Sprite.quadro {quadro_w}x{quadro_h} não cabe na imagem {largura}x{altura}"
            ));
        }
        Ok(Folha {
            quadro_w,
            quadro_h,
            colunas: largura / quadro_w,
            linhas: altura / quadro_h,
        })
    }

    /// Recorte da coluna/linha pedidas. Valores fora da folha (ou inválidos) ficam presos no último quadro,
    /// então uma animação mal configurada nunca lê fora da imagem.
    pub fn recorte(&self, coluna: f64, linha: f64) -> Recorte {
        let c = indice(coluna, self.colunas);
        let l = indice(linha, self.linhas);
        Recorte {
            x: (c * self.quadro_w) as i32,
            y: (l * self.quadro_h) as i32,
            w: self.quadro_w,
            h: self.quadro_h,
        }
    }
}

fn indice(v: f64, n: u32) -> u32 {
    if !v.is_finite() || v < 0.0 {
        0
    } else {
        (v as u32).min(n.saturating_sub(1))
    }
}

/// `(coluna, linha)` atuais da `Animacao` da entidade; `(0, 0)` se ela não tiver animação.
pub fn quadro_atual(ent: &Entidade) -> (f64, f64) {
    let Some(a) = ent.componente("Animacao") else {
        return (0.0, 0.0);
    };
    let num = |k: &str| a.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
    (num("quadro"), num("linha"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn divide_a_imagem_em_quadros() {
        let f = Folha::nova(128, 64, 32, 32).unwrap();
        assert_eq!((f.colunas, f.linhas), (4, 2));
        assert_eq!(
            f.recorte(2.0, 1.0),
            Recorte {
                x: 64,
                y: 32,
                w: 32,
                h: 32
            }
        );
    }

    #[test]
    fn sobra_na_borda_e_ignorada() {
        let f = Folha::nova(100, 40, 32, 32).unwrap();
        assert_eq!((f.colunas, f.linhas), (3, 1));
    }

    #[test]
    fn quadro_fora_da_folha_fica_preso_no_ultimo() {
        let f = Folha::nova(64, 32, 32, 32).unwrap();
        assert_eq!(f.recorte(9.0, 9.0).x, 32);
        assert_eq!(f.recorte(9.0, 9.0).y, 0);
        assert_eq!(f.recorte(-1.0, f64::NAN).x, 0);
    }

    #[test]
    fn quadro_invalido_e_recusado() {
        assert!(Folha::nova(64, 64, 0, 32).is_err());
        assert!(Folha::nova(16, 64, 32, 32).is_err());
        assert!(Folha::nova(64, 16, 32, 32).is_err());
    }
}
