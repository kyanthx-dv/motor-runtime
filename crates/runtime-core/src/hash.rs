//! Hasher rápido e não criptográfico (estilo FxHash) para as tabelas internas. Sem dependência nova.
//! Seguro aqui porque as chaves vêm do projeto do próprio usuário, não de um atacante em rede.

use std::hash::{BuildHasherDefault, Hasher};

const K: u64 = 0xf135_7aea_2e62_a9c5;

#[derive(Default, Clone, Copy)]
pub struct FxHasher {
    hash: u64,
}

impl FxHasher {
    fn somar(&mut self, w: u64) {
        self.hash = self.hash.wrapping_add(w).wrapping_mul(K);
    }
}

impl Hasher for FxHasher {
    fn write(&mut self, bytes: &[u8]) {
        for parte in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..parte.len()].copy_from_slice(parte);
            self.somar(u64::from_le_bytes(b));
        }
    }

    fn write_u8(&mut self, i: u8) {
        self.somar(u64::from(i));
    }

    fn write_u64(&mut self, i: u64) {
        self.somar(i);
    }

    fn write_usize(&mut self, i: usize) {
        self.somar(i as u64);
    }

    fn finish(&self) -> u64 {
        self.hash.rotate_left(26)
    }
}

pub type Construtor = BuildHasherDefault<FxHasher>;
