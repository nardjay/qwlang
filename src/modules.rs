use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::{Expr, ExprKind, InterpPart, MatchPattern, Program, Stmt};
use crate::error::{ErrorCategory, QwError};
use crate::lexer::Lexer;
use crate::parser::Parser;

pub fn resolve_imports(program: Program, entry_file: &str) -> Result<Program, QwError> {
    let mut visited = HashSet::new();
    let entry_path = Path::new(entry_file);
    if let Ok(canon) = fs::canonicalize(entry_path) {
        visited.insert(canon);
    }
    let base_dir = entry_path.parent().unwrap_or_else(|| Path::new("."));
    let mut merged = Vec::new();
    collect_statements(program.statements, base_dir, &mut visited, &mut merged, None)?;
    Ok(Program { statements: merged })
}

fn collect_statements(
    stmts: Vec<Stmt>,
    base_dir: &Path,
    visited: &mut HashSet<PathBuf>,
    out: &mut Vec<Stmt>,
    module_ns: Option<&str>,
) -> Result<(), QwError> {
    for stmt in stmts {
        match stmt {
            Stmt::Import { ref module, span } => {
                if let Some(src) = std_source(module) {
                    if visited.insert(PathBuf::from(format!("<std>/{}", module))) {
                        let file = format!("<std>/{}.qw", module);
                        let tokens = Lexer::new(src, &file).tokenize()?;
                        let mod_prog = Parser::new(tokens, &file).parse()?;
                        let mod_name = module.rsplit('.').next().unwrap_or(module).to_string();
                        collect_statements(mod_prog.statements, base_dir, visited, out, Some(&mod_name))?;
                    }
                    continue;
                }
                if matches!(
                    module.as_str(),
                    "math" | "files" | "sys" | "net" | "thread" | "json" | "random" | "time" | "os"
                ) {
                    out.push(stmt);
                    continue;
                }

                let mod_path = find_module_file(base_dir, module).ok_or_else(|| {
                    QwError::new(
                        ErrorCategory::Io,
                        format!("Could not find module '{}'", module),
                        base_dir.display().to_string(),
                        span.line,
                        span.column,
                    )
                })?;

                let mod_name = Path::new(module)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(module)
                    .to_string();

                let canon = fs::canonicalize(&mod_path).unwrap_or_else(|_| mod_path.clone());
                if visited.insert(canon) {
                    let mod_src = fs::read_to_string(&mod_path).map_err(|e| {
                        QwError::new(
                            ErrorCategory::Io,
                            format!("Failed to read module '{}': {}", mod_path.display(), e),
                            mod_path.display().to_string(),
                            span.line,
                            span.column,
                        )
                    })?;

                    let mod_file_str = mod_path.display().to_string();
                    let mut lexer = Lexer::new(&mod_src, &mod_file_str);
                    let tokens = lexer.tokenize()?;
                    let mut parser = Parser::new(tokens, &mod_file_str);
                    let mod_prog = parser.parse()?;

                    let mod_dir = mod_path.parent().unwrap_or(base_dir);
                    collect_statements(
                        mod_prog.statements,
                        mod_dir,
                        visited,
                        out,
                        Some(&mod_name),
                    )?;
                }
            }
            Stmt::StructDecl { name, fields, span } => {
                let final_name = if let Some(ns) = module_ns {
                    format!("{}__{}", ns, name)
                } else {
                    name
                };
                out.push(Stmt::StructDecl {
                    name: final_name,
                    fields,
                    span,
                });
            }
            Stmt::EnumDecl { name, variants, span } => {
                let final_name = if let Some(ns) = module_ns {
                    format!("{}__{}", ns, name)
                } else {
                    name
                };
                out.push(Stmt::EnumDecl {
                    name: final_name,
                    variants,
                    span,
                });
            }
            Stmt::VarDecl {
                name,
                declared_ty,
                inferred_ty,
                mut value,
                span,
            } => {
                let final_name = if let Some(ns) = module_ns {
                    rewrite_expr(&mut value, ns);
                    format!("{}__{}", ns, name)
                } else {
                    name
                };
                out.push(Stmt::VarDecl {
                    name: final_name,
                    declared_ty,
                    inferred_ty,
                    value,
                    span,
                });
            }
            Stmt::FnDecl {
                name,
                owner_struct,
                params,
                return_ty,
                mut body,
                span,
            } => {
                if let Some(ns) = module_ns {
                    let namespaced = if let Some(ref owner) = owner_struct {
                        format!("{}__{}__{}", ns, owner, name.split("__").last().unwrap_or(&name))
                    } else {
                        format!("{}__{}", ns, name)
                    };
                    rewrite_internal_calls(&mut body, ns);
                    out.push(Stmt::FnDecl {
                        name: namespaced,
                        owner_struct: owner_struct.map(|o| format!("{}__{}", ns, o)),
                        params,
                        return_ty,
                        body,
                        span,
                    });
                } else {
                    out.push(Stmt::FnDecl {
                        name,
                        owner_struct,
                        params,
                        return_ty,
                        body,
                        span,
                    });
                }
            }
            other => out.push(other),
        }
    }
    Ok(())
}

fn rewrite_internal_calls(stmts: &mut [Stmt], ns: &str) {
    for stmt in stmts {
        match stmt {
            Stmt::VarDecl { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::IndexAssign { value, .. }
            | Stmt::FieldAssign { value, .. } => rewrite_expr(value, ns),
            Stmt::Say { expr, .. } | Stmt::Throw { expr, .. } | Stmt::ExprStmt { expr, .. } => {
                rewrite_expr(expr, ns)
            }
            Stmt::If {
                branches,
                else_body,
                ..
            } => {
                for (c, b) in branches {
                    rewrite_expr(c, ns);
                    rewrite_internal_calls(b, ns);
                }
                if let Some(b) = else_body {
                    rewrite_internal_calls(b, ns);
                }
            }
            Stmt::Match {
                expr,
                cases,
                else_body,
                ..
            } => {
                rewrite_expr(expr, ns);
                for c in cases {
                    if let MatchPattern::Expr(p) = &mut c.pattern {
                        rewrite_expr(p, ns);
                    }
                    rewrite_internal_calls(&mut c.body, ns);
                }
                if let Some(b) = else_body {
                    rewrite_internal_calls(b, ns);
                }
            }
            Stmt::While {
                condition, body, ..
            } => {
                rewrite_expr(condition, ns);
                rewrite_internal_calls(body, ns);
            }
            Stmt::Repeat { count, body, .. } => {
                rewrite_expr(count, ns);
                rewrite_internal_calls(body, ns);
            }
            Stmt::For { iterable, body, .. } => {
                rewrite_expr(iterable, ns);
                rewrite_internal_calls(body, ns);
            }
            Stmt::TryCatch {
                try_body,
                catch_body,
                ..
            } => {
                rewrite_internal_calls(try_body, ns);
                rewrite_internal_calls(catch_body, ns);
            }
            Stmt::Return { value: Some(e), .. } => rewrite_expr(e, ns),
            _ => {}
        }
    }
}

fn rewrite_expr(expr: &mut Expr, ns: &str) {
    match &mut expr.kind {
        ExprKind::Interp(parts) => {
            for p in parts {
                if let InterpPart::Expr(e) = p {
                    rewrite_expr(e, ns);
                }
            }
        }
        ExprKind::List(items) => {
            for i in items {
                rewrite_expr(i, ns);
            }
        }
        ExprKind::Dict(entries) | ExprKind::StructInit { fields: entries, .. } => {
            for (_, v) in entries {
                rewrite_expr(v, ns);
            }
        }
        ExprKind::Index { target, index } => {
            rewrite_expr(target, ns);
            rewrite_expr(index, ns);
        }
        ExprKind::Field { target, .. } => rewrite_expr(target, ns),
        ExprKind::Spawn(inner) => rewrite_expr(inner, ns),
        ExprKind::Closure { body, .. } => rewrite_internal_calls(body, ns),
        ExprKind::Binary { left, right, .. } => {
            rewrite_expr(left, ns);
            rewrite_expr(right, ns);
        }
        ExprKind::Unary { right, .. } => rewrite_expr(right, ns),
        ExprKind::Call {
            callee,
            callee_is_var,
            args,
        } => {
            for a in args.iter_mut() {
                rewrite_expr(a, ns);
            }
            // A call through a local closure/function variable must not be
            // namespaced — it refers to `qw_v_<name>`, not a module function.
            if *callee_is_var {
                return;
            }
            let builtins = [
                "input", "len", "num", "int", "str", "push", "pop", "read_file", "write_file",
                "append_file", "file_exists", "exec", "exec_output", "args", "split", "join",
                "contains", "replace", "trim", "substr", "chars", "starts_with", "ends_with",
                "sleep", "http_get", "http_post", "http_serve", "join_task", "map", "filter", "json_parse",
                "json_stringify", "random_int", "random_float", "time_now_ms", "time_now_sec",
                "env_get", "env_set", "os_list_dir", "os_mkdir", "os_remove", "sqrt", "abs",
                "floor", "ceil", "sin", "cos", "pow",
            ];
            if !builtins.contains(&callee.as_str()) {
                *callee = format!("{}__{}", ns, callee);
            }
        }
        ExprKind::ModuleCall { args, .. }
        | ExprKind::MethodCall { args, .. }
        | ExprKind::EnumVariant { args, .. } => {
            for a in args {
                rewrite_expr(a, ns);
            }
        }
        _ => {}
    }
}

/// Standard library modules, embedded in the qw binary (see std/*.qw).
fn std_source(module: &str) -> Option<&'static str> {
    match module {
        "std.num" => Some(include_str!("../std/num.qw")),
        "std.text" => Some(include_str!("../std/text.qw")),
        "std.list" => Some(include_str!("../std/list.qw")),
        "std.time" => Some(include_str!("../std/time.qw")),
        _ => None,
    }
}

fn find_module_file(base_dir: &Path, module: &str) -> Option<PathBuf> {
    let direct = if module.ends_with(".qw") {
        base_dir.join(module)
    } else {
        base_dir.join(format!("{}.qw", module))
    };
    if direct.exists() {
        return Some(direct);
    }

    let in_modules = base_dir.join("modules").join(format!("{}.qw", module));
    if in_modules.exists() {
        return Some(in_modules);
    }

    let in_pkg = base_dir.join("modules").join(module).join(format!("{}.qw", module));
    if in_pkg.exists() {
        return Some(in_pkg);
    }

    let in_pkg_main = base_dir.join("modules").join(module).join("main.qw");
    if in_pkg_main.exists() {
        return Some(in_pkg_main);
    }

    None
}
