//! Modo celular no computador (`--celular LARGURAxALTURA`): janela no formato do aparelho, controles de toque sempre
//! visíveis, mouse no lugar do dedo e o direcional da tela acompanhando o teclado. Só as contas, sem SDL.

/// Menor e maior lado aceitos para a janela.
const LADO: std::ops::RangeInclusive<u32> = 160..=4096;

/// `"900x405"` -> `(900, 405)`.
pub fn ler_tamanho(texto: &str) -> Option<(u32, u32)> {
    let (l, a) = texto.split_once(['x', 'X'])?;
    let (l, a) = (l.trim().parse().ok()?, a.trim().parse().ok()?);
    (LADO.contains(&l) && LADO.contains(&a)).then_some((l, a))
}

/// Ponteiro do mouse -> ponto do dedo como o SDL o entregaria: dividido pela tela lógica quando o SDL a controla
/// (`caber`, `inteiro`, `expandir`) e pela janela nos modos com escala própria.
pub fn dedo_do_mouse(x: i32, y: i32, base: (f64, f64)) -> (f32, f32) {
    let eixo = |v: i32, t: f64| (f64::from(v) / t.max(1.0)).clamp(0.0, 1.0) as f32;
    (eixo(x, base.0), eixo(y, base.1))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tamanho_da_janela_do_aparelho() {
        assert_eq!(ler_tamanho("900x405"), Some((900, 405)));
        assert_eq!(ler_tamanho("405X900"), Some((405, 900)));
        for ruim in ["", "900", "900x", "0x400", "100x400", "900x99999", "axb"] {
            assert_eq!(ler_tamanho(ruim), None, "{ruim}");
        }
    }

    #[test]
    fn mouse_vira_dedo_normalizado_e_preso_a_tela() {
        assert_eq!(dedo_do_mouse(400, 225, (800.0, 450.0)), (0.5, 0.5));
        assert_eq!(dedo_do_mouse(-5, 999, (800.0, 450.0)), (0.0, 1.0));
    }
}
