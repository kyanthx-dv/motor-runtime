//! Interpolação só visual: o jogo simula em passo fixo (1/60 s) e o desenho mistura a posição do passo anterior com a do
//! passo atual usando a sobra do acumulador (`Relogio::fracao()`). Nada aqui escreve na cena: o estado do jogo não muda.
//! Sem SDL: testável em qualquer lugar.

/// Deslocamento (em pixels lógicos) a partir do qual se considera teleporte (entidade recriada ou movida de vez):
/// nesse caso não há interpolação, para não desenhar um "risco" atravessando a tela.
pub const LIMITE_TELEPORTE: f64 = 100.0;

/// Posições (x, y) do passo anterior, na mesma ordem de `Cena::posicoes()`.
#[derive(Default)]
pub struct Anterior {
    v: Vec<(f64, f64)>,
}

impl Anterior {
    /// Guarda as posições de ANTES de um passo (reaproveita o vetor).
    pub fn guardar<I: Iterator<Item = (f64, f64)>>(&mut self, atuais: I) {
        self.v.clear();
        self.v.extend(atuais);
    }

    /// Esquece tudo (cena nova): até o próximo passo, o desenho usa só a posição atual.
    pub fn limpar(&mut self) {
        self.v.clear();
    }

    /// Posição a desenhar da entidade `i`, dado onde ela está agora e `t` (0 = passo anterior, 1 = atual).
    pub fn posicao(&self, i: usize, atual: (f64, f64), t: f64) -> (f64, f64) {
        match self.v.get(i) {
            Some(&a) => misturar(a, atual, t),
            None => atual,
        }
    }
}

/// Mistura linear de `a` (anterior) com `b` (atual); `t` é limitado a 0..=1. Teleporte: devolve `b`.
pub fn misturar(a: (f64, f64), b: (f64, f64), t: f64) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    if !(dx.is_finite() && dy.is_finite())
        || dx * dx + dy * dy > LIMITE_TELEPORTE * LIMITE_TELEPORTE
    {
        return b;
    }
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    (a.0 + dx * t, a.1 + dy * t)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn extremos_e_meio() {
        let (a, b) = ((10.0, 20.0), (12.0, 20.0));
        assert_eq!(misturar(a, b, 0.0), a);
        assert_eq!(misturar(a, b, 1.0), b);
        assert_eq!(misturar(a, b, 0.5), (11.0, 20.0));
    }

    #[test]
    fn t_fora_de_0_a_1_e_limitado() {
        let (a, b) = ((0.0, 0.0), (2.0, 2.0));
        assert_eq!(misturar(a, b, -3.0), a);
        assert_eq!(misturar(a, b, 9.0), b);
        assert_eq!(misturar(a, b, f64::NAN), b);
    }

    #[test]
    fn teleporte_nao_e_interpolado() {
        let (a, b) = ((0.0, 0.0), (500.0, 0.0));
        assert_eq!(misturar(a, b, 0.5), b);
        assert_eq!(misturar(a, (f64::NAN, 0.0), 0.5).0.is_nan(), true);
    }

    #[test]
    fn sem_anterior_usa_a_posicao_atual() {
        let mut ant = Anterior::default();
        assert_eq!(ant.posicao(0, (5.0, 6.0), 0.5), (5.0, 6.0));
        ant.guardar([(1.0, 1.0)].into_iter());
        assert_eq!(ant.posicao(0, (3.0, 1.0), 0.5), (2.0, 1.0));
        // entidade a mais que o anterior (não deveria ocorrer): usa a atual
        assert_eq!(ant.posicao(1, (9.0, 9.0), 0.5), (9.0, 9.0));
        ant.limpar();
        assert_eq!(ant.posicao(0, (3.0, 1.0), 0.5), (3.0, 1.0));
    }

    /// Movimento lento (0,2 px por passo) desenhado em 3 quadros por passo fica suave: sem saltos maiores que ~0,07 px,
    /// e o estado simulado (posições dos passos) não depende da interpolação.
    #[test]
    fn movimento_lento_fica_suave_sem_mudar_o_estado() {
        let passo = 0.2;
        let mut estado = (100.0, 50.0); // posição do jogo, só avança em passo fixo
        let mut ant = Anterior::default();
        let mut desenhadas = Vec::new();
        for _ in 0..10 {
            ant.guardar(std::iter::once(estado));
            estado.0 += passo;
            for k in 0..3 {
                let t = k as f64 / 3.0;
                desenhadas.push(ant.posicao(0, estado, t).0);
            }
        }
        assert!((estado.0 - 102.0).abs() < 1e-9);
        let maior_salto = desenhadas
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f64::max);
        assert!(maior_salto < 0.14, "{maior_salto}");
        assert!(desenhadas.windows(2).all(|w| w[1] >= w[0] - 1e-12)); // nunca volta
    }
}
