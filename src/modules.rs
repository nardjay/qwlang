use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::{Expr, ExprKind, InterpPart, MatchPattern, Program, Stmt};
use crate::error::{ErrorCategory, QwError};
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::types::QwType;

pub fn resolve_imports(program: Program, entry_file: &str) -> Result<Program, QwError> {
    resolve_imports_warn(program, entry_file).map(|(p, _)| p)
}

/// Like `resolve_imports`, but also returns warnings (import cycles, function name clashes).
pub fn resolve_imports_warn(program: Program, entry_file: &str) -> Result<(Program, Vec<String>), QwError> {
    let mut visited = HashSet::new();
    let entry_path = Path::new(entry_file);
    let entry_canon = fs::canonicalize(entry_path).unwrap_or_else(|_| entry_path.to_path_buf());
    visited.insert(entry_canon.clone());
    let mut stack = vec![entry_canon];
    let base_dir = entry_path.parent().unwrap_or_else(|| Path::new("."));
    let entry_fns: HashSet<String> = program
        .statements
        .iter()
        .filter_map(|s| match s {
            Stmt::FnDecl { name, owner_struct: None, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    let mut merged = Vec::new();
    let mut user_mods = HashSet::new();
    let mut warnings = Vec::new();
    collect_statements(
        program.statements,
        base_dir,
        &mut visited,
        &mut stack,
        &mut merged,
        None,
        &mut user_mods,
        &mut warnings,
    )?;
    rewrite_module_refs(&mut merged, &user_mods);
    check_private_calls(&mut merged, entry_file)?;
    let entry_name = display_name(entry_path);
    warnings.extend(name_clash_warnings(&merged, &entry_fns, &entry_name));
    Ok((Program { statements: merged }, warnings))
}

/// Reject `mod.fn()` calls to a `private fn` from outside that module.
fn check_private_calls(merged: &mut [Stmt], entry_file: &str) -> Result<(), QwError> {
    let private: HashSet<String> = merged
        .iter()
        .filter_map(|s| match s {
            Stmt::FnDecl { name, owner_struct: None, private: true, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    if private.is_empty() {
        return Ok(());
    }
    for s in merged.iter_mut() {
        let ctx: Option<String> = match &*s {
            Stmt::FnDecl { name, .. } => name.split_once("__").map(|(ns, _)| ns.to_string()),
            _ => None,
        };
        let mut err: Option<QwError> = None;
        let mut fs = |_: &mut Stmt| {};
        let mut fe = |e: &mut Expr| {
            if err.is_some() {
                return;
            }
            if let ExprKind::ModuleCall { module, func, .. } = &e.kind {
                let full = format!("{}__{}", module, func);
                if private.contains(&full) && ctx.as_deref() != Some(module.as_str()) {
                    err = Some(QwError::new(
                        ErrorCategory::Semantic,
                        format!("'{}' is private to module '{}'", func, module),
                        entry_file.to_string(),
                        e.span.line,
                        e.span.column,
                    ));
                }
            }
        };
        walk_stmts(std::slice::from_mut(s), &mut fs, &mut fe);
        if let Some(e) = err {
            return Err(e);
        }
    }
    Ok(())
}

/// Warn when a module function's bare name is also used by the main file or another module.
/// Bare calls then use one version silently, so the user should know.
fn name_clash_warnings(merged: &[Stmt], entry_fns: &HashSet<String>, entry_file: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut by_bare: Vec<(String, Vec<String>)> = Vec::new();
    for s in merged {
        if let Stmt::FnDecl { name, owner_struct: None, private: false, .. } = s {
            if let Some((ns, bare)) = name.split_once("__") {
                if entry_fns.contains(bare) {
                    warnings.push(format!(
                        "warning: '{bare}' is defined in {entry_file} and in module '{ns}'. Bare calls to {bare}() use {entry_file}'s version. Use {ns}.{bare}() for the module's version."
                    ));
                }
                match by_bare.iter_mut().find(|(b, _)| b == bare) {
                    Some((_, nss)) => nss.push(ns.to_string()),
                    None => by_bare.push((bare.to_string(), vec![ns.to_string()])),
                }
            }
        }
    }
    for (bare, nss) in by_bare {
        if nss.len() > 1 {
            warnings.push(format!(
                "warning: '{bare}' is defined in modules {}. Bare calls to {bare}() are ambiguous. Use {}.{bare}() or similar.",
                nss.join(", "),
                nss[0]
            ));
        }
    }
    warnings
}

fn display_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.display().to_string())
}

fn collect_statements(
    stmts: Vec<Stmt>,
    base_dir: &Path,
    visited: &mut HashSet<PathBuf>,
    stack: &mut Vec<PathBuf>,
    out: &mut Vec<Stmt>,
    module_ns: Option<&str>,
    user_mods: &mut HashSet<String>,
    warnings: &mut Vec<String>,
) -> Result<(), QwError> {
    let mut stmts = stmts;
    if let Some(ns) = module_ns {
        rename_local_types(&mut stmts, ns);
        namespace_global_refs(&mut stmts, ns);
    }
    for stmt in stmts {
        match stmt {
            Stmt::Import { ref module, span } => {
                if let Some(src) = std_source(module) {
                    if visited.insert(PathBuf::from(format!("<std>/{}", module))) {
                        let file = format!("<std>/{}.qw", module);
                        let tokens = Lexer::new(src, &file).tokenize()?;
                        let mod_prog = Parser::new(tokens, &file).parse()?;
                        let mod_name = module.rsplit('.').next().unwrap_or(module).to_string();
                        collect_statements(mod_prog.statements, base_dir, visited, stack, out, Some(&mod_name), user_mods, warnings)?;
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

                // `lib.helpers` and `helpers.qw` both use the namespace `helpers`.
                let mod_name = module
                    .strip_suffix(".qw")
                    .unwrap_or(module)
                    .rsplit('.')
                    .next()
                    .unwrap_or(module)
                    .to_string();
                user_mods.insert(mod_name.clone());

                let canon = fs::canonicalize(&mod_path).unwrap_or_else(|_| mod_path.clone());
                if let Some(pos) = stack.iter().position(|p| *p == canon) {
                    let mut chain: Vec<String> = stack[pos..].iter().map(|p| display_name(p)).collect();
                    chain.push(display_name(&canon));
                    if pos == 0 {
                        return Err(QwError::new(
                            ErrorCategory::Io,
                            format!("Import cycle reaches the main file: {}. A module cannot import the file that imports it.", chain.join(" -> ")),
                            stack.last().map(|p| p.display().to_string()).unwrap_or_default(),
                            span.line,
                            span.column,
                        ));
                    }
                    warnings.push(format!(
                        "warning: import cycle: {}. It works, but cycles are easy to break by accident.",
                        chain.join(" -> ")
                    ));
                } else if visited.insert(canon.clone()) {
                    stack.push(canon.clone());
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
                        stack,
                        out,
                        Some(&mod_name),
                        user_mods,
                        warnings,
                    )?;
                    stack.pop();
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
            Stmt::ConstDecl {
                name,
                mut value,
                ty,
                span,
            } => {
                // A module-level `const` is referenced from the importer as
                // `<module>__<NAME>` (see `rewrite_module_refs`), so it has to be
                // namespaced here exactly like a module-level `var`.
                let final_name = if let Some(ns) = module_ns {
                    rewrite_expr(&mut value, ns);
                    format!("{}__{}", ns, name)
                } else {
                    name
                };
                out.push(Stmt::ConstDecl {
                    name: final_name,
                    ty,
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
                private,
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
                        private,
                    });
                } else {
                    out.push(Stmt::FnDecl {
                        name,
                        owner_struct,
                        params,
                        return_ty,
                        body,
                        span,
                        private,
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

/// A module's own `var`/`const` globals are emitted as `<ns>__<name>`, so every
/// place the module refers to them with a bare name must gain the same prefix —
/// `const LIMIT = BASE + 1` has to become `config__LIMIT = config__BASE + 1`.
///
/// Shadowing is resolved per top-level statement: inside a function, its
/// parameters and local declarations keep their plain names, so a function that
/// declares its own `b` still refers to that local and the module global `b`
/// remains reachable from the functions that do not shadow it.
fn namespace_global_refs(stmts: &mut [Stmt], ns: &str) {
    let globals: HashSet<String> = stmts
        .iter()
        .filter_map(|s| match s {
            Stmt::VarDecl { name, .. } | Stmt::ConstDecl { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    if globals.is_empty() {
        return;
    }

    for stmt in stmts.iter_mut() {
        // Shadowed names: only names that are also module globals matter.
        let mut shadowed: HashSet<String> = HashSet::new();
        match stmt {
            Stmt::StructDecl { .. } | Stmt::EnumDecl { .. } => continue,
            Stmt::FnDecl { params, body, .. } => {
                for p in params.iter() {
                    shadowed.insert(p.name.clone());
                }
                for s in body.iter() {
                    collect_bound_names(s, &mut shadowed);
                }
                let blocked: HashSet<String> = shadowed
                    .into_iter()
                    .filter(|n| globals.contains(n))
                    .collect();
                rewrite_global_refs(body, &globals, ns, &blocked);
            }
            other => {
                // The declaration name itself is the global, so look only at what
                // the statement's expressions bind (closures, nested functions).
                collect_outer_bindings(other, &mut shadowed);
                let blocked: HashSet<String> = shadowed
                    .into_iter()
                    .filter(|n| globals.contains(n))
                    .collect();
                rewrite_global_refs(std::slice::from_mut(other), &globals, ns, &blocked);
            }
        }
    }
}

/// Bindings introduced by the expressions of a single top-level statement, used
/// to decide which module globals that statement shadows.
fn collect_outer_bindings(stmt: &Stmt, out: &mut HashSet<String>) {
    match stmt {
        Stmt::VarDecl { value, .. } | Stmt::ConstDecl { value, .. } => {
            collect_bound_names_in_expr(value, out);
        }
        other => collect_bound_names(other, out),
    }
}

/// Prefixes every bare reference to a module global, except the names in
/// `blocked` (the ones this scope shadows).
fn rewrite_global_refs(stmts: &mut [Stmt], globals: &HashSet<String>, ns: &str, blocked: &HashSet<String>) {
    walk_stmts(
        stmts,
        &mut |_s: &mut Stmt| {},
        &mut |e: &mut Expr| {
            let name = match &e.kind {
                ExprKind::Ident(n) if globals.contains(n) => Some(n.clone()),
                ExprKind::Call { callee, callee_is_var, .. } if *callee_is_var && globals.contains(callee) => {
                    Some(callee.clone())
                }
                _ => None,
            };
            let Some(n) = name else { return };
            if blocked.contains(&n) {
                return;
            }
            match &mut e.kind {
                ExprKind::Ident(old) => *old = format!("{}__{}", ns, n),
                ExprKind::Call { callee, .. } => *callee = format!("{}__{}", ns, n),
                _ => {}
            }
        },
    );
}

/// Collects every name a statement tree binds, so `namespace_global_refs` can
/// avoid rewriting it.
fn collect_bound_names(stmt: &Stmt, out: &mut HashSet<String>) {
    match stmt {
        Stmt::VarDecl { name, value, .. } | Stmt::ConstDecl { name, value, .. } => {
            out.insert(name.clone());
            collect_bound_names_in_expr(value, out);
        }
        Stmt::Assign { value, .. } | Stmt::IndexAssign { value, .. } | Stmt::FieldAssign { value, .. } => {
            collect_bound_names_in_expr(value, out);
        }
        Stmt::Say { expr, .. } | Stmt::Throw { expr, .. } | Stmt::ExprStmt { expr, .. } => {
            collect_bound_names_in_expr(expr, out);
        }
        Stmt::If { branches, else_body, .. } => {
            for (c, b) in branches {
                collect_bound_names_in_expr(c, out);
                b.iter().for_each(|s| collect_bound_names(s, out));
            }
            if let Some(b) = else_body {
                b.iter().for_each(|s| collect_bound_names(s, out));
            }
        }
        Stmt::While { condition, body, .. } | Stmt::Repeat { count: condition, body, .. } => {
            collect_bound_names_in_expr(condition, out);
            body.iter().for_each(|s| collect_bound_names(s, out));
        }
        Stmt::For { var_name, iterable, body, .. } => {
            out.insert(var_name.clone());
            collect_bound_names_in_expr(iterable, out);
            body.iter().for_each(|s| collect_bound_names(s, out));
        }
        Stmt::Match { expr, cases, else_body, .. } => {
            collect_bound_names_in_expr(expr, out);
            for c in cases {
                if let MatchPattern::Enum { bindings, .. } = &c.pattern {
                    for b in bindings {
                        out.insert(b.clone());
                    }
                }
                if let MatchPattern::Expr(p) = &c.pattern {
                    collect_bound_names_in_expr(p, out);
                }
                c.body.iter().for_each(|s| collect_bound_names(s, out));
            }
            if let Some(b) = else_body {
                b.iter().for_each(|s| collect_bound_names(s, out));
            }
        }
        Stmt::TryCatch { try_body, catch_body, err_var, .. } => {
            if let Some(v) = err_var {
                out.insert(v.clone());
            }
            try_body.iter().for_each(|s| collect_bound_names(s, out));
            catch_body.iter().for_each(|s| collect_bound_names(s, out));
        }
        Stmt::FnDecl { params, body, .. } => {
            for p in params {
                out.insert(p.name.clone());
            }
            body.iter().for_each(|s| collect_bound_names(s, out));
        }
        Stmt::Return { value: Some(e), .. } => collect_bound_names_in_expr(e, out),
        _ => {}
    }
}

fn collect_bound_names_in_expr(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Interp(parts) => {
            for p in parts {
                if let InterpPart::Expr(e) = p {
                    collect_bound_names_in_expr(e, out);
                }
            }
        }
        ExprKind::List(items) => items.iter().for_each(|i| collect_bound_names_in_expr(i, out)),
        ExprKind::Dict(entries) => {
            entries.iter().for_each(|(_, _, v)| collect_bound_names_in_expr(v, out))
        }
        ExprKind::StructInit { fields: entries, .. } => {
            entries.iter().for_each(|(_, v)| collect_bound_names_in_expr(v, out))
        }
        ExprKind::Index { target, index } | ExprKind::Binary { left: target, right: index, .. } => {
            collect_bound_names_in_expr(target, out);
            collect_bound_names_in_expr(index, out);
        }
        ExprKind::Field { target, .. } | ExprKind::Unary { right: target, .. } | ExprKind::Spawn(target) => {
            collect_bound_names_in_expr(target, out)
        }
        ExprKind::Closure { params, body, .. } => {
            for p in params {
                out.insert(p.name.clone());
            }
            body.iter().for_each(|s| collect_bound_names(s, out));
        }
        ExprKind::Call { args, .. } => args.iter().for_each(|a| collect_bound_names_in_expr(a, out)),
        _ => {}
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
        ExprKind::Dict(entries) => {
            for (_, _, v) in entries {
                rewrite_expr(v, ns);
            }
        }
        ExprKind::StructInit { fields: entries, .. } => {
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
                "sleep", "http_get", "http_post", "http_serve", "http_serve_body",
                "gui_window", "gui_text", "gui_button", "join_task", "map", "filter", "json_parse",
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

type ExprFn<'a> = &'a mut dyn FnMut(&mut Expr);
type StmtFn<'a> = &'a mut dyn FnMut(&mut Stmt);

fn walk_stmts(stmts: &mut [Stmt], fs: StmtFn, fe: ExprFn) {
    for s in stmts.iter_mut() {
        fs(s);
        walk_stmt(s, fs, fe);
    }
}

fn walk_stmt(s: &mut Stmt, fs: StmtFn, fe: ExprFn) {
    match s {
        Stmt::VarDecl { value, .. }
        | Stmt::ConstDecl { value, .. }
        | Stmt::Assign { value, .. }
        | Stmt::FieldAssign { value, .. }
        | Stmt::Say { expr: value, .. }
        | Stmt::Throw { expr: value, .. }
        | Stmt::ExprStmt { expr: value, .. } => walk_expr(value, fs, fe),
        Stmt::IndexAssign { index, value, .. } => {
            walk_expr(index, fs, fe);
            walk_expr(value, fs, fe);
        }
        Stmt::If { branches, else_body, .. } => {
            for (c, b) in branches.iter_mut() {
                walk_expr(c, fs, fe);
                walk_stmts(b, fs, fe);
            }
            if let Some(b) = else_body {
                walk_stmts(b, fs, fe);
            }
        }
        Stmt::While { condition, body, .. } => {
            walk_expr(condition, fs, fe);
            walk_stmts(body, fs, fe);
        }
        Stmt::Repeat { count, body, .. } => {
            walk_expr(count, fs, fe);
            walk_stmts(body, fs, fe);
        }
        Stmt::For { iterable, body, .. } => {
            walk_expr(iterable, fs, fe);
            walk_stmts(body, fs, fe);
        }
        Stmt::Match { expr, cases, else_body, .. } => {
            walk_expr(expr, fs, fe);
            for c in cases.iter_mut() {
                if let MatchPattern::Expr(p) = &mut c.pattern {
                    walk_expr(p, fs, fe);
                }
                walk_stmts(&mut c.body, fs, fe);
            }
            if let Some(b) = else_body {
                walk_stmts(b, fs, fe);
            }
        }
        Stmt::TryCatch { try_body, catch_body, .. } => {
            walk_stmts(try_body, fs, fe);
            walk_stmts(catch_body, fs, fe);
        }
        Stmt::FnDecl { body, .. } => walk_stmts(body, fs, fe),
        Stmt::Return { value: Some(e), .. } => walk_expr(e, fs, fe),
        _ => {}
    }
}

fn walk_expr(e: &mut Expr, fs: StmtFn, fe: ExprFn) {
    fe(e);
    match &mut e.kind {
        ExprKind::Interp(parts) => {
            for p in parts.iter_mut() {
                if let InterpPart::Expr(x) = p {
                    walk_expr(x, fs, fe);
                }
            }
        }
        ExprKind::List(items) => items.iter_mut().for_each(|i| walk_expr(i, fs, fe)),
        ExprKind::Dict(entries) => {
            entries.iter_mut().for_each(|(_, _, v)| walk_expr(v, fs, fe))
        }
        ExprKind::StructInit { fields: entries, .. } => {
            entries.iter_mut().for_each(|(_, v)| walk_expr(v, fs, fe))
        }
        ExprKind::Index { target, index } => {
            walk_expr(target, fs, fe);
            walk_expr(index, fs, fe);
        }
        ExprKind::Field { target, .. } => walk_expr(target, fs, fe),
        ExprKind::EnumVariant { args, .. } | ExprKind::Call { args, .. } | ExprKind::ModuleCall { args, .. } => {
            args.iter_mut().for_each(|a| walk_expr(a, fs, fe))
        }
        ExprKind::MethodCall { receiver, args, .. } => {
            walk_expr(receiver, fs, fe);
            args.iter_mut().for_each(|a| walk_expr(a, fs, fe));
        }
        ExprKind::Closure { body, .. } => walk_stmts(body, fs, fe),
        ExprKind::Spawn(inner) => walk_expr(inner, fs, fe),
        ExprKind::Range { start, end, .. } => {
            walk_expr(start, fs, fe);
            walk_expr(end, fs, fe);
        }
        ExprKind::Binary { left, right, .. } => {
            walk_expr(left, fs, fe);
            walk_expr(right, fs, fe);
        }
        ExprKind::Unary { right, .. } => walk_expr(right, fs, fe),
        _ => {}
    }
}

/// `mathx.count` (read) and `mathx.count = 5` (write) on an imported user
/// module become the namespaced global `mathx__count`.
fn rewrite_module_refs(stmts: &mut [Stmt], mods: &HashSet<String>) {
    walk_stmts(
        stmts,
        &mut |s: &mut Stmt| {
            let replacement = match s {
                Stmt::FieldAssign { target, target_ty, op, field, value, span } if mods.contains(target.as_str()) => {
                    Some(Stmt::Assign {
                        name: format!("{}__{}", target, field),
                        op: *op,
                        value: value.clone(),
                        target_ty: target_ty.clone(),
                        span: *span,
                    })
                }
                _ => None,
            };
            if let Some(r) = replacement {
                *s = r;
            }
        },
        &mut |e: &mut Expr| {
            let name = match &e.kind {
                ExprKind::Field { target, field } => match &target.kind {
                    ExprKind::Ident(m) if mods.contains(m.as_str()) => Some(format!("{}__{}", m, field)),
                    _ => None,
                },
                _ => None,
            };
            if let Some(n) = name {
                e.kind = ExprKind::Ident(n);
            }
        },
    );
}

/// Gives a module's own struct and enum names their namespaced form (`Pt` ->
/// `shapes__Pt`) everywhere the module uses them: type annotations, struct
/// literals, enum variants, and match patterns.
fn rename_local_types(stmts: &mut [Stmt], ns: &str) {
    let local: HashSet<String> = stmts
        .iter()
        .filter_map(|s| match s {
            Stmt::StructDecl { name, .. } | Stmt::EnumDecl { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    if local.is_empty() {
        return;
    }
    let fix_name = |n: &mut String| {
        if local.contains(n.as_str()) {
            *n = format!("{}__{}", ns, n);
        }
    };
    walk_stmts(
        stmts,
        &mut |s: &mut Stmt| match s {
            Stmt::VarDecl { declared_ty: Some(t), .. } => rename_ty(t, &local, ns),
            Stmt::ConstDecl { ty, .. } => rename_ty(ty, &local, ns),
            Stmt::Assign { target_ty, .. } | Stmt::IndexAssign { target_ty, .. } | Stmt::FieldAssign { target_ty, .. } => {
                rename_ty(target_ty, &local, ns)
            }
            Stmt::For { var_ty, .. } => rename_ty(var_ty, &local, ns),
            Stmt::TryCatch { enclosing_return_ty, .. } => rename_ty(enclosing_return_ty, &local, ns),
            Stmt::StructDecl { fields, .. } => fields.iter_mut().for_each(|f| rename_ty(&mut f.ty, &local, ns)),
            Stmt::EnumDecl { variants, .. } => variants
                .iter_mut()
                .flat_map(|v| v.payload_tys.iter_mut())
                .for_each(|t| rename_ty(t, &local, ns)),
            Stmt::FnDecl { params, return_ty, .. } => {
                params.iter_mut().for_each(|p| rename_ty(&mut p.ty, &local, ns));
                rename_ty(return_ty, &local, ns);
            }
            Stmt::Match { cases, .. } => {
                for c in cases.iter_mut() {
                    if let MatchPattern::Enum { enum_name, .. } = &mut c.pattern {
                        fix_name(enum_name);
                    }
                }
            }
            _ => {}
        },
        &mut |e: &mut Expr| match &mut e.kind {
            ExprKind::StructInit { name, .. } => fix_name(name),
            ExprKind::EnumVariant { enum_name, .. } => fix_name(enum_name),
            ExprKind::ModuleCall { module, .. } => fix_name(module),
            ExprKind::Field { target, .. } => {
                if let ExprKind::Ident(n) = &mut target.kind {
                    fix_name(n);
                }
            }
            ExprKind::Closure { params, return_ty, .. } => {
                params.iter_mut().for_each(|p| rename_ty(&mut p.ty, &local, ns));
                rename_ty(return_ty, &local, ns);
            }
            _ => {}
        },
    );
}

fn rename_ty(t: &mut QwType, local: &HashSet<String>, ns: &str) {
    match t {
        QwType::Struct(n) | QwType::Enum(n) => {
            if local.contains(n.as_str()) {
                *n = format!("{}__{}", ns, n);
            }
        }
        QwType::List(inner) | QwType::Task(inner) => rename_ty(inner, local, ns),
        QwType::Fn(params, ret) => {
            params.iter_mut().for_each(|p| rename_ty(p, local, ns));
            rename_ty(ret, local, ns);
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
        "std.ui" => Some(include_str!("../std/ui.qw")),
        _ => None,
    }
}

fn find_module_file(base_dir: &Path, module: &str) -> Option<PathBuf> {
    // Dotted names map to folders: `lib.helpers` -> `lib/helpers.qw`.
    let stem = module.strip_suffix(".qw").unwrap_or(module).replace('.', "/");
    let direct = base_dir.join(format!("{}.qw", stem));
    if direct.exists() {
        return Some(direct);
    }

    let in_modules = base_dir.join("modules").join(format!("{}.qw", stem));
    if in_modules.exists() {
        return Some(in_modules);
    }

    let in_pkg = base_dir.join("modules").join(&stem).join(format!("{}.qw", stem));
    if in_pkg.exists() {
        return Some(in_pkg);
    }

    let in_pkg_main = base_dir.join("modules").join(&stem).join("main.qw");
    if in_pkg_main.exists() {
        return Some(in_pkg_main);
    }

    None
}
