//! Diálogos prontos (`estado.dialogos`): caixa de fala com "máquina de escrever", nome de quem fala e escolhas.
//! Sem SDL: a lógica é testável sozinha; a caixa é feita com a interface (`estado.interface`) e variáveis.
//!
//! ```json
//! "dialogos": {
//!   "velocidade": 45, "congela": true, "colunas": 56,
//!   "falas": {
//!     "velho": [
//!       {"quem": "Velho", "texto": "Olá, viajante!"},
//!       {"quem": "Velho", "texto": "Quer uma missão?", "escolhas": [
//!           {"texto": "Sim", "ir": "aceitou", "emitir": "missao_aceita"},
//!           {"texto": "Não", "ir": "fim"}]},
//!       {"id": "aceitou", "quem": "Velho", "texto": "Ótimo! Boa sorte."}
//!     ]}}
//! ```
//! - Regra `{"dialogo": {"nome": "velho"}}` abre o diálogo. As falas vão em ordem; `id` dá nome a uma fala para `ir`.
//! - `escolhas` (até 6): cada uma pode ter `ir` (id de uma fala, ou `"fim"`; sem `ir`, segue para a próxima) e `emitir`.
//!   Uma fala também aceita `emitir` (dispara ao aparecer) e `ir` (pula para outra em vez da seguinte).
//! - `emitir: "x"` vira o gatilho de regra `{"evento":"componente","nome":"dialogo.x"}`; ao fechar sai `dialogo.fim`.
//! - Teclas: Espaço/Enter/E avançam (e completam o texto que ainda está aparecendo), setas ou W/S escolhem, 1 a 6 também.
//!   Clique ou toque na caixa avança; nas opções, escolhe.
//! - `velocidade`: letras por segundo (padrão 45; 0 = tudo de uma vez). `congela`: o jogo para enquanto a caixa está aberta
//!   (padrão true). `colunas`: letras por linha antes de quebrar (padrão 56, de 10 a 200); cada fala cabe em 3 linhas.
//! - A caixa padrão entra sozinha na interface. `"interface": "propria"` desliga isso: você desenha com as variáveis
//!   `dialogo_aberto`, `dialogo_quem`, `dialogo_l1`..`dialogo_l3`, `dialogo_op1`..`dialogo_op6`, `dialogo_sel`.
//!   Para a caixa própria receber clique, use os ids `dialogo_caixa` e `dialogo_op1`..`dialogo_op6`.
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const LINHAS: usize = 3;
/// Na tela vertical a caixa é estreita: linhas mais curtas e mais delas, para caber o mesmo texto.
const LINHAS_VERTICAL: usize = 7;
const COLUNAS: u64 = 56;
const COLUNAS_VERTICAL: u64 = 30;
const VARS_LINHAS: [&str; LINHAS_VERTICAL] = [
    "dialogo_l1",
    "dialogo_l2",
    "dialogo_l3",
    "dialogo_l4",
    "dialogo_l5",
    "dialogo_l6",
    "dialogo_l7",
];

fn vertical(estado: &Value) -> bool {
    crate::tela::orientacao(estado) == crate::tela::Orientacao::Vertical
}
/// A voz (`som_letra`) toca a cada tantas letras reveladas.
const LETRAS_POR_SOM: f32 = 3.0;
pub const MAX_ESCOLHAS: usize = 6;
const OPCOES: [&str; MAX_ESCOLHAS] = [
    "dialogo_op1",
    "dialogo_op2",
    "dialogo_op3",
    "dialogo_op4",
    "dialogo_op5",
    "dialogo_op6",
];
const MAX_FALAS: usize = 512;
const MAX_NOS: usize = 256;
const MAX_TEXTO: usize = 400;

#[derive(Debug, Clone, PartialEq)]
struct Escolha {
    texto: String,
    ir: Destino,
    emitir: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Destino {
    Proxima,
    Fim,
    No(usize),
}

#[derive(Debug, Clone, PartialEq)]
struct No {
    quem: String,
    linhas: Vec<String>,
    escolhas: Vec<Escolha>,
    ir: Destino,
    emitir: Option<String>,
    /// Retrato (1 + posição em `retratos`, 0 = sem), ícone (idem) e som da fala.
    retrato: usize,
    icone: usize,
    som: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dialogos {
    falas: HashMap<String, Vec<No>>,
    velocidade: f32,
    congela: bool,
    /// Som tocado a cada poucas letras (voz da "máquina de escrever").
    som_letra: Option<String>,
    /// Linhas da caixa (3 na horizontal, 7 na vertical).
    max_linhas: usize,
    /// Letras por linha.
    colunas: usize,
}

/// Imagens usadas (`campo` = "retrato" ou "icone") em ordem alfabética, sem repetir: a posição + 1 vira o número da variável.
fn imagens(estado: &Value, campo: &str) -> Vec<String> {
    let mut v: Vec<String> = estado
        .get("dialogos")
        .and_then(|d| d.get("falas"))
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|f| f.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|n| n.get(campo).and_then(Value::as_str))
        .map(str::to_string)
        .collect();
    v.sort();
    v.dedup();
    v
}

fn texto<'a>(v: &'a Value, k: &str, onde: &str) -> Result<Option<&'a str>, String> {
    match v.get(k) {
        None => Ok(None),
        Some(Value::String(s)) if s.chars().count() <= MAX_TEXTO => Ok(Some(s)),
        Some(_) => Err(format!(
            "{onde}: `{k}` precisa ser texto de até {MAX_TEXTO} letras"
        )),
    }
}

/// Quebra em linhas de até `colunas` letras, só entre palavras (palavra maior que a linha é cortada).
fn quebrar(t: &str, colunas: usize) -> Vec<String> {
    let mut linhas = Vec::new();
    let mut atual = String::new();
    for palavra in t.split_whitespace() {
        let mut p: Vec<char> = palavra.chars().collect();
        while p.len() > colunas {
            if !atual.is_empty() {
                linhas.push(std::mem::take(&mut atual));
            }
            linhas.push(p.drain(..colunas).collect());
        }
        let p: String = p.into_iter().collect();
        let tam = atual.chars().count();
        if !atual.is_empty() && tam + 1 + p.chars().count() > colunas {
            linhas.push(std::mem::take(&mut atual));
        }
        if !atual.is_empty() {
            atual.push(' ');
        }
        atual.push_str(&p);
    }
    if !atual.is_empty() {
        linhas.push(atual);
    }
    linhas
}

/// Lê `estado.dialogos`. `None` se a cena não tem diálogos.
pub fn ler(estado: &Value) -> Result<Option<Dialogos>, String> {
    let Some(d) = estado.get("dialogos") else {
        return Ok(None);
    };
    let o = d
        .as_object()
        .ok_or("estado.dialogos precisa ser um objeto")?;
    for k in o.keys() {
        if ![
            "velocidade",
            "congela",
            "colunas",
            "falas",
            "interface",
            "fonte",
            "tamanho",
            "som_letra",
        ]
        .contains(&k.as_str())
        {
            return Err(format!("estado.dialogos: chave desconhecida \"{k}\""));
        }
    }
    let velocidade = match o.get("velocidade") {
        None => 45.0,
        Some(v) => v
            .as_f64()
            .filter(|n| (0.0..=2000.0).contains(n))
            .ok_or("estado.dialogos.velocidade precisa estar entre 0 e 2000")?
            as f32,
    };
    let congela = match o.get("congela") {
        None => true,
        Some(v) => v
            .as_bool()
            .ok_or("estado.dialogos.congela é true ou false")?,
    };
    let vertical = vertical(estado);
    let max_linhas = if vertical { LINHAS_VERTICAL } else { LINHAS };
    let colunas = match o.get("colunas") {
        None if vertical => COLUNAS_VERTICAL as usize,
        None => COLUNAS as usize,
        Some(v) => {
            v.as_u64()
                .filter(|n| (10..=200).contains(n))
                .ok_or("estado.dialogos.colunas precisa estar entre 10 e 200")? as usize
        }
    };
    let som_letra = match o.get("som_letra") {
        None => None,
        Some(Value::String(s)) if !s.is_empty() && s.len() <= 64 => Some(s.clone()),
        Some(_) => {
            return Err("estado.dialogos.som_letra é o nome de um som de `estado.sons`".into())
        }
    };
    let retratos = imagens(estado, "retrato");
    let icones = imagens(estado, "icone");
    // Sem `falas`, a caixa existe só para o `falar(...)` dos scripts.
    let vazias = Map::new();
    let falas = match o.get("falas") {
        None => Some(&vazias),
        Some(f) => f.as_object().filter(|f| !f.is_empty()),
    }
    .filter(|f| f.len() <= MAX_FALAS)
    .ok_or("estado.dialogos.falas precisa ser um objeto com 1 a 64 diálogos")?;
    let mut saida = HashMap::new();
    let mut total = 0;
    for (nome, lista) in falas {
        let onde = format!("estado.dialogos.falas.{nome}");
        let lista = lista
            .as_array()
            .filter(|l| !l.is_empty())
            .ok_or_else(|| format!("{onde}: precisa ser uma lista com pelo menos 1 fala"))?;
        total += lista.len();
        if total > MAX_NOS {
            return Err(format!(
                "estado.dialogos: no máximo {MAX_NOS} falas no total"
            ));
        }
        let mut ids: HashMap<&str, usize> = HashMap::new();
        for (i, f) in lista.iter().enumerate() {
            if let Some(id) = f.get("id").and_then(Value::as_str) {
                if id == "fim" || ids.insert(id, i).is_some() {
                    return Err(format!(
                        "{onde}: id \"{id}\" repetido ou reservado (\"fim\")"
                    ));
                }
            }
        }
        let destino = |v: Option<&Value>, onde: &str| -> Result<Destino, String> {
            match v {
                None => Ok(Destino::Proxima),
                Some(Value::String(s)) if s == "fim" => Ok(Destino::Fim),
                Some(Value::String(s)) => {
                    ids.get(s.as_str()).map(|&i| Destino::No(i)).ok_or_else(|| {
                        format!("{onde}: `ir` aponta para \"{s}\", que não é id de nenhuma fala")
                    })
                }
                Some(_) => Err(format!("{onde}: `ir` é o id de uma fala ou \"fim\"")),
            }
        };
        let mut nos = Vec::new();
        for (i, f) in lista.iter().enumerate() {
            let onde = format!("{onde}[{i}]");
            let obj = f
                .as_object()
                .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?;
            for k in obj.keys() {
                if ![
                    "id", "quem", "texto", "escolhas", "ir", "emitir", "retrato", "icone", "som",
                ]
                .contains(&k.as_str())
                {
                    return Err(format!("{onde}: chave desconhecida \"{k}\""));
                }
            }
            let t = texto(f, "texto", &onde)?.ok_or_else(|| format!("{onde}: falta `texto`"))?;
            let linhas = quebrar(t, colunas);
            if linhas.is_empty() || linhas.len() > max_linhas {
                return Err(format!(
                    "{onde}: o texto precisa caber em {max_linhas} linhas de {colunas} letras (divida em duas falas)"
                ));
            }
            let mut escolhas = Vec::new();
            if let Some(e) = f.get("escolhas") {
                let l = e
                    .as_array()
                    .filter(|l| !l.is_empty() && l.len() <= MAX_ESCOLHAS)
                    .ok_or_else(|| format!("{onde}: `escolhas` tem de 1 a {MAX_ESCOLHAS} itens"))?;
                for (j, c) in l.iter().enumerate() {
                    let onde = format!("{onde}.escolhas[{j}]");
                    for k in c
                        .as_object()
                        .ok_or_else(|| format!("{onde}: precisa ser um objeto"))?
                        .keys()
                    {
                        if !["texto", "ir", "emitir"].contains(&k.as_str()) {
                            return Err(format!("{onde}: chave desconhecida \"{k}\""));
                        }
                    }
                    let ct = texto(c, "texto", &onde)?
                        .filter(|t| !t.is_empty() && t.chars().count() <= 40)
                        .ok_or_else(|| format!("{onde}: `texto` de 1 a 40 letras"))?;
                    escolhas.push(Escolha {
                        texto: ct.to_string(),
                        ir: destino(c.get("ir"), &onde)?,
                        emitir: texto(c, "emitir", &onde)?.map(str::to_string),
                    });
                }
            }
            nos.push(No {
                quem: texto(f, "quem", &onde)?.unwrap_or("").to_string(),
                linhas,
                escolhas,
                ir: destino(f.get("ir"), &onde)?,
                emitir: texto(f, "emitir", &onde)?.map(str::to_string),
                retrato: texto(f, "retrato", &onde)?
                    .and_then(|t| retratos.iter().position(|x| x == t))
                    .map_or(0, |i| i + 1),
                icone: texto(f, "icone", &onde)?
                    .and_then(|t| icones.iter().position(|x| x == t))
                    .map_or(0, |i| i + 1),
                som: texto(f, "som", &onde)?.map(str::to_string),
            });
        }
        saida.insert(nome.clone(), nos);
    }
    Ok(Some(Dialogos {
        falas: saida,
        velocidade,
        congela,
        som_letra,
        max_linhas,
        colunas,
    }))
}

/// Nomes dos diálogos (para a regra `dialogo` conferir o nome na carga).
pub fn nomes(estado: &Value) -> Vec<String> {
    estado
        .get("dialogos")
        .and_then(|d| d.get("falas"))
        .and_then(Value::as_object)
        .map(|f| f.keys().cloned().collect())
        .unwrap_or_default()
}

/// Variáveis que a caixa usa, com valor inicial.
type Inicial = fn() -> Value;
const VARS: &[(&str, Inicial)] = &[
    ("dialogo_aberto", || json!(false)),
    ("dialogo_quem", || json!("")),
    ("dialogo_l1", || json!("")),
    ("dialogo_l2", || json!("")),
    ("dialogo_l3", || json!("")),
    ("dialogo_op1", || json!("")),
    ("dialogo_op2", || json!("")),
    ("dialogo_op3", || json!("")),
    ("dialogo_op4", || json!("")),
    ("dialogo_op5", || json!("")),
    ("dialogo_op6", || json!("")),
    ("dialogo_sel", || json!(1)),
    ("dialogo_n", || json!(0)),
    ("dialogo_retrato", || json!(0)),
    ("dialogo_icone", || json!(0)),
    ("dialogo_resposta", || json!(0)),
];

/// Antes de ler a cena: declara as variáveis e, sem `"interface": "propria"`, põe a caixa padrão na interface.
/// Nome interno das falas dos scripts (não é um nome que o jogo possa usar).
const DO_SCRIPT: &str = "(script)";

/// Um script usa `falar`/`perguntar` e o jogo não tem `estado.dialogos`: cria a caixa padrão, com fonte acentuada.
pub fn preparar_para_scripts(estado: &mut Value) -> Result<(), String> {
    if estado.get("dialogos").is_some() || !estado.is_object() {
        return Ok(());
    }
    let mut json = json!({ "estado": estado.take() });
    json["estado"]["dialogos"] = json!({ "fonte": crate::pacote::FONTE_PADRAO });
    let r = preparar(&mut json);
    *estado = json["estado"].take();
    r
}

/// O texto do script abre a caixa de fala?
pub fn script_fala(texto: &str) -> bool {
    ["falar", "perguntar", "say", "ask"].iter().any(|f| {
        texto.match_indices(f).any(|(i, _)| {
            let antes = texto[..i].chars().next_back();
            let depois = texto[i + f.len()..].trim_start();
            !antes.is_some_and(|c| c.is_alphanumeric() || "_.:".contains(c))
                && depois.starts_with(['(', '"', '\''])
        })
    })
}

pub fn preparar(json: &mut Value) -> Result<(), String> {
    let Some(estado) = json.get_mut("estado").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let Some(d) = estado.get("dialogos") else {
        return Ok(());
    };
    let vertical = vertical(&Value::Object(estado.clone()));
    let propria = d.get("interface").and_then(Value::as_str) == Some("propria");
    let fonte = d.get("fonte").and_then(Value::as_str).map(str::to_string);
    let tamanho = d.get("tamanho").and_then(Value::as_u64).unwrap_or(16);
    let (retratos, icones) = (
        imagens(&Value::Object(estado.clone()), "retrato"),
        imagens(&Value::Object(estado.clone()), "icone"),
    );
    let vars = estado
        .entry("vars")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or("estado.vars precisa ser um objeto")?;
    for (n, v) in VARS {
        vars.entry(n.to_string()).or_insert_with(v);
    }
    if vertical {
        for n in &VARS_LINHAS[LINHAS..] {
            vars.entry(n.to_string()).or_insert_with(|| json!(""));
        }
    }
    if propria {
        return Ok(());
    }
    let lista = estado
        .entry("interface")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or("estado.interface precisa ser uma lista")?;
    lista.push(caixa_padrao(
        fonte.as_deref(),
        tamanho,
        &retratos,
        &icones,
        vertical,
    ));
    Ok(())
}

fn caixa_padrao(
    fonte: Option<&str>,
    tamanho: u64,
    retratos: &[String],
    icones: &[String],
    vertical: bool,
) -> Value {
    let (linhas, largura, w_opcao) = if vertical {
        (LINHAS_VERTICAL, 430, 400)
    } else {
        (LINHAS, 760, 360)
    };
    let altura = 56 + 24 * linhas as i32;
    let aberto = json!([{"variavel": "dialogo_aberto", "op": "==", "valor": true}]);
    // Texto com a fonte escolhida (a de pixels não tem letras acentuadas).
    let txt = |mut v: Value| {
        if let (Some(f), Some(o)) = (fonte, v.as_object_mut()) {
            o.insert("fonte".into(), json!(f));
        }
        v
    };
    // Opção `n` de `k` visíveis: cada combinação tem a sua posição, para a pilha sempre encostar na caixa
    // (filho invisível dentro de um painel fixo deixaria um buraco).
    let opcao = |n: u32, k: u32| {
        txt(
            json!({"id": format!("dialogo_op{n}_{k}"), "tipo": "painel", "ancora": "base", "w": w_opcao, "h": 34,
          "y": -(altura + 22 + 40 * (k - n) as i32),
          "se": [{"variavel": "dialogo_n", "op": "==", "valor": k}],
          "estilo": crate::ui::estilo_vidro(8),
          "hover": {"cor": [60, 60, 60]},
          "filhos": [
            txt(json!({"tipo": "texto", "texto": format!("{{dialogo_op{n}}}"), "ancora": "centro", "tamanho": tamanho})),
            {"tipo": "painel", "ancora": "esq", "x": 10, "w": 8, "h": 8,
             "se": [{"variavel": "dialogo_sel", "op": "==", "valor": n}],
             "estilo": {"cor": [255, 214, 64], "raio": 4}}]}),
        )
    };
    // Textos em duas versões: sem retrato (colados à esquerda) e com retrato (deslocados para dar lugar à imagem).
    let mut filhos = Vec::new();
    for (x, cond) in [(18, "=="), (116, "!=")] {
        let se = json!([{"variavel": "dialogo_retrato", "op": cond, "valor": 0}]);
        let mut t = |mut v: Value| {
            v["x"] = json!(x);
            v["se"] = se.clone();
            filhos.push(txt(v));
        };
        t(
            json!({"tipo": "texto", "texto": "{dialogo_quem}", "y": 10, "tamanho": tamanho + 2, "cor": [255, 214, 64]}),
        );
        for (i, nome) in VARS_LINHAS[..linhas].iter().enumerate() {
            t(
                json!({"tipo": "texto", "texto": format!("{{{nome}}}"), "y": 38 + 24 * i as i32, "tamanho": tamanho}),
            );
        }
    }
    for (i, arq) in retratos.iter().enumerate() {
        filhos.push(
            json!({"tipo": "imagem", "arquivo": arq, "w": 96, "h": 96, "ancora": "esq", "x": 10,
            "se": [{"variavel": "dialogo_retrato", "op": "==", "valor": i + 1}]}),
        );
    }
    for (i, arq) in icones.iter().enumerate() {
        filhos.push(json!({"tipo": "imagem", "arquivo": arq, "w": 24, "h": 24, "ancora": "topo_dir", "x": -12, "y": 10,
            "se": [{"variavel": "dialogo_icone", "op": "==", "valor": i + 1}]}));
    }
    for k in 1..=MAX_ESCOLHAS as u32 {
        for n in 1..=k {
            filhos.push(opcao(n, k));
        }
    }
    json!({"id": "dialogo_caixa", "tipo": "painel", "ancora": "base", "y": -14, "w": largura, "h": altura, "se": aberto, "estilo": crate::ui::estilo_vidro(14),
      "clicavel": true, "filhos": filhos})
}

/// `dialogo_op2` e `dialogo_op2_3` (da caixa padrão) valem como a opção 2.
pub fn numero_da_opcao(id: &str) -> Option<usize> {
    let r = id.strip_prefix("dialogo_op")?;
    let n: usize = r.split('_').next()?.parse().ok()?;
    (1..=MAX_ESCOLHAS).contains(&n).then_some(n)
}

/// Diálogo em andamento.
pub struct Controle {
    d: Dialogos,
    atual: Option<(String, usize)>,
    revelado: f32,
    sel: usize,
    eventos: Vec<String>,
    sons: Vec<String>,
    mudou: bool,
    /// Opção escolhida por último (0 = nenhuma) e falas de script à espera.
    resposta: usize,
    fila: std::collections::VecDeque<(String, String, Vec<String>)>,
}

impl Controle {
    pub fn novo(d: Dialogos) -> Self {
        Controle {
            d,
            atual: None,
            revelado: 0.0,
            sel: 0,
            eventos: Vec::new(),
            sons: Vec::new(),
            mudou: true,
            resposta: 0,
            fila: Default::default(),
        }
    }

    pub fn aberto(&self) -> bool {
        self.atual.is_some()
    }

    /// O jogo deve ficar parado enquanto a caixa está aberta?
    pub fn congela(&self) -> bool {
        self.d.congela && self.aberto()
    }

    fn no(&self) -> Option<&No> {
        let (n, i) = self.atual.as_ref()?;
        self.d.falas.get(n)?.get(*i)
    }

    fn total(&self) -> usize {
        self.no()
            .map_or(0, |n| n.linhas.iter().map(|l| l.chars().count()).sum())
    }

    fn digitando(&self) -> bool {
        self.revelado < self.total() as f32
    }

    pub fn iniciar(&mut self, nome: &str) -> Result<(), String> {
        if !self.d.falas.contains_key(nome) {
            return Err(format!("dialogo: não existe o diálogo \"{nome}\""));
        }
        self.atual = Some((nome.to_string(), 0));
        self.entrar();
        Ok(())
    }

    /// Fala escrita num script: o texto é dividido em quantas caixas precisar e as opções ficam na última. Se já
    /// houver uma caixa aberta, espera a vez.
    pub fn falar(&mut self, quem: &str, texto: &str, opcoes: &[String]) {
        if self.aberto() {
            if self.fila.len() < MAX_FALAS {
                self.fila
                    .push_back((quem.to_string(), texto.to_string(), opcoes.to_vec()));
            }
            return;
        }
        let linhas = quebrar(texto, self.d.colunas);
        let caixas: Vec<&[String]> = linhas.chunks(self.d.max_linhas).collect();
        let ultima = caixas.len().saturating_sub(1);
        let nos: Vec<No> = caixas
            .iter()
            .enumerate()
            .map(|(i, l)| No {
                quem: quem.to_string(),
                linhas: l.to_vec(),
                escolhas: opcoes
                    .iter()
                    .filter(|_| i == ultima)
                    .map(|t| Escolha {
                        texto: t.clone(),
                        ir: Destino::Fim,
                        emitir: None,
                    })
                    .collect(),
                ir: Destino::Proxima,
                emitir: None,
                retrato: 0,
                icone: 0,
                som: None,
            })
            .collect();
        if nos.is_empty() {
            return;
        }
        self.d.falas.insert(DO_SCRIPT.to_string(), nos);
        // Uma fala na fila não apaga a resposta que outro script ainda vai ler.
        if !opcoes.is_empty() {
            self.resposta = 0;
        }
        self.atual = Some((DO_SCRIPT.to_string(), 0));
        self.entrar();
    }

    fn entrar(&mut self) {
        self.revelado = if self.d.velocidade == 0.0 {
            f32::MAX
        } else {
            0.0
        };
        self.sel = 0;
        self.mudou = true;
        if let Some(e) = self.no().and_then(|n| n.emitir.clone()) {
            self.eventos.push(format!("dialogo.{e}"));
        }
        if let Some(som) = self.no().and_then(|n| n.som.clone()) {
            self.sons.push(som);
        }
    }

    fn ir(&mut self, destino: Destino) {
        let Some((nome, i)) = self.atual.clone() else {
            return;
        };
        let tam = self.d.falas[&nome].len();
        let prox = match destino {
            Destino::Fim => None,
            Destino::No(n) => Some(n),
            Destino::Proxima => Some(i + 1).filter(|n| *n < tam),
        };
        match prox {
            Some(n) => {
                self.atual = Some((nome, n));
                self.entrar();
            }
            None => {
                self.atual = None;
                self.mudou = true;
                self.eventos.push("dialogo.fim".to_string());
                if let Some((q, t, o)) = self.fila.pop_front() {
                    self.falar(&q, &t, &o);
                }
            }
        }
    }

    pub fn passo(&mut self, dt: f32) {
        if self.aberto() && self.digitando() {
            let antes = (self.revelado / LETRAS_POR_SOM) as usize;
            self.revelado += dt.max(0.0) * self.d.velocidade;
            self.mudou = true;
            // Um "blip" a cada poucas letras (no máximo um por passo, para não encher o áudio).
            if let Some(s) = &self.d.som_letra {
                if (self.revelado / LETRAS_POR_SOM) as usize > antes {
                    self.sons.push(s.clone());
                }
            }
        }
    }

    /// Espaço/Enter/clique na caixa: completa o texto, ou segue (ou escolhe, se houver opções).
    pub fn confirmar(&mut self) {
        if !self.aberto() {
            return;
        }
        if self.digitando() {
            self.revelado = f32::MAX;
            self.mudou = true;
            return;
        }
        let Some(n) = self.no() else { return };
        if n.escolhas.is_empty() {
            let d = n.ir.clone();
            self.ir(d);
        } else {
            self.escolher(self.sel + 1);
        }
    }

    /// Escolhe a opção `n` (1 a 6). Só vale com o texto completo.
    pub fn escolher(&mut self, n: usize) {
        if !self.aberto() || self.digitando() {
            return;
        }
        let Some(e) = self
            .no()
            .and_then(|no| no.escolhas.get(n.wrapping_sub(1)).cloned())
        else {
            return;
        };
        if let Some(x) = e.emitir {
            self.eventos.push(format!("dialogo.{x}"));
        }
        self.resposta = n;
        self.ir(e.ir);
    }

    /// Setas: move a opção marcada (dá a volta).
    pub fn mover(&mut self, delta: i32) {
        let n = self.no().map_or(0, |n| n.escolhas.len());
        if n == 0 || self.digitando() {
            return;
        }
        self.sel = (self.sel as i32 + delta).rem_euclid(n as i32) as usize;
        self.mudou = true;
    }

    /// Sons pedidos (`som` da fala e `som_letra`): o jogo toca os de `estado.sons`.
    pub fn tomar_sons(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sons)
    }

    /// Eventos de regra acumulados (`dialogo.<x>` e `dialogo.fim`).
    pub fn tomar_eventos(&mut self) -> Vec<String> {
        std::mem::take(&mut self.eventos)
    }

    /// Variáveis a gravar na cena, só quando algo mudou desde a última vez.
    pub fn variaveis(&mut self) -> Vec<(&'static str, Value)> {
        if !std::mem::take(&mut self.mudou) {
            return Vec::new();
        }
        let mut v: Vec<(&'static str, Value)> = vec![("dialogo_aberto", json!(self.aberto()))];
        let mut linhas = vec![String::new(); self.d.max_linhas];
        let mut ops: [String; MAX_ESCOLHAS] = std::array::from_fn(|_| String::new());
        let mut quem = String::new();
        if let Some(n) = self.no() {
            quem = n.quem.clone();
            let mut falta = if self.revelado >= f32::MAX / 2.0 {
                usize::MAX
            } else {
                self.revelado as usize
            };
            for (i, l) in n.linhas.iter().enumerate() {
                let cs: Vec<char> = l.chars().collect();
                let t = cs.len().min(falta);
                linhas[i] = cs[..t].iter().collect();
                falta = falta.saturating_sub(cs.len());
            }
            if !self.digitando() {
                for (i, e) in n.escolhas.iter().enumerate() {
                    ops[i] = e.texto.clone();
                }
            }
        }
        v.push(("dialogo_quem", json!(quem)));
        for (i, l) in linhas.into_iter().enumerate() {
            v.push((VARS_LINHAS[i], json!(l)));
        }
        for (i, o) in ops.iter().enumerate() {
            v.push((OPCOES[i], json!(o)));
        }
        let (retrato, icone) = self.no().map_or((0, 0), |n| (n.retrato, n.icone));
        v.push(("dialogo_retrato", json!(retrato)));
        v.push(("dialogo_icone", json!(icone)));
        v.push(("dialogo_sel", json!(self.sel + 1)));
        v.push(("dialogo_resposta", json!(self.resposta)));
        v.push((
            "dialogo_n",
            json!(ops.iter().filter(|o| !o.is_empty()).count()),
        ));
        v
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn estado() -> Value {
        json!({"dialogos": {"velocidade": 10, "colunas": 20, "falas": {"velho": [
            {"quem": "Velho", "texto": "Olá, viajante! Tudo bem por aí?", "emitir": "oi"},
            {"quem": "Velho", "texto": "Quer uma missão?", "escolhas": [
                {"texto": "Sim", "ir": "aceitou", "emitir": "missao"},
                {"texto": "Não", "ir": "fim"}]},
            {"id": "aceitou", "quem": "Velho", "texto": "Ótimo!", "ir": "fim"},
            {"quem": "Velho", "texto": "nunca aparece"}]}}})
    }

    fn controle() -> Controle {
        Controle::novo(ler(&estado()).unwrap().unwrap())
    }

    fn var(c: &mut Controle, nome: &str) -> Value {
        c.mudou = true;
        c.variaveis()
            .into_iter()
            .find(|(n, _)| *n == nome)
            .unwrap()
            .1
    }

    fn estado_rico() -> Value {
        json!({"dialogos": {"velocidade": 30, "som_letra": "voz", "falas": {"v": [
            {"quem": "A", "texto": "Oi", "retrato": "r/b.png", "icone": "i/x.png", "som": "chamado"},
            {"quem": "B", "texto": "Tchau", "retrato": "r/a.png"},
            {"quem": "C", "texto": "Sem imagem"}]}}})
    }

    #[test]
    fn retrato_icone_e_som_viram_variaveis_e_pedidos_de_som() {
        let mut c = Controle::novo(ler(&estado_rico()).unwrap().unwrap());
        c.iniciar("v").unwrap();
        // retratos em ordem alfabética: a.png = 1, b.png = 2
        assert_eq!(var(&mut c, "dialogo_retrato"), json!(2));
        assert_eq!(var(&mut c, "dialogo_icone"), json!(1));
        assert_eq!(c.tomar_sons(), vec!["chamado"]);
        c.passo(0.5); // 15 letras/s pedidas, o texto tem 2: a voz toca no máximo uma vez
        let sons = c.tomar_sons();
        assert!(
            sons.len() <= 1 && sons.iter().all(|s| s == "voz"),
            "{sons:?}"
        );
        c.confirmar();
        c.confirmar();
        assert_eq!(var(&mut c, "dialogo_retrato"), json!(1));
        assert_eq!(var(&mut c, "dialogo_icone"), json!(0));
        c.confirmar();
        c.confirmar();
        assert_eq!(var(&mut c, "dialogo_retrato"), json!(0), "sem imagem");
    }

    #[test]
    fn caixa_padrao_cria_uma_imagem_por_retrato_e_icone() {
        let mut j = json!({"estado": estado_rico()});
        preparar(&mut j).unwrap();
        let t = serde_json::to_string(&j["estado"]["interface"]).unwrap();
        assert!(
            t.contains("r/a.png") && t.contains("r/b.png") && t.contains("i/x.png"),
            "{t}"
        );
        assert!(
            ler(&json!({"dialogos": {"som_letra": 3, "falas": {"v": [{"texto": "a"}]}}})).is_err()
        );
        assert!(ler(&json!({"dialogos": {"falas": {"v": [{"texto": "a", "som": 3}]}}})).is_err());
    }

    #[test]
    fn quebra_so_entre_palavras_e_corta_palavra_gigante() {
        assert_eq!(
            quebrar("um dois tres quatro", 9),
            vec!["um dois", "tres", "quatro"]
        );
        assert_eq!(quebrar("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
        assert!(quebrar("   ", 10).is_empty());
    }

    #[test]
    fn texto_aparece_letra_por_letra_e_confirmar_completa() {
        let mut c = controle();
        c.iniciar("velho").unwrap();
        assert_eq!(var(&mut c, "dialogo_aberto"), json!(true));
        assert_eq!(var(&mut c, "dialogo_l1"), json!(""));
        c.passo(0.5); // 10 letras/s => 5 letras
        assert_eq!(var(&mut c, "dialogo_l1"), json!("Olá, "));
        c.confirmar();
        assert_eq!(var(&mut c, "dialogo_l1"), json!("Olá, viajante! Tudo"));
        assert_eq!(var(&mut c, "dialogo_l2"), json!("bem por aí?"));
        assert_eq!(var(&mut c, "dialogo_quem"), json!("Velho"));
    }

    #[test]
    fn segue_em_ordem_escolhe_com_setas_e_dispara_eventos() {
        let mut c = controle();
        c.iniciar("velho").unwrap();
        c.confirmar();
        c.confirmar(); // próxima fala (com escolhas), ainda digitando
        assert_eq!(
            var(&mut c, "dialogo_op1"),
            json!(""),
            "opções só depois do texto"
        );
        c.confirmar();
        assert_eq!(var(&mut c, "dialogo_op1"), json!("Sim"));
        assert_eq!(var(&mut c, "dialogo_op2"), json!("Não"));
        c.mover(1);
        assert_eq!(var(&mut c, "dialogo_sel"), json!(2));
        c.mover(1);
        assert_eq!(var(&mut c, "dialogo_sel"), json!(1), "dá a volta");
        c.confirmar(); // escolhe "Sim" -> id aceitou
        assert_eq!(var(&mut c, "dialogo_quem"), json!("Velho"));
        c.confirmar(); // completa "Ótimo!"
        c.confirmar(); // ir: fim
        assert!(!c.aberto());
        assert_eq!(var(&mut c, "dialogo_aberto"), json!(false));
        assert_eq!(
            c.tomar_eventos(),
            vec!["dialogo.oi", "dialogo.missao", "dialogo.fim"]
        );
    }

    #[test]
    fn escolher_por_numero_e_fim_direto() {
        let mut c = controle();
        c.iniciar("velho").unwrap();
        c.confirmar();
        c.confirmar();
        c.confirmar();
        c.escolher(9); // não existe: nada acontece
        assert!(c.aberto());
        c.escolher(2); // "Não" -> fim
        assert!(!c.aberto());
        assert_eq!(c.tomar_eventos(), vec!["dialogo.oi", "dialogo.fim"]);
    }

    #[test]
    fn velocidade_zero_mostra_tudo_e_congela_depende_da_config() {
        let mut e = estado();
        e["dialogos"]["velocidade"] = json!(0);
        e["dialogos"]["congela"] = json!(false);
        let mut c = Controle::novo(ler(&e).unwrap().unwrap());
        assert!(!c.congela());
        c.iniciar("velho").unwrap();
        assert!(!c.congela(), "congela: false");
        assert_eq!(var(&mut c, "dialogo_l1"), json!("Olá, viajante! Tudo"));
        assert!(controle().iniciar("nao_existe").is_err());
    }

    #[test]
    fn erros_de_escrita_na_carga_sao_claros() {
        let e = |mut v: Value, f: &dyn Fn(&mut Value)| {
            f(&mut v);
            ler(&v).unwrap_err()
        };
        assert!(e(estado(), &|v| v["dialogos"]["falas"]["velho"][1]
            ["escolhas"][0]["ir"] = json!("xx"))
        .contains("\"xx\""));
        assert!(
            e(estado(), &|v| v["dialogos"]["falas"]["velho"][0]["texto"] =
                json!("a ".repeat(100)))
            .contains("3 linhas")
        );
        assert!(e(estado(), &|v| v["dialogos"]["falas"]["velho"][0]["foo"] =
            json!(1))
        .contains("foo"));
        assert!(e(estado(), &|v| v["dialogos"]["falas"]["velho"][1]
            ["escolhas"] = json!([]))
        .contains("escolhas"));
        assert!(e(estado(), &|v| v["dialogos"]["falas"]["velho"][2]["id"] =
            json!("fim"))
        .contains("reservado"));
        assert!(e(estado(), &|v| v["dialogos"]["velocidade"] = json!(-1)).contains("velocidade"));
        assert!(ler(&json!({})).unwrap().is_none());
    }

    #[test]
    fn id_de_opcao_vira_numero() {
        assert_eq!(numero_da_opcao("dialogo_op2"), Some(2));
        assert_eq!(numero_da_opcao("dialogo_op3_4"), Some(3));
        assert_eq!(numero_da_opcao("dialogo_op9"), None);
        assert_eq!(numero_da_opcao("dialogo_caixa"), None);
        assert_eq!(numero_da_opcao("outro"), None);
    }

    #[test]
    fn preparar_declara_variaveis_e_poe_a_caixa_sem_duplicar_o_que_ja_existe() {
        let mut j = json!({"estado": estado()});
        j["estado"]["vars"] = json!({"pontos": 0, "dialogo_sel": 3});
        preparar(&mut j).unwrap();
        assert_eq!(j["estado"]["vars"]["dialogo_sel"], json!(3));
        assert_eq!(j["estado"]["vars"]["dialogo_l1"], json!(""));
        assert_eq!(j["estado"]["interface"][0]["id"], "dialogo_caixa");
        // A caixa padrão precisa passar pela leitura de verdade da interface.
        crate::ui::ler(&j["estado"]).expect("caixa padrão válida");
        let mut p = json!({"estado": estado()});
        p["estado"]["dialogos"]["interface"] = json!("propria");
        preparar(&mut p).unwrap();
        assert!(p["estado"].get("interface").is_none());
        assert_eq!(p["estado"]["vars"]["dialogo_aberto"], json!(false));
    }

    #[test]
    fn na_vertical_a_caixa_cabe_na_tela_e_tem_mais_linhas() {
        let texto = "palavra ".repeat(20);
        let mut j = json!({"estado": {"tela": {"orientacao": "vertical"},
            "dialogos": {"falas": {"a": [{"quem": "Ana", "texto": texto.trim()}]}}}});
        preparar(&mut j).unwrap();
        let caixa = &j["estado"]["interface"][0];
        assert!(caixa["w"].as_i64().unwrap() <= 450, "{caixa}");
        assert_eq!(j["estado"]["vars"]["dialogo_l7"], "");
        let mut c = Controle::novo(ler(&j["estado"]).unwrap().unwrap());
        assert_eq!(
            c.variaveis()
                .iter()
                .filter(|(n, _)| n.starts_with("dialogo_l"))
                .count(),
            7
        );
        // Na horizontal continua como sempre: três linhas.
        j["estado"].as_object_mut().unwrap().remove("tela");
        let mut c = Controle::novo(ler(&j["estado"]).unwrap().unwrap());
        assert_eq!(
            c.variaveis()
                .iter()
                .filter(|(n, _)| n.starts_with("dialogo_l"))
                .count(),
            3
        );
    }

    #[test]
    fn fala_de_script_divide_o_texto_faz_fila_e_guarda_a_resposta() {
        let mut e = json!({"vars": {}});
        preparar_para_scripts(&mut e).unwrap();
        assert_eq!(e["interface"][0]["id"], "dialogo_caixa");
        let mut c = Controle::novo(ler(&e).unwrap().unwrap());
        c.falar("Ana", &"palavra ".repeat(30), &["Sim".into(), "Não".into()]);
        c.falar("Bia", "Depois", &[]);
        assert_eq!(var(&mut c, "dialogo_quem"), json!("Ana"));
        c.confirmar();
        assert_eq!(var(&mut c, "dialogo_n"), json!(0));
        c.confirmar();
        c.confirmar();
        assert_eq!(var(&mut c, "dialogo_n"), json!(2), "opções na última caixa");
        c.escolher(2);
        assert_eq!(var(&mut c, "dialogo_quem"), json!("Bia"));
        assert_eq!(var(&mut c, "dialogo_resposta"), json!(2));
        c.confirmar();
        c.confirmar();
        assert!(!c.aberto());
    }

    #[test]
    fn descobre_scripts_que_falam() {
        assert!(script_fala("quando('x', function(e) falar('a', 'b') end)"));
        assert!(script_fala("local r = perguntar (\"a\", \"b\")"));
        assert!(!script_fala("local mask = task(1)"));
        assert!(!script_fala("e:falar()"));
    }
}
