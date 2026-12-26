//! O jogo abre mesmo com algo em falta. Apagar um botão, uma variável ou uma imagem que ainda está em uso é descuido
//! comum: aqui o pedaço quebrado sai (ou ganha um substituto visível) e o aviso vai para o registro de erros.
//!
//! - Imagem em falta ou estragada: quadrado rosa. Script: fica sem script. Letra: a do player. Som: silêncio.
//! - Variável em falta: nasce com 0 (`false` num `alternar`).
//! - Regra sem ação, regra de um elemento da interface que não existe, e ação sobre uma interface que não existe: ignoradas.
//!
//! - `Falar` de um diálogo que não existe: o objeto não fala. Cor incompleta: a padrão. Tamanho 0: o menor que vale.
//!
//! Só o player usa isto; quem carrega com `pacote::carregar_pasta` continua a receber o erro.
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const ROSA: [u8; 3] = [255, 0, 200];
/// Lado do substituto de um tileset: grande, para as células que o mapa usa caberem nele.
const LADO_TILESET: u32 = 1024;

fn png_rosa(lado: u32) -> Vec<u8> {
    let mut saida = Vec::new();
    let mut c = png::Encoder::new(&mut saida, lado, lado);
    c.set_color(png::ColorType::Rgba);
    c.set_depth(png::BitDepth::Eight);
    let pontos = [ROSA[0], ROSA[1], ROSA[2], 255].repeat((lado * lado) as usize);
    if let Ok(mut w) = c.write_header() {
        let _ = w.write_image_data(&pontos);
    }
    saida
}

/// WAV mono de 16 bits com uma amostra em silêncio.
fn wav_mudo() -> Vec<u8> {
    let mut b = b"RIFF".to_vec();
    b.extend(38u32.to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(44100u32.to_le_bytes());
    b.extend(88200u32.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(2u32.to_le_bytes());
    b.extend([0, 0]);
    b
}

/// O conteúdo serve? A extensão diz o que o arquivo tem de ser.
fn conferir(caminho: &str, bytes: &[u8]) -> Result<(), String> {
    if caminho.ends_with(".png") {
        runtime_core::sprite::inspecionar_png_bytes(bytes)?;
    } else if caminho.ends_with(".ttf") {
        crate::texto_ttf::Fonte::de_bytes(bytes)?;
    } else if caminho.ends_with(".wav") || caminho.ends_with(".ogg") {
        crate::audio::decodificar(bytes)?;
    } else if (caminho.ends_with(".luau") || caminho.ends_with(".rhai"))
        && std::str::from_utf8(bytes).is_err()
    {
        return Err("não é UTF-8".into());
    }
    Ok(())
}

fn substituto(caminho: &str, tilesets: &[String]) -> Option<(Vec<u8>, &'static str)> {
    if caminho.ends_with(".png") {
        let lado = if tilesets.iter().any(|t| t == caminho) {
            LADO_TILESET
        } else {
            16
        };
        Some((png_rosa(lado), "aparece um quadrado rosa no lugar"))
    } else if caminho.ends_with(".luau") || caminho.ends_with(".rhai") {
        Some((Vec::new(), "o objeto fica sem script"))
    } else if caminho.ends_with(".ttf") {
        let b = crate::recursos::embutido(crate::pacote::FONTE_PADRAO)?;
        Some((b.to_vec(), "usa a letra padrão"))
    } else if caminho.ends_with(".wav") || caminho.ends_with(".ogg") {
        Some((wav_mudo(), "fica sem som"))
    } else {
        None
    }
}

/// Lê os arquivos do jogo e troca os que faltam por um substituto, avisando uma vez por arquivo.
pub struct Leitor<F> {
    ler: F,
    tilesets: Vec<String>,
    avisos: BTreeMap<String, String>,
}

impl<F: FnMut(&str) -> Result<Vec<u8>, String>> Leitor<F> {
    pub fn novo(ler: F) -> Self {
        Self {
            ler,
            tilesets: Vec::new(),
            avisos: BTreeMap::new(),
        }
    }

    pub fn ler(&mut self, caminho: &str) -> Result<Vec<u8>, String> {
        let r = (self.ler)(caminho).and_then(|b| conferir(caminho, &b).map(|()| b));
        let Err(e) = r else { return r };
        let Some((bytes, efeito)) = substituto(caminho, &self.tilesets) else {
            return Err(e);
        };
        self.avisos
            .insert(caminho.to_string(), format!("{caminho}: {e} ({efeito})"));
        Ok(bytes)
    }

    /// Sem substituto: para arquivos que podem não existir.
    pub fn procurar(&mut self, caminho: &str) -> Result<Vec<u8>, String> {
        (self.ler)(caminho)
    }

    pub fn avisos(self) -> Vec<String> {
        self.avisos.into_values().collect()
    }

    /// `Sprite` com a imagem em falta vira um `Retangulo` rosa: a folha de quadros não teria como ser cortada.
    pub fn sprites(&mut self, json: &mut Value) {
        let mut listas: Vec<&mut Value> = Vec::new();
        let Some(raiz) = json.as_object_mut() else {
            return;
        };
        for (k, v) in raiz {
            if k == "entidades" {
                listas.push(v);
            } else if k == "estado" {
                if let Some(m) = v.get_mut("modelos").and_then(Value::as_object_mut) {
                    listas.extend(m.values_mut());
                }
            }
        }
        for o in listas
            .into_iter()
            .filter_map(Value::as_array_mut)
            .flatten()
            .filter_map(Value::as_object_mut)
        {
            if let Some(t) = o
                .get("Tiles")
                .and_then(|t| t["tileset"]["arquivo"].as_str())
            {
                self.tilesets.push(t.to_string());
            }
            let Some(arq) = o.get("Sprite").and_then(|s| s["arquivo"].as_str()) else {
                continue;
            };
            let arq = arq.to_string();
            let r = (self.ler)(&arq).and_then(|b| conferir(&arq, &b));
            let Err(e) = r else { continue };
            self.avisos.insert(
                arq.clone(),
                format!("{arq}: {e} (aparece um quadrado rosa no lugar)"),
            );
            o.remove("Sprite");
            o.remove("Animacao");
            o.insert("Retangulo".into(), json!({"w": 24, "h": 24, "cor": ROSA}));
        }
    }
}

fn nome_de_variavel(n: &str) -> bool {
    !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Variáveis citadas por um pedaço de `estado`, com o valor com que nascem se faltarem.
fn variaveis(v: &Value, desenho: bool, achadas: &mut BTreeMap<String, Value>) {
    match v {
        Value::Array(l) => l.iter().for_each(|x| variaveis(x, desenho, achadas)),
        Value::Object(m) => {
            // Dentro de uma lista, `{nome}` é um campo do item e não uma variável.
            if desenho && m.get("tipo").and_then(Value::as_str) == Some("lista") {
                return;
            }
            let zero = if m.get("tipo").and_then(Value::as_str) == Some("alternar") {
                json!(false)
            } else {
                json!(0)
            };
            let mut anotar = |n: &str| {
                if nome_de_variavel(n) {
                    achadas.entry(n.to_string()).or_insert_with(|| zero.clone());
                }
            };
            if let Some(n) = m.get("variavel").and_then(Value::as_str) {
                anotar(n);
            }
            if desenho {
                if m.get("tipo").and_then(Value::as_str) == Some("barra") {
                    for k in ["valor", "max"] {
                        if let Some(n) = m.get(k).and_then(Value::as_str) {
                            anotar(n);
                        }
                    }
                }
                if let Some(t) = m.get("texto").and_then(Value::as_str) {
                    for p in crate::hud_jogo::analisar_texto(t).unwrap_or_default() {
                        if let crate::hud_jogo::Parte::Var(n) = p {
                            anotar(&n);
                        }
                    }
                }
            }
            m.values().for_each(|x| variaveis(x, desenho, achadas));
        }
        _ => {}
    }
}

/// Tira de todo `fazer` as ações sobre interfaces e diálogos que não existem.
fn acoes(v: &mut Value, interfaces: &[String], dialogos: &[String], avisos: &mut Vec<String>) {
    match v {
        Value::Array(l) => l
            .iter_mut()
            .for_each(|x| acoes(x, interfaces, dialogos, avisos)),
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                if let (true, Value::Array(l)) = (k == "fazer", &mut *x) {
                    l.retain(|a| match interface_da_acao(a) {
                        Some(n) if !interfaces.iter().any(|i| i == n) => {
                            avisos.push(format!(
                                "a interface \"{n}\" não existe: a ação que mexe nela foi ignorada"
                            ));
                            false
                        }
                        _ => match a["dialogo"]["nome"].as_str() {
                            Some(n) if !dialogos.iter().any(|d| d == n) => {
                                avisos.push(format!(
                                    "o diálogo \"{n}\" não existe: a ação que o abre foi ignorada"
                                ));
                                false
                            }
                            _ => true,
                        },
                    });
                }
                acoes(x, interfaces, dialogos, avisos);
            }
        }
        _ => {}
    }
}

fn interface_da_acao(a: &Value) -> Option<&str> {
    ["abrir_interface", "fechar_interface", "trocar_interface"]
        .iter()
        .find_map(|k| a.get(k))?
        .get("nome")?
        .as_str()
}

/// Antes dos preparos: `Falar` sem diálogo, cores incompletas e tamanhos zerados.
pub fn antes(json: &mut Value) -> Vec<String> {
    let mut avisos = Vec::new();
    let dialogos = crate::dialogo::nomes(&json["estado"]);
    let existe = |n: &str| dialogos.iter().any(|d| d == n);
    if let Some(l) = json.get_mut("entidades").and_then(Value::as_array_mut) {
        for e in l.iter_mut().filter_map(Value::as_object_mut) {
            let nome = e
                .get("nome")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string();
            let Some(f) = e.get_mut("Falar") else {
                continue;
            };
            let cala = match &mut f["dialogo"] {
                Value::String(n) => !existe(n),
                Value::Array(l) => {
                    l.retain(|x| x.as_str().or(x["dialogo"].as_str()).is_none_or(existe));
                    l.is_empty()
                }
                _ => false,
            };
            if cala {
                e.remove("Falar");
                avisos.push(format!(
                    "\"{nome}\" não tem um diálogo que exista: fica sem falar"
                ));
            }
        }
        for e in l.iter_mut() {
            if let Some(r) = e.get_mut("Retangulo") {
                minimos(r, &[("w", 1.0), ("h", 1.0)], &mut avisos);
            }
            cores(e, &mut avisos);
        }
    }
    for k in ["interface", "interfaces"] {
        if let Some(v) = json["estado"].get_mut(k) {
            elementos(v, &mut avisos);
        }
    }
    for k in ["interface", "interfaces", "camadas", "luz", "modelos"] {
        if let Some(v) = json["estado"].get_mut(k) {
            cores(v, &mut avisos);
        }
    }
    avisos.sort();
    avisos.dedup();
    avisos
}

fn minimos(v: &mut Value, campos: &[(&str, f64)], avisos: &mut Vec<String>) {
    let Some(m) = v.as_object_mut() else { return };
    for (k, menor) in campos {
        if m.get(*k)
            .and_then(Value::as_f64)
            .is_some_and(|n| n < *menor)
        {
            avisos.push(format!("`{k}` era pequeno demais: ficou {menor}"));
            m.insert((*k).to_string(), json!(*menor as i64));
        }
    }
}

/// Elementos da interface, em qualquer nível.
fn elementos(v: &mut Value, avisos: &mut Vec<String>) {
    if v.get("tipo").is_some() {
        let campos = [("w", 1.0), ("h", 1.0), ("tamanho", 6.0), ("escala", 1.0)];
        minimos(v, &campos, avisos);
        if let Some(e) = v.get_mut("estilo").and_then(Value::as_object_mut) {
            // Borda de grossura 0 é não ter borda.
            if e.get("borda")
                .is_some_and(|b| b["largura"].as_f64() == Some(0.0))
            {
                e.remove("borda");
            }
        }
    }
    match v {
        Value::Array(l) => l.iter_mut().for_each(|x| elementos(x, avisos)),
        Value::Object(m) => m.values_mut().for_each(|x| elementos(x, avisos)),
        _ => {}
    }
}

/// Uma `cor` com menos de três números volta a ser a padrão.
fn cores(v: &mut Value, avisos: &mut Vec<String>) {
    match v {
        Value::Array(l) => l.iter_mut().for_each(|x| cores(x, avisos)),
        Value::Object(m) => {
            if m.get("cor")
                .and_then(Value::as_array)
                .is_some_and(|c| c.len() < 3)
            {
                m.remove("cor");
                avisos.push("uma cor estava incompleta: ficou a padrão".into());
            }
            m.values_mut().for_each(|x| cores(x, avisos));
        }
        _ => {}
    }
}

/// Conserta as referências de `estado` a coisas que não existem. Corre depois dos preparos do pacote.
pub fn referencias(json: &mut Value) -> Vec<String> {
    let mut avisos = Vec::new();
    let Some(estado) = json.get_mut("estado").filter(|e| e.is_object()) else {
        return avisos;
    };
    let mut achadas = BTreeMap::new();
    for k in ["interface", "interfaces", "hud"] {
        variaveis(&estado[k], true, &mut achadas);
    }
    for k in ["regras", "dialogos", "quests"] {
        variaveis(&estado[k], false, &mut achadas);
    }
    if estado.get("vars").is_none() && !achadas.is_empty() {
        estado["vars"] = Value::Object(Map::new());
    }
    if let Some(vars) = estado.get_mut("vars").and_then(Value::as_object_mut) {
        for (n, zero) in achadas {
            if !vars.contains_key(&n) {
                avisos.push(format!(
                    "a variável \"{n}\" é usada mas não existe: começa em {zero}"
                ));
                vars.insert(n, zero);
            }
        }
    }
    let interfaces = crate::interfaces::nomes(estado);
    let dialogos = crate::dialogo::nomes(estado);
    for k in ["regras", "dialogos"] {
        if let Some(v) = estado.get_mut(k) {
            acoes(v, &interfaces, &dialogos, &mut avisos);
        }
    }
    // Com a interface ilegível não há lista de elementos: o erro dela aparece na carga, com o lugar exato.
    if crate::interfaces::ler(estado).is_err() {
        return avisos;
    }
    let ids = crate::regras::ids_da_interface(estado);
    if let Some(l) = estado.get_mut("regras").and_then(Value::as_array_mut) {
        l.retain(|r| {
            // Vazia de origem ou porque as ações dela foram ignoradas: não tem o que fazer.
            if r["fazer"].as_array().is_some_and(Vec::is_empty) {
                avisos.push("uma regra sem nenhuma ação foi ignorada".into());
                return false;
            }
            let q = &r["quando"];
            let Some(nome) = q["nome"].as_str() else {
                return true;
            };
            let falta = match q["evento"].as_str() {
                Some("ui") => (!ids.iter().any(|i| i == nome)).then_some(("o elemento", nome)),
                Some("componente") => nome
                    .strip_prefix("interface.abriu.")
                    .or_else(|| nome.strip_prefix("interface.fechou."))
                    .filter(|n| !interfaces.iter().any(|i| i == n))
                    .map(|n| ("a interface", n)),
                _ => None,
            };
            if let Some((o_que, n)) = falta {
                avisos.push(format!(
                    "{o_que} \"{n}\" não existe: a regra dele foi ignorada"
                ));
            }
            falta.is_none()
        });
    }
    avisos.dedup();
    avisos
}
