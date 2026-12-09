pub mod ast;
pub mod cargo_bridge;
pub mod codegen;
pub mod error;
pub mod fmt;
pub mod lexer;
pub mod lsp;
pub mod modules;
mod os;
pub mod parser;
pub mod repl;
pub mod runtime;
pub mod semantic;
pub mod token;
pub mod types;

pub use semantic::SymbolTable;

use codegen::CodeGenerator;
use error::QwError;
use lexer::Lexer;
use modules::resolve_imports;
use parser::Parser;
use semantic::SemanticAnalyzer;

pub fn compile_to_rust(source: &str, file: &str, strict: bool) -> Result<String, QwError> {
    compile_to_rust_with_mode(source, file, strict, false)
}

/// Compile to freestanding (`no_std`) Rust targeting a kernel entry point.
/// Used by `qw --os` / `qw build --os`.
pub fn compile_to_rust_os(source: &str, file: &str, strict: bool) -> Result<String, QwError> {
    compile_to_rust_with_mode(source, file, strict, true)
}

fn compile_to_rust_with_mode(
    source: &str,
    file: &str,
    strict: bool,
    os: bool,
) -> Result<String, QwError> {
    let mut lexer = Lexer::new(source, file);
    let tokens = lexer.tokenize()?;

    let mut parser = Parser::new(tokens, file);
    let program = parser.parse()?;
    let (mut program, warnings) = modules::resolve_imports_warn(program, file)?;
    for w in &warnings {
        eprintln!("{}", w);
    }

    let mut analyzer = SemanticAnalyzer::new(file, strict);
    let uses_dyn = analyzer.analyze(&mut program)?;

    if os {
        crate::os::validate_program(&program, file)?;
    }

    let generator = CodeGenerator::new(uses_dyn, os);
    Ok(generator.generate(&program))
}

pub fn check_source(source: &str, file: &str, strict: bool) -> Result<(), QwError> {
    let mut lexer = Lexer::new(source, file);
    let tokens = lexer.tokenize()?;

    let mut parser = Parser::new(tokens, file);
    let program = parser.parse()?;
    let (mut program, warnings) = modules::resolve_imports_warn(program, file)?;
    for w in &warnings {
        eprintln!("{}", w);
    }

    let mut analyzer = SemanticAnalyzer::new(file, strict);
    analyzer.analyze(&mut program)?;

    Ok(())
}

/// Run the whole front end and return the first error (if any) *together with*
/// the symbols resolved before it. This is what `qw lsp` uses so an editor can
/// show squiggles and hover types while a file is still incomplete.
pub fn check_with_symbols(
    source: &str,
    file: &str,
    strict: bool,
) -> (Result<(), QwError>, SymbolTable) {
    let mut lexer = Lexer::new(source, file);
    let tokens = match lexer.tokenize() {
        Ok(t) => t,
        Err(e) => return (Err(e), SymbolTable::default()),
    };

    let parsed = match Parser::new(tokens, file).parse() {
        Ok(p) => p,
        Err(e) => return (Err(e), SymbolTable::default()),
    };

    let mut program = match resolve_imports(parsed, file) {
        Ok(p) => p,
        Err(e) => return (Err(e), SymbolTable::default()),
    };

    let mut analyzer = SemanticAnalyzer::new(file, strict);
    let result = analyzer.analyze(&mut program).map(|_| ());
    (result, analyzer.symbol_table())
}
