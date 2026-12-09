use crate::token::Span;
use crate::types::QwType;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub statements: Vec<Stmt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    IntDiv,
    Rem,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: QwType,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructField {
    pub name: String,
    pub ty: QwType,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumVariantDef {
    pub name: String,
    pub payload_tys: Vec<QwType>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InterpPart {
    Literal(String),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum MatchPattern {
    Enum {
        enum_name: String,
        variant: String,
        bindings: Vec<String>,
    },
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchCase {
    pub pattern: MatchPattern,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    VarDecl {
        name: String,
        declared_ty: Option<QwType>,
        inferred_ty: QwType,
        value: Expr,
        span: Span,
    },
    ConstDecl {
        name: String,
        ty: QwType,
        value: Expr,
        span: Span,
    },
    Assign {
        name: String,
        op: AssignOp,
        value: Expr,
        target_ty: QwType,
        span: Span,
    },
    IndexAssign {
        target: String,
        target_ty: QwType,
        op: AssignOp,
        index: Expr,
        value: Expr,
        span: Span,
    },
    FieldAssign {
        target: String,
        target_ty: QwType,
        op: AssignOp,
        field: String,
        value: Expr,
        span: Span,
    },
    Say {
        expr: Expr,
        span: Span,
    },
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_body: Option<Vec<Stmt>>,
        span: Span,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    Repeat {
        count: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    For {
        var_name: String,
        var_ty: QwType,
        iterable: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Match {
        expr: Expr,
        cases: Vec<MatchCase>,
        else_body: Option<Vec<Stmt>>,
        span: Span,
    },
    TryCatch {
        try_body: Vec<Stmt>,
        err_var: Option<String>,
        catch_body: Vec<Stmt>,
        enclosing_return_ty: QwType,
        in_loop: bool,
        span: Span,
    },
    Throw {
        expr: Expr,
        span: Span,
    },
    StructDecl {
        name: String,
        fields: Vec<StructField>,
        span: Span,
    },
    EnumDecl {
        name: String,
        variants: Vec<EnumVariantDef>,
        span: Span,
    },
    FnDecl {
        name: String,
        owner_struct: Option<String>,
        params: Vec<Param>,
        return_ty: QwType,
        body: Vec<Stmt>,
        span: Span,
        // private fn in a module: callable only from inside that module.
        private: bool,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    Import {
        module: String,
        span: Span,
    },
    ExprStmt {
        expr: Expr,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: QwType,
    pub span: Span,
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Self {
            kind,
            ty: QwType::Unknown,
            span,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Str(String),
    Interp(Vec<InterpPart>),
    Bool(bool),
    Null,
    Ident(String),
    List(Vec<Expr>),
    /// Literal dict: `(key, key type, value)`. The key keeps its type so that
    /// `5` and "5" are distinct keys.
    Dict(Vec<(String, QwType, Expr)>),
    StructInit {
        name: String,
        fields: Vec<(String, Expr)>,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
    },
    Field {
        target: Box<Expr>,
        field: String,
    },
    EnumVariant {
        enum_name: String,
        variant: String,
        args: Vec<Expr>,
    },
    Closure {
        params: Vec<Param>,
        return_ty: QwType,
        body: Vec<Stmt>,
    },
    Spawn(Box<Expr>),
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        right: Box<Expr>,
    },
    Call {
        callee: String,
        /// True when `callee` names a variable holding a function/closure rather
        /// than a declared function, so codegen emits `qw_v_x(..)` not `qw_fn_x(..)`.
        callee_is_var: bool,
        args: Vec<Expr>,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
    ModuleCall {
        module: String,
        func: String,
        args: Vec<Expr>,
    },
}
