//! The HolyC++ compiler as a library, so tests and tools can use it without the
//! command line in the way.
//!
//! The front end is decode, then lex. Each stage owns its errors and reports a
//! span, never a bare string: the first thing a user sees when something is wrong
//! is the position.

pub mod ast;
pub mod codegen;
pub mod consteval;
pub mod ct;
pub mod decode;
pub mod lexer;
pub mod parser;
pub mod preprocess;
pub mod sema;
pub mod share;
pub mod token;

pub use codegen::{compile, Codegen, CodegenError};
pub use decode::{decode, Encoding};
pub use lexer::{lex, LexError};
pub use parser::{parse, ParseError, Parser};
pub use preprocess::{expand, includes_in, Expansion};
pub use sema::{check, Sema, SemaError, Stats};
pub use token::{Kind, Pos, Span, Token};
