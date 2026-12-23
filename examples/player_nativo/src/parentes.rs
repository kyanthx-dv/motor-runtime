//! Pai e filhos (componente `Pai`). Sem SDL.
//!
//! Nas regras, o `alvo` pode andar pela hierarquia a partir de `a` ou `b`: `"a.pai"`, `"a.filhos"`,
//! `"a.filho:copa"` (pelo nome), `"a.filho:0"` (pelo número, na ordem de criação) e combinações, como
//! `"a.pai.filhos"`. Nos scripts: `e.pai()`, `e.filhos()`, `e.filho("copa")`, `e.filho(0)`.
use runtime_core::Cena;

pub fn pai(cena: &Cena, id: u64) -> Option<u64> {
    cena.get(id)?.pai().filter(|p| cena.get(*p).is_some())
}

/// Filhos diretos, na ordem de criação.
pub fn filhos(cena: &Cena, id: u64) -> Vec<u64> {
    let mut v: Vec<u64> = cena
        .ids()
        .into_iter()
        .filter(|i| cena.get(*i).is_some_and(|e| e.pai() == Some(id)))
        .collect();
    v.sort_unstable();
    v
}

#[derive(Debug, PartialEq)]
enum Passo<'a> {
    Pai,
    Filhos,
    Nome(&'a str),
    Numero(usize),
}

/// `Some` se o alvo é relativo (começa com `a.` ou `b.`): o lado (`true` = `a`) e o resto.
pub fn relativo(alvo: &str) -> Option<(bool, &str)> {
    alvo.strip_prefix("a.")
        .map(|r| (true, r))
        .or_else(|| alvo.strip_prefix("b.").map(|r| (false, r)))
}

fn passos(resto: &str) -> Option<Vec<Passo<'_>>> {
    resto
        .split('.')
        .map(|p| match p {
            "pai" => Some(Passo::Pai),
            "filhos" => Some(Passo::Filhos),
            _ => p
                .strip_prefix("filho:")
                .filter(|n| !n.is_empty())
                .map(|n| n.parse().map_or(Passo::Nome(n), Passo::Numero)),
        })
        .collect()
}

/// Erro claro para um alvo relativo mal escrito (outros alvos passam).
pub fn validar(alvo: &str, onde: &str) -> Result<(), String> {
    match relativo(alvo) {
        Some((_, r)) if passos(r).is_none() => Err(format!(
            "{onde}: alvo \"{alvo}\" inválido (use a.pai, a.filhos, a.filho:nome ou a.filho:0)"
        )),
        _ => Ok(()),
    }
}

/// Ids do alvo: relativo anda pela hierarquia; senão, todos os objetos com esse nome.
pub fn resolver(cena: &Cena, par: (u64, u64), alvo: &str) -> Vec<u64> {
    let Some((lado_a, resto)) = relativo(alvo) else {
        return cena.find_all(alvo);
    };
    let Some(passos) = passos(resto) else {
        return Vec::new();
    };
    let inicio = if lado_a { par.0 } else { par.1 };
    let mut atual = vec![inicio];
    for p in passos {
        let mut prox = Vec::new();
        for id in atual {
            match p {
                Passo::Pai => prox.extend(pai(cena, id)),
                Passo::Filhos => prox.extend(filhos(cena, id)),
                Passo::Numero(n) => prox.extend(filhos(cena, id).get(n).copied()),
                Passo::Nome(n) => prox.extend(
                    filhos(cena, id)
                        .into_iter()
                        .find(|f| cena.get(*f).is_some_and(|e| e.nome == n)),
                ),
            }
        }
        prox.sort_unstable();
        prox.dedup();
        atual = prox;
    }
    atual
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn cena() -> (Cena, u64, u64, u64) {
        let mut c = Cena::nova();
        let arvore = c
            .create(&json!({"nome": "arvore", "Transform": {"x": 0, "y": 0}}))
            .unwrap();
        let filho = |c: &mut Cena, n: &str| {
            c.create(&json!({"nome": n, "Transform": {"x": 0, "y": 0}, "Pai": {"id": arvore}}))
                .unwrap()
        };
        let copa = filho(&mut c, "copa");
        let tronco = filho(&mut c, "tronco");
        (c, arvore, copa, tronco)
    }

    #[test]
    fn anda_pela_hierarquia() {
        let (c, arvore, copa, tronco) = cena();
        let par = (arvore, copa);
        assert_eq!(resolver(&c, par, "a.filhos"), vec![copa, tronco]);
        assert_eq!(resolver(&c, par, "a.filho:tronco"), vec![tronco]);
        assert_eq!(resolver(&c, par, "a.filho:1"), vec![tronco]);
        assert_eq!(resolver(&c, par, "b.pai"), vec![arvore]);
        assert_eq!(resolver(&c, par, "b.pai.filho:copa"), vec![copa]);
        assert!(resolver(&c, par, "a.pai").is_empty());
        assert!(resolver(&c, par, "a.filho:9").is_empty());
        assert_eq!(resolver(&c, par, "copa"), vec![copa]);
        assert!(validar("a.irmao", "t").is_err());
        assert!(validar("b.filho:", "t").is_err());
        assert!(validar("qualquer nome", "t").is_ok());
    }
}
