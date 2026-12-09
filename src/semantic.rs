use std::collections::{HashMap, HashSet};

use crate::ast::{
    AssignOp, BinaryOp, Expr, ExprKind, InterpPart, MatchPattern, Program, Stmt, UnaryOp,
};
use crate::error::{ErrorCategory, QwError};
use crate::token::Span;
use crate::types::QwType;

#[derive(Debug, Clone)]
struct FnSig {
    params: Vec<QwType>,
    return_ty: QwType,
    is_builtin: bool,
    min_args: usize,
    max_args: usize,
}

/// Everything the front end knows about a program, flattened to strings for
/// editor display. See `SemanticAnalyzer::symbol_table`.
#[derive(Debug, Clone, Default)]
pub struct SymbolTable {
    pub vars: HashMap<String, String>,
    pub fns: HashMap<String, String>,
    pub structs: HashMap<String, Vec<(String, String)>>,
    pub enums: HashMap<String, Vec<(String, Vec<String>)>>,
}

impl SymbolTable {
    /// One-line type display used by hover, e.g. `x: list[int>`.
    pub fn describe(&self, word: &str) -> Option<String> {
        if word.is_empty() {
            return None;
        }
        if let Some(ty) = self.vars.get(word) {
            return Some(format!("var {}: {}", word, ty));
        }
        if let Some(sig) = self.fns.get(word) {
            return Some(sig.clone());
        }
        if let Some(fields) = self.structs.get(word) {
            let body: Vec<String> = fields.iter().map(|(k, v)| format!("    {}: {}", k, v)).collect();
            return Some(format!("struct {}\n{}\nend", word, body.join("\n")));
        }
        if let Some(variants) = self.enums.get(word) {
            let body: Vec<String> = variants
                .iter()
                .map(|(k, v)| {
                    if v.is_empty() {
                        format!("    {}", k)
                    } else {
                        format!("    {}({})", k, v.join(", "))
                    }
                })
                .collect();
            return Some(format!("enum {}\n{}\nend", word, body.join("\n")));
        }
        // `Color.red` / `user.age` style lookups.
        if let Some(dot) = word.find('.') {
            let (head, tail) = (&word[..dot], &word[dot + 1..]);
            if let Some(fields) = self.structs.get(head) {
                if let Some((_, ty)) = fields.iter().find(|(k, _)| k == tail) {
                    return Some(format!("{}: {}", word, ty));
                }
            }
            if let Some(variants) = self.enums.get(head) {
                if let Some((_, payload)) = variants.iter().find(|(k, _)| k == tail) {
                    if payload.is_empty() {
                        return Some(format!("{}::{} (variant of enum {})", head, tail, head));
                    }
                    return Some(format!(
                        "{}::{}({})",
                        head,
                        tail,
                        payload.join(", ")
                    ));
                }
            }
        }
        None
    }
}

pub struct SemanticAnalyzer {
    file: String,
    strict: bool,
    scopes: Vec<HashMap<String, QwType>>,
    // Top-level scopes hidden while checking a function body (functions cannot read them).
    hidden_scopes: Vec<HashMap<String, QwType>>,
    var_unified: HashMap<String, QwType>,
    functions: HashMap<String, FnSig>,
    // Module functions marked `private fn`; bare-name lookup never resolves to them.
    private_fns: HashSet<String>,
    structs: HashMap<String, HashMap<String, QwType>>,
    enums: HashMap<String, HashMap<String, Vec<QwType>>>,
    in_function: bool,
    current_fn_scope: String,
    loop_depth: usize,
    current_fn_return: QwType,
    uses_dyn: bool,
    /// Set when the program uses dicts. Dicts hold `QwValue`, so the runtime must be emitted,
    /// but this is not a strict-mode violation.
    uses_dict: bool,
}

impl SemanticAnalyzer {
    pub fn new(file: impl Into<String>, strict: bool) -> Self {
        let mut functions = HashMap::new();
        let mut add_builtin = |name: &str, params: Vec<QwType>, ret: QwType, min: usize, max: usize| {
            functions.insert(
                name.to_string(),
                FnSig {
                    params,
                    return_ty: ret,
                    is_builtin: true,
                    min_args: min,
                    max_args: max,
                },
            );
        };

        add_builtin("input", vec![QwType::Str], QwType::Str, 0, 1);
        add_builtin("len", vec![QwType::Unknown], QwType::Int, 1, 1);
        add_builtin("num", vec![QwType::Unknown], QwType::Float, 1, 1);
        add_builtin("int", vec![QwType::Unknown], QwType::Int, 1, 1);
        add_builtin("str", vec![QwType::Unknown], QwType::Str, 1, 1);
        add_builtin("push", vec![QwType::Unknown, QwType::Unknown], QwType::Void, 2, 2);
        add_builtin("pop", vec![QwType::Unknown], QwType::Unknown, 1, 1);

        add_builtin("read_file", vec![QwType::Str], QwType::Str, 1, 1);
        add_builtin("write_file", vec![QwType::Str, QwType::Str], QwType::Void, 2, 2);
        add_builtin("append_file", vec![QwType::Str, QwType::Str], QwType::Void, 2, 2);
        add_builtin("file_exists", vec![QwType::Str], QwType::Bool, 1, 1);
        add_builtin("env_get", vec![QwType::Str], QwType::Str, 1, 1);
        add_builtin("env_set", vec![QwType::Str, QwType::Str], QwType::Void, 2, 2);
        add_builtin("os_list_dir", vec![QwType::Str], QwType::List(Box::new(QwType::Str)), 1, 1);
        add_builtin("os_mkdir", vec![QwType::Str], QwType::Void, 1, 1);
        add_builtin("os_remove", vec![QwType::Str], QwType::Void, 1, 1);

        add_builtin("exec", vec![QwType::Str], QwType::Int, 1, 1);
        add_builtin("exec_output", vec![QwType::Str], QwType::Str, 1, 1);
        add_builtin("args", vec![], QwType::List(Box::new(QwType::Str)), 0, 0);
        add_builtin("sleep", vec![QwType::Int], QwType::Void, 1, 1);
        add_builtin("http_get", vec![QwType::Str], QwType::Str, 1, 1);
        add_builtin("http_post", vec![QwType::Str, QwType::Str], QwType::Str, 2, 2);
        add_builtin("http_serve", vec![QwType::Int, QwType::Unknown], QwType::Void, 2, 2);
        add_builtin("http_serve_body", vec![QwType::Int, QwType::Unknown], QwType::Void, 2, 2);
        add_builtin(
            "gui_window",
            vec![QwType::Str, QwType::Int, QwType::Int, QwType::Unknown],
            QwType::Void,
            4,
            4,
        );
        add_builtin(
            "gui_text",
            vec![QwType::Str, QwType::Int, QwType::Int, QwType::Int],
            QwType::Void,
            4,
            4,
        );
        add_builtin(
            "gui_button",
            vec![
                QwType::Str,
                QwType::Int,
                QwType::Int,
                QwType::Int,
                QwType::Int,
            ],
            QwType::Bool,
            5,
            5,
        );
        add_builtin("json_parse", vec![QwType::Str], QwType::Dyn, 1, 1);
        add_builtin("json_stringify", vec![QwType::Unknown], QwType::Str, 1, 1);
        add_builtin("random_int", vec![QwType::Int, QwType::Int], QwType::Int, 2, 2);
        add_builtin("random_float", vec![], QwType::Float, 0, 0);
        add_builtin("time_now_ms", vec![], QwType::Int, 0, 0);
        add_builtin("time_now_sec", vec![], QwType::Int, 0, 0);

        add_builtin("join_task", vec![QwType::Unknown], QwType::Unknown, 1, 1);
        add_builtin("map", vec![QwType::Unknown, QwType::Unknown], QwType::Unknown, 2, 2);
        add_builtin("filter", vec![QwType::Unknown, QwType::Unknown], QwType::Unknown, 2, 2);

        add_builtin("split", vec![QwType::Str, QwType::Str], QwType::List(Box::new(QwType::Str)), 2, 2);
        add_builtin("join", vec![QwType::List(Box::new(QwType::Str)), QwType::Str], QwType::Str, 2, 2);
        add_builtin("contains", vec![QwType::Str, QwType::Str], QwType::Bool, 2, 2);
        add_builtin("replace", vec![QwType::Str, QwType::Str, QwType::Str], QwType::Str, 3, 3);
        add_builtin("trim", vec![QwType::Str], QwType::Str, 1, 1);
        add_builtin("upper", vec![QwType::Str], QwType::Str, 1, 1);
        add_builtin("lower", vec![QwType::Str], QwType::Str, 1, 1);
        add_builtin("substr", vec![QwType::Str, QwType::Int, QwType::Int], QwType::Str, 3, 3);
        add_builtin("chars", vec![QwType::Str], QwType::List(Box::new(QwType::Str)), 1, 1);
        add_builtin("starts_with", vec![QwType::Str, QwType::Str], QwType::Bool, 2, 2);
        add_builtin("ends_with", vec![QwType::Str, QwType::Str], QwType::Bool, 2, 2);

        for name in ["sqrt", "abs", "floor", "ceil", "sin", "cos"] {
            add_builtin(name, vec![QwType::Float], QwType::Float, 1, 1);
        }
        add_builtin("pow", vec![QwType::Float, QwType::Float], QwType::Float, 2, 2);

        Self {
            file: file.into(),
            strict,
            scopes: vec![HashMap::new()],
            hidden_scopes: Vec::new(),
            var_unified: HashMap::new(),
            functions,
            private_fns: HashSet::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            in_function: false,
            current_fn_scope: "main".to_string(),
            loop_depth: 0,
            current_fn_return: QwType::Unknown,
            uses_dyn: false,
            uses_dict: false,
        }
    }

    /// A literal whose element type is still unknown (`[]`, `{}`) is acceptable
    /// for any matching declared container type, e.g. `var xs: list[int] = []`.
    /// Strict-mode compatibility of a call argument with its declared parameter.
    /// Loose types (`Unknown`, `Dyn`, `Null`) are never a mismatch: they mean the
    /// checker has nothing to compare, and rejecting them would turn inference
    /// gaps into false errors.
    fn arg_type_ok(param: &QwType, arg: &QwType) -> bool {
        if param == arg {
            return true;
        }
        match param {
            QwType::Unknown | QwType::Dyn | QwType::Void => true,
            QwType::Float => matches!(arg, QwType::Int | QwType::Unknown | QwType::Dyn),
            QwType::List(inner) => match arg {
                // A bare `list` parameter declares no element type, so any list fits.
                QwType::List(ai) => {
                    matches!(**inner, QwType::Unknown | QwType::Dyn)
                        || **ai == **inner
                        || matches!(**ai, QwType::Unknown | QwType::Dyn)
                }
                other => Self::literal_fits_annotation(param, other),
            },
            QwType::Dict(declared) => match (declared, arg) {
                (_, QwType::Dict(None)) => true,
                (Some(pv), QwType::Dict(Some(av))) => **pv == **av || matches!(**av, QwType::Unknown | QwType::Dyn),
                (None, QwType::Dict(_)) => true,
                (_, other) => matches!(other, QwType::Unknown | QwType::Dyn),
            },
            QwType::Fn(..) => matches!(arg, QwType::Fn(..)),
            QwType::Task(..) => matches!(arg, QwType::Task(..)),
            _ => matches!(arg, QwType::Unknown | QwType::Dyn),
        }
    }

    fn literal_fits_annotation(declared: &QwType, actual: &QwType) -> bool {
        match (declared, actual) {
            (QwType::List(_), QwType::List(inner)) => **inner == QwType::Unknown,
            (QwType::Dict(_), QwType::Dict(None)) => true,
            _ => false,
        }
    }

    /// Checks a value written into a `dict[str, V]` against `V`. Untyped dicts accept anything.
    fn dict_value_error(declared: &QwType, value_ty: &QwType) -> bool {
        match declared {
            QwType::Dict(Some(v)) => {
                !matches!(value_ty, QwType::Unknown | QwType::Dyn | QwType::Null)
                    && **v != *value_ty
                    && !(**v == QwType::Float && *value_ty == QwType::Int)
                    && !Self::literal_fits_annotation(v, value_ty)
            }
            _ => false,
        }
    }

    fn all_paths_return(stmts: &[Stmt]) -> bool {
        for s in stmts {
            match s {
                Stmt::Return { .. } | Stmt::Throw { .. } => return true,
                Stmt::If {
                    branches,
                    else_body: Some(eb),
                    ..
                } => {
                    if branches.iter().all(|(_, b)| Self::all_paths_return(b))
                        && Self::all_paths_return(eb)
                    {
                        return true;
                    }
                }
                Stmt::Match {
                    cases,
                    else_body: Some(eb),
                    ..
                } => {
                    if !cases.is_empty()
                        && cases.iter().all(|c| Self::all_paths_return(&c.body))
                        && Self::all_paths_return(eb)
                    {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn normalize_ty(&self, ty: &mut QwType) {
        match ty {
            QwType::Struct(name) if self.enums.contains_key(name) => {
                *ty = QwType::Enum(name.clone());
            }
            QwType::List(inner) => self.normalize_ty(inner),
            _ => {}
        }
    }

    pub fn analyze(&mut self, program: &mut Program) -> Result<bool, QwError> {
        for stmt in &program.statements {
            match stmt {
                Stmt::StructDecl { name, fields, span } => {
                    if self.structs.contains_key(name) {
                        return Err(self.error(format!("Struct '{}' is already defined", name), *span));
                    }
                    let mut field_map = HashMap::new();
                    for f in fields {
                        if field_map.contains_key(&f.name) {
                            return Err(self.error(
                                format!("Duplicate field '{}' in struct '{}'", f.name, name),
                                *span,
                            ));
                        }
                        if f.ty == QwType::Dyn {
                            self.uses_dyn = true;
                        }
                        field_map.insert(f.name.clone(), f.ty.clone());
                    }
                    self.structs.insert(name.clone(), field_map);
                }
                Stmt::EnumDecl {
                    name,
                    variants,
                    span,
                } => {
                    if self.enums.contains_key(name) {
                        return Err(self.error(format!("Enum '{}' is already defined", name), *span));
                    }
                    let mut vmap = HashMap::new();
                    for v in variants {
                        if vmap.contains_key(&v.name) {
                            return Err(self.error(
                                format!("Duplicate variant '{}' in enum '{}'", v.name, name),
                                *span,
                            ));
                        }
                        vmap.insert(v.name.clone(), v.payload_tys.clone());
                    }
                    self.enums.insert(name.clone(), vmap);
                }
                _ => {}
            }
        }

        for stmt in &mut program.statements {
            match stmt {
                Stmt::StructDecl { fields, .. } => {
                    for f in fields {
                        self.normalize_ty(&mut f.ty);
                    }
                }
                Stmt::EnumDecl { variants, .. } => {
                    for v in variants {
                        for pt in &mut v.payload_tys {
                            self.normalize_ty(pt);
                        }
                    }
                }
                Stmt::FnDecl {
                    params, return_ty, ..
                } => {
                    for p in params {
                        self.normalize_ty(&mut p.ty);
                    }
                    self.normalize_ty(return_ty);
                }
                Stmt::VarDecl {
                    declared_ty: Some(dt),
                    ..
                } => self.normalize_ty(dt),
                _ => {}
            }
        }

        for stmt in &program.statements {
            if let Stmt::StructDecl { name, fields, .. } = stmt {
                let mut field_map = HashMap::new();
                for f in fields {
                    field_map.insert(f.name.clone(), f.ty.clone());
                }
                self.structs.insert(name.clone(), field_map);
            } else if let Stmt::EnumDecl { name, variants, .. } = stmt {
                let mut vmap = HashMap::new();
                for v in variants {
                    vmap.insert(v.name.clone(), v.payload_tys.clone());
                }
                self.enums.insert(name.clone(), vmap);
            }
        }

        for stmt in &program.statements {
            if let Stmt::FnDecl {
                name,
                params,
                return_ty,
                span,
                private,
                ..
            } = stmt
            {
                if *private {
                    self.private_fns.insert(name.clone());
                }
                if self.functions.contains_key(name) {
                    return Err(self.error(
                        format!("Function '{}' is already defined", name),
                        *span,
                    ));
                }
                let mut seen = HashSet::new();
                let mut param_tys = Vec::with_capacity(params.len());
                for p in params {
                    if !seen.insert(&p.name) {
                        return Err(self.error(
                            format!("Duplicate parameter '{}' in function '{}'", p.name, name),
                            *span,
                        ));
                    }
                    param_tys.push(p.ty.clone());
                }
                self.functions.insert(
                    name.clone(),
                    FnSig {
                        params: param_tys,
                        return_ty: return_ty.clone(),
                        is_builtin: false,
                        min_args: params.len(),
                        max_args: params.len(),
                    },
                );
            }
        }

        // Pass 2: Infer top-level statements
        for stmt in &mut program.statements {
            if !matches!(
                stmt,
                Stmt::FnDecl { .. } | Stmt::StructDecl { .. } | Stmt::EnumDecl { .. }
            ) {
                self.analyze_stmt(stmt)?;
            }
        }

        // Pass 3: Fixed-point inference for function bodies (3 iterations)
        for _ in 0..3 {
            for stmt in &mut program.statements {
                if matches!(stmt, Stmt::FnDecl { .. }) {
                    self.analyze_stmt(stmt)?;
                }
            }
        }

        for sig in self.functions.values_mut() {
            if !sig.is_builtin {
                for p in &mut sig.params {
                    if *p == QwType::Unknown {
                        *p = QwType::Dyn;
                    }
                }
                if sig.return_ty == QwType::Unknown {
                    sig.return_ty = QwType::Void;
                }
            }
        }

        // Pass 4: Re-run with finalized function signatures & unified variable types
        self.scopes = vec![HashMap::new()];
        self.uses_dyn = false;
        self.uses_dict = false;
        self.loop_depth = 0;
        // An untyped `list` parameter becomes Vec<QwValue>, which needs the dynamic runtime.
        // Mark it so the runtime is emitted. This is not a strict-mode fallback.
        for stmt in &program.statements {
            if let Stmt::FnDecl { params, .. } = stmt {
                if params.iter().any(|p| matches!(&p.ty, QwType::List(inner) if **inner == QwType::Dyn)) {
                    self.uses_dict = true;
                }
            }
        }
        for stmt in &mut program.statements {
            self.analyze_stmt(stmt)?;
        }

        if self.strict && self.uses_dyn {
            return Err(QwError::new(
                ErrorCategory::Semantic,
                "Strict mode violation: dynamic 'QwValue' fallback was triggered. Add explicit types or avoid mixed-type values.",
                &self.file,
                0,
                0,
            ));
        }

        Ok(self.uses_dyn || self.uses_dict)
    }

    fn analyze_stmt(&mut self, stmt: &mut Stmt) -> Result<(), QwError> {
        match stmt {
            Stmt::StructDecl { fields, .. } => {
                for f in fields {
                    if f.ty == QwType::Dyn {
                        self.uses_dyn = true;
                    }
                }
                Ok(())
            }
            Stmt::EnumDecl { variants, .. } => {
                for v in variants {
                    for pt in &v.payload_tys {
                        if *pt == QwType::Dyn {
                            self.uses_dyn = true;
                        }
                    }
                }
                Ok(())
            }
            Stmt::ConstDecl {
                name,
                ty,
                value,
                span,
            } => {
                let val_ty = self.analyze_expr(value)?;
                if !matches!(ty, QwType::Unknown) {
                    if self.strict
                        && *ty != val_ty
                        && !matches!(val_ty, QwType::Unknown)
                        && !Self::literal_fits_annotation(ty, &val_ty)
                        && !(*ty == QwType::Float && val_ty == QwType::Int)
                    {
                        return Err(self.error(
                            format!(
                                "Strict type mismatch for constant '{}': expected '{}', got '{}'",
                                name, ty, val_ty
                            ),
                            *span,
                        ));
                    }
                    if let QwType::Dict(Some(_)) = ty {
                        if let ExprKind::Dict(entries) = &value.kind {
                            for (_, _, v) in entries {
                                if Self::dict_value_error(ty, &v.ty) {
                                    return Err(self.error(
                                        format!("Dict value in constant '{}' does not match declared type '{}'", name, ty),
                                        *span,
                                    ));
                                }
                            }
                        }
                    }
                    self.define_var(name, ty.clone());
                    return Ok(());
                }
                *ty = val_ty.clone();
                self.define_var(name, val_ty);
                Ok(())
            }
            Stmt::VarDecl {
                name,
                declared_ty,
                inferred_ty,
                value,
                span,
            } => {
                let val_ty = self.analyze_expr(value)?;
                let mut final_ty = match declared_ty {
                    Some(dt) => {
                        if let QwType::Dict(Some(_)) = dt {
                            if let ExprKind::Dict(entries) = &value.kind {
                                for (_, _, v) in entries {
                                    if Self::dict_value_error(dt, &v.ty) {
                                        return Err(self.error(
                                            format!("Dict value in '{}' does not match declared type '{}'", name, dt),
                                            *span,
                                        ));
                                    }
                                }
                            }
                        }
                        // `var d: dict[str, int] = {}` must keep the annotation: an
                        // empty literal carries no value type of its own.
                        let empty_dict_literal = matches!(
                            (&*dt, &val_ty, &value.kind),
                            (QwType::Dict(Some(_)), QwType::Dict(None), ExprKind::Dict(e)) if e.is_empty()
                        );
                        if self.strict
                            && *dt != val_ty
                            && !empty_dict_literal
                            && !matches!(val_ty, QwType::Unknown)
                            && !Self::literal_fits_annotation(dt, &val_ty)
                        {
                            if !(*dt == QwType::Float && val_ty == QwType::Int) {
                                return Err(self.error(
                                    format!(
                                        "Strict type mismatch for '{}': expected '{}', got '{}'",
                                        name, dt, val_ty
                                    ),
                                    *span,
                                ));
                            }
                        }
                        dt.clone()
                    }
                    None => match val_ty {
                        QwType::Null | QwType::Unknown => {
                            self.uses_dyn = true;
                            QwType::Dyn
                        }
                        QwType::List(ref inner) if **inner == QwType::Unknown => {
                            if self.strict {
                                return Err(self.error(
                                    format!(
                                        "Cannot infer element type of empty list '{}' in strict mode; add a type annotation like 'var {}: list[int] = []'",
                                        name, name
                                    ),
                                    *span,
                                ));
                            }
                            self.uses_dyn = true;
                            QwType::List(Box::new(QwType::Unknown))
                        }
                        other => other,
                    },
                };

                // If variable was unified to Dyn by a later reassignment in an earlier pass, honor that!
                let key = format!("{}::{}@{}:{}", self.current_fn_scope, name, span.line, span.column);
                if let Some(prev_unified) = self.var_unified.get(&key) {
                    if *prev_unified == QwType::Dyn {
                        final_ty = QwType::Dyn;
                    }
                }
                self.var_unified.insert(key, final_ty.clone());

                if matches!(final_ty, QwType::Dyn) {
                    self.uses_dyn = true;
                }
                *inferred_ty = final_ty.clone();
                self.define_var(name, final_ty);
                Ok(())
            }
            Stmt::Assign {
                name,
                op,
                value,
                target_ty,
                span,
            } => {
                let existing = self.get_var(name).ok_or_else(|| {
                    self.error(format!("Undefined variable: {}", name), *span)
                })?;
                let val_ty = self.analyze_expr(value)?;
                if *op == AssignOp::DivAssign && existing == QwType::Int {
                    return Err(self.error(
                        format!("'/=' on int '{}' would make it a decimal. Write {} = {} // n for integer division", name, name, name),
                        *span,
                    ));
                }
                let unified = if *op == AssignOp::Assign {
                    QwType::unify(&existing, &val_ty)
                } else {
                    existing.clone()
                };
                if unified == QwType::Dyn {
                    self.uses_dyn = true;
                    // Mark any matching VarDecl key as Dyn so Pass 4 emits QwValue at declaration
                    let prefix = format!("{}::{}@", self.current_fn_scope, name);
                    for (k, v) in self.var_unified.iter_mut() {
                        if k.starts_with(&prefix) {
                            *v = QwType::Dyn;
                        }
                    }
                }
                *target_ty = unified.clone();
                self.update_var(name, unified);
                Ok(())
            }
            Stmt::IndexAssign {
                target,
                target_ty,
                index,
                value,
                span,
                ..
            } => {
                let t_ty = self.get_var(target).ok_or_else(|| {
                    self.error(format!("Undefined variable: {}", target), *span)
                })?;
                *target_ty = t_ty.clone();
                self.analyze_expr(index)?;
                let val_ty = self.analyze_expr(value)?;
                if Self::dict_value_error(&t_ty, &val_ty) {
                    return Err(self.error(
                        format!("Cannot store '{}' in '{}': dict values must be '{}'", val_ty, target, match &t_ty { QwType::Dict(Some(v)) => v.to_string(), _ => String::new() }),
                        *span,
                    ));
                }
                Ok(())
            }
            Stmt::FieldAssign {
                target,
                target_ty,
                field,
                value,
                span,
                ..
            } => {
                let t_ty = self.get_var(target).ok_or_else(|| {
                    self.error(format!("Undefined variable: {}", target), *span)
                })?;
                *target_ty = t_ty.clone();
                if let QwType::Struct(ref sname) = t_ty {
                    let fields = self.structs.get(sname).ok_or_else(|| {
                        self.error(format!("Unknown struct '{}'", sname), *span)
                    })?;
                    let expected_ty = fields.get(field).ok_or_else(|| {
                        self.error(
                            format!("Struct '{}' has no field '{}'", sname, field),
                            *span,
                        )
                    })?.clone();
                    let val_ty = self.analyze_expr(value)?;
                    if expected_ty != QwType::Dyn && val_ty != expected_ty && val_ty != QwType::Unknown {
                        if !(expected_ty == QwType::Float && val_ty == QwType::Int) {
                            return Err(self.error(
                                format!(
                                    "Field '{}.{}' expects '{}', got '{}'",
                                    sname, field, expected_ty, val_ty
                                ),
                                *span,
                            ));
                        }
                    }
                } else if matches!(t_ty, QwType::Dict(_)) {
                    self.uses_dict = true;
                    self.analyze_expr(value)?;
                } else {
                    self.uses_dyn = true;
                    self.analyze_expr(value)?;
                }
                Ok(())
            }
            Stmt::Say { expr, .. } | Stmt::Throw { expr, .. } => {
                self.analyze_expr(expr)?;
                Ok(())
            }
            Stmt::If {
                branches,
                else_body,
                ..
            } => {
                for (cond, body) in branches {
                    self.analyze_expr(cond)?;
                    self.push_scope();
                    for s in body {
                        self.analyze_stmt(s)?;
                    }
                    self.pop_scope();
                }
                if let Some(body) = else_body {
                    self.push_scope();
                    for s in body {
                        self.analyze_stmt(s)?;
                    }
                    self.pop_scope();
                }
                Ok(())
            }
            Stmt::Match {
                expr,
                cases,
                else_body,
                span,
            } => {
                self.analyze_expr(expr)?;
                for c in cases {
                    self.push_scope();
                    match &mut c.pattern {
                        MatchPattern::Enum {
                            enum_name,
                            variant,
                            bindings,
                        } => {
                            let payload_tys = self
                                .enums
                                .get(enum_name)
                                .ok_or_else(|| {
                                    self.error(format!("Undefined enum '{}'", enum_name), *span)
                                })?
                                .get(variant)
                                .ok_or_else(|| {
                                    self.error(
                                        format!("Enum '{}' has no variant '{}'", enum_name, variant),
                                        *span,
                                    )
                                })?
                                .clone();
                            for (i, b) in bindings.iter().enumerate() {
                                let bty = payload_tys.get(i).cloned().unwrap_or(QwType::Dyn);
                                self.define_var(b, bty);
                            }
                        }
                        MatchPattern::Expr(p) => {
                            self.analyze_expr(p)?;
                        }
                    }
                    for s in &mut c.body {
                        self.analyze_stmt(s)?;
                    }
                    self.pop_scope();
                }
                if let Some(body) = else_body {
                    self.push_scope();
                    for s in body {
                        self.analyze_stmt(s)?;
                    }
                    self.pop_scope();
                }
                Ok(())
            }
            Stmt::While {
                condition, body, ..
            } => {
                self.analyze_expr(condition)?;
                self.loop_depth += 1;
                self.push_scope();
                for s in body {
                    self.analyze_stmt(s)?;
                }
                self.pop_scope();
                self.loop_depth -= 1;
                Ok(())
            }
            Stmt::Repeat { count, body, .. } => {
                self.analyze_expr(count)?;
                self.loop_depth += 1;
                self.push_scope();
                for s in body {
                    self.analyze_stmt(s)?;
                }
                self.pop_scope();
                self.loop_depth -= 1;
                Ok(())
            }
            Stmt::For {
                var_name,
                var_ty,
                iterable,
                body,
                ..
            } => {
                let iter_ty = self.analyze_expr(iterable)?;
                let elem_ty = match iter_ty {
                    QwType::List(inner) => *inner,
                    QwType::Str => QwType::Str,
                    QwType::Range => QwType::Int,
                    // Iterating a dict yields its keys. Per-dict key types are not
                    // tracked, so the loop variable is dynamic by design; that is not
                    // a strict-mode fallback.
                    QwType::Dict(_) => QwType::Dyn,
                    _ => {
                        self.uses_dyn = true;
                        QwType::Dyn
                    }
                };
                *var_ty = elem_ty.clone();
                self.loop_depth += 1;
                self.push_scope();
                self.define_var(var_name, elem_ty);
                for s in body {
                    self.analyze_stmt(s)?;
                }
                self.pop_scope();
                self.loop_depth -= 1;
                Ok(())
            }
            Stmt::Break { span } => {
                if self.loop_depth == 0 {
                    return Err(self.error("'break' can only be used inside a loop", *span));
                }
                Ok(())
            }
            Stmt::Continue { span } => {
                if self.loop_depth == 0 {
                    return Err(self.error("'continue' can only be used inside a loop", *span));
                }
                Ok(())
            }
            Stmt::TryCatch {
                try_body,
                err_var,
                catch_body,
                enclosing_return_ty,
                in_loop,
                ..
            } => {
                *in_loop = self.loop_depth > 0;
                self.push_scope();
                for s in try_body {
                    self.analyze_stmt(s)?;
                }
                self.pop_scope();

                if self.in_function && self.current_fn_return != QwType::Unknown {
                    *enclosing_return_ty = self.current_fn_return.clone();
                } else {
                    *enclosing_return_ty = QwType::Void;
                }

                self.push_scope();
                if let Some(ev) = err_var {
                    self.define_var(ev, QwType::Str);
                }
                for s in catch_body {
                    self.analyze_stmt(s)?;
                }
                self.pop_scope();
                Ok(())
            }
            Stmt::FnDecl {
                name,
                params,
                return_ty,
                body,
                ..
            } => {
                let sig = self.functions.get(name).cloned().unwrap();
                for (i, p) in params.iter_mut().enumerate() {
                    if p.ty == QwType::Unknown {
                        p.ty = sig.params[i].clone();
                    }
                }

                let prev_in_fn = self.in_function;
                let prev_ret = self.current_fn_return.clone();
                let prev_scope = std::mem::replace(&mut self.current_fn_scope, name.clone());
                self.in_function = true;
                self.current_fn_return = if *return_ty != QwType::Unknown {
                    return_ty.clone()
                } else {
                    sig.return_ty.clone()
                };

                let outer = std::mem::replace(&mut self.scopes, vec![HashMap::new()]);
                self.hidden_scopes = outer;
                for p in params.iter() {
                    let t = if p.ty == QwType::Unknown {
                        QwType::Dyn
                    } else {
                        p.ty.clone()
                    };
                    self.define_var(&p.name, t);
                }
                for s in &mut *body {
                    self.analyze_stmt(s)?;
                }
                self.scopes = std::mem::take(&mut self.hidden_scopes);

                let inferred_ret = if self.current_fn_return == QwType::Unknown {
                    QwType::Void
                } else {
                    self.current_fn_return.clone()
                };
                *return_ty = inferred_ret.clone();

                if let Some(entry) = self.functions.get_mut(name) {
                    entry.return_ty = inferred_ret;
                    for (i, p) in params.iter().enumerate() {
                        if entry.params[i] == QwType::Unknown && p.ty != QwType::Unknown {
                            entry.params[i] = p.ty.clone();
                        }
                    }
                }

                if !matches!(
                    self.functions.get(name).map(|s| &s.return_ty),
                    Some(QwType::Void) | Some(QwType::Unknown) | None
                ) && !Self::all_paths_return(body)
                {
                    let ret_t = self.functions.get(name).unwrap().return_ty.clone();
                    let fn_span = body.first().map(|s| match s {
                        Stmt::VarDecl { span, .. }
                        | Stmt::Assign { span, .. }
                        | Stmt::Say { span, .. }
                        | Stmt::If { span, .. }
                        | Stmt::Return { span, .. }
                        | Stmt::ExprStmt { span, .. } => *span,
                        _ => Span::new(0, 0),
                    }).unwrap_or_else(|| Span::new(0, 0));
                    self.in_function = prev_in_fn;
                    self.current_fn_return = prev_ret;
                    self.current_fn_scope = prev_scope;
                    return Err(self.error(
                        format!("Function '{}' returns '{}' but not all code paths return a value", name, ret_t),
                        fn_span,
                    ));
                }
                self.in_function = prev_in_fn;
                self.current_fn_return = prev_ret;
                self.current_fn_scope = prev_scope;
                Ok(())
            }
            Stmt::Return { value, span } => {
                if !self.in_function {
                    return Err(self.error("'return' can only be used inside a function", *span));
                }
                if let Some(expr) = value {
                    let ty = self.analyze_expr(expr)?;
                    self.current_fn_return = QwType::unify(&self.current_fn_return, &ty);
                } else {
                    self.current_fn_return = QwType::unify(&self.current_fn_return, &QwType::Void);
                }
                Ok(())
            }
            Stmt::Import { .. } => Ok(()),
            Stmt::ExprStmt { expr, .. } => {
                self.analyze_expr(expr)?;
                Ok(())
            }
        }
    }

    fn resolve_callee_name(&self, callee: &str) -> Option<String> {
        if self.functions.contains_key(callee) {
            return Some(callee.to_string());
        }
        let suffix = format!("__{}", callee);
        let matches: Vec<&String> = self
            .functions
            .keys()
            .filter(|k| k.ends_with(&suffix) && !self.private_fns.contains(*k))
            .collect();
        if matches.len() == 1 {
            Some(matches[0].clone())
        } else {
            None
        }
    }

    fn analyze_expr(&mut self, expr: &mut Expr) -> Result<QwType, QwError> {
        let span = expr.span;

        if let ExprKind::ModuleCall { module, func, args } = &mut expr.kind {
            if self.enums.contains_key(module) {
                let enum_name = module.clone();
                let variant = func.clone();
                let moved_args = std::mem::take(args);
                expr.kind = ExprKind::EnumVariant {
                    enum_name,
                    variant,
                    args: moved_args,
                };
            } else if let Some(_var_ty) = self.get_var(module) {
                let recv = Expr::new(ExprKind::Ident(module.clone()), span);
                let moved_args = std::mem::take(args);
                expr.kind = ExprKind::MethodCall {
                    receiver: Box::new(recv),
                    method: func.clone(),
                    args: moved_args,
                };
            } else {
                let resolved = if module == "ui" && func == "window" {
                    if self.in_function {
                        return Err(self.error("'ui.window' can only be called at top level", span));
                    }
                    if !matches!(args.first().map(|arg| &arg.kind), Some(ExprKind::Str(_))) {
                        return Err(self.error("'ui.window' title must be a string literal", span));
                    }
                    "gui_window".to_string()
                } else if matches!(
                    module.as_str(),
                    "math" | "files" | "sys" | "net" | "thread" | "json" | "random" | "time" | "os"
                ) {
                    func.clone()
                } else {
                    format!("{}__{}", module, func)
                };
                let moved_args = std::mem::take(args);
                expr.kind = ExprKind::Call {
                    callee: resolved,
                    callee_is_var: false,
                    args: moved_args,
                };
            }
        }

        if let ExprKind::Field { target, field } = &expr.kind {
            if let ExprKind::Ident(ref name) = target.kind {
                if let Some(variants) = self.enums.get(name) {
                    if !variants.contains_key(field) {
                        return Err(self.error(
                            format!("Enum '{}' has no variant '{}'", name, field),
                            span,
                        ));
                    }
                    let enum_name = name.clone();
                    let variant = field.clone();
                    expr.kind = ExprKind::EnumVariant {
                        enum_name,
                        variant,
                        args: Vec::new(),
                    };
                }
            }
        }

        let ty = match &mut expr.kind {
            ExprKind::Int(_) => QwType::Int,
            ExprKind::Float(_) => QwType::Float,
            ExprKind::Str(_) => QwType::Str,
            ExprKind::Interp(parts) => {
                for p in parts {
                    if let InterpPart::Expr(e) = p {
                        self.analyze_expr(e)?;
                    }
                }
                QwType::Str
            }
            ExprKind::Bool(_) => QwType::Bool,
            ExprKind::Null => {
                self.uses_dyn = true;
                QwType::Null
            }
            ExprKind::EnumVariant {
                enum_name,
                variant,
                args,
            } => {
                let variants = self.enums.get(enum_name).cloned().ok_or_else(|| {
                    self.error(format!("Undefined enum '{}'", enum_name), span)
                })?;
                let payload_tys = variants.get(variant).ok_or_else(|| {
                    self.error(
                        format!("Enum '{}' has no variant '{}'", enum_name, variant),
                        span,
                    )
                })?;
                if args.len() != payload_tys.len() {
                    return Err(self.error(
                        format!(
                            "Variant '{}.{}' expects {} argument(s), got {}",
                            enum_name,
                            variant,
                            payload_tys.len(),
                            args.len()
                        ),
                        span,
                    ));
                }
                for a in args {
                    self.analyze_expr(a)?;
                }
                QwType::Enum(enum_name.clone())
            }
            ExprKind::Closure {
                params,
                return_ty,
                body,
            } => {
                for p in params.iter() {
                    if p.ty == QwType::Unknown {
                        return Err(self.error(
                            format!("Closure parameter '{}' needs a type, e.g. '{}: int'", p.name, p.name),
                            span,
                        ));
                    }
                }
                let prev_in_fn = self.in_function;
                let prev_ret = self.current_fn_return.clone();
                self.in_function = true;
                self.current_fn_return = return_ty.clone();
                self.push_scope();
                for p in params.iter() {
                    self.define_var(&p.name, p.ty.clone());
                }
                for s in body {
                    self.analyze_stmt(s)?;
                }
                self.pop_scope();
                if *return_ty == QwType::Unknown {
                    *return_ty = if self.current_fn_return == QwType::Unknown {
                        QwType::Void
                    } else {
                        self.current_fn_return.clone()
                    };
                }
                self.in_function = prev_in_fn;
                self.current_fn_return = prev_ret;
                let ptys: Vec<QwType> = params.iter().map(|p| p.ty.clone()).collect();
                QwType::Fn(ptys, Box::new(return_ty.clone()))
            }
            ExprKind::Range { start, end, .. } => {
                self.analyze_expr(start)?;
                self.analyze_expr(end)?;
                QwType::Range
            }
            ExprKind::Spawn(inner) => {
                let inner_ty = self.analyze_expr(inner)?;
                QwType::Task(Box::new(inner_ty))
            }
            ExprKind::Ident(name) => self.get_var(name).ok_or_else(|| {
                let hidden = self
                    .hidden_scopes
                    .iter()
                    .any(|s| s.contains_key(name));
                if hidden {
                    self.error(
                        format!("Undefined variable: {} (functions cannot read top-level variables; pass it as a parameter)", name),
                        span,
                    )
                } else {
                    self.error(format!("Undefined variable: {}", name), span)
                }
            })?,
            ExprKind::List(items) => {
                let mut elem_ty = QwType::Unknown;
                for item in items {
                    let t = self.analyze_expr(item)?;
                    elem_ty = QwType::unify(&elem_ty, &t);
                }
                if elem_ty == QwType::Dyn {
                    self.uses_dyn = true;
                }
                QwType::List(Box::new(elem_ty))
            }
            ExprKind::Dict(entries) => {
                self.uses_dict = true;
                for (_, _, val) in entries {
                    self.analyze_expr(val)?;
                }
                QwType::Dict(None)
            }
            ExprKind::StructInit { name, fields } => {
                let struct_fields = self.structs.get(name).cloned().ok_or_else(|| {
                    self.error(format!("Undefined struct '{}'", name), span)
                })?;
                if fields.len() != struct_fields.len() {
                    return Err(self.error(
                        format!(
                            "Struct '{}' expects {} field(s), got {}",
                            name,
                            struct_fields.len(),
                            fields.len()
                        ),
                        span,
                    ));
                }
                for (fname, fexpr) in fields {
                    let expected_ty = struct_fields.get(fname).ok_or_else(|| {
                        self.error(
                            format!("Struct '{}' has no field '{}'", name, fname),
                            span,
                        )
                    })?;
                    let actual_ty = self.analyze_expr(fexpr)?;
                    if *expected_ty != QwType::Dyn
                        && actual_ty != *expected_ty
                        && actual_ty != QwType::Unknown
                    {
                        if !(*expected_ty == QwType::Float && actual_ty == QwType::Int) {
                            return Err(self.error(
                                format!(
                                    "Field '{}.{}' expects '{}', got '{}'",
                                    name, fname, expected_ty, actual_ty
                                ),
                                span,
                            ));
                        }
                    }
                }
                QwType::Struct(name.clone())
            }
            ExprKind::Index { target, index } => {
                let t_ty = self.analyze_expr(target)?;
                self.analyze_expr(index)?;
                match t_ty {
                    QwType::List(inner) => *inner,
                    QwType::Str => QwType::Str,
                    // Dict values are always dynamic (QwValue); reading one is not a fallback.
                    QwType::Dict(_) => {
                        self.uses_dict = true;
                        QwType::Dyn
                    }
                    _ => {
                        self.uses_dyn = true;
                        QwType::Dyn
                    }
                }
            }
            ExprKind::Field { target, field } => {
                let t_ty = self.analyze_expr(target)?;
                if let QwType::Struct(ref sname) = t_ty {
                    let fields = self.structs.get(sname).ok_or_else(|| {
                        self.error(format!("Undefined struct '{}'", sname), span)
                    })?;
                    fields.get(field).cloned().ok_or_else(|| {
                        self.error(
                            format!("Struct '{}' has no field '{}'", sname, field),
                            span,
                        )
                    })?
                } else if matches!(t_ty, QwType::Dict(_)) {
                    self.uses_dict = true;
                    QwType::Dyn
                } else {
                    self.uses_dyn = true;
                    QwType::Dyn
                }
            }
            ExprKind::Binary { left, op, right } => {
                let l_ty = self.analyze_expr(left)?;
                let r_ty = self.analyze_expr(right)?;
                match op {
                    BinaryOp::Eq
                    | BinaryOp::Neq
                    | BinaryOp::Lt
                    | BinaryOp::Lte
                    | BinaryOp::Gt
                    | BinaryOp::Gte
                    | BinaryOp::And
                    | BinaryOp::Or => QwType::Bool,
                    BinaryOp::Add => {
                        if l_ty == QwType::Str || r_ty == QwType::Str {
                            QwType::Str
                        } else {
                            QwType::unify(&l_ty, &r_ty)
                        }
                    }
                    BinaryOp::Div => {
                        // '/' is true division: int / int gives float
                        match QwType::unify(&l_ty, &r_ty) {
                            QwType::Int => QwType::Float,
                            other => other,
                        }
                    }
                    BinaryOp::IntDiv => {
                        let ty = QwType::unify(&l_ty, &r_ty);
                        if ty != QwType::Int {
                            return Err(self.error(
                                "'//' (floor division) works on int values only. Use '/' for decimal division".to_string(),
                                span,
                            ));
                        }
                        QwType::Int
                    }
                    BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Rem => {
                        QwType::unify(&l_ty, &r_ty)
                    }
                }
            }
            ExprKind::Unary { op, right } => {
                let r_ty = self.analyze_expr(right)?;
                match op {
                    UnaryOp::Neg => r_ty,
                    UnaryOp::Not => QwType::Bool,
                }
            }
            ExprKind::MethodCall {
                receiver,
                method,
                args,
            } => {
                let recv_ty = self.analyze_expr(receiver)?;
                let mut arg_types = vec![recv_ty.clone()];
                for arg in args.iter_mut() {
                    arg_types.push(self.analyze_expr(arg)?);
                }

                if let QwType::Struct(sname) = recv_ty {
                    let fn_name = format!("{}__{}", sname, method);
                    let sig = self.functions.get(&fn_name).cloned().ok_or_else(|| {
                        self.error(
                            format!("Struct '{}' has no method '{}'", sname, method),
                            span,
                        )
                    })?;
                    if arg_types.len() < sig.min_args || arg_types.len() > sig.max_args {
                        return Err(self.error(
                            format!(
                                "Method '{}.{}' expects {} argument(s), got {}",
                                sname,
                                method,
                                sig.min_args.saturating_sub(1),
                                arg_types.len().saturating_sub(1)
                            ),
                            span,
                        ));
                    }
                    if let Some(entry) = self.functions.get_mut(&fn_name) {
                        for (i, at) in arg_types.iter().enumerate() {
                            if *at != QwType::Unknown {
                                entry.params[i] = QwType::unify(&entry.params[i], at);
                            }
                        }
                    }
                    self.functions.get(&fn_name).unwrap().return_ty.clone()
                } else {
                    return Err(self.error(
                        format!("Cannot call method '{}' on type '{}'", method, recv_ty),
                        span,
                    ));
                }
            }
            ExprKind::Call {
                callee,
                callee_is_var,
                args,
            } => {
                if let Some(var_ty) = self.get_var(callee) {
                    *callee_is_var = true;
                    let mut arg_types = Vec::with_capacity(args.len());
                    for arg in args.iter_mut() {
                        arg_types.push(self.analyze_expr(arg)?);
                    }
                    match var_ty {
                        QwType::Fn(_, ret_ty) => *ret_ty,
                        QwType::Unknown | QwType::Dyn => {
                            let inferred = QwType::Fn(arg_types, Box::new(QwType::Unknown));
                            self.update_var(callee, inferred);
                            QwType::Unknown
                        }
                        _ => {
                            return Err(self.error(
                                format!("'{}' is not a function", callee),
                                span,
                            ));
                        }
                    }
                } else {
                    let resolved_name = self.resolve_callee_name(callee).ok_or_else(|| {
                        self.error(format!("Undefined function: {}", callee), span)
                    })?;
                    *callee = resolved_name.clone();

                    let sig = self.functions.get(&resolved_name).cloned().unwrap();
                    if args.len() < sig.min_args || args.len() > sig.max_args {
                        return Err(self.error(
                            format!(
                                "Function '{}' expects {}..={} argument(s), got {}",
                                resolved_name,
                                sig.min_args,
                                sig.max_args,
                                args.len()
                            ),
                            span,
                        ));
                    }

                    let mut arg_types = Vec::with_capacity(args.len());
                    for arg in args.iter_mut() {
                        arg_types.push(self.analyze_expr(arg)?);
                    }

                    // Strict mode: an argument must satisfy its parameter's declared
                    // type. Without this the mismatch only surfaced later in rustc,
                    // after a full rebuild, as an error about `String` vs `i64`.
                    if self.strict {
                        for (i, (param_ty, arg_ty)) in
                            sig.params.iter().zip(arg_types.iter()).enumerate()
                        {
                            if !Self::arg_type_ok(param_ty, arg_ty) {
                                return Err(self.error(
                                    format!(
                                        "Function '{}' argument {} expects '{}', got '{}'",
                                        display_fn_name(&resolved_name),
                                        i + 1,
                                        param_ty,
                                        arg_ty
                                    ),
                                    span,
                                ));
                            }
                        }
                    }

                    if resolved_name == "push" {
                        if let ExprKind::Ident(list_name) = &args[0].kind {
                            let item_ty = arg_types[1].clone();
                            let new_list_ty = QwType::List(Box::new(item_ty));
                            if let Some(existing) = self.get_var(list_name) {
                                let unified = QwType::unify(&existing, &new_list_ty);
                                self.update_var(list_name, unified.clone());
                                args[0].ty = unified;
                            }
                        }
                        return Ok(QwType::Void);
                    }

                    if resolved_name == "pop" {
                        return match &arg_types[0] {
                            QwType::List(inner) => Ok((**inner).clone()),
                            _ => Ok(QwType::Dyn),
                        };
                    }

                    if resolved_name == "join_task" {
                        return match &arg_types[0] {
                            QwType::Task(inner) => Ok((**inner).clone()),
                            _ => Ok(QwType::Dyn),
                        };
                    }

                    if resolved_name == "map" {
                        if let QwType::Fn(_, ret_ty) = &arg_types[1] {
                            return Ok(QwType::List(ret_ty.clone()));
                        }
                        return Ok(arg_types[0].clone());
                    }

                    if resolved_name == "filter" {
                        return Ok(arg_types[0].clone());
                    }

                    if resolved_name == "json_parse" {
                        self.uses_dyn = true;
                        return Ok(QwType::Dyn);
                    }

                    if !sig.is_builtin {
                        if let Some(entry) = self.functions.get_mut(&resolved_name) {
                            for (i, at) in arg_types.iter().enumerate() {
                                if *at != QwType::Unknown {
                                    entry.params[i] = QwType::unify(&entry.params[i], at);
                                }
                            }
                        }
                        self.functions.get(&resolved_name).unwrap().return_ty.clone()
                    } else {
                        sig.return_ty
                    }
                }
            }
            ExprKind::ModuleCall { .. } => unreachable!(),
        };

        // Reading a variable that is already dynamic (a dict value, a dict key from a
        // `for` loop) is not itself a fallback: the decision was made where the type
        // was set.
        if matches!(ty, QwType::Dyn)
            && !matches!(expr.kind, ExprKind::Ident(_))
            && !matches!(expr.kind, ExprKind::Index { .. } | ExprKind::Field { .. })
        {

            self.uses_dyn = true;
        }
        expr.ty = ty.clone();
        Ok(ty)
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define_var(&mut self, name: &str, ty: QwType) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    fn get_var(&self, name: &str) -> Option<QwType> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }

    fn update_var(&mut self, name: &str, ty: QwType) {
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_string(), ty);
                return;
            }
        }
    }

    /// Snapshot of everything resolved so far, for editor tooling (`qw lsp`).
    /// Safe to call even when `analyze` returned an error: it reports the
    /// symbols known up to the point where analysis stopped, which is what an
    /// editor wants while the file is still being typed.
    pub fn symbol_table(&self) -> SymbolTable {
        let mut vars: HashMap<String, String> = HashMap::new();
        for scope in &self.scopes {
            for (name, ty) in scope {
                vars.insert(name.clone(), ty.to_string());
            }
        }
        for (name, ty) in &self.var_unified {
            vars.entry(name.clone()).or_insert_with(|| ty.to_string());
        }

        let mut fns: HashMap<String, String> = HashMap::new();
        for (name, sig) in &self.functions {
            let params: Vec<String> = sig.params.iter().map(|p| p.to_string()).collect();
            let ret = if sig.return_ty == QwType::Void || sig.return_ty == QwType::Unknown {
                String::new()
            } else {
                format!(" -> {}", sig.return_ty)
            };
            let arity = if sig.min_args == sig.max_args {
                format!("{} arg", sig.min_args)
            } else {
                format!("{}..{} args", sig.min_args, sig.max_args)
            };
            fns.insert(
                name.clone(),
                format!("fn {}({}){}   ({})", name, params.join(", "), ret, arity),
            );
        }

        let mut structs: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for (s, fields) in &self.structs {
            structs.insert(
                s.clone(),
                fields.iter().map(|(k, v)| (k.clone(), v.to_string())).collect(),
            );
        }

        let mut enums: HashMap<String, Vec<(String, Vec<String>)>> = HashMap::new();
        for (e, variants) in &self.enums {
            enums.insert(
                e.clone(),
                variants
                    .iter()
                    .map(|(k, v)| (k.clone(), v.iter().map(|t| t.to_string()).collect()))
                    .collect(),
            );
        }

        SymbolTable {
            vars,
            fns,
            structs,
            enums,
        }
    }

    fn error(&self, message: impl Into<String>, span: Span) -> QwError {
        QwError::new(
            ErrorCategory::Semantic,
            message,
            &self.file,
            span.line,
            span.column,
        )
    }
}

/// Namespaced internal names (`num__is_even`) read as dotted calls (`num.is_even`)
/// in diagnostics, matching how the import-clash warnings spell them.
fn display_fn_name(name: &str) -> String {
    name.replace("__", ".")
}
