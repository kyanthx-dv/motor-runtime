//! Relógio de passo fixo com acumulador. Sem SDL: testável em qualquer lugar.
//!
//! `acc += dt_real; enquanto acc >= dt_fixo (e passos < máximo) { passo; acc -= dt_fixo }`.
//! Se mesmo assim sobrar mais de um passo (aparelho lento demais), o atraso é DESCARTADO e o quadro é marcado
//! como saturado: recuperar tempo atrasado gastaria mais tempo ainda ("espiral da morte").

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quadro {
    /// Passos fixos a executar neste quadro.
    pub passos: u32,
    /// Verdadeiro se o limite de passos foi atingido e o atraso excedente foi descartado.
    pub saturado: bool,
}

#[derive(Debug, Clone)]
pub struct Relogio {
    dt_fixo: f64,
    max_passos: u32,
    max_real: f64,
    acc: f64,
    /// Quantidade de quadros saturados desde o início (ou desde `zerar`).
    pub saturados: u64,
    /// Soma, em segundos, do atraso descartado.
    pub descartado: f64,
}

impl Relogio {
    pub fn novo(dt_fixo: f64, max_passos: u32, max_real: f64) -> Self {
        assert!(dt_fixo > 0.0 && max_passos > 0 && max_real > 0.0);
        Self {
            dt_fixo,
            max_passos,
            max_real,
            acc: 0.0,
            saturados: 0,
            descartado: 0.0,
        }
    }

    pub fn dt_fixo(&self) -> f64 {
        self.dt_fixo
    }

    pub fn max_passos(&self) -> u32 {
        self.max_passos
    }

    /// Sobra do acumulador como fração do passo (0 a 1), útil para interpolar o desenho no futuro.
    pub fn fracao(&self) -> f64 {
        (self.acc / self.dt_fixo).clamp(0.0, 1.0)
    }

    pub fn zerar(&mut self) {
        self.acc = 0.0;
        self.saturados = 0;
        self.descartado = 0.0;
    }

    /// Consome `real` segundos de tempo real e diz quantos passos fixos rodar.
    pub fn quadro(&mut self, real: f64) -> Quadro {
        let real = if real.is_finite() {
            real.clamp(0.0, self.max_real)
        } else {
            0.0
        };
        self.acc += real;
        let mut passos = 0;
        while self.acc >= self.dt_fixo && passos < self.max_passos {
            self.acc -= self.dt_fixo;
            passos += 1;
        }
        let saturado = self.acc >= self.dt_fixo;
        if saturado {
            self.descartado += self.acc;
            self.acc = 0.0;
            self.saturados += 1;
        }
        Quadro { passos, saturado }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const DT: f64 = 1.0 / 60.0;

    #[test]
    fn um_quadro_normal_roda_um_passo() {
        let mut r = Relogio::novo(DT, 4, 0.25);
        assert_eq!(
            r.quadro(DT),
            Quadro {
                passos: 1,
                saturado: false
            }
        );
        assert_eq!(r.saturados, 0);
    }

    #[test]
    fn quadros_lentos_rodam_varios_passos_sem_saturar() {
        let mut r = Relogio::novo(DT, 4, 0.25);
        let (mut passos, mut real) = (0u32, 0.0f64);
        for _ in 0..120 {
            let q = r.quadro(1.0 / 30.0);
            assert!(!q.saturado);
            assert_eq!(q.passos, 2);
            passos += q.passos;
            real += 1.0 / 30.0;
        }
        // Sem saturação o tempo simulado acompanha o tempo real (menos a sobra do acumulador).
        assert!((passos as f64 * DT - real).abs() < DT);
    }

    #[test]
    fn display_rapido_pode_ter_quadros_sem_passo() {
        let mut r = Relogio::novo(DT, 4, 0.25);
        let passos: u32 = (0..144).map(|_| r.quadro(1.0 / 144.0).passos).sum();
        assert!((59..=61).contains(&passos), "{passos}");
    }

    #[test]
    fn atraso_grande_e_limitado_e_descartado() {
        let mut r = Relogio::novo(DT, 4, 0.25);
        let q = r.quadro(0.1); // seriam 6 passos
        assert_eq!(
            q,
            Quadro {
                passos: 4,
                saturado: true
            }
        );
        assert_eq!(r.saturados, 1);
        assert!(r.descartado > DT && r.descartado < 3.0 * DT);
        // Nada fica acumulado: o próximo quadro normal volta a rodar 1 passo.
        assert_eq!(r.quadro(DT).passos, 1);
    }

    #[test]
    fn pausa_longa_e_cortada_pelo_tempo_maximo() {
        let mut r = Relogio::novo(DT, 4, 0.25);
        let q = r.quadro(30.0); // app voltou de 30 s em segundo plano
        assert_eq!(q.passos, 4);
        assert!(q.saturado);
        assert!(r.descartado <= 0.25);
    }

    #[test]
    fn tempo_invalido_nao_roda_passo() {
        let mut r = Relogio::novo(DT, 4, 0.25);
        for v in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
            assert_eq!(r.quadro(v).passos, 0);
        }
        assert_eq!(r.saturados, 0);
    }

    #[test]
    fn nao_ha_espiral_a_cada_quadro_o_trabalho_e_limitado() {
        let mut r = Relogio::novo(DT, 4, 0.25);
        for _ in 0..1000 {
            assert!(r.quadro(0.2).passos <= 4);
        }
        assert_eq!(r.saturados, 1000);
    }
}
