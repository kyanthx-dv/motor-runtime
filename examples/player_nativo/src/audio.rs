//! Áudio do jogo (PR 7 do Jogo v1), sem SDL: decodifica WAV e mistura vozes. O `jogo.rs` só liga isto ao dispositivo
//! do SDL. `estado.sons` liga o nome de um `emitir` a um WAV em `assets/` (PCM 16 bits, mono ou estéreo).
use serde_json::Value;
use std::sync::Arc;

pub const MAX_SONS: usize = 64;
pub const MAX_VOZES: usize = 32;
/// Limite de duração por arquivo (segundos): o jogo carrega tudo na memória antes do primeiro quadro.
pub const MAX_SEGUNDOS: usize = 240;

/// Som já decodificado: mono, 16 bits, na taxa original.
#[derive(Debug, Clone, PartialEq)]
pub struct Som {
    pub taxa: u32,
    pub amostras: Vec<i16>,
}

/// (formato, canais, taxa, bits) do bloco `fmt `.
type Formato = (u16, u16, u32, u16);

fn u16_le(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]))
}

fn u32_le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(i)?,
        *b.get(i + 1)?,
        *b.get(i + 2)?,
        *b.get(i + 3)?,
    ]))
}

/// WAV PCM de 16 bits (1 ou 2 canais). Estéreo vira mono (média). Qualquer outra coisa é erro legível.
/// WAV ou OGG (Vorbis), pelo conteúdo do arquivo.
pub fn decodificar(b: &[u8]) -> Result<Som, String> {
    if b.starts_with(b"OggS") {
        decodificar_ogg(b)
    } else {
        decodificar_wav(b)
    }
}

fn decodificar_ogg(b: &[u8]) -> Result<Som, String> {
    let ruim = |e| format!("OGG inválido (precisa ser Vorbis): {e}");
    let mut l = lewton::inside_ogg::OggStreamReader::new(std::io::Cursor::new(b)).map_err(ruim)?;
    let (canais, taxa) = (
        usize::from(l.ident_hdr.audio_channels),
        l.ident_hdr.audio_sample_rate,
    );
    if !(1..=2).contains(&canais) || !(8_000..=96_000).contains(&taxa) {
        return Err("OGG precisa ter 1 ou 2 canais e de 8000 a 96000 Hz".into());
    }
    let mut amostras: Vec<i16> = Vec::new();
    while let Some(p) = l.read_dec_packet_itl().map_err(ruim)? {
        amostras.extend(p.chunks_exact(canais).map(|q| {
            let soma: i32 = q.iter().map(|a| i32::from(*a)).sum();
            (soma / canais as i32) as i16
        }));
        if amostras.len() > taxa as usize * MAX_SEGUNDOS {
            return Err(format!("OGG passa de {MAX_SEGUNDOS} s"));
        }
    }
    if amostras.is_empty() {
        return Err("OGG vazio".into());
    }
    Ok(Som { taxa, amostras })
}

pub fn decodificar_wav(b: &[u8]) -> Result<Som, String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("não é um arquivo WAV (RIFF/WAVE)".into());
    }
    let mut fmt: Option<Formato> = None;
    let mut dados: Option<&[u8]> = None;
    let mut i: usize = 12;
    while i.checked_add(8).is_some_and(|f| f <= b.len()) {
        let id = &b[i..i + 4];
        let n = u32_le(b, i + 4).ok_or("WAV truncado")? as usize;
        let ini = i + 8;
        let fim = ini.checked_add(n).ok_or("WAV com tamanho inválido")?;
        let corpo = b.get(ini..fim.min(b.len())).ok_or("WAV truncado")?;
        if id == b"fmt " {
            if corpo.len() < 16 {
                return Err("WAV: bloco fmt curto".into());
            }
            fmt = Some((
                u16_le(corpo, 0).unwrap_or(0),
                u16_le(corpo, 2).unwrap_or(0),
                u32_le(corpo, 4).unwrap_or(0),
                u16_le(corpo, 14).unwrap_or(0),
            ));
        } else if id == b"data" {
            dados = Some(corpo);
        }
        i = fim.saturating_add(n & 1); // blocos são alinhados em 2 bytes
    }
    let (formato, canais, taxa, bits) = fmt.ok_or("WAV sem bloco fmt")?;
    let dados = dados.ok_or("WAV sem bloco data")?;
    if formato != 1 || bits != 16 {
        return Err("WAV precisa ser PCM de 16 bits (sem compressão)".into());
    }
    if !(1..=2).contains(&canais) {
        return Err("WAV precisa ter 1 ou 2 canais".into());
    }
    if !(8_000..=96_000).contains(&taxa) {
        return Err("WAV com taxa de amostragem fora de 8000 a 96000 Hz".into());
    }
    let passo = 2 * canais as usize;
    let quadros = dados.len() / passo;
    if quadros == 0 {
        return Err("WAV vazio".into());
    }
    if quadros > taxa as usize * MAX_SEGUNDOS {
        return Err(format!("WAV passa de {MAX_SEGUNDOS} s"));
    }
    let amostras = dados
        .chunks_exact(passo)
        .map(|q| {
            let l = i16::from_le_bytes([q[0], q[1]]) as i32;
            if canais == 2 {
                let r = i16::from_le_bytes([q[2], q[3]]) as i32;
                ((l + r) / 2) as i16
            } else {
                l as i16
            }
        })
        .collect();
    Ok(Som { taxa, amostras })
}

/// `estado.sons`: `{"nome": "sons/arquivo.wav"}`. Devolve os pares na ordem do JSON (objeto ordenado por nome).
pub fn ler_sons(estado: &Value) -> Result<Vec<(String, String)>, String> {
    let Some(s) = estado.get("sons") else {
        return Ok(Vec::new());
    };
    let m = s
        .as_object()
        .filter(|m| m.len() <= MAX_SONS)
        .ok_or_else(|| format!("estado.sons precisa ser um objeto com até {MAX_SONS} sons"))?;
    let mut saida = Vec::new();
    for (nome, v) in m {
        if nome.is_empty() || nome.chars().count() > 60 {
            return Err(format!(
                "estado.sons: nome \"{nome}\" precisa ter de 1 a 60 letras"
            ));
        }
        let arq = v
            .as_str()
            .ok_or_else(|| format!("estado.sons.{nome}: precisa ser o caminho de um arquivo"))?;
        runtime_core::sprite::validar_caminho(arq)
            .map_err(|e| format!("estado.sons.{nome}: {e}"))?;
        saida.push((nome.clone(), arq.to_string()));
    }
    Ok(saida)
}

#[derive(Debug)]
struct Voz {
    som: Arc<Som>,
    pos: f64,
    /// Música de fundo: volta ao início quando acaba.
    repetir: bool,
    volume: f32,
}

/// Mistura vozes na taxa do dispositivo. Vive dentro do callback de áudio do SDL.
#[derive(Debug)]
pub struct Mixer {
    taxa: f64,
    vozes: Vec<Voz>,
    /// Volume geral de 0.0 a 1.0 (menu `volume`).
    volume: f32,
}

impl Mixer {
    pub fn novo(taxa_dispositivo: u32) -> Self {
        Mixer {
            taxa: taxa_dispositivo.max(1) as f64,
            vozes: Vec::new(),
            volume: 1.0,
        }
    }

    /// Volume geral de 0.0 (mudo) a 1.0. Valor fora da faixa é cortado; NaN vale 1.0.
    pub fn definir_volume(&mut self, v: f32) {
        self.volume = if v.is_nan() { 1.0 } else { v.clamp(0.0, 1.0) };
    }

    /// Começa a tocar do início. Com todas as vozes ocupadas, a mais antiga é cortada.
    pub fn tocar(&mut self, som: Arc<Som>) {
        self.empurrar(som, false, 1.0);
    }

    /// Música de fundo: toca em laço até `parar_tudo`. Nunca é a voz cortada quando as vozes acabam.
    pub fn tocar_repetindo(&mut self, som: Arc<Som>) {
        // Som vazio em laço nunca terminaria e ocuparia uma voz para sempre.
        if som.amostras.is_empty() {
            return;
        }
        self.empurrar(som, true, 1.0);
    }

    /// Um som com volume próprio (0 a 1).
    pub fn tocar_com(&mut self, som: Arc<Som>, volume: f32) {
        self.empurrar(som, false, volume);
    }

    /// Troca a música: pedir a que já toca só muda o volume, sem recomeçar.
    pub fn musica(&mut self, som: Arc<Som>, volume: f32) {
        if let Some(v) = self
            .vozes
            .iter_mut()
            .find(|v| v.repetir && Arc::ptr_eq(&v.som, &som))
        {
            v.volume = volume;
            return;
        }
        self.parar_musica();
        if !som.amostras.is_empty() {
            self.empurrar(som, true, volume);
        }
    }

    pub fn parar_musica(&mut self) {
        self.vozes.retain(|v| !v.repetir);
    }

    fn empurrar(&mut self, som: Arc<Som>, repetir: bool, volume: f32) {
        if self.vozes.len() >= MAX_VOZES {
            let p = self.vozes.iter().position(|v| !v.repetir).unwrap_or(0);
            self.vozes.remove(p);
        }
        self.vozes.push(Voz {
            som,
            pos: 0.0,
            repetir,
            volume,
        });
    }

    /// Silencia tudo (ao reiniciar a partida).
    pub fn parar_tudo(&mut self) {
        self.vozes.clear();
    }

    pub fn vozes(&self) -> usize {
        self.vozes.len()
    }

    /// Preenche `saida` (mono) somando todas as vozes; vozes que acabaram saem.
    pub fn misturar(&mut self, saida: &mut [i16]) {
        saida.fill(0);
        for v in &mut self.vozes {
            let vol = self.volume * v.volume;
            let passo = v.som.taxa as f64 / self.taxa;
            let n = v.som.amostras.len();
            for o in saida.iter_mut() {
                if v.repetir && n > 0 && v.pos as usize >= n {
                    v.pos -= n as f64;
                }
                let i = v.pos as usize;
                let Some(&a) = v.som.amostras.get(i) else {
                    break;
                };
                let a = ((a as i32 / 2) as f32 * vol) as i32;
                *o = (*o as i32 + a).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                v.pos += passo;
            }
        }
        self.vozes
            .retain(|v| v.repetir || (v.pos as usize) < v.som.amostras.len());
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    pub fn wav(canais: u16, taxa: u32, amostras: &[i16]) -> Vec<u8> {
        let dados: Vec<u8> = amostras.iter().flat_map(|a| a.to_le_bytes()).collect();
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + dados.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(canais.to_le_bytes());
        b.extend(taxa.to_le_bytes());
        b.extend((taxa * 2 * canais as u32).to_le_bytes());
        b.extend((2 * canais).to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((dados.len() as u32).to_le_bytes());
        b.extend(dados);
        b
    }

    #[test]
    fn decodifica_mono_e_estereo() {
        let s = decodificar_wav(&wav(1, 22050, &[1, -2, 3])).unwrap();
        assert_eq!((s.taxa, s.amostras), (22050, vec![1, -2, 3]));
        let s = decodificar_wav(&wav(2, 44100, &[100, 300, -100, -300])).unwrap();
        assert_eq!(s.amostras, vec![200, -200]);
    }

    #[test]
    fn rejeita_wav_invalido() {
        assert!(decodificar_wav(b"nada").is_err());
        assert!(decodificar_wav(&wav(1, 22050, &[])).is_err());
        assert!(decodificar_wav(&wav(3, 22050, &[1, 2, 3])).is_err());
        assert!(decodificar_wav(&wav(1, 100, &[1])).is_err());
        let mut b = wav(1, 22050, &[1, 2]);
        b[20] = 3; // formato float
        assert!(decodificar_wav(&b).is_err());
        let mut b = wav(1, 22050, &[1, 2]);
        b.truncate(30);
        let _ = decodificar_wav(&b); // truncado: não pode dar panic
    }

    #[test]
    fn ler_sons_valida() {
        assert!(ler_sons(&json!({})).unwrap().is_empty());
        let ok = ler_sons(&json!({"sons": {"moeda": "sons/m.wav"}})).unwrap();
        assert_eq!(ok, vec![("moeda".to_string(), "sons/m.wav".to_string())]);
        assert!(ler_sons(&json!({"sons": 1})).is_err());
        assert!(ler_sons(&json!({"sons": {"a": 1}})).is_err());
        assert!(ler_sons(&json!({"sons": {"a": "../x.wav"}})).is_err());
        assert!(ler_sons(&json!({"sons": {"": "a.wav"}})).is_err());
    }

    #[test]
    fn mixer_toca_ate_o_fim_e_soma_vozes() {
        let s = Arc::new(Som {
            taxa: 1000,
            amostras: vec![1000; 4],
        });
        let mut m = Mixer::novo(1000);
        let mut buf = [7i16; 8];
        m.misturar(&mut buf);
        assert_eq!(buf, [0; 8]);
        m.tocar(s.clone());
        m.tocar(s);
        assert_eq!(m.vozes(), 2);
        m.misturar(&mut buf);
        assert_eq!(&buf[..4], &[1000; 4]); // duas vozes de metade do volume
        assert_eq!(&buf[4..], &[0; 4]);
        assert_eq!(m.vozes(), 0);
    }

    #[test]
    fn mixer_volume_geral_escala_corta_e_ignora_nan() {
        let s = Arc::new(Som {
            taxa: 1000,
            amostras: vec![1000; 4],
        });
        let rodar = |v: f32| {
            let mut m = Mixer::novo(1000);
            m.definir_volume(v);
            m.tocar(s.clone());
            m.tocar(s.clone());
            let mut buf = [0i16; 4];
            m.misturar(&mut buf);
            buf[0]
        };
        assert_eq!(rodar(1.0), 1000);
        assert_eq!(rodar(0.5), 500);
        assert_eq!(rodar(0.0), 0);
        assert_eq!(rodar(7.0), 1000); // acima de 1 é cortado
        assert_eq!(rodar(-1.0), 0);
        assert_eq!(rodar(f32::NAN), 1000);
    }

    #[test]
    fn mixer_reamostra_e_limita_vozes() {
        let s = Arc::new(Som {
            taxa: 500,
            amostras: vec![200; 2],
        });
        let mut m = Mixer::novo(1000); // dispositivo 2x: cada amostra dura 2 posições
        m.tocar(s.clone());
        let mut buf = [0i16; 6];
        m.misturar(&mut buf);
        assert_eq!(buf, [100, 100, 100, 100, 0, 0]);
        for _ in 0..(MAX_VOZES + 5) {
            m.tocar(s.clone());
        }
        assert_eq!(m.vozes(), MAX_VOZES);
    }

    #[test]
    fn musica_repete_ate_parar_tudo() {
        let som = Arc::new(Som {
            taxa: 1000,
            amostras: vec![100, 200, 300, 400],
        });
        let mut m = Mixer::novo(1000);
        m.tocar_repetindo(som);
        let mut saida = [0i16; 10];
        m.misturar(&mut saida);
        // Metade do valor (mistura com margem) e volta ao início depois de 4 amostras.
        assert_eq!(saida, [50, 100, 150, 200, 50, 100, 150, 200, 50, 100]);
        assert_eq!(m.vozes(), 1, "a música continua depois de acabar o arquivo");
        m.parar_tudo();
        assert_eq!(m.vozes(), 0);
    }

    #[test]
    fn musica_nao_e_cortada_quando_as_vozes_acabam() {
        let curto = Arc::new(Som {
            taxa: 1000,
            amostras: vec![1; 1000],
        });
        let mut m = Mixer::novo(1000);
        m.tocar_repetindo(curto.clone());
        for _ in 0..40 {
            m.tocar(curto.clone());
        }
        assert_eq!(m.vozes(), MAX_VOZES);
        assert!(m.vozes.iter().any(|v| v.repetir));
    }

    #[test]
    fn som_vazio_em_laco_nao_ocupa_voz() {
        let mut m = Mixer::novo(1000);
        m.tocar_repetindo(Arc::new(Som {
            taxa: 1000,
            amostras: Vec::new(),
        }));
        assert_eq!(m.vozes(), 0);
    }

    #[test]
    fn musica_troca_sem_recomecar_a_mesma_e_respeita_o_volume() {
        let a = Arc::new(Som {
            taxa: 100,
            amostras: vec![1000; 50],
        });
        let b = Arc::new(Som {
            taxa: 100,
            amostras: vec![1000; 50],
        });
        let mut m = Mixer::novo(100);
        m.musica(a.clone(), 0.5);
        m.musica(a, 0.5);
        assert_eq!(m.vozes(), 1);
        let mut s = [0i16; 60];
        m.misturar(&mut s);
        assert_eq!((s[0], s[59]), (250, 250), "repete com metade do volume");
        m.musica(b, 1.0);
        assert_eq!(m.vozes(), 1);
        m.parar_musica();
        assert_eq!(m.vozes(), 0);
    }

    #[test]
    fn ogg_estragado_da_erro_e_nao_derruba() {
        assert!(decodificar(b"OggS").is_err());
        assert!(decodificar(&[b"OggS".as_slice(), &[7; 200]].concat()).is_err());
        let s = decodificar(include_bytes!("../tests/dados/toque.ogg")).unwrap();
        assert_eq!(s.taxa, 22050);
        assert!(s.amostras.len() > 4000 && s.amostras.iter().any(|a| a.abs() > 2000));
    }
}
