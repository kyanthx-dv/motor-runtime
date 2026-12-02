//! Contrato de comandos dos scripts (convidados): um lote JSON por invocação, aplicado **de forma atômica**.
//! Primeiro o lote inteiro é validado contra o estado atual (formato, ids, campos, números finitos, limites);
//! só se tudo for válido ele é aplicado. Qualquer erro recusa o lote todo, e nada muda na cena.
//!
//! Comandos (`op`): `definir` (id, comp, campo, valor), `destruir` (id), `criar` (dados), `depois` (seg, token),
//! `tween` (id, comp, campo, valor, dur, curva?, fim?) e `emitir` (nome, dados?).
//! Um comando só enxerga o estado de ANTES do lote (ids criados no lote só valem no lote seguinte).

use crate::cena::Cena;
use crate::erro::{Codigo, Erro};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// Máximo de comandos por lote.
pub const MAX_COMANDOS: usize = 1000;
const MAX_NOME_EVENTO: usize = 64;

fn invalido(i: usize, c: Codigo, detalhe: impl std::fmt::Display) -> Erro {
    Erro::novo(c, format!("comando {i}: {detalhe}"))
}

fn id_de(o: &Map<String, Value>, i: usize) -> Result<u64, Erro> {
    match o.get("id").and_then(Value::as_f64) {
        Some(f) if f >= 0.0 && f.fract() == 0.0 && f <= 9_007_199_254_740_991.0 => Ok(f as u64),
        _ => Err(invalido(
            i,
            Codigo::ComandoInvalido,
            "id precisa ser um inteiro >= 0",
        )),
    }
}

fn texto<'a>(o: &'a Map<String, Value>, k: &str, i: usize) -> Result<&'a str, Erro> {
    o.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| invalido(i, Codigo::ComandoInvalido, format!("{k} precisa ser texto")))
}

fn numero(o: &Map<String, Value>, k: &str, i: usize) -> Result<f64, Erro> {
    o.get(k)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .ok_or_else(|| {
            invalido(
                i,
                Codigo::ComandoInvalido,
                format!("{k} precisa ser um número finito"),
            )
        })
}

/// Texto de um campo, sem alocar (ausente ou não-texto vira ""). A validação já garantiu os campos usados.
fn st<'a>(o: &'a Map<String, Value>, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).unwrap_or("")
}

fn token(o: &Map<String, Value>, k: &str, i: usize) -> Result<u64, Erro> {
    o.get(k).and_then(Value::as_u64).ok_or_else(|| {
        invalido(
            i,
            Codigo::ComandoInvalido,
            format!("{k} precisa ser um inteiro >= 0"),
        )
    })
}

impl Cena {
    /// Valida e aplica um lote de comandos. Devolve os ids criados (na ordem dos `criar`).
    /// Em caso de erro nada foi aplicado.
    pub fn aplicar_comandos(&mut self, lote: &Value) -> Result<Vec<u64>, Erro> {
        let Value::Array(cmds) = lote else {
            return Err(Erro::novo(
                Codigo::LoteInvalido,
                "o lote precisa ser uma lista de comandos",
            ));
        };
        if cmds.len() > MAX_COMANDOS {
            return Err(Erro::novo(
                Codigo::LoteInvalido,
                format!("lote com {} comandos (máximo {MAX_COMANDOS})", cmds.len()),
            ));
        }
        // 1) validar tudo
        let (mut folga_depois, mut folga_tween) = self.folga_tempo();
        let mut ids_novos: HashSet<u64> = HashSet::new();
        for (i, c) in cmds.iter().enumerate() {
            let Value::Object(o) = c else {
                return Err(invalido(
                    i,
                    Codigo::ComandoInvalido,
                    "precisa ser um objeto",
                ));
            };
            let op = texto(o, "op", i)?;
            match op {
                "definir" => {
                    let (id, comp, campo) =
                        (id_de(o, i)?, texto(o, "comp", i)?, texto(o, "campo", i)?);
                    numero(o, "valor", i)?;
                    let proibido = (comp == "Transform" && campo == "escala")
                        || (comp == "Pai" && campo == "id");
                    if proibido || self.numero(id, comp, campo).is_none() {
                        return Err(invalido(
                            i,
                            Codigo::ComandoInvalido,
                            format!(
                                "{comp}.{campo} não é um campo numérico alterável da entidade {id}"
                            ),
                        ));
                    }
                }
                "destruir" => {
                    let id = id_de(o, i)?;
                    if self.get(id).is_none() {
                        return Err(invalido(
                            i,
                            Codigo::ComandoInvalido,
                            format!("entidade {id} não existe"),
                        ));
                    }
                }
                "criar" => {
                    let dados = o.get("dados").ok_or_else(|| {
                        invalido(i, Codigo::ComandoInvalido, "criar precisa de dados")
                    })?;
                    // Validação dos componentes numa cena descartável (não mexe nesta).
                    Cena::nova()
                        .create(dados)
                        .map_err(|e| Erro::novo(e.codigo, format!("comando {i}: {}", e.detalhe)))?;
                    if let Some(id) = dados.get("id").and_then(Value::as_u64) {
                        if self.get(id).is_some() || !ids_novos.insert(id) {
                            return Err(invalido(
                                i,
                                Codigo::IdDuplicado,
                                format!("id {id} já existe"),
                            ));
                        }
                    }
                }
                "depois" => {
                    let seg = o.get("seg").and_then(Value::as_f64).unwrap_or(f64::NAN);
                    Cena::validar_depois(seg)
                        .map_err(|e| Erro::novo(e.codigo, format!("comando {i}: {}", e.detalhe)))?;
                    token(o, "token", i)?;
                    if folga_depois == 0 {
                        return Err(invalido(
                            i,
                            Codigo::TempoLimite,
                            "limite de temporizadores ativos",
                        ));
                    }
                    folga_depois -= 1;
                }
                "tween" => {
                    let (id, comp, campo) =
                        (id_de(o, i)?, texto(o, "comp", i)?, texto(o, "campo", i)?);
                    let valor = o.get("valor").and_then(Value::as_f64).unwrap_or(f64::NAN);
                    let dur = o.get("dur").and_then(Value::as_f64).unwrap_or(f64::NAN);
                    let curva = o.get("curva").and_then(Value::as_str).unwrap_or("");
                    self.validar_tween(id, comp, campo, valor, dur, curva)
                        .map_err(|e| Erro::novo(e.codigo, format!("comando {i}: {}", e.detalhe)))?;
                    if o.get("fim").is_some_and(|f| !matches!(f, Value::Null)) {
                        token(o, "fim", i)?;
                    }
                    if folga_tween == 0 {
                        return Err(invalido(
                            i,
                            Codigo::TweenLimite,
                            "limite de animações ativas",
                        ));
                    }
                    folga_tween -= 1;
                }
                "emitir" => {
                    let nome = texto(o, "nome", i)?;
                    if nome.is_empty() || nome.chars().count() > MAX_NOME_EVENTO {
                        return Err(invalido(
                            i,
                            Codigo::ComandoInvalido,
                            "nome do evento inválido",
                        ));
                    }
                }
                outro => {
                    return Err(invalido(
                        i,
                        Codigo::ComandoDesconhecido,
                        format!("op desconhecida \"{outro}\""),
                    ))
                }
            }
        }
        // 2) aplicar (a validação garante que nada aqui falha)
        let u = |o: &Map<String, Value>, k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(0);
        let f = |o: &Map<String, Value>, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let mut criados = Vec::new();
        for c in cmds {
            let Value::Object(o) = c else { continue };
            match st(o, "op") {
                "definir" => {
                    self.definir_numero(u(o, "id"), st(o, "comp"), st(o, "campo"), f(o, "valor"));
                }
                "destruir" => self.destroy(u(o, "id")),
                "criar" => {
                    if let Some(dados) = o.get("dados") {
                        if let Ok(id) = self.create(dados) {
                            criados.push(id);
                        }
                    }
                }
                "depois" => {
                    let _ = self.depois(f(o, "seg"), u(o, "token"));
                }
                "tween" => {
                    let _ = self.tween(
                        u(o, "id"),
                        st(o, "comp"),
                        st(o, "campo"),
                        f(o, "valor"),
                        f(o, "dur"),
                        st(o, "curva"),
                        o.get("fim").and_then(Value::as_u64),
                    );
                }
                "emitir" => {
                    let dados = o.get("dados").cloned().unwrap_or(Value::Null);
                    self.eventos.push((st(o, "nome").to_string(), dados));
                }
                _ => {}
            }
        }
        Ok(criados)
    }
}
