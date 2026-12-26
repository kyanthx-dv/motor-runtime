//! Scene e Entity. Porta `Scene` de `core/scene.js` mantendo ordem de criação e contadores idênticos.

use crate::erro::{Codigo, Erro};
use crate::hash::Construtor;
use crate::validar::{inteiro, validar, verdadeiro};
use indexmap::IndexMap;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};

/// Limite de `Ritmo.valor`.
pub const RITMO_MAX: f64 = 4.0;

/// Maior inteiro exato em f64 (2^53 - 1). O JS aceita ids maiores; o contrato recusa (estreitamento).
const ID_MAX: f64 = 9_007_199_254_740_991.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Entidade {
    pub id: u64,
    pub nome: String,
    /// Componentes na ordem em que chegaram (a ordem faz parte do contrato). Atenção: `Transform.x/y` e
    /// `Velocity.vx/vy` vivem tipados em `transform`/`velocity` e NÃO aparecem aqui; use `para_json`/`componente`.
    pub(crate) componentes: IndexMap<String, Value, Construtor>,
    /// `Transform.x/y` tipados (a verdade fica aqui, não no `Value`).
    pub(crate) transform: Option<(f64, f64)>,
    /// `Transform.px/py` tipados: a posição de antes do último passo (o passo grava aqui, sem passar por `Value`).
    /// Enquanto for `None`, `px/py` valem o que estiver no JSON do componente (ex.: vindo do `create`).
    pub(crate) prev: Option<(f64, f64)>,
    /// `Velocity.vx/vy` tipados.
    pub(crate) velocity: Option<(f64, f64)>,
    /// `Pai.id` já extraído na criação (evita buscar em `Value` nas operações quentes).
    pai: Option<u64>,
    /// Bit de cada componente presente (ver `Cena::nomes`); só vale enquanto `Cena::sem_indice` for falso.
    pub(crate) mascara: u128,
}

/// `{ a, b, ...resto }`: devolve os campos tipados ao objeto do componente.
fn juntar(resto: &Value, a: (&str, f64), b: (&str, f64)) -> Value {
    let mut m = Map::new();
    m.insert(a.0.to_string(), Value::from(a.1));
    m.insert(b.0.to_string(), Value::from(b.1));
    if let Value::Object(r) = resto {
        for (k, v) in r {
            m.insert(k.clone(), v.clone());
        }
    }
    Value::Object(m)
}

/// Tira `ka`/`kb` (números, já validados) do componente `nome` e os devolve tipados.
fn extrair(
    c: &mut IndexMap<String, Value, Construtor>,
    nome: &str,
    ka: &str,
    kb: &str,
) -> Option<(f64, f64)> {
    let Value::Object(m) = c.get_mut(nome)? else {
        return None;
    };
    let a = m.get(ka)?.as_f64()?;
    let b = m.get(kb)?.as_f64()?;
    let resto: Map<String, Value> = m
        .iter()
        .filter(|(k, _)| k.as_str() != ka && k.as_str() != kb)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    *m = resto;
    Some((a, b))
}

impl Entidade {
    /// Forma do JSON do save: `{ id, nome, ...componentes }`.
    pub fn para_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("id".to_string(), Value::from(self.id));
        m.insert("nome".to_string(), Value::from(self.nome.clone()));
        for (k, v) in &self.componentes {
            m.insert(k.clone(), self.completo(k, v));
        }
        Value::Object(m)
    }

    /// Cópia de um componente, com os campos tipados de volta no lugar.
    fn completo(&self, k: &str, v: &Value) -> Value {
        match (k, self.transform, self.velocity) {
            ("Transform", Some((x, y)), _) => {
                let mut j = juntar(v, ("x", x), ("y", y));
                if let (Some((px, py)), Value::Object(m)) = (self.prev, &mut j) {
                    m.insert("px".to_string(), Value::from(px));
                    m.insert("py".to_string(), Value::from(py));
                }
                j
            }
            ("Velocity", _, Some((vx, vy))) => juntar(v, ("vx", vx), ("vy", vy)),
            _ => v.clone(),
        }
    }

    /// Um componente como JSON (com `x/y` e `vx/vy` de volta no lugar).
    pub fn componente(&self, nome: &str) -> Option<Value> {
        if nome == "id" || nome == "nome" {
            return None;
        }
        // Só este: copiar a entidade inteira para ler um componente custava quase tudo do passo dos scripts.
        Some(self.completo(nome, self.componentes.get(nome)?))
    }

    /// Id do pai, se houver `Pai` válido.
    pub fn pai(&self) -> Option<u64> {
        self.pai
    }
}

/// Lê `Pai.id` dos componentes (só na criação).
fn pai_de(componentes: &IndexMap<String, Value, Construtor>) -> Option<u64> {
    let p = componentes.get("Pai").filter(|v| verdadeiro(v))?;
    let f = inteiro(p.as_object()?.get("id")?)?;
    Some(f as u64)
}

/// Quando a física usa a grade espacial para podar pares.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ModoGrade {
    /// Só quando a cena é esparsa o bastante para a grade compensar (padrão).
    #[default]
    Auto,
    /// Sempre (com cena pequena, não: abaixo de 48 corpos varre todos os pares). Serve para teste.
    Sempre,
    /// Nunca: varre todos os pares, como o JS.
    Nunca,
}

#[derive(Debug, Clone)]
pub struct Cena {
    pub(crate) entidades: IndexMap<u64, Entidade, Construtor>,
    /// Índice pai -> filhos existentes (a chave pode apontar para um pai que não existe).
    pub(crate) filhos: HashMap<u64, Vec<u64>, Construtor>,
    /// Nome de componente -> bit (até 128 nomes distintos por cena). Acima disso `sem_indice` liga e a query usa o caminho lento.
    pub(crate) nomes: HashMap<String, u32, Construtor>,
    pub(crate) sem_indice: bool,
    pub(crate) proximo: u64,
    pub(crate) remover: BTreeSet<u64>,
    /// Estado aberto da cena (variáveis, câmera, ...): JSON puro por enquanto.
    pub estado: Value,
    pub jogando: bool,
    /// Tempo simulado (soma dos `dt` dos passos) e número de passos, como `Engine.tempo`/`Engine.passos`.
    pub tempo: f64,
    pub passos: u64,
    /// Poda de pares da física por grade espacial. O resultado é idêntico em qualquer modo; só muda o caminho de cálculo.
    pub fisica_grade: ModoGrade,
    /// Maior velocidade que a física deixa (pixels por segundo). Quem hospeda pode subir; os subpassos acompanham.
    pub vel_max: f64,
    /// Eixos de entrada (x, y) em [-1, 1] para o `controles`; quem hospeda o loop atualiza antes de cada passo.
    pub entrada: (f64, f64),
    /// Decisão do modo `Auto`, válida por alguns passos: (passos até reavaliar, usar a grade?).
    pub(crate) grade_cache: (u32, bool),
    /// Eventos emitidos pelas operações (ex.: `variavel-mudou`), na ordem; `eventos_pendentes` esvazia a fila.
    pub(crate) eventos: Vec<(String, Value)>,
    pub(crate) tempo_estado: crate::tempo::Tempo,
    pub(crate) laco: crate::laco::Laco,
}

impl Default for Cena {
    fn default() -> Self {
        Self::nova()
    }
}

impl Entidade {
    /// Ver `Cena::ritmo`.
    pub(crate) fn ritmo(&self) -> f64 {
        self.componentes
            .get("Ritmo")
            .and_then(|r| r.get("valor"))
            .and_then(Value::as_f64)
            .map_or(1.0, |v| v.clamp(0.0, RITMO_MAX))
    }
}

impl Cena {
    pub fn nova() -> Self {
        Cena {
            entidades: IndexMap::default(),
            filhos: HashMap::default(),
            nomes: HashMap::default(),
            sem_indice: false,
            proximo: 1,
            remover: BTreeSet::new(),
            estado: Value::Object(Map::new()),
            jogando: false,
            tempo: 0.0,
            passos: 0,
            fisica_grade: ModoGrade::Auto,
            vel_max: crate::fisica::VEL_MAX,
            entrada: (0.0, 0.0),
            grade_cache: (0, false),
            eventos: Vec::new(),
            tempo_estado: Default::default(),
            laco: Default::default(),
        }
    }

    /// Entrega e esvazia os eventos emitidos desde a última chamada.
    pub fn eventos_pendentes(&mut self) -> Vec<(String, Value)> {
        std::mem::take(&mut self.eventos)
    }

    pub fn proximo_id(&self) -> u64 {
        self.proximo
    }

    /// Ids na ordem de criação.
    pub fn ids(&self) -> Vec<u64> {
        self.entidades.keys().copied().collect()
    }

    /// Ids marcados para remoção no próximo `flush`, em ordem crescente.
    pub fn remover_ids(&self) -> Vec<u64> {
        self.remover.iter().copied().collect()
    }

    pub fn len(&self) -> usize {
        self.entidades.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entidades.is_empty()
    }

    /// `(id, Transform.x, Transform.y)` de cada entidade que tem `Transform`, na ordem de criação. Só leitura:
    /// não aloca nem altera a cena (usado para empacotar posições sem passar por `Value`).
    pub fn posicoes(&self) -> impl Iterator<Item = (u64, f64, f64)> + '_ {
        self.entidades
            .values()
            .filter_map(|e| e.transform.map(|(x, y)| (e.id, x, y)))
    }

    pub fn get(&self, id: u64) -> Option<&Entidade> {
        self.entidades.get(&id)
    }

    /// Primeira entidade (por ordem de criação) com esse nome.
    pub fn find(&self, nome: &str) -> Option<&Entidade> {
        self.entidades.values().find(|e| e.nome == nome)
    }

    pub fn find_all(&self, nome: &str) -> Vec<u64> {
        self.entidades
            .values()
            .filter(|e| e.nome == nome)
            .map(|e| e.id)
            .collect()
    }

    /// Cria uma entidade. ATENÇÃO (igual ao JS): o contador de ids avança ANTES da validação dos
    /// componentes, então um `create` recusado por validação consome um id.
    pub fn create(&mut self, dados: &Value) -> Result<u64, Erro> {
        let Value::Object(obj) = dados else {
            return Err(Erro::novo(
                Codigo::CreateDadosInvalidos,
                "create precisa de um objeto",
            ));
        };
        let explicito = match obj.get("id") {
            None | Some(Value::Null) => None,
            Some(v) => match inteiro(v) {
                Some(f) if (0.0..=ID_MAX).contains(&f) => Some(f as u64),
                _ => {
                    return Err(Erro::novo(
                        Codigo::IdInvalido,
                        "id de entidade precisa ser um inteiro >= 0 (até 2^53-1)",
                    ))
                }
            },
        };
        let id = match explicito {
            Some(i) => i,
            None => {
                let i = self.proximo;
                self.proximo += 1;
                i
            }
        };
        if self.entidades.contains_key(&id) {
            return Err(Erro::novo(
                Codigo::IdDuplicado,
                format!("id de entidade duplicado: {id}"),
            ));
        }
        if id >= self.proximo {
            self.proximo = id + 1;
        }
        let nome = match obj.get("nome") {
            Some(v) if verdadeiro(v) => match v {
                Value::String(s) => s.clone(),
                _ => {
                    return Err(Erro::novo(
                        Codigo::NomeInvalido,
                        "nome precisa ser texto (estreitamento do contrato)",
                    ))
                }
            },
            _ => String::new(),
        };
        let mut componentes = IndexMap::default();
        for (k, v) in obj {
            if k != "id" && k != "nome" {
                componentes.insert(k.clone(), v.clone());
            }
        }
        validar(id, &nome, &componentes)?;
        let pai = pai_de(&componentes);
        let mut mascara = 0u128;
        for k in componentes.keys() {
            match self.bit(k) {
                Some(b) => mascara |= 1u128 << b,
                None => self.sem_indice = true,
            }
        }
        if let Some(p) = pai {
            self.filhos.entry(p).or_default().push(id);
        }
        let transform = extrair(&mut componentes, "Transform", "x", "y");
        let velocity = extrair(&mut componentes, "Velocity", "vx", "vy");
        self.entidades.insert(
            id,
            Entidade {
                id,
                nome,
                componentes,
                transform,
                prev: None,
                velocity,
                pai,
                mascara,
            },
        );
        Ok(id)
    }

    /// Só marca. A remoção real acontece no `flush`. Remover um pai marca todos os descendentes.
    pub fn destroy(&mut self, id: u64) {
        self.remover.insert(id);
        // Mesmo resultado do JS (ponto fixo sobre TODAS as marcadas), mas andando só pelo índice de filhos.
        let mut pilha: Vec<u64> = self.remover.iter().copied().collect();
        while let Some(p) = pilha.pop() {
            if let Some(fs) = self.filhos.get(&p) {
                for &c in fs {
                    if self.remover.insert(c) {
                        pilha.push(c);
                    }
                }
            }
        }
    }

    /// Remove as marcadas, preservando a ordem de criação das que ficam.
    pub fn flush(&mut self) {
        let marcadas = std::mem::take(&mut self.remover);
        if marcadas.is_empty() {
            return;
        }
        // Uma passada só (retain preserva a ordem); remover um a um custaria O(n) por entidade.
        let pais: BTreeSet<u64> = marcadas
            .iter()
            .filter_map(|id| self.entidades.get(id).and_then(|e| e.pai))
            .collect();
        for p in pais {
            if let Some(lista) = self.filhos.get_mut(&p) {
                lista.retain(|c| !marcadas.contains(c));
            }
        }
        self.entidades.retain(|id, _| !marcadas.contains(id));
    }

    /// Cópia sem id e sem `Modelo`; `ajustes.x`/`ajustes.y` trocam a posição se houver `Transform`.
    pub fn clonar(&mut self, origem: u64, ajustes: &Value) -> Result<u64, Erro> {
        let src = self.entidades.get(&origem).ok_or_else(|| {
            Erro::novo(
                Codigo::OrigemInexistente,
                "clonar: objeto de origem não existe",
            )
        })?;
        let Value::Object(completo) = src.para_json() else {
            unreachable!("para_json sempre devolve objeto")
        };
        let mut m: Map<String, Value> = completo
            .iter()
            .filter(|(k, _)| k.as_str() != "id" && k.as_str() != "Modelo")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if let Some(Value::Object(t)) = m.get_mut("Transform") {
            for k in ["x", "y"] {
                if let Some(v) = ajustes.as_object().and_then(|a| a.get(k)) {
                    t.insert(k.to_string(), v.clone());
                }
            }
        }
        self.create(&Value::Object(m))
    }

    /// Lê um campo numérico de um componente (ex.: `numero(id, "Transform", "x")`).
    pub fn numero(&self, id: u64, comp: &str, campo: &str) -> Option<f64> {
        let e = self.entidades.get(&id)?;
        let json = || e.componentes.get(comp)?.as_object()?.get(campo)?.as_f64();
        match (comp, campo) {
            ("Transform", "x") => e.transform.map(|t| t.0),
            ("Transform", "y") => e.transform.map(|t| t.1),
            ("Velocity", "vx") => e.velocity.map(|t| t.0),
            ("Velocity", "vy") => e.velocity.map(|t| t.1),
            ("Transform", "px") => e.prev.map(|t| t.0).or_else(json),
            ("Transform", "py") => e.prev.map(|t| t.1).or_else(json),
            _ => json(),
        }
    }

    /// Põe o objeto em `(x, y)` do mundo. Num filho, muda a distância ao pai (`Pai.dx/dy`): sem isso a hierarquia
    /// desfazia a mudança no passo seguinte.
    pub fn mover_para(&mut self, id: u64, x: f64, y: f64) -> bool {
        if !(x.is_finite() && y.is_finite()) {
            return false;
        }
        if self
            .entidades
            .get(&id)
            .is_none_or(|e| e.transform.is_none())
        {
            return false;
        }
        let pai = self.entidades.get(&id).and_then(|e| e.pai());
        let onde = pai.and_then(|p| self.entidades.get(&p)?.transform);
        if let (Some(p), Some((px, py))) = (pai, onde) {
            let rot = self.numero(p, "Transform", "rot").unwrap_or(0.0);
            let (mut dx, mut dy) = (x - px, y - py);
            if let Some(Value::Object(m)) = self.comp_mut(id, "Pai") {
                if m.get("girar") == Some(&Value::Bool(true)) {
                    let (c, s) = (rot.cos(), rot.sin());
                    (dx, dy) = (dx * c + dy * s, dy * c - dx * s);
                }
                m.insert("dx".to_string(), Value::from(dx));
                m.insert("dy".to_string(), Value::from(dy));
            }
        }
        if let Some(e) = self.entidades.get_mut(&id) {
            e.transform = Some((x, y));
        }
        true
    }

    /// `Ritmo.valor`: a velocidade do tempo deste objeto (0 a 4; 1, ou sem o componente, é o normal).
    pub fn ritmo(&self, id: u64) -> f64 {
        self.entidades.get(&id).map_or(1.0, |e| e.ritmo())
    }

    /// Troca um campo (número, booleano ou texto) de um componente genérico, só se ele JÁ existe e o novo valor é do
    /// mesmo tipo. Não serve para os componentes com campos tipados (`Transform`, `Velocity`) nem para `Pai`.
    pub fn definir_valor(&mut self, id: u64, comp: &str, campo: &str, valor: &Value) -> bool {
        if matches!(comp, "Transform" | "Velocity" | "Pai") {
            return false;
        }
        if valor.as_f64().is_some_and(|n| !n.is_finite()) {
            return false;
        }
        let Some(e) = self.entidades.get_mut(&id) else {
            return false;
        };
        let Some(Value::Object(m)) = e.componentes.get_mut(comp) else {
            return false;
        };
        match (m.get_mut(campo), valor) {
            (Some(v @ Value::Number(_)), Value::Number(_))
            | (Some(v @ Value::Bool(_)), Value::Bool(_))
            | (Some(v @ Value::String(_)), Value::String(_)) => {
                *v = valor.clone();
                true
            }
            _ => false,
        }
    }

    /// Grava qualquer valor JSON num campo de um componente genérico que já existe (cria o campo se faltar).
    /// Para estado interno de sistemas do hospedeiro (ex.: `Animacao._forca`). Não serve para `Transform`,
    /// `Velocity` nem `Pai` (campos tipados ou com índice). Devolve se gravou.
    pub fn definir_livre(&mut self, id: u64, comp: &str, campo: &str, valor: Value) -> bool {
        if matches!(comp, "Transform" | "Velocity" | "Pai") {
            return false;
        }
        let Some(Value::Object(m)) = self
            .entidades
            .get_mut(&id)
            .and_then(|e| e.componentes.get_mut(comp))
        else {
            return false;
        };
        m.insert(campo.to_string(), valor);
        true
    }

    /// Põe (ou troca) um componente genérico numa entidade que já existe. Não serve para os que têm campos tipados ou
    /// índice (`Transform`, `Velocity`, `Pai`) nem para `Modelo`, que esconde a entidade. Devolve se pôs.
    pub fn anexar(&mut self, id: u64, comp: &str, valor: Value) -> bool {
        let reservado = matches!(
            comp,
            "Transform" | "Velocity" | "Pai" | "Modelo" | "id" | "nome"
        );
        if reservado || !valor.is_object() || !self.entidades.contains_key(&id) {
            return false;
        }
        self.por_componente(id, comp, valor);
        true
    }

    /// Troca um campo numérico que JÁ existe, sem passar por `create`. Recusa valor não finito e os campos
    /// que têm regra própria (`Transform.escala`) ou alimentam índices (`Pai.id`). Devolve se mudou.
    pub fn definir_numero(&mut self, id: u64, comp: &str, campo: &str, valor: f64) -> bool {
        if !valor.is_finite()
            || (comp == "Transform" && campo == "escala")
            || (comp == "Pai" && campo == "id")
        {
            return false;
        }
        let Some(e) = self.entidades.get_mut(&id) else {
            return false;
        };
        let tipado = match (comp, campo) {
            ("Transform", "x") => Some((&mut e.transform, true)),
            ("Transform", "y") => Some((&mut e.transform, false)),
            ("Velocity", "vx") => Some((&mut e.velocity, true)),
            ("Velocity", "vy") => Some((&mut e.velocity, false)),
            // px/py tipados (depois do primeiro passo); antes disso vivem só no JSON do componente.
            ("Transform", "px") if e.prev.is_some() => Some((&mut e.prev, true)),
            ("Transform", "py") if e.prev.is_some() => Some((&mut e.prev, false)),
            _ => None,
        };
        if let Some((slot, primeiro)) = tipado {
            return match slot {
                Some(t) => {
                    if primeiro {
                        t.0 = valor;
                    } else {
                        t.1 = valor;
                    }
                    true
                }
                None => false,
            };
        }
        let Some(Value::Object(m)) = e.componentes.get_mut(comp) else {
            return false;
        };
        match m.get_mut(campo) {
            Some(v @ Value::Number(_)) => {
                *v = Value::from(valor);
                true
            }
            _ => false,
        }
    }

    /// Percorre, em ordem de criação, as entidades que têm `Transform` e `Velocity`, entregando a posição para
    /// ser alterada e a velocidade. Respeita `jogando` (esconde `Modelo`). É o "laço quente" de um sistema de movimento.
    pub fn para_cada_movel(&mut self, mut f: impl FnMut(u64, &mut (f64, f64), (f64, f64))) {
        let jogando = self.jogando;
        let sem_indice = self.sem_indice;
        let bit_modelo = self.nomes.get("Modelo").map_or(0, |&b| 1u128 << b);
        for e in self.entidades.values_mut() {
            if jogando {
                let modelo = if sem_indice {
                    e.componentes.contains_key("Modelo")
                } else {
                    e.mascara & bit_modelo != 0
                };
                if modelo {
                    continue;
                }
            }
            if let (Some(t), Some(v)) = (e.transform.as_mut(), e.velocity) {
                f(e.id, t, v);
            }
        }
    }

    /// Bit do componente `nome`, registrando-o se for novo. `None` quando já há 128 nomes.
    fn bit(&mut self, nome: &str) -> Option<u32> {
        if let Some(&b) = self.nomes.get(nome) {
            return Some(b);
        }
        if self.nomes.len() >= 128 {
            return None;
        }
        let b = self.nomes.len() as u32;
        self.nomes.insert(nome.to_string(), b);
        Some(b)
    }

    /// Componente genérico (`Value`) para edição no lugar. Não serve para os campos tipados `Transform.x/y`/`Velocity.vx/vy`.
    /// Chama `f` em cada entidade visível que tem `Transform` (mesma regra de `query(&["Transform"])`), em ordem de
    /// criação, sem montar lista de ids nem buscar cada uma por id.
    pub(crate) fn para_cada_transform_mut(&mut self, mut f: impl FnMut(&mut Entidade)) {
        if self.sem_indice {
            for id in self.query(&["Transform"]) {
                if let Some(e) = self.entidades.get_mut(&id) {
                    f(e);
                }
            }
            return;
        }
        let Some(&b) = self.nomes.get("Transform") else {
            return;
        };
        let exigida = 1u128 << b;
        let ocultar = if self.jogando {
            self.nomes.get("Modelo").map_or(0, |&m| 1u128 << m)
        } else {
            0
        };
        for e in self.entidades.values_mut() {
            if e.mascara & ocultar == 0 && e.mascara & exigida == exigida {
                f(e);
            }
        }
    }

    pub(crate) fn comp_mut(&mut self, id: u64, nome: &str) -> Option<&mut Value> {
        self.entidades.get_mut(&id)?.componentes.get_mut(nome)
    }

    /// `e[nome] = valor`: troca no lugar (mantém a posição) ou acrescenta ao fim, e mantém o índice de componentes.
    pub(crate) fn por_componente(&mut self, id: u64, nome: &str, valor: Value) {
        let bit = self.bit(nome);
        if bit.is_none() {
            self.sem_indice = true;
        }
        if let Some(e) = self.entidades.get_mut(&id) {
            e.componentes.insert(nome.to_string(), valor);
            if let Some(b) = bit {
                e.mascara |= 1u128 << b;
            }
        }
    }

    /// `delete e[nome]`.
    pub(crate) fn tirar_componente(&mut self, id: u64, nome: &str) {
        let bit = self.nomes.get(nome).copied();
        if let Some(e) = self.entidades.get_mut(&id) {
            e.componentes.shift_remove(nome);
            if let Some(b) = bit {
                e.mascara &= !(1u128 << b);
            }
        }
    }

    /// `e.Velocity ||= { vx: 0, vy: 0 }`.
    pub(crate) fn garantir_velocity(&mut self, id: u64) {
        let falta = self
            .entidades
            .get(&id)
            .is_some_and(|e| e.velocity.is_none());
        if falta {
            self.por_componente(id, "Velocity", Value::Object(Map::new()));
            if let Some(e) = self.entidades.get_mut(&id) {
                e.velocity = Some((0.0, 0.0));
            }
        }
    }

    pub(crate) fn velocity_mut(&mut self, id: u64) -> Option<&mut (f64, f64)> {
        self.entidades.get_mut(&id)?.velocity.as_mut()
    }

    /// Entidades (ids, em ordem de criação) que têm TODOS os componentes pedidos.
    /// Durante o jogo (`jogando`), entidades com `Modelo` ficam de fora.
    pub fn query(&self, comp: &[&str]) -> Vec<u64> {
        if self.sem_indice {
            return self.query_lento(comp);
        }
        let mut exigida = 0u128;
        for c in comp {
            if *c == "id" || *c == "nome" {
                continue;
            }
            match self.nomes.get(*c) {
                Some(&b) => exigida |= 1u128 << b,
                // Nenhuma entidade jamais teve esse componente.
                None => return Vec::new(),
            }
        }
        let ocultar = if self.jogando {
            self.nomes.get("Modelo").map_or(0, |&b| 1u128 << b)
        } else {
            0
        };
        self.entidades
            .values()
            .filter(|e| e.mascara & ocultar == 0 && e.mascara & exigida == exigida)
            .map(|e| e.id)
            .collect()
    }

    fn query_lento(&self, comp: &[&str]) -> Vec<u64> {
        self.entidades
            .values()
            .filter(|e| !(self.jogando && e.componentes.contains_key("Modelo")))
            .filter(|e| {
                comp.iter()
                    .all(|c| *c == "id" || *c == "nome" || e.componentes.contains_key(*c))
            })
            .map(|e| e.id)
            .collect()
    }

    pub fn clear(&mut self) {
        self.entidades.clear();
        self.filhos.clear();
        self.nomes.clear();
        self.sem_indice = false;
        self.eventos.clear();
        self.remover.clear();
        self.proximo = 1;
        self.estado = Value::Object(Map::new());
        self.jogando = false;
    }

    /// `ancestral` está na cadeia de pais de `e`? (limite de 100 saltos, como o JS)
    pub(crate) fn descende_de(&self, e: &Entidade, ancestral: &Entidade) -> bool {
        let mut atual = Some(e);
        let mut n = 0;
        while let Some(x) = atual {
            let Some(p) = x.pai() else { break };
            if n >= 100 {
                break;
            }
            n += 1;
            if p == ancestral.id {
                return true;
            }
            atual = self.entidades.get(&p);
        }
        false
    }
}
