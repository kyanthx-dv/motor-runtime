//! Núcleo do runtime do motor.
//!
//! Compatível com o motor JS atual (`core/scene.js` e `core/serializer.js`), que é o oráculo:
//! as regras estão em `contracts/CONTRATO.md` e os casos em `contracts/vetores/*.json`.
//! Os componentes são `serde_json::Value` por enquanto (camada de compatibilidade).

mod animacao;
mod camera;
mod caminho;
pub mod cena;
pub mod comandos;
pub mod erro;
mod fisica;
mod hash;
mod hierarquia;
pub mod laco;
mod listas;
mod passo;
pub mod quadro;
pub mod serializador;
pub mod sprite;
mod tempo;
mod tiles;
mod validar;
mod variaveis;

pub use cena::{Cena, Entidade, ModoGrade};
pub use erro::{Codigo, Erro};
