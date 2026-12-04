//! Laço do player: SDL2 (janela, input, desenho de retângulos) + `runtime-core` + `Relogio` de passo fixo.
use crate::fonte;
use crate::relogio::Relogio;
use runtime_core::Cena;
use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::Keycode;
use sdl2::pixels::Color;
use sdl2::rect::Rect;
use std::time::{Duration, Instant};

/// Tela lógica da cena (a mesma que a ABI usa); o SDL escala para a janela.
const TELA: (f64, f64) = (800.0, 450.0);
const DT_FIXO: f64 = 1.0 / 60.0;
/// Evita que a soma de dt de um passo fique um fio abaixo do necessário (o núcleo tem o próprio acumulador).
const DT_CHAMADA: f64 = DT_FIXO + 1e-9;
const MAX_PASSOS: u32 = 4;
const MAX_REAL: f64 = 0.25;
const CARGAS: [u32; 3] = [1000, 5000, 10000];
const REINICIO_S: f64 = 45.0;

#[derive(Debug, Clone)]
pub struct Opcoes {
    pub carga: u32,
    /// Fecha sozinho depois de N segundos (para o CI e para testes sem mão humana).
    pub auto_sair: Option<f64>,
    /// Renderer por software (também escolhido se `SDL_VIDEODRIVER=dummy`).
    pub software: bool,
}

impl Opcoes {
    pub fn padrao() -> Self {
        Self {
            carga: 1000,
            auto_sair: None,
            software: false,
        }
    }
}

struct Lcg(u64);
impl Lcg {
    fn prox(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

/// Entidades com posição aleatória e velocidade suave rumo ao centro (mesma cena da demo Flutter).
fn criar_cena(n: u32) -> Result<Cena, String> {
    let mut rnd = Lcg(7);
    let mut cena = Cena::nova();
    let (cx, cy) = (TELA.0 / 2.0, TELA.1 / 2.0);
    for _ in 0..n {
        let x = 12.0 + rnd.prox() * (TELA.0 - 24.0);
        let y = 12.0 + rnd.prox() * (TELA.1 - 24.0);
        let ent = serde_json::json!({
            "nome": "e",
            "Transform": {"x": x, "y": y},
            "Velocity": {"vx": (cx - x) * 0.02, "vy": (cy - y) * 0.02},
        });
        cena.create(&ent)
            .map_err(|e| format!("{}: {}", e.codigo.como_str(), e.detalhe))?;
    }
    Ok(cena)
}

pub fn executar(op: Opcoes) -> Result<(), String> {
    // Android: só horizontal (o SDL sobrepõe o manifest; este hint é o que vale). No computador não tem efeito.
    sdl2::hint::set("SDL_IOS_ORIENTATIONS", "LandscapeLeft LandscapeRight");
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let janela = video
        .window("player nativo (spike)", 800, 450)
        .position_centered()
        .resizable()
        .build()
        .map_err(|e| e.to_string())?;
    let sem_tela = std::env::var("SDL_VIDEODRIVER")
        .map(|v| v == "dummy")
        .unwrap_or(false);
    let mut b = janela.into_canvas();
    if !(op.software || sem_tela) {
        b = b.accelerated().present_vsync();
    } else {
        b = b.software();
    }
    let mut canvas = b.build().map_err(|e| e.to_string())?;
    canvas
        .set_logical_size(TELA.0 as u32, TELA.1 as u32)
        .map_err(|e| e.to_string())?;
    let info = canvas.info();
    println!(
        "player: SDL {} | video {} | renderer {} (vsync {})",
        sdl2::version::version(),
        video.current_video_driver(),
        info.name,
        info.flags & 4 != 0
    );
    let vsync = info.flags & 4 != 0;
    let mut eventos = sdl.event_pump()?;

    let mut carga = op.carga;
    let mut cena = criar_cena(carga)?;
    let mut relogio = Relogio::novo(DT_FIXO, MAX_PASSOS, MAX_REAL);
    let mut pausado = false;
    let mut desde_reinicio = 0.0f64;
    let mut sat_antes = 0u64;
    let mut ultima_sat: Option<Instant> = None;

    let mut rects: [Vec<Rect>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let cores = [
        Color::RGB(64, 196, 255),
        Color::RGB(255, 196, 64),
        Color::RGB(129, 199, 132),
        Color::RGB(240, 98, 146),
    ];
    let mut texto: Vec<(i32, i32, u32, u32)> = Vec::new();
    let mut texto_sdl: Vec<Rect> = Vec::new();

    let inicio = Instant::now();
    let mut ultimo = inicio;
    let mut quadros_janela = 0u32;
    let mut inicio_janela = inicio;
    let mut fps = 0.0f64;
    let mut max_passos_visto = 0u32;
    let mut quadro_ms = 0.0f64;
    let (mut total_quadros, mut total_passos) = (0u64, 0u64);

    'principal: loop {
        for ev in eventos.poll_iter() {
            match ev {
                Event::Quit { .. }
                | Event::KeyDown {
                    keycode: Some(Keycode::Escape),
                    ..
                } => break 'principal,
                // A cena é sempre 16:9 (800x450 lógicos); o SDL escala sem deformar e deixa faixas nos lados ou em cima.
                Event::Window {
                    win_event: WindowEvent::SizeChanged(..),
                    ..
                } => canvas
                    .set_logical_size(TELA.0 as u32, TELA.1 as u32)
                    .map_err(|e| e.to_string())?,
                Event::KeyDown {
                    keycode: Some(k),
                    repeat: false,
                    ..
                } => match k {
                    Keycode::Space | Keycode::P => pausado = !pausado,
                    Keycode::Num1 => {
                        carga = trocar(&mut cena, &mut relogio, 1000, &mut desde_reinicio)?
                    }
                    Keycode::Num2 => {
                        carga = trocar(&mut cena, &mut relogio, 5000, &mut desde_reinicio)?
                    }
                    Keycode::Num3 => {
                        carga = trocar(&mut cena, &mut relogio, 10000, &mut desde_reinicio)?
                    }
                    _ => {}
                },
                // Toque: metade de cima troca a carga (1.000 -> 5.000 -> 10.000), metade de baixo pausa.
                Event::FingerDown { y, .. } => {
                    if y < 0.5 {
                        let i = CARGAS.iter().position(|&c| c == carga).unwrap_or(0);
                        carga = trocar(
                            &mut cena,
                            &mut relogio,
                            CARGAS[(i + 1) % 3],
                            &mut desde_reinicio,
                        )?;
                    } else {
                        pausado = !pausado;
                    }
                }
                _ => {}
            }
        }

        // Cena nova (início, troca de carga, reinício): criá-la leva tempo e isso NÃO é atraso do jogo.
        if desde_reinicio == 0.0 {
            ultimo = Instant::now();
        }
        let agora = Instant::now();
        let real = agora.duration_since(ultimo).as_secs_f64();
        ultimo = agora;
        // Pausado: o tempo real continua passando, mas nada é acumulado (ao retomar não há "salto").
        let passos = if pausado {
            0
        } else {
            relogio.quadro(real).passos
        };
        for _ in 0..passos {
            cena.avancar(DT_CHAMADA, TELA).map_err(|e| e.detalhe)?;
        }
        if relogio.saturados != sat_antes {
            if relogio.saturados > sat_antes {
                ultima_sat = Some(agora);
            }
            sat_antes = relogio.saturados;
        }
        let ult_passos = passos;
        max_passos_visto = max_passos_visto.max(passos);
        total_passos += passos as u64;
        total_quadros += 1;
        if !pausado {
            desde_reinicio += real.min(MAX_REAL);
            if desde_reinicio > REINICIO_S {
                carga = trocar(&mut cena, &mut relogio, carga, &mut desde_reinicio)?;
            }
        }

        // Desenho temporário: fundo + retângulos 4x4 em 4 cores + HUD.
        // Faixas fora do 16:9 em preto; a área da cena em cinza-azulado.
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.clear();
        canvas.set_draw_color(Color::RGB(16, 20, 24));
        canvas.fill_rect(Rect::new(0, 0, TELA.0 as u32, TELA.1 as u32))?;
        for r in rects.iter_mut() {
            r.clear();
        }
        for (i, (_, x, y)) in cena.posicoes().enumerate() {
            rects[i & 3].push(Rect::new(x as i32 - 2, y as i32 - 2, 4, 4));
        }
        for (r, c) in rects.iter().zip(cores) {
            canvas.set_draw_color(c);
            canvas.fill_rects(r)?;
        }
        let linhas = [
            format!("FPS {:.0}  N {}", fps, cena.len()),
            format!(
                "TEMPO {:.1} MS  PASSOS {} MAX {}/{}",
                quadro_ms, ult_passos, max_passos_visto, MAX_PASSOS
            ),
            if pausado {
                "PAUSA".to_string()
            } else if recente(ultima_sat, agora) {
                format!("SATURADO {}", relogio.saturados)
            } else {
                "SEM ATRASO".to_string()
            },
        ];
        texto.clear();
        let esc = 2;
        let larg = linhas
            .iter()
            .map(|l| fonte::largura(l, esc))
            .max()
            .unwrap_or(0)
            + 12;
        for (i, l) in linhas.iter().enumerate() {
            fonte::retangulos(l, 8, 8 + i as i32 * 8 * esc, esc, &mut texto);
        }
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.fill_rect(Rect::new(4, 4, larg as u32, 3 * 8 * esc as u32 + 8))?;
        texto_sdl.clear();
        texto_sdl.extend(texto.iter().map(|&(x, y, w, h)| Rect::new(x, y, w, h)));
        let aviso = recente(ultima_sat, agora) && !pausado;
        canvas.set_draw_color(if aviso {
            Color::RGB(255, 138, 128)
        } else {
            Color::RGB(185, 246, 202)
        });
        canvas.fill_rects(&texto_sdl)?;
        canvas.present();

        quadros_janela += 1;
        let dj = agora.duration_since(inicio_janela).as_secs_f64();
        if dj >= 1.0 {
            fps = quadros_janela as f64 / dj;
            quadro_ms = dj * 1000.0 / quadros_janela as f64;
            println!(
                "player: fps {:.1} | quadro medio {:.2} ms | n {} | passos/quadro {} (max {}) | saturados {} (descartado {:.2} s) | {}",
                fps,
                quadro_ms,
                cena.len(),
                ult_passos,
                max_passos_visto,
                relogio.saturados,
                relogio.descartado,
                if pausado { "pausado" } else { "rodando" }
            );
            quadros_janela = 0;
            inicio_janela = agora;
        }
        if !vsync {
            std::thread::sleep(Duration::from_millis(2));
        }
        if let Some(s) = op.auto_sair {
            if agora.duration_since(inicio).as_secs_f64() >= s {
                break;
            }
        }
    }
    println!(
        "player: saiu normalmente | quadros {total_quadros} | passos {total_passos} | saturados {} | carga final {carga}",
        relogio.saturados
    );
    Ok(())
}

fn trocar(cena: &mut Cena, relogio: &mut Relogio, n: u32, desde: &mut f64) -> Result<u32, String> {
    *cena = criar_cena(n)?;
    relogio.zerar();
    *desde = 0.0;
    Ok(n)
}

/// O aviso fica vermelho só por 2 s depois da última saturação (o total continua no console).
fn recente(ultima: Option<Instant>, agora: Instant) -> bool {
    ultima.is_some_and(|t| agora.duration_since(t).as_secs_f64() < 2.0)
}
