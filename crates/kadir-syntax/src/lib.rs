//! KADİR sözdizimi: lexer, AST ve ayrıştırıcı.
pub mod ast;
pub mod lexer;
pub mod parser;

pub use parser::{ParseResult, is_reserved, parse};
