//! Pacote manual de jogo (etapa 1): uma pasta `jogo/` com `cena.json` (formato do contrato) e `assets/` (vazia por enquanto).
//! O JSON é lido, validado e convertido UMA vez, no arranque; o laço por quadro só usa a `Cena` já montada e a lista de
//! visuais. Sem SDL aqui: testável em qualquer lugar. Não é o exportador final.
//!
//! Visual de cada entidade com `Transform`: componente opcional `Retangulo { w, h, cor: [r, g, b] }` (inteiros;
//! padrão 6x6 cinza). Entidades sem `Transform` existem na cena mas não são desenhadas. A ordem das entidades no
//! JSON é a ordem de desenho (a primeira fica atrás).

use crate::render::Cor;
use runtime_core::{serializador, Cena};
use serde_json::Value;
use std::path::Path;

pub const ARQUIVO_CENA: &str = "cena.json";
const LADO_PADRAO: u32 = 6;
const LADO_MAX: u32 = 1000;
const COR_PADRAO: Cor = Cor(200, 200, 200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visual {
    pub w: u32,
    pub h: u32,
    pub cor: Cor,
}

/// Retângulo de desenho `(x, y, w, h)` de uma entidade, em pixels lógicos: a posição do runtime é o CENTRO do
/// retângulo, então o canto superior esquerdo fica meia largura/altura para trás. É a única regra de conversão:
/// o player e o `--despejar` usam esta função, e o editor segue a mesma convenção.
pub fn retangulo(x: f64, y: f64, v: &Visual) -> (f32, f32, f32, f32) {
    (
        x as f32 - v.w as f32 / 2.0,
        y as f32 - v.h as f32 / 2.0,
        v.w as f32,
        v.h as f32,
    )
}

/// Roda `passos` passos fixos (1/60 s) do pacote em `pasta` SEM janela e devolve uma linha por entidade desenhável:
/// `ret x y w h r g b` (canto superior esquerdo, 2 casas). Serve para comparar, de forma determinística, o que o
/// player desenharia com o que o editor mostra.
pub fn despejar(pasta: &Path, passos: u32) -> Result<String, String> {
    let mut pk = carregar_pasta(pasta)?;
    for _ in 0..passos {
        pk.cena.avancar(DT_PASSO, TELA).map_err(|e| e.detalhe)?;
    }
    let mut s = String::new();
    for ((_, x, y), v) in pk.cena.posicoes().zip(pk.visuais.iter()) {
        let (rx, ry, w, h) = retangulo(x, y, v);
        s.push_str(&format!(
            "ret {rx:.2} {ry:.2} {w:.2} {h:.2} {} {} {}\n",
            v.cor.0, v.cor.1, v.cor.2
        ));
    }
    Ok(s)
}

/// Tela lógica da cena (a mesma que a ABI usa).
pub const TELA: (f64, f64) = (800.0, 450.0);
/// Passo fixo do jogo e a chamada que o laço faz por passo (um fio acima, para o acumulador do núcleo não ficar curto).
pub const DT_FIXO: f64 = 1.0 / 60.0;
pub const DT_PASSO: f64 = DT_FIXO + 1e-9;

/// Cena pronta para rodar. `visuais[i]` é o visual da i-ésima entidade que tem `Transform`, na mesma ordem de
/// `Cena::posicoes()`.
pub struct Pacote {
    pub cena: Cena,
    pub visuais: Vec<Visual>,
}

/// Lê e valida o texto do `cena.json`. Todo erro é uma frase legível que cita o arquivo.
pub fn carregar_texto(texto: &str) -> Result<Pacote, String> {
    let json: Value = serde_json::from_str(texto).map_err(|e| {
        format!(
            "{ARQUIVO_CENA}: JSON inválido na linha {}, coluna {} ({e})",
            e.line(),
            e.column()
        )
    })?;
    let mut cena = Cena::nova();
    serializador::de_json(&mut cena, &json).map_err(|e| format!("{ARQUIVO_CENA}: {e}"))?;
    let mut visuais = Vec::with_capacity(cena.len());
    for (id, _, _) in cena.posicoes() {
        let ent = cena
            .get(id)
            .ok_or_else(|| format!("{ARQUIVO_CENA}: entidade {id} sumiu durante o carregamento"))?;
        visuais.push(visual_de(id, ent.componente("Retangulo"))?);
    }
    Ok(Pacote { cena, visuais })
}

/// Lê `<pasta>/cena.json` do disco (computador).
pub fn carregar_pasta(pasta: &Path) -> Result<Pacote, String> {
    let caminho = pasta.join(ARQUIVO_CENA);
    let texto = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("não foi possível ler {}: {e}", caminho.display()))?;
    carregar_texto(&texto)
}

fn visual_de(id: u64, comp: Option<Value>) -> Result<Visual, String> {
    let Some(comp) = comp else {
        return Ok(Visual {
            w: LADO_PADRAO,
            h: LADO_PADRAO,
            cor: COR_PADRAO,
        });
    };
    let erro = |d: &str| format!("{ARQUIVO_CENA}: entidade {id}: Retangulo {d}");
    let Value::Object(m) = &comp else {
        return Err(erro("precisa ser um objeto"));
    };
    let lado = |k: &str| -> Result<u32, String> {
        match m.get(k) {
            None => Ok(LADO_PADRAO),
            Some(v) => match v.as_f64() {
                Some(f) if (1.0..=LADO_MAX as f64).contains(&f) && f.fract() == 0.0 => Ok(f as u32),
                _ => Err(erro(&format!(
                    "{k} precisa ser um inteiro de 1 a {LADO_MAX}"
                ))),
            },
        }
    };
    let msg_cor = "cor precisa ser [r, g, b] com inteiros de 0 a 255";
    let cor = match m.get("cor") {
        None => COR_PADRAO,
        Some(Value::Array(a)) if a.len() == 3 => {
            let mut c = [0u8; 3];
            for (i, x) in a.iter().enumerate() {
                c[i] = match x.as_u64() {
                    Some(n) if n <= 255 => n as u8,
                    _ => return Err(erro(msg_cor)),
                };
            }
            Cor(c[0], c[1], c[2])
        }
        Some(_) => return Err(erro(msg_cor)),
    };
    Ok(Visual {
        w: lado("w")?,
        h: lado("h")?,
        cor,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::path::PathBuf;

    fn pasta_jogo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("jogo")
    }

    #[test]
    fn retangulo_e_centrado_na_posicao() {
        let v = Visual {
            w: 20,
            h: 10,
            cor: Cor(1, 2, 3),
        };
        assert_eq!(retangulo(100.0, 80.0, &v), (90.0, 75.0, 20.0, 10.0));
    }

    #[test]
    fn despejar_parado_e_em_movimento() {
        let d = std::env::temp_dir().join(format!("despejar_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cena = |extra: &str| {
            format!(
                r#"{{"formato":1,"estado":{{}},"entidades":[{{"id":1,"Transform":{{"x":100,"y":80}},"Retangulo":{{"w":20,"h":20,"cor":[1,2,3]}}{extra}}}]}}"#
            )
        };
        std::fs::write(d.join(ARQUIVO_CENA), cena("")).unwrap();
        assert_eq!(
            despejar(&d, 0).unwrap(),
            "ret 90.00 70.00 20.00 20.00 1 2 3\n"
        );
        assert_eq!(
            despejar(&d, 60).unwrap(),
            "ret 90.00 70.00 20.00 20.00 1 2 3\n"
        );
        std::fs::write(
            d.join(ARQUIVO_CENA),
            cena(r#","Velocity":{"vx":60,"vy":0}"#),
        )
        .unwrap();
        // 60 passos de 1/60 s a 60 px/s: o centro anda 60 px
        assert_eq!(
            despejar(&d, 60).unwrap(),
            "ret 150.00 70.00 20.00 20.00 1 2 3\n"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn comp(c: &Cena, nome: &str, campo: &str) -> f64 {
        c.find(nome)
            .and_then(|e| e.componente("Transform"))
            .and_then(|t| t.get(campo).and_then(Value::as_f64))
            .unwrap()
    }

    #[test]
    fn estrutura_do_pacote() {
        assert!(pasta_jogo().join("cena.json").is_file());
        assert!(pasta_jogo().join("assets").is_dir());
    }

    #[test]
    fn carrega_a_cena_manual_do_repositorio() {
        let p = carregar_pasta(&pasta_jogo()).unwrap();
        assert_eq!(p.cena.len(), 12);
        assert_eq!(p.visuais.len(), 12); // todas as 12 têm Transform
        assert_eq!(p.cena.find("heroi").map(|e| e.id), Some(11));
        assert_eq!(p.cena.find("espada").map(|e| e.id), Some(12));
        assert_eq!(
            p.visuais[10],
            Visual {
                w: 18,
                h: 18,
                cor: Cor(64, 196, 255)
            }
        );
    }

    #[test]
    fn a_cena_manual_roda_com_passo_fixo_e_a_espada_segue_o_heroi() {
        let mut p = carregar_pasta(&pasta_jogo()).unwrap();
        let (x0, y0) = (comp(&p.cena, "heroi", "x"), comp(&p.cena, "heroi", "y"));
        for _ in 0..60 {
            p.cena.avancar(1.0 / 60.0 + 1e-9, (800.0, 450.0)).unwrap();
        }
        let (x1, y1) = (comp(&p.cena, "heroi", "x"), comp(&p.cena, "heroi", "y"));
        assert!((x1 - x0 - 12.0).abs() < 0.5, "{x0} -> {x1}"); // vx = 12 px/s por 1 s
        assert_eq!(y1, y0);
        let esp = comp(&p.cena, "espada", "x");
        assert!((esp - (x1 + 18.0)).abs() < 0.5, "espada {esp}, heroi {x1}");
    }

    #[test]
    fn json_com_erro_de_sintaxe_diz_arquivo_linha_e_coluna() {
        let Err(e) = carregar_texto("{\n  \"formato\": 1,\n  \"entidades\": [,]\n}") else {
            panic!("devia falhar");
        };
        assert!(e.starts_with("cena.json: JSON inválido na linha 3"), "{e}");
    }

    #[test]
    fn erro_do_contrato_vem_com_codigo_estavel() {
        let Err(e) = carregar_texto("{\"formato\":1,\"entidades\":42}") else {
            panic!("devia falhar");
        };
        assert!(
            e.contains("cena.json") && e.contains("save_invalido"),
            "{e}"
        );
        let Err(e) = carregar_texto("{\"formato\":99,\"entidades\":[]}") else {
            panic!("devia falhar");
        };
        assert!(e.contains("formato_futuro"), "{e}");
    }

    #[test]
    fn retangulo_invalido_diz_qual_entidade_e_o_que_esta_errado() {
        let base = |r: &str| {
            format!("{{\"entidades\":[{{\"id\":7,\"nome\":\"a\",\"Transform\":{{\"x\":1,\"y\":2}},\"Retangulo\":{r}}}]}}")
        };
        for ruim in [
            "{\"cor\":[1,2]}",
            "{\"cor\":[1,2,300]}",
            "{\"cor\":\"vermelho\"}",
            "{\"w\":0}",
            "{\"h\":2000}",
            "{\"w\":3.5}",
            "5",
        ] {
            let Err(e) = carregar_texto(&base(ruim)) else {
                panic!("devia falhar: {ruim}");
            };
            assert!(
                e.contains("entidade 7") && e.contains("Retangulo"),
                "{ruim}: {e}"
            );
        }
        assert!(carregar_texto(&base("{\"w\":3,\"h\":4,\"cor\":[1,2,3]}")).is_ok());
    }

    #[test]
    fn entidade_sem_retangulo_ganha_o_visual_padrao_e_sem_transform_nao_e_desenhada() {
        let p = carregar_texto(
            "{\"entidades\":[{\"id\":1,\"nome\":\"a\",\"Transform\":{\"x\":1,\"y\":2}},{\"id\":2,\"nome\":\"b\"}]}",
        )
        .unwrap();
        assert_eq!(p.cena.len(), 2);
        assert_eq!(p.visuais.len(), 1);
        assert_eq!(p.visuais[0].w, 6);
    }

    #[test]
    fn arquivo_ausente_cita_o_caminho() {
        let Err(e) = carregar_pasta(Path::new("/nao/existe/jogo")) else {
            panic!("devia falhar");
        };
        assert!(
            e.contains("cena.json") && e.contains("não foi possível ler"),
            "{e}"
        );
    }
}
