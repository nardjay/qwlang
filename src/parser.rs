use crate::ast::{
    AssignOp, BinaryOp, EnumVariantDef, Expr, ExprKind, InterpPart, MatchCase, MatchPattern, Param,
    Program, Stmt, StructField, UnaryOp,
};
use crate::error::{ErrorCategory, QwError};
use crate::lexer::Lexer;
use crate::token::{Span, Token, TokenKind};
use crate::types::QwType;

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    file: String,
}

impl Parser {
    pub fn new(tokens: Vec<Token>, file: impl Into<String>) -> Self {
        Self {
            tokens,
            pos: 0,
            file: file.into(),
        }
    }

    pub fn parse(&mut self) -> Result<Program, QwError> {
        let mut statements = Vec::new();
        self.skip_newlines();

        while !self.is_at_end() {
            statements.push(self.parse_statement()?);
            self.skip_newlines();
        }

        Ok(Program { statements })
    }

    fn parse_statement(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        match self.peek_kind() {
            TokenKind::Var => self.parse_var_decl(),
            TokenKind::Const => self.parse_const_decl(),
            TokenKind::Say => self.parse_say(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::Repeat => self.parse_repeat(),
            TokenKind::For => self.parse_for(),
            TokenKind::Break => {
                self.advance();
                self.expect_end_of_statement()?;
                Ok(Stmt::Break { span })
            }
            TokenKind::Continue => {
                self.advance();
                self.expect_end_of_statement()?;
                Ok(Stmt::Continue { span })
            }
            TokenKind::Match => self.parse_match(),
            TokenKind::Try => self.parse_try_catch(),
            TokenKind::Throw => self.parse_throw(),
            TokenKind::Struct => self.parse_struct_decl(),
            TokenKind::Enum => self.parse_enum_decl(),
            TokenKind::Fn => self.parse_fn_decl(),
            TokenKind::Ident(w) if w.as_str() == "private" && matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind), Some(TokenKind::Fn)) => {
                self.advance(); // consume 'private'
                let mut stmt = self.parse_fn_decl()?;
                if let Stmt::FnDecl { private, .. } = &mut stmt {
                    *private = true;
                }
                Ok(stmt)
            }
            TokenKind::Return => self.parse_return(),
            TokenKind::Import => self.parse_import(),
            _ => self.parse_assign_or_expr(span),
        }
    }

    fn parse_enum_decl(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance(); // 'enum'
        let name = self.expect_ident("Expected enum name after 'enum'")?;
        self.expect_end_of_statement()?;
        self.skip_newlines();

        let mut variants = Vec::new();
        while !self.is_at_end() && !matches!(self.peek_kind(), TokenKind::End) {
            let vname = self.expect_ident("Expected enum variant name")?;
            let mut payload_tys = Vec::new();
            if matches!(self.peek_kind(), TokenKind::LParen) {
                self.advance();
                if !matches!(self.peek_kind(), TokenKind::RParen) {
                    loop {
                        payload_tys.push(self.parse_type_name()?);
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RParen, "Expected ')' after enum variant payload types")?;
            }
            variants.push(EnumVariantDef {
                name: vname,
                payload_tys,
            });
            self.skip_newlines();
        }

        self.expect(&TokenKind::End, "Expected 'end' to close 'enum'")?;
        self.expect_end_of_statement()?;
        Ok(Stmt::EnumDecl {
            name,
            variants,
            span,
        })
    }

    fn parse_match(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance(); // 'match'
        let expr = self.parse_expr()?;
        self.expect_end_of_statement()?;
        self.skip_newlines();

        let mut cases = Vec::new();
        let mut else_body = None;

        while matches!(self.peek_kind(), TokenKind::Case) {
            self.advance(); // 'case'
            let pat_expr = self.parse_expr()?;
            let pattern = match pat_expr.kind {
                ExprKind::ModuleCall {
                    module,
                    func,
                    args,
                } => {
                    let mut bindings = Vec::with_capacity(args.len());
                    for a in args {
                        if let ExprKind::Ident(b) = a.kind {
                            bindings.push(b);
                        } else {
                            return Err(self.error(
                                "Pattern bindings in 'case' must be identifier names",
                                a.span,
                            ));
                        }
                    }
                    MatchPattern::Enum {
                        enum_name: module,
                        variant: func,
                        bindings,
                    }
                }
                _ => MatchPattern::Expr(pat_expr),
            };
            self.expect_end_of_statement()?;
            let body = self.parse_block_until(&[TokenKind::Case, TokenKind::Else, TokenKind::End])?;
            cases.push(MatchCase { pattern, body });
        }

        if matches!(self.peek_kind(), TokenKind::Else) {
            self.advance();
            self.expect_end_of_statement()?;
            else_body = Some(self.parse_block_until(&[TokenKind::End])?);
        }

        self.expect(&TokenKind::End, "Expected 'end' to close 'match'")?;
        self.expect_end_of_statement()?;
        Ok(Stmt::Match {
            expr,
            cases,
            else_body,
            span,
        })
    }

    fn parse_struct_decl(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let name = self.expect_ident("Expected struct name after 'struct'")?;
        self.expect_end_of_statement()?;
        self.skip_newlines();

        let mut fields = Vec::new();
        while !self.is_at_end() && !matches!(self.peek_kind(), TokenKind::End) {
            let fname = self.expect_ident("Expected field name inside struct")?;
            let fty = if matches!(self.peek_kind(), TokenKind::Colon) {
                self.advance();
                self.parse_type_name()?
            } else {
                QwType::Dyn
            };
            fields.push(StructField {
                name: fname,
                ty: fty,
            });
            self.skip_newlines();
        }

        self.expect(&TokenKind::End, "Expected 'end' to close 'struct' declaration")?;
        self.expect_end_of_statement()?;

        Ok(Stmt::StructDecl { name, fields, span })
    }

    fn parse_try_catch(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        self.expect_end_of_statement()?;
        let try_body = self.parse_block_until(&[TokenKind::Catch])?;
        self.expect(&TokenKind::Catch, "Expected 'catch' after 'try' block")?;

        let err_var = if let TokenKind::Ident(name) = self.peek_kind().clone() {
            self.advance();
            Some(name)
        } else {
            None
        };
        self.expect_end_of_statement()?;

        let catch_body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(&TokenKind::End, "Expected 'end' to close 'try/catch' block")?;
        self.expect_end_of_statement()?;

        Ok(Stmt::TryCatch {
            try_body,
            err_var,
            catch_body,
            enclosing_return_ty: QwType::Void,
            in_loop: false,
            span,
        })
    }

    fn parse_throw(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let expr = self.parse_expr()?;
        self.expect_end_of_statement()?;
        Ok(Stmt::Throw { expr, span })
    }

    /// `shapes.Pt` (a type from an imported module) becomes `shapes__Pt`,
    /// the name the module's struct was given when it was imported.
    fn join_qualified_name(&mut self, first: String) -> String {
        let mut name = first;
        while matches!(self.peek_kind(), TokenKind::Dot) {
            let part = match self.tokens.get(self.pos + 1).map(|t| t.kind.clone()) {
                Some(TokenKind::Ident(part)) => part,
                _ => break,
            };
            self.advance();
            self.advance();
            name = format!("{}__{}", name, part);
        }
        name
    }

    fn parse_type_name(&mut self) -> Result<QwType, QwError> {
        let span = self.current_span();
        match self.peek_kind().clone() {
            TokenKind::Ident(first) => {
                self.advance();
                let name = self.join_qualified_name(first);
                match name.as_str() {
                    "int" => Ok(QwType::Int),
                    "float" | "decimal" => Ok(QwType::Float),
                    "str" | "string" => Ok(QwType::Str),
                    "bool" => Ok(QwType::Bool),
                    "dict" => {
                        // Optional `dict[K, V]`. Dicts are string/int-keyed `QwValue`
                        // maps; K is parsed for readability and V is checked on writes.
                        if matches!(self.peek_kind(), TokenKind::LBracket) {
                            self.advance();
                            self.parse_type_name()?;
                            self.expect(&TokenKind::Comma, "Expected ',' between dict key and value types")?;
                            let value_ty = self.parse_type_name()?;
                            self.expect(&TokenKind::RBracket, "Expected ']' after dict value type")?;
                            return Ok(QwType::Dict(Some(Box::new(value_ty))));
                        }
                        Ok(QwType::Dict(None))
                    }
                    "dyn" => Ok(QwType::Dyn),
                    "void" => Ok(QwType::Void),
                    "list" => {
                        if matches!(self.peek_kind(), TokenKind::LBracket) {
                            self.advance();
                            let inner = self.parse_type_name()?;
                            self.expect(&TokenKind::RBracket, "Expected \']\' after list element type")?;
                            Ok(QwType::List(Box::new(inner)))
                        } else {
                            Ok(QwType::List(Box::new(QwType::Dyn)))
                        }
                    }
                    "fn" => {
                        // A function type is spelled `fn(T1, T2) -> R`.
                        // The `fn` token was already consumed above, so we must
                        // expect `(` directly here.
                        if matches!(self.peek_kind(), TokenKind::LParen) {
                            let mut param_types = Vec::new();
                            self.advance();
                            if !matches!(self.peek_kind(), TokenKind::RParen) {
                                loop {
                                    param_types.push(self.parse_type_name()?);
                                    if matches!(self.peek_kind(), TokenKind::Comma) {
                                        self.advance();
                                    } else {
                                        break;
                                    }
                                }
                            }
                            self.expect(&TokenKind::RParen, "Expected ')' after function parameters")?;
                            self.expect(&TokenKind::Arrow, "Expected '->' after function parameters")?;
                            let return_ty = self.parse_type_name()?;
                            Ok(QwType::Fn(param_types, Box::new(return_ty)))
                        } else {
                            Ok(QwType::Struct(name))
                        }
                    }
                    other => {
                        // `Dict`, `List`, `String` look like built-in types but are spelled
                        // lowercase; without this the user gets a confusing struct-name
                        // mismatch later (e.g. "expected 'Dict', got 'dict'").
                        if let Some(lower) = builtin_type_misspelling(other) {
                            return Err(self.error(
                                format!(
                                    "Unknown type '{}'. Did you mean '{}'? Type names are lowercase.",
                                    other, lower
                                ),
                                span,
                            ));
                        }
                        Ok(QwType::Struct(other.to_string()))
                    }
                }
            }
            TokenKind::Fn => {
                // A function type is spelled `fn(T1, T2) -> R`.
                self.advance(); // consume 'fn'
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    let mut param_types = Vec::new();
                    self.advance(); // consume '('
                    if !matches!(self.peek_kind(), TokenKind::RParen) {
                        loop {
                            param_types.push(self.parse_type_name()?);
                            if matches!(self.peek_kind(), TokenKind::Comma) {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(&TokenKind::RParen, "Expected ')' after function parameters")?;
                    self.expect(&TokenKind::Arrow, "Expected '->' after function parameters")?;
                    let return_ty = self.parse_type_name()?;
                    Ok(QwType::Fn(param_types, Box::new(return_ty)))
                } else {
                    Ok(QwType::Struct("fn".to_string()))
                }
            }
            _ => Err(self.error("Expected type name", span)),
        }
    }

    fn parse_const_decl(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let name = self.expect_ident("Expected constant name after 'const'")?;
        // `const MAX: int = 100` is allowed; the annotation is kept in `ty` and
        // checked by the semantic pass (`const` without one keeps Unknown and
        // is filled in with the inferred type).
        let ty = if matches!(self.peek_kind(), TokenKind::Colon) {
            self.advance();
            self.parse_type_name()?
        } else {
            QwType::Unknown
        };
        self.expect(&TokenKind::Equal, "Expected '=' after constant name")?;
        let value = self.parse_expr()?;
        self.expect_end_of_statement()?;
        Ok(Stmt::ConstDecl { name, ty, value, span })
    }

    fn parse_var_decl(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let name = self.expect_ident("Expected variable name after 'var'")?;
        let declared_ty = if matches!(self.peek_kind(), TokenKind::Colon) {
            self.advance();
            Some(self.parse_type_name()?)
        } else {
            None
        };
        self.expect(&TokenKind::Equal, "Expected '=' after variable name")?;
        let value = self.parse_expr()?;
        self.expect_end_of_statement()?;
        Ok(Stmt::VarDecl {
            name,
            declared_ty,
            inferred_ty: QwType::Unknown,
            value,
            span,
        })
    }

    fn parse_say(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let expr = self.parse_expr()?;
        self.expect_end_of_statement()?;
        Ok(Stmt::Say { expr, span })
    }

    fn parse_if(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let cond = self.parse_expr()?;
        self.expect_end_of_statement()?;

        let mut branches = Vec::new();
        let first_body = self.parse_block_until(&[TokenKind::Else, TokenKind::End])?;
        branches.push((cond, first_body));

        let mut else_body = None;

        while matches!(self.peek_kind(), TokenKind::Else) {
            self.advance();
            if matches!(self.peek_kind(), TokenKind::If) {
                self.advance();
                let elif_cond = self.parse_expr()?;
                self.expect_end_of_statement()?;
                let elif_body = self.parse_block_until(&[TokenKind::Else, TokenKind::End])?;
                branches.push((elif_cond, elif_body));
            } else {
                self.expect_end_of_statement()?;
                let body = self.parse_block_until(&[TokenKind::End])?;
                else_body = Some(body);
                break;
            }
        }

        self.expect(&TokenKind::End, "Expected 'end' to close 'if' block")?;
        self.expect_end_of_statement()?;

        Ok(Stmt::If {
            branches,
            else_body,
            span,
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let condition = self.parse_expr()?;
        self.expect_end_of_statement()?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(&TokenKind::End, "Expected 'end' to close 'while' loop")?;
        self.expect_end_of_statement()?;
        Ok(Stmt::While {
            condition,
            body,
            span,
        })
    }

    fn parse_repeat(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let count = self.parse_expr()?;
        self.expect_end_of_statement()?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(&TokenKind::End, "Expected 'end' to close 'repeat' loop")?;
        self.expect_end_of_statement()?;
        Ok(Stmt::Repeat { count, body, span })
    }

    fn parse_for(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let var_name = self.expect_ident("Expected loop variable name after 'for'")?;
        self.expect(&TokenKind::In, "Expected 'in' after loop variable")?;
        let iterable = self.parse_expr()?;
        self.expect_end_of_statement()?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(&TokenKind::End, "Expected 'end' to close 'for' loop")?;
        self.expect_end_of_statement()?;
        Ok(Stmt::For {
            var_name,
            var_ty: QwType::Unknown,
            iterable,
            body,
            span,
        })
    }

    fn parse_fn_decl(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let first = self.expect_ident("Expected function name after 'fn'")?;

        let (owner_struct, name) = if matches!(self.peek_kind(), TokenKind::Dot) {
            self.advance();
            let method_name = self.expect_ident("Expected method name after '.'")?;
            (Some(first.clone()), format!("{}__{}", first, method_name))
        } else {
            (None, first)
        };

        let mut params = Vec::new();
        if matches!(self.peek_kind(), TokenKind::LParen) {
            self.advance();
            if !matches!(self.peek_kind(), TokenKind::RParen) {
                loop {
                    let pname = self.expect_ident("Expected parameter name")?;
                    let pty = if matches!(self.peek_kind(), TokenKind::Colon) {
                        self.advance();
                        self.parse_type_name()?
                    } else if pname == "self" {
                        if let Some(ref s) = owner_struct {
                            QwType::Struct(s.clone())
                        } else {
                            QwType::Unknown
                        }
                    } else {
                        QwType::Unknown
                    };
                    params.push(Param {
                        name: pname,
                        ty: pty,
                    });
                    if matches!(self.peek_kind(), TokenKind::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
            self.expect(&TokenKind::RParen, "Expected ')' after parameter list")?;
        }

        let return_ty = if matches!(self.peek_kind(), TokenKind::Arrow) {
            self.advance();
            self.parse_type_name()?
        } else {
            QwType::Unknown
        };

        self.expect_end_of_statement()?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(&TokenKind::End, "Expected 'end' to close 'fn' block")?;
        self.expect_end_of_statement()?;

        Ok(Stmt::FnDecl {
            name,
            owner_struct,
            params,
            return_ty,
            body,
            span,
            private: false,
        })
    }

    fn parse_return(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let value = if matches!(self.peek_kind(), TokenKind::Newline | TokenKind::Eof | TokenKind::End) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect_end_of_statement()?;
        Ok(Stmt::Return { value, span })
    }

    fn parse_import(&mut self) -> Result<Stmt, QwError> {
        let span = self.current_span();
        self.advance();
        let module = match self.peek_kind().clone() {
            TokenKind::Ident(name) => {
                self.advance();
                let mut full = name;
                while matches!(self.peek_kind(), TokenKind::Dot) {
                    self.advance();
                    match self.peek_kind().clone() {
                        TokenKind::Ident(part) => {
                            self.advance();
                            full.push('.');
                            full.push_str(&part);
                        }
                        _ => return Err(self.error("Expected name after '.' in import", span)),
                    }
                }
                full
            }
            TokenKind::Str(path) => {
                self.advance();
                path
            }
            _ => return Err(self.error("Expected module name or path after 'import'", span)),
        };
        self.expect_end_of_statement()?;
        Ok(Stmt::Import { module, span })
    }

    fn parse_assign_or_expr(&mut self, span: Span) -> Result<Stmt, QwError> {
        let expr = self.parse_expr()?;

        let assign_op = match self.peek_kind() {
            TokenKind::Equal => Some(AssignOp::Assign),
            TokenKind::PlusEqual => Some(AssignOp::AddAssign),
            TokenKind::MinusEqual => Some(AssignOp::SubAssign),
            TokenKind::StarEqual => Some(AssignOp::MulAssign),
            TokenKind::SlashEqual => Some(AssignOp::DivAssign),
            _ => None,
        };

        if let Some(op) = assign_op {
            self.advance();
            let value = self.parse_expr()?;
            self.expect_end_of_statement()?;

            return match expr.kind {
                ExprKind::Ident(name) => Ok(Stmt::Assign {
                    name,
                    op,
                    value,
                    target_ty: QwType::Unknown,
                    span,
                }),
                ExprKind::Index { target, index } => {
                    if let ExprKind::Ident(name) = target.kind {
                        Ok(Stmt::IndexAssign {
                            target: name,
                            target_ty: QwType::Unknown,
                            op,
                            index: *index,
                            value,
                            span,
                        })
                    } else {
                        Err(self.error("Invalid indexed assignment target", span))
                    }
                }
                ExprKind::Field { target, field } => {
                    if let ExprKind::Ident(name) = target.kind {
                        Ok(Stmt::FieldAssign {
                            target: name,
                            target_ty: QwType::Unknown,
                            op,
                            field,
                            value,
                            span,
                        })
                    } else {
                        Err(self.error("Invalid field assignment target", span))
                    }
                }
                _ => Err(self.error("Invalid assignment target", span)),
            };
        }

        self.expect_end_of_statement()?;
        Ok(Stmt::ExprStmt { expr, span })
    }

    fn parse_block_until(&mut self, stop_tokens: &[TokenKind]) -> Result<Vec<Stmt>, QwError> {
        let mut stmts = Vec::new();
        self.skip_newlines();

        while !self.is_at_end() && !stop_tokens.contains(self.peek_kind()) {
            stmts.push(self.parse_statement()?);
            self.skip_newlines();
        }

        Ok(stmts)
    }

    pub fn parse_expr(&mut self) -> Result<Expr, QwError> {
        let expr = self.parse_or()?;
        if matches!(self.peek_kind(), TokenKind::DotDot | TokenKind::DotDotEq) {
            let span = self.current_span();
            let inclusive = matches!(self.peek_kind(), TokenKind::DotDotEq);
            self.advance();
            let end = self.parse_or()?;
            return Ok(Expr::new(
                ExprKind::Range {
                    start: Box::new(expr),
                    end: Box::new(end),
                    inclusive,
                },
                span,
            ));
        }
        Ok(expr)
    }

    fn parse_or(&mut self) -> Result<Expr, QwError> {
        let mut expr = self.parse_and()?;
        while matches!(self.peek_kind(), TokenKind::Or) {
            let span = self.current_span();
            self.advance();
            let right = self.parse_and()?;
            expr = Expr::new(
                ExprKind::Binary {
                    left: Box::new(expr),
                    op: BinaryOp::Or,
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(expr)
    }

    fn parse_and(&mut self) -> Result<Expr, QwError> {
        let mut expr = self.parse_equality()?;
        while matches!(self.peek_kind(), TokenKind::And) {
            let span = self.current_span();
            self.advance();
            let right = self.parse_equality()?;
            expr = Expr::new(
                ExprKind::Binary {
                    left: Box::new(expr),
                    op: BinaryOp::And,
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(expr)
    }

    fn parse_equality(&mut self) -> Result<Expr, QwError> {
        let mut expr = self.parse_comparison()?;
        while let Some(op) = match self.peek_kind() {
            TokenKind::EqualEqual => Some(BinaryOp::Eq),
            TokenKind::BangEqual => Some(BinaryOp::Neq),
            _ => None,
        } {
            let span = self.current_span();
            self.advance();
            let right = self.parse_comparison()?;
            expr = Expr::new(
                ExprKind::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(expr)
    }

    fn parse_comparison(&mut self) -> Result<Expr, QwError> {
        let mut expr = self.parse_term()?;
        while let Some(op) = match self.peek_kind() {
            TokenKind::Less => Some(BinaryOp::Lt),
            TokenKind::LessEqual => Some(BinaryOp::Lte),
            TokenKind::Greater => Some(BinaryOp::Gt),
            TokenKind::GreaterEqual => Some(BinaryOp::Gte),
            _ => None,
        } {
            let span = self.current_span();
            self.advance();
            let right = self.parse_term()?;
            expr = Expr::new(
                ExprKind::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(expr)
    }

    fn parse_term(&mut self) -> Result<Expr, QwError> {
        let mut expr = self.parse_factor()?;
        while let Some(op) = match self.peek_kind() {
            TokenKind::Plus => Some(BinaryOp::Add),
            TokenKind::Minus => Some(BinaryOp::Sub),
            _ => None,
        } {
            let span = self.current_span();
            self.advance();
            let right = self.parse_factor()?;
            expr = Expr::new(
                ExprKind::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(expr)
    }

    fn parse_factor(&mut self) -> Result<Expr, QwError> {
        let mut expr = self.parse_unary()?;
        while let Some(op) = match self.peek_kind() {
            TokenKind::Star => Some(BinaryOp::Mul),
            TokenKind::Slash => Some(BinaryOp::Div),
            TokenKind::SlashSlash => Some(BinaryOp::IntDiv),
            TokenKind::Percent => Some(BinaryOp::Rem),
            _ => None,
        } {
            let span = self.current_span();
            self.advance();
            let right = self.parse_unary()?;
            expr = Expr::new(
                ExprKind::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, QwError> {
        let span = self.current_span();
        match self.peek_kind() {
            TokenKind::Minus => {
                self.advance();
                let right = self.parse_unary()?;
                Ok(Expr::new(
                    ExprKind::Unary {
                        op: UnaryOp::Neg,
                        right: Box::new(right),
                    },
                    span,
                ))
            }
            TokenKind::Not => {
                self.advance();
                let right = self.parse_unary()?;
                Ok(Expr::new(
                    ExprKind::Unary {
                        op: UnaryOp::Not,
                        right: Box::new(right),
                    },
                    span,
                ))
            }
            TokenKind::Spawn => {
                self.advance();
                let inner = self.parse_postfix()?;
                Ok(Expr::new(ExprKind::Spawn(Box::new(inner)), span))
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, QwError> {
        let mut expr = self.parse_primary()?;

        loop {
            let span = self.current_span();
            if matches!(self.peek_kind(), TokenKind::LParen) {
                self.advance();
                let mut args = Vec::new();
                if !matches!(self.peek_kind(), TokenKind::RParen) {
                    loop {
                        args.push(self.parse_expr()?);
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RParen, "Expected ')' after arguments")?;

                match expr.kind {
                    ExprKind::Ident(name) => {
                        expr = Expr::new(
                            ExprKind::Call {
                                callee: name,
                                callee_is_var: false,
                                args,
                            },
                            span,
                        );
                    }
                    ExprKind::Field { target, field } => {
                        if let ExprKind::Ident(module) = target.kind {
                            expr = Expr::new(
                                ExprKind::ModuleCall {
                                    module,
                                    func: field,
                                    args,
                                },
                                span,
                            );
                        } else {
                            expr = Expr::new(
                                ExprKind::MethodCall {
                                    receiver: target,
                                    method: field,
                                    args,
                                },
                                span,
                            );
                        }
                    }
                    _ => return Err(self.error("Can only call named functions or methods", span)),
                }
            } else if matches!(self.peek_kind(), TokenKind::LBracket) {
                self.advance();
                let index = self.parse_expr()?;
                self.expect(&TokenKind::RBracket, "Expected ']' after index")?;
                expr = Expr::new(
                    ExprKind::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                    },
                    span,
                );
            } else if matches!(self.peek_kind(), TokenKind::Dot) {
                self.advance();
                let field = self.expect_ident("Expected field name after '.'")?;
                expr = Expr::new(
                    ExprKind::Field {
                        target: Box::new(expr),
                        field,
                    },
                    span,
                );
            } else {
                break;
            }
        }

        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, QwError> {
        let span = self.current_span();
        let kind = self.peek_kind().clone();
        match kind {
            TokenKind::Int(v) => {
                self.advance();
                Ok(Expr::new(ExprKind::Int(v), span))
            }
            TokenKind::Float(v) => {
                self.advance();
                Ok(Expr::new(ExprKind::Float(v), span))
            }
            TokenKind::Str(s) => {
                self.advance();
                if let Some(parts) = self.try_parse_interp(&s, span) {
                    Ok(Expr::new(ExprKind::Interp(parts), span))
                } else {
                    Ok(Expr::new(ExprKind::Str(s), span))
                }
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::new(ExprKind::Bool(true), span))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::new(ExprKind::Bool(false), span))
            }
            TokenKind::Null => {
                self.advance();
                Ok(Expr::new(ExprKind::Null, span))
            }
            TokenKind::Fn => {
                self.advance();
                self.expect(&TokenKind::LParen, "Expected '(' in closure expression")?;
                let mut params = Vec::new();
                if !matches!(self.peek_kind(), TokenKind::RParen) {
                    loop {
                        let pname = self.expect_ident("Expected closure parameter name")?;
                        let pty = if matches!(self.peek_kind(), TokenKind::Colon) {
                            self.advance();
                            self.parse_type_name()?
                        } else {
                            QwType::Unknown
                        };
                        params.push(Param {
                            name: pname,
                            ty: pty,
                        });
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RParen, "Expected ')' after closure parameters")?;
                let return_ty = if matches!(self.peek_kind(), TokenKind::Arrow) {
                    self.advance();
                    self.parse_type_name()?
                } else {
                    QwType::Unknown
                };
                self.skip_newlines();
                let body = self.parse_block_until(&[TokenKind::End])?;
                self.expect(&TokenKind::End, "Expected 'end' to close closure")?;
                Ok(Expr::new(
                    ExprKind::Closure {
                        params,
                        return_ty,
                        body,
                    },
                    span,
                ))
            }
            TokenKind::Ident(first) => {
                self.advance();
                // `shapes.Pt { ... }`: a struct literal from an imported module.
                let qualified = matches!(self.peek_kind(), TokenKind::Dot)
                    && matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind), Some(TokenKind::Ident(_)))
                    && matches!(self.tokens.get(self.pos + 2).map(|t| &t.kind), Some(TokenKind::LBrace));
                let name = if qualified {
                    self.join_qualified_name(first)
                } else {
                    first
                };
                if matches!(self.peek_kind(), TokenKind::LBrace) {
                    self.advance();
                    self.skip_newlines();
                    let mut fields = Vec::new();
                    if !matches!(self.peek_kind(), TokenKind::RBrace) {
                        loop {
                            self.skip_newlines();
                            let fname = self.expect_ident("Expected struct field name")?;
                            self.expect(&TokenKind::Colon, "Expected ':' after struct field name")?;
                            let fval = self.parse_expr()?;
                            fields.push((fname, fval));
                            self.skip_newlines();
                            if matches!(self.peek_kind(), TokenKind::Comma) {
                                self.advance();
                                self.skip_newlines();
                                if matches!(self.peek_kind(), TokenKind::RBrace) {
                                    break;
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(&TokenKind::RBrace, "Expected '}' to close struct literal")?;
                    Ok(Expr::new(ExprKind::StructInit { name, fields }, span))
                } else {
                    Ok(Expr::new(ExprKind::Ident(name), span))
                }
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(&TokenKind::RParen, "Expected ')' after expression")?;
                Ok(expr)
            }
            TokenKind::LBracket => {
                self.advance();
                let mut items = Vec::new();
                if !matches!(self.peek_kind(), TokenKind::RBracket) {
                    loop {
                        items.push(self.parse_expr()?);
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.advance();
                            if matches!(self.peek_kind(), TokenKind::RBracket) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RBracket, "Expected ']' to close list")?;
                Ok(Expr::new(ExprKind::List(items), span))
            }
            TokenKind::LBrace => {
                self.advance();
                self.skip_newlines();
                let mut entries = Vec::new();
                if !matches!(self.peek_kind(), TokenKind::RBrace) {
                    loop {
                        self.skip_newlines();
                        let (key, key_ty) = match self.peek_kind().clone() {
                            TokenKind::Ident(k) => {
                                self.advance();
                                (k, QwType::Str)
                            }
                            TokenKind::Str(k) => {
                                self.advance();
                                (k, QwType::Str)
                            }
                            TokenKind::Int(n) => {
                                self.advance();
                                (n.to_string(), QwType::Int)
                            }
                            _ => {
                                return Err(self.error(
                                    "Expected dictionary key (identifier, string, or integer)",
                                    self.current_span(),
                                ))
                            }
                        };
                        self.expect(&TokenKind::Colon, "Expected ':' after dictionary key")?;
                        let val = self.parse_expr()?;
                        entries.push((key, key_ty, val));
                        self.skip_newlines();
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.advance();
                            self.skip_newlines();
                            if matches!(self.peek_kind(), TokenKind::RBrace) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RBrace, "Expected '}' to close dictionary")?;
                Ok(Expr::new(ExprKind::Dict(entries), span))
            }
            _ => Err(self.error(
                format!("Unexpected token {:?} in expression", kind),
                span,
            )),
        }
    }

    fn try_parse_interp(&self, s: &str, span: Span) -> Option<Vec<InterpPart>> {
        if !s.contains('{') {
            return None;
        }
        let mut parts = Vec::new();
        let mut literal_buf = String::new();
        let chars: Vec<char> = s.chars().collect();
        let mut i = 0;
        let mut found_expr = false;

        while i < chars.len() {
            if chars[i] == '{' {
                if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == '}') {
                    let end = i + 1 + rel_end;
                    let inner: String = chars[i + 1..end].iter().collect();
                    if let Ok(tokens) = Lexer::new(&inner, &self.file).tokenize() {
                        let mut sub_parser = Parser::new(tokens, &self.file);
                        if let Ok(mut expr) = sub_parser.parse_expr() {
                            if sub_parser.is_at_end() {
                                expr.span = span;
                                if !literal_buf.is_empty() {
                                    parts.push(InterpPart::Literal(std::mem::take(&mut literal_buf)));
                                }
                                parts.push(InterpPart::Expr(expr));
                                found_expr = true;
                                i = end + 1;
                                continue;
                            }
                        }
                    }
                }
                literal_buf.push('{');
                i += 1;
            } else {
                literal_buf.push(chars[i]);
                i += 1;
            }
        }

        if !found_expr {
            None
        } else {
            if !literal_buf.is_empty() {
                parts.push(InterpPart::Literal(literal_buf));
            }
            Some(parts)
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Newline) {
            self.advance();
        }
    }

    fn expect_end_of_statement(&mut self) -> Result<(), QwError> {
        match self.peek_kind() {
            TokenKind::Newline => {
                self.skip_newlines();
                Ok(())
            }
            TokenKind::Eof
            | TokenKind::End
            | TokenKind::Else
            | TokenKind::Catch
            | TokenKind::Case => Ok(()),
            other => Err(self.error(
                format!("Expected end of statement (newline), found {:?}", other),
                self.current_span(),
            )),
        }
    }

    fn expect(&mut self, expected: &TokenKind, msg: &str) -> Result<(), QwError> {
        if self.peek_kind() == expected {
            self.advance();
            Ok(())
        } else {
            Err(self.error(msg, self.current_span()))
        }
    }

    fn expect_ident(&mut self, msg: &str) -> Result<String, QwError> {
        let span = self.current_span();
        match self.peek_kind().clone() {
            TokenKind::Ident(name) => {
                self.advance();
                Ok(name)
            }
            other => match keyword_name(&other) {
                Some(name) => {
                    self.advance();
                    Ok(name)
                }
                None => Err(self.error(msg, span)),
            },
        }
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn current_span(&self) -> Span {
        self.tokens[self.pos].span
    }

    fn is_at_end(&self) -> bool {
        matches!(self.peek_kind(), TokenKind::Eof)
    }

    fn advance(&mut self) -> &Token {
        if !self.is_at_end() {
            self.pos += 1;
        }
        &self.tokens[self.pos - 1]
    }

    fn error(&self, message: impl Into<String>, span: Span) -> QwError {
        QwError::new(
            ErrorCategory::Parse,
            message,
            &self.file,
            span.line,
            span.column,
        )
    }
}

/// Returns the lowercase built-in type name when `name` looks like a capitalised
/// built-in (`Dict`, `List`, `String`, ...). Those otherwise silently become struct
/// names and surface later as a confusing type mismatch.
fn builtin_type_misspelling(name: &str) -> Option<&'static str> {
    match name {
        "Dict" | "DICT" => Some("dict"),
        "List" | "LIST" | "Array" => Some("list"),
        "String" | "STR" => Some("str"),
        "Int" | "Integer" => Some("int"),
        "Float" | "Decimal" => Some("float"),
        "Bool" | "Boolean" => Some("bool"),
        _ => None,
    }
}

/// Maps a keyword token back to its source spelling so it can be used as an
/// identifier (e.g. `enum Kind { match }` or `struct S { type: int }`).
/// Block terminators (`end`, `else`, `case`, `catch`) are excluded: accepting
/// them as names would make block parsing ambiguous.
fn keyword_name(kind: &TokenKind) -> Option<String> {
    let name = match kind {
        TokenKind::Say => "say",
        TokenKind::Var => "var",
        TokenKind::Const => "const",
        TokenKind::If => "if",
        TokenKind::While => "while",
        TokenKind::Repeat => "repeat",
        TokenKind::For => "for",
        TokenKind::In => "in",
        TokenKind::Break => "break",
        TokenKind::Continue => "continue",
        TokenKind::Fn => "fn",
        TokenKind::Return => "return",
        TokenKind::Import => "import",
        TokenKind::Struct => "struct",
        TokenKind::Enum => "enum",
        TokenKind::Match => "match",
        TokenKind::Spawn => "spawn",
        TokenKind::Try => "try",
        TokenKind::Throw => "throw",
        TokenKind::True => "true",
        TokenKind::False => "false",
        TokenKind::Null => "null",
        TokenKind::And => "and",
        TokenKind::Or => "or",
        TokenKind::Not => "not",
        _ => return None,
    };
    Some(name.to_string())
}
