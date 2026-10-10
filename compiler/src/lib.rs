//! Siqod compiler library.

pub mod ast;
pub mod codegen;
pub mod consteval;
pub mod diag;
pub mod driver;
pub mod elf;
pub mod effects;
pub mod exhaust;
pub mod fmt;
pub mod interp;
#[cfg(all(test, target_arch = "x86_64", any(windows, target_os = "linux")))]
pub(crate) mod jit;
pub mod json;
pub mod lexer;
pub mod lower;
pub mod manifest;
pub mod lsp;
pub mod ownership;
pub mod parser;
pub mod prop;
pub mod pe;
pub mod rc;
pub mod sched;
pub mod resolve;
pub mod runtime;
pub mod sir;
pub mod source;
pub mod stdlib;
pub mod sys;
pub mod tasks;
pub mod token;
pub mod tools;
pub mod tyctx;
pub mod typeck;
pub mod types;
pub mod x64;
