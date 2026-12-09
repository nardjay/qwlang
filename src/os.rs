use std::collections::HashSet;

use crate::ast::{Expr, ExprKind, InterpPart, MatchPattern, Program, Stmt};
use crate::error::{ErrorCategory, QwError};
use crate::token::Span;
use crate::types::QwType;

#[derive(Clone, Copy)]
enum ExprContext {
    Normal,
    Say,
    ForIterable,
}

pub(crate) fn validate_program(program: &Program, file: &str) -> Result<(), QwError> {
    let functions: HashSet<String> = program
        .statements
        .iter()
        .filter_map(|stmt| match stmt {
            Stmt::FnDecl { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();

    for stmt in &program.statements {
        validate_stmt(stmt, file, &functions)?;
    }

    Ok(())
}

fn unsupported(file: &str, span: Span, feature: &str) -> QwError {
    QwError::new(
        ErrorCategory::Semantic,
        format!("{} is not supported in --os mode yet", feature),
        file,
        span.line,
        span.column,
    )
}

fn validate_type(ty: &QwType, span: Span, file: &str) -> Result<(), QwError> {
    match ty {
        QwType::Int
        | QwType::Float
        | QwType::Bool
        | QwType::Void
        | QwType::Struct(_)
        | QwType::Enum(_) => Ok(()),
        _ => Err(unsupported(
            file,
            span,
            &format!("Type '{}' (requires std/alloc or unsupported runtime support)", ty),
        )),
    }
}

fn validate_expr(
    expr: &Expr,
    context: ExprContext,
    file: &str,
    functions: &HashSet<String>,
) -> Result<(), QwError> {
    match (&expr.kind, context) {
        (ExprKind::Str(_), ExprContext::Say) => return Ok(()),
        (ExprKind::Interp(parts), ExprContext::Say) => {
            for part in parts {
                if let InterpPart::Expr(value) = part {
                    validate_expr(value, ExprContext::Normal, file, functions)?;
                }
            }
            return Ok(());
        }
        (ExprKind::Range { start, end, .. }, ExprContext::ForIterable) => {
            if !matches!(&start.ty, QwType::Int) || !matches!(&end.ty, QwType::Int) {
                return Err(unsupported(
                    file,
                    expr.span,
                    "Ranges with non-integer endpoints",
                ));
            }
            validate_expr(start, ExprContext::Normal, file, functions)?;
            validate_expr(end, ExprContext::Normal, file, functions)?;
            return Ok(());
        }
        (ExprKind::Spawn(_), _) => {
            return Err(unsupported(file, expr.span, "`spawn` (no kernel thread runtime)"));
        }
        _ => {}
    }

    validate_type(&expr.ty, expr.span, file)?;

    match &expr.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) | ExprKind::Bool(_) => Ok(()),
        ExprKind::Interp(_) => Err(unsupported(
            file,
            expr.span,
            "String interpolation outside `say` (it requires allocation)",
        )),
        ExprKind::Null => Err(unsupported(file, expr.span, "Null/dynamic values")),
        ExprKind::Ident(_) => Ok(()),
        ExprKind::List(_) => Err(unsupported(file, expr.span, "Lists (no allocator)")),
        ExprKind::Dict(_) => Err(unsupported(
            file,
            expr.span,
            "Dictionaries (no allocator or dynamic runtime)",
        )),
        ExprKind::StructInit { fields, .. } => {
            for (_, value) in fields {
                validate_expr(value, ExprContext::Normal, file, functions)?;
            }
            Ok(())
        }
        ExprKind::Index { target, index } => {
            validate_expr(target, ExprContext::Normal, file, functions)?;
            validate_expr(index, ExprContext::Normal, file, functions)
        }
        ExprKind::Field { target, .. } => {
            validate_expr(target, ExprContext::Normal, file, functions)
        }
        ExprKind::EnumVariant { args, .. } => {
            for arg in args {
                validate_expr(arg, ExprContext::Normal, file, functions)?;
            }
            Ok(())
        }
        ExprKind::Closure { .. } => Err(unsupported(
            file,
            expr.span,
            "Closures (function values are not supported by the kernel backend)",
        )),
        ExprKind::Spawn(_) => unreachable!(),
        ExprKind::Range { .. } => Err(unsupported(
            file,
            expr.span,
            "Range values outside a `for` loop",
        )),
        ExprKind::Binary { left, right, .. } => {
            validate_expr(left, ExprContext::Normal, file, functions)?;
            validate_expr(right, ExprContext::Normal, file, functions)
        }
        ExprKind::Unary { right, .. } => {
            validate_expr(right, ExprContext::Normal, file, functions)
        }
        ExprKind::Call {
            callee,
            callee_is_var,
            args,
        } => {
            if *callee_is_var {
                return Err(unsupported(
                    file,
                    expr.span,
                    "Calls through closure variables",
                ));
            }
            if !functions.contains(callee) {
                let supported_builtin = matches!(
                    callee.as_str(),
                    "int" | "num" | "sqrt" | "abs" | "floor" | "ceil" | "sin" | "cos" | "pow"
                );
                if !supported_builtin {
                    return Err(unsupported(
                        file,
                        expr.span,
                        &format!("Built-in function `{}` (no OS runtime implementation)", callee),
                    ));
                }
                if args
                    .iter()
                    .any(|arg| !matches!(&arg.ty, QwType::Int | QwType::Float))
                {
                    return Err(unsupported(
                        file,
                        expr.span,
                        &format!("Non-numeric arguments to built-in `{}`", callee),
                    ));
                }
            }
            for arg in args {
                validate_expr(arg, ExprContext::Normal, file, functions)?;
            }
            Ok(())
        }
        ExprKind::MethodCall { receiver, args, .. } => {
            validate_expr(receiver, ExprContext::Normal, file, functions)?;
            for arg in args {
                validate_expr(arg, ExprContext::Normal, file, functions)?;
            }
            Ok(())
        }
        ExprKind::ModuleCall { .. } => Err(unsupported(
            file,
            expr.span,
            "Unresolved module calls",
        )),
    }
}

fn validate_stmts(
    statements: &[Stmt],
    file: &str,
    functions: &HashSet<String>,
) -> Result<(), QwError> {
    for stmt in statements {
        validate_stmt(stmt, file, functions)?;
    }
    Ok(())
}

fn validate_stmt(
    stmt: &Stmt,
    file: &str,
    functions: &HashSet<String>,
) -> Result<(), QwError> {
    match stmt {
        Stmt::VarDecl {
            inferred_ty,
            value,
            span,
            ..
        } => {
            validate_type(inferred_ty, *span, file)?;
            validate_expr(value, ExprContext::Normal, file, functions)
        }
        Stmt::ConstDecl {
            ty, value, span, ..
        } => {
            validate_type(ty, *span, file)?;
            validate_expr(value, ExprContext::Normal, file, functions)
        }
        Stmt::Assign {
            target_ty,
            value,
            span,
            ..
        } => {
            validate_type(target_ty, *span, file)?;
            validate_expr(value, ExprContext::Normal, file, functions)
        }
        Stmt::IndexAssign {
            target_ty,
            index,
            value,
            span,
            ..
        } => {
            validate_type(target_ty, *span, file)?;
            validate_expr(index, ExprContext::Normal, file, functions)?;
            validate_expr(value, ExprContext::Normal, file, functions)
        }
        Stmt::FieldAssign {
            target_ty,
            value,
            span,
            ..
        } => {
            validate_type(target_ty, *span, file)?;
            validate_expr(value, ExprContext::Normal, file, functions)
        }
        Stmt::Say { expr, .. } => validate_expr(expr, ExprContext::Say, file, functions),
        Stmt::If {
            branches,
            else_body,
            ..
        } => {
            for (condition, body) in branches {
                validate_expr(condition, ExprContext::Normal, file, functions)?;
                validate_stmts(body, file, functions)?;
            }
            if let Some(body) = else_body {
                validate_stmts(body, file, functions)?;
            }
            Ok(())
        }
        Stmt::While {
            condition, body, ..
        } => {
            validate_expr(condition, ExprContext::Normal, file, functions)?;
            validate_stmts(body, file, functions)
        }
        Stmt::Repeat { count, body, .. } => {
            validate_expr(count, ExprContext::Normal, file, functions)?;
            validate_stmts(body, file, functions)
        }
        Stmt::For {
            var_ty,
            iterable,
            body,
            span,
            ..
        } => {
            validate_type(var_ty, *span, file)?;
            validate_expr(iterable, ExprContext::ForIterable, file, functions)?;
            validate_stmts(body, file, functions)
        }
        Stmt::Break { .. } | Stmt::Continue { .. } => Ok(()),
        Stmt::Match {
            expr,
            cases,
            else_body,
            ..
        } => {
            validate_expr(expr, ExprContext::Normal, file, functions)?;
            for case in cases {
                if let MatchPattern::Expr(pattern) = &case.pattern {
                    validate_expr(pattern, ExprContext::Normal, file, functions)?;
                }
                validate_stmts(&case.body, file, functions)?;
            }
            if let Some(body) = else_body {
                validate_stmts(body, file, functions)?;
            }
            Ok(())
        }
        Stmt::TryCatch { span, .. } => Err(unsupported(
            file,
            *span,
            "`try/catch` (the kernel runtime does not provide unwinding)",
        )),
        Stmt::Throw { expr, .. } => validate_expr(expr, ExprContext::Normal, file, functions),
        Stmt::StructDecl { fields, span, .. } => {
            for field in fields {
                validate_type(&field.ty, *span, file)?;
            }
            Ok(())
        }
        Stmt::EnumDecl {
            variants, span, ..
        } => {
            for variant in variants {
                for ty in &variant.payload_tys {
                    validate_type(ty, *span, file)?;
                }
            }
            Ok(())
        }
        Stmt::FnDecl {
            params,
            return_ty,
            body,
            span,
            ..
        } => {
            for param in params {
                validate_type(&param.ty, *span, file)?;
            }
            validate_type(return_ty, *span, file)?;
            validate_stmts(body, file, functions)
        }
        Stmt::Return { value, .. } => {
            if let Some(value) = value {
                validate_expr(value, ExprContext::Normal, file, functions)?;
            }
            Ok(())
        }
        Stmt::Import { .. } => Ok(()),
        Stmt::ExprStmt { expr, .. } => {
            validate_expr(expr, ExprContext::Normal, file, functions)
        }
    }
}
