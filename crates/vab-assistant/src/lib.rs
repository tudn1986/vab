pub mod calc;
pub mod files;
pub mod mask;
pub mod model;
pub mod package;
pub mod pdf;
pub mod preview;
pub mod skill;
pub mod sources;
pub mod system;
pub mod tools;
pub mod turn;

#[cfg(test)]
mod turn_tests;

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}
