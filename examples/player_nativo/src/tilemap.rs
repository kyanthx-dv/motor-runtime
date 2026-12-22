//! Mapas de tiles desenhados pelo player (componente `Tiles`, já existente no `runtime-core`, com colisão automática).
//! Sem SDL: a leitura, a conta das células visíveis e o desenho (como lista de itens) são testáveis sozinhos.
//!
//! ```json
//! {"id": 5, "nome": "chao", "Transform": {"x": 0, "y": 0},          // canto superior esquerdo do mapa
//!  "Tiles": {"tamanho": 32, "colunas": 25, "linhas": 14, "dados": [0,1,1,2,...],   // 0 = vazio, k = paleta[k-1]
//!    "tileset": {"arquivo": "sprites/tiles.png", "w": 16, "h": 16},                // tamanho de um tile NA IMAGEM
//!    "frente": false,
//!    "paleta": [
//!      {"solido": true, "cor": [90, 70, 50]},                          // 1: cor lisa
//!      {"solido": true, "quadro": [0, 0], "lados": ["cima"]},          // 2: coluna 0, linha 0 do tileset; só vale por cima
//!      {"solido": true, "auto": [[0,0],[1,0], ... 16 quadros ...]},    // 3: auto-tile (escolhe o quadro pelos vizinhos)
//!      {"quadros": [[4,0],[5,0],[6,0]], "fps": 4}                      // 4: tile animado (água)
//!    ]}}
//! ```
//! - `tamanho` é o tamanho de um tile no mundo; na imagem cada tile mede `tileset.w` x `tileset.h` (escala sozinha).
//! - Camadas: cada entidade com `Tiles` é uma camada. Desenham na ordem das entidades, atrás dos objetos; com
//!   `frente: true` desenham por cima deles. Só as células visíveis na tela são desenhadas (mapas de até 512 x 512).
//! - Aparência de cada item da paleta (a primeira que existir): `auto`, `quadros`, `quadro`, `cor`. Sem nenhuma, o tile
//!   não é desenhado (útil para colisão invisível).
//! - `auto`: 16 quadros `[coluna, linha]`, escolhidos pelos 4 vizinhos IGUAIS (cima=1, direita=2, baixo=4, esquerda=8:
//!   o índice é a soma). Fora do mapa conta como vizinho diferente.
//! - `solido` e `lados` (quais lados bloqueiam, como em `Body.lados`) valem para a colisão; tiles com `lados` diferentes
//!   não se juntam num mesmo colisor.
//! - Mudar um tile durante o jogo: ação de regra `{"pintar": {"mapa": "chao", "em": "b", "valor": 0}}`.
use crate::camera_vista::VistaCamera;
use crate::render::{Cor, ItemDesenho, Recorte, RetF, SpriteHandle};
use runtime_core::Cena;
use serde_json::Value;
use std::collections::HashMap;

pub const MAX_MAPAS: usize = 16;
pub const MAX_CELULAS: i64 = 512 * 512;
const MAX_LADO: f64 = 4096.0;

pub type Quadro = (u32, u32);
/// Texturas dos tilesets por arquivo: (handle, largura, altura da imagem).
pub type Texturas = HashMap<String, (SpriteHandle, u32, u32)>;

#[derive(Debug, Clone, PartialEq)]
pub enum Aparencia {
    Nada,
    Cor(Cor),
    Quadro(Quadro),
    Auto(Box<[Quadro; 16]>),
    Anim { quadros: Vec<Quadro>, fps: f64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tileset {
    pub arquivo: String,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mapa {
    pub id: u64,
    pub tamanho: f64,
    pub colunas: i64,
    pub linhas: i64,
    pub frente: bool,
    pub tileset: Option<Tileset>,
    pub paleta: Vec<Aparencia>,
}

fn inteiro(v: &Value, onde: &str, campo: &str, min: f64, max: f64) -> Result<f64, String> {
    v.as_f64()
        .filter(|n| n.is_finite() && n.fract() == 0.0 && (min..=max).contains(n))
        .ok_or_else(|| format!("{onde}: {campo} precisa ser inteiro de {min} a {max}"))
}

fn quadro(v: &Value, onde: &str) -> Result<Quadro, String> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or_else(|| format!("{onde}: um quadro é [coluna, linha]"))?;
    Ok((
        inteiro(&a[0], onde, "coluna", 0.0, MAX_LADO)? as u32,
        inteiro(&a[1], onde, "linha", 0.0, MAX_LADO)? as u32,
    ))
}

fn aparencia(p: &Value, onde: &str, tem_tileset: bool) -> Result<Aparencia, String> {
    let precisa_tileset = |nome: &str| -> Result<(), String> {
        if tem_tileset {
            Ok(())
        } else {
            Err(format!("{onde}: \"{nome}\" precisa de Tiles.tileset"))
        }
    };
    if let Some(a) = p.get("auto") {
        precisa_tileset("auto")?;
        let lista = a.as_array().filter(|l| l.len() == 16).ok_or_else(|| {
            format!("{onde}: auto precisa de 16 quadros (um por combinação de vizinhos)")
        })?;
        let mut q = [(0, 0); 16];
        for (i, v) in lista.iter().enumerate() {
            q[i] = quadro(v, onde)?;
        }
        return Ok(Aparencia::Auto(Box::new(q)));
    }
    if let Some(a) = p.get("quadros") {
        precisa_tileset("quadros")?;
        let lista = a
            .as_array()
            .filter(|l| (1..=64).contains(&l.len()))
            .ok_or_else(|| format!("{onde}: quadros precisa de 1 a 64 quadros"))?;
        let quadros = lista
            .iter()
            .map(|v| quadro(v, onde))
            .collect::<Result<Vec<_>, _>>()?;
        let fps = match p.get("fps") {
            None => 8.0,
            Some(v) => v
                .as_f64()
                .filter(|f| *f > 0.0 && *f <= 60.0)
                .ok_or_else(|| format!("{onde}: fps precisa ser maior que 0 e até 60"))?,
        };
        return Ok(Aparencia::Anim { quadros, fps });
    }
    if let Some(q) = p.get("quadro") {
        precisa_tileset("quadro")?;
        return Ok(Aparencia::Quadro(quadro(q, onde)?));
    }
    if let Some(c) = p.get("cor") {
        let rgb = c
            .as_array()
            .filter(|a| a.len() == 3)
            .and_then(|a| {
                let n = |i: usize| a[i].as_u64().filter(|v| *v <= 255).map(|v| v as u8);
                Some(Cor(n(0)?, n(1)?, n(2)?))
            })
            .ok_or_else(|| format!("{onde}: cor precisa ser [r, g, b] de 0 a 255"))?;
        return Ok(Aparencia::Cor(rgb));
    }
    Ok(Aparencia::Nada)
}

/// Lê os mapas da cena (uma vez por cena; os dados `dados` continuam na cena e mudam durante o jogo).
pub fn ler(cena: &Cena) -> Result<Vec<Mapa>, String> {
    let ids = cena.query(&["Transform", "Tiles"]);
    if ids.len() > MAX_MAPAS {
        return Err(format!(
            "Tiles: no máximo {MAX_MAPAS} mapas (camadas) por cena"
        ));
    }
    let mut mapas = Vec::new();
    for id in ids {
        let onde = format!("entidade {id}: Tiles");
        let t = cena
            .get(id)
            .and_then(|e| e.componente("Tiles"))
            .ok_or_else(|| format!("{onde}: sumiu durante a leitura"))?;
        let get = |k: &str| t.get(k).ok_or_else(|| format!("{onde}: falta `{k}`"));
        let tamanho = get("tamanho")?
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0 && *n <= MAX_LADO)
            .ok_or_else(|| format!("{onde}: tamanho precisa ser maior que 0 e até {MAX_LADO}"))?;
        let colunas = inteiro(get("colunas")?, &onde, "colunas", 1.0, 512.0)? as i64;
        let linhas = inteiro(get("linhas")?, &onde, "linhas", 1.0, 512.0)? as i64;
        if colunas * linhas > MAX_CELULAS {
            return Err(format!(
                "{onde}: mapa grande demais (máximo {MAX_CELULAS} células)"
            ));
        }
        let tileset = match t.get("tileset") {
            None => None,
            Some(ts) => {
                let arquivo = ts
                    .get("arquivo")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("{onde}: tileset.arquivo ausente"))?;
                runtime_core::sprite::validar_caminho(arquivo)
                    .map_err(|e| format!("{onde}: {e}"))?;
                let lado = |k: &str| -> Result<u32, String> {
                    let v = ts
                        .get(k)
                        .ok_or_else(|| format!("{onde}: tileset.{k} ausente"))?;
                    Ok(inteiro(v, &onde, &format!("tileset.{k}"), 1.0, MAX_LADO)? as u32)
                };
                Some(Tileset {
                    arquivo: arquivo.to_string(),
                    w: lado("w")?,
                    h: lado("h")?,
                })
            }
        };
        let paleta = get("paleta")?
            .as_array()
            .ok_or_else(|| format!("{onde}: paleta precisa ser uma lista"))?
            .iter()
            .enumerate()
            .map(|(i, p)| aparencia(p, &format!("{onde}.paleta[{i}]"), tileset.is_some()))
            .collect::<Result<Vec<_>, _>>()?;
        mapas.push(Mapa {
            id,
            tamanho,
            colunas,
            linhas,
            frente: t.get("frente").and_then(Value::as_bool).unwrap_or(false),
            tileset,
            paleta,
        });
    }
    Ok(mapas)
}

/// Arquivos de tileset usados pelos mapas, sem repetição.
pub fn tilesets_usados(mapas: &[Mapa]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for m in mapas {
        if let Some(t) = &m.tileset {
            if !v.contains(&t.arquivo) {
                v.push(t.arquivo.clone());
            }
        }
    }
    v
}

/// Confere que todo quadro usado cabe na imagem do tileset (`largura` x `altura` em pixels).
pub fn conferir(m: &Mapa, largura: u32, altura: u32) -> Result<(), String> {
    let Some(t) = &m.tileset else { return Ok(()) };
    let (cols, lins) = (largura / t.w, altura / t.h);
    if cols == 0 || lins == 0 {
        return Err(format!(
            "Tiles: tileset {} ({largura}x{altura}) é menor que um tile {}x{}",
            t.arquivo, t.w, t.h
        ));
    }
    let cabe = |q: &Quadro| q.0 < cols && q.1 < lins;
    for (i, p) in m.paleta.iter().enumerate() {
        let ok = match p {
            Aparencia::Quadro(q) => cabe(q),
            Aparencia::Auto(a) => a.iter().all(cabe),
            Aparencia::Anim { quadros, .. } => quadros.iter().all(cabe),
            _ => true,
        };
        if !ok {
            return Err(format!(
                "Tiles: paleta[{i}] usa um quadro fora do tileset {} ({cols} colunas x {lins} linhas de tiles)",
                t.arquivo
            ));
        }
    }
    Ok(())
}

/// Encaixa as bordas em pixels inteiros: tiles vizinhos dividem a mesma borda (sem frestas com zoom quebrado).
fn encaixar(r: RetF) -> Option<RetF> {
    let (x0, y0) = (r.x.round(), r.y.round());
    let (x1, y1) = ((r.x + r.w).round(), (r.y + r.h).round());
    (x1 > x0 && y1 > y0).then_some(RetF {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

/// Itens de desenho dos mapas: `(atrás dos objetos, na frente deles)`. `tempo` (s de jogo) move os tiles animados.
pub fn itens(
    mapas: &[Mapa],
    cena: &Cena,
    cam: &VistaCamera,
    tex: &Texturas,
    tempo: f64,
) -> (Vec<ItemDesenho>, Vec<ItemDesenho>) {
    let (mut atras, mut frente) = (Vec::new(), Vec::new());
    let (vx0, vy0, vx1, vy1) = cam.visivel();
    for m in mapas {
        let Some((_, ox, oy)) = cena.posicoes().find(|p| p.0 == m.id) else {
            continue;
        };
        let s = m.tamanho;
        let c0 = (((vx0 - ox) / s).floor() as i64).max(0);
        let c1 = (((vx1 - ox) / s).ceil() as i64 - 1).min(m.colunas - 1);
        let r0 = (((vy0 - oy) / s).floor() as i64).max(0);
        let r1 = (((vy1 - oy) / s).ceil() as i64 - 1).min(m.linhas - 1);
        let saida = if m.frente { &mut frente } else { &mut atras };
        let textura = m
            .tileset
            .as_ref()
            .and_then(|t| tex.get(&t.arquivo).map(|x| (t, x.0)));
        for r in r0..=r1 {
            for c in c0..=c1 {
                let k = cena.tile_em(m.id, ox + (c as f64 + 0.5) * s, oy + (r as f64 + 0.5) * s);
                if k < 1.0 {
                    continue;
                }
                let Some(ap) = m.paleta.get(k as usize - 1) else {
                    continue;
                };
                let Some(destino) = encaixar(cam.retangulo(RetF {
                    x: (ox + c as f64 * s) as f32,
                    y: (oy + r as f64 * s) as f32,
                    w: s as f32,
                    h: s as f32,
                })) else {
                    continue;
                };
                let q = match ap {
                    Aparencia::Nada => continue,
                    Aparencia::Cor(cor) => {
                        saida.push(ItemDesenho::Cor(*cor, destino));
                        continue;
                    }
                    Aparencia::Quadro(q) => *q,
                    Aparencia::Auto(a) => a[usize::from(cena.tile_mascara(m.id, c, r)) & 15],
                    Aparencia::Anim { quadros, fps } => {
                        quadros[((tempo.max(0.0) * fps) as usize) % quadros.len()]
                    }
                };
                if let Some((t, handle)) = textura {
                    saida.push(ItemDesenho::Sprite {
                        handle,
                        recorte: Some(Recorte {
                            x: (q.0 * t.w) as i32,
                            y: (q.1 * t.h) as i32,
                            w: t.w,
                            h: t.h,
                        }),
                        destino,
                        rotacao: 0.0,
                        flip_x: false,
                        flip_y: false,
                    });
                }
            }
        }
    }
    (atras, frente)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn cena_com(tiles: Value) -> Cena {
        let mut c = Cena::nova();
        c.create(&json!({"nome": "mapa", "Transform": {"x": 0, "y": 0}, "Tiles": tiles}))
            .unwrap();
        c
    }

    fn mapa_cor(colunas: i64, linhas: i64) -> Value {
        let dados: Vec<i64> = vec![1; (colunas * linhas) as usize];
        json!({"tamanho": 10, "colunas": colunas, "linhas": linhas, "dados": dados,
               "paleta": [{"solido": true, "cor": [10, 20, 30]}]})
    }

    #[test]
    fn so_as_celulas_visiveis_sao_desenhadas() {
        let c = cena_com(mapa_cor(100, 100));
        let mapas = ler(&c).unwrap();
        let cam = VistaCamera::identidade((800.0, 450.0));
        let (atras, frente) = itens(&mapas, &c, &cam, &Texturas::new(), 0.0);
        assert_eq!(atras.len(), 80 * 45);
        assert!(frente.is_empty());
    }

    #[test]
    fn mapa_pequeno_desenha_tudo_e_frente_vai_para_o_outro_lado() {
        let mut t = mapa_cor(4, 3);
        t["frente"] = json!(true);
        let c = cena_com(t);
        let mapas = ler(&c).unwrap();
        let cam = VistaCamera::identidade((800.0, 450.0));
        let (atras, frente) = itens(&mapas, &c, &cam, &Texturas::new(), 0.0);
        assert!(atras.is_empty());
        assert_eq!(frente.len(), 12);
    }

    #[test]
    fn tiles_vizinhos_dividem_a_borda() {
        let c = cena_com(mapa_cor(3, 1));
        let mapas = ler(&c).unwrap();
        let cam = VistaCamera::ler(
            &json!({"camera": {"x": 14.3, "y": 5.0, "zoom": 1.37}}),
            1.0,
            (800.0, 450.0),
        );
        let (atras, _) = itens(&mapas, &c, &cam, &Texturas::new(), 0.0);
        let rs: Vec<RetF> = atras
            .iter()
            .map(|i| match i {
                ItemDesenho::Cor(_, r) => *r,
                _ => panic!(),
            })
            .collect();
        assert_eq!(rs.len(), 3);
        for p in rs.windows(2) {
            assert_eq!(p[0].x + p[0].w, p[1].x, "sem fresta entre tiles");
        }
    }

    #[test]
    fn leitura_valida_a_paleta() {
        let base = |paleta: Value| {
            cena_com(
                json!({"tamanho": 8, "colunas": 1, "linhas": 1, "dados": [1], "paleta": paleta}),
            )
        };
        assert!(ler(&base(json!([{"solido": true}]))).is_ok());
        assert!(
            ler(&base(json!([{"quadro": [0, 0]}]))).is_err(),
            "quadro sem tileset"
        );
        assert!(ler(&base(json!([{"cor": [1, 2]}]))).is_err());
        let c = cena_com(
            json!({"tamanho": 8, "colunas": 1, "linhas": 1, "dados": [1],
            "tileset": {"arquivo": "sprites/t.png", "w": 8, "h": 8},
            "paleta": [{"auto": [[0, 0]]}]}),
        );
        assert!(ler(&c).is_err(), "auto precisa de 16 quadros");
    }

    #[test]
    fn quadro_fora_do_tileset_e_recusado() {
        let c = cena_com(
            json!({"tamanho": 8, "colunas": 1, "linhas": 1, "dados": [1],
            "tileset": {"arquivo": "sprites/t.png", "w": 8, "h": 8},
            "paleta": [{"quadro": [2, 0]}]}),
        );
        let m = &ler(&c).unwrap()[0];
        assert!(conferir(m, 16, 8).is_err());
        assert!(conferir(m, 24, 8).is_ok());
        assert_eq!(
            tilesets_usados(std::slice::from_ref(m)),
            vec!["sprites/t.png"]
        );
    }

    #[test]
    fn auto_escolhe_o_quadro_pelos_vizinhos() {
        let quadros: Vec<Value> = (0..16).map(|i| json!([i, 0])).collect();
        let c = cena_com(
            json!({"tamanho": 10, "colunas": 3, "linhas": 1, "dados": [1, 1, 1],
            "tileset": {"arquivo": "sprites/t.png", "w": 8, "h": 8},
            "paleta": [{"solido": true, "auto": quadros}]}),
        );
        let mapas = ler(&c).unwrap();
        let mut tex = Texturas::new();
        tex.insert("sprites/t.png".into(), (SpriteHandle(1), 128, 8));
        let cam = VistaCamera::identidade((800.0, 450.0));
        let (atras, _) = itens(&mapas, &c, &cam, &tex, 0.0);
        let col = |i: usize| match atras[i] {
            ItemDesenho::Sprite {
                recorte: Some(r), ..
            } => r.x / 8,
            _ => panic!(),
        };
        // esquerda só tem vizinho à direita (2), meio tem direita e esquerda (2+8), direita só esquerda (8)
        assert_eq!((col(0), col(1), col(2)), (2, 10, 8));
    }

    #[test]
    fn animado_troca_de_quadro_com_o_tempo() {
        let c = cena_com(
            json!({"tamanho": 10, "colunas": 1, "linhas": 1, "dados": [1],
            "tileset": {"arquivo": "sprites/t.png", "w": 8, "h": 8},
            "paleta": [{"quadros": [[0, 0], [1, 0]], "fps": 2}]}),
        );
        let mapas = ler(&c).unwrap();
        let mut tex = Texturas::new();
        tex.insert("sprites/t.png".into(), (SpriteHandle(1), 16, 8));
        let cam = VistaCamera::identidade((800.0, 450.0));
        let x = |t: f64| match itens(&mapas, &c, &cam, &tex, t).0[0] {
            ItemDesenho::Sprite {
                recorte: Some(r), ..
            } => r.x,
            _ => panic!(),
        };
        assert_eq!((x(0.0), x(0.6), x(1.1)), (0, 8, 0));
    }
}
