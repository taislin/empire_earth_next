//! Compression (PKWARE DCL) and UEncryption, tested against the former C++ golden vectors.

pub mod compression;
mod dcl;
mod dcl_tables;
pub mod encryption;

#[cfg(test)]
mod golden;
