//! Makine kodu üretimi: KADİR IR → nesne dosyası (.o).
//!
//! Arka uçlar `Backend` trait'i arkasında gizlenir (bkz. docs/BACKEND-COMPARISON.md).
//! İlk arka uç Cranelift'tir; ileride LLVM ve Wasm eklenecektir.

pub mod cranelift;
pub mod wasm;

use kadir_ir::Module;
use target_lexicon::Triple;

/// Bir makine kodu üreticisinin ortak arayüzü.
pub trait Backend {
    fn name(&self) -> &'static str;
    fn emit_object(&self, module: &Module, target: &Triple) -> Result<Vec<u8>, String>;
}
