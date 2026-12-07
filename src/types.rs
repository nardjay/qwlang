use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QwType {
    Int,
    Float,
    Bool,
    Str,
    List(Box<QwType>),
    Dict(Option<Box<QwType>>),
    Struct(String),
    Enum(String),
    Task(Box<QwType>),
    Fn(Vec<QwType>, Box<QwType>),
    Null,
    Range,
    Void,
    Dyn,
    Unknown,
}

impl QwType {
    pub fn rust_type(&self) -> String {
        match self {
            QwType::Int => "i64".to_string(),
            QwType::Float => "f64".to_string(),
            QwType::Bool => "bool".to_string(),
            QwType::Str => "String".to_string(),
            QwType::List(inner) => format!("Vec<{}>", inner.rust_type()),
            QwType::Dict(_) => "std::collections::HashMap<String, QwValue>".to_string(),
            QwType::Struct(name) => format!("qw_s_{}", name),
            QwType::Enum(name) => format!("qw_e_{}", name),
            QwType::Task(inner) => format!("std::thread::JoinHandle<{}>", inner.rust_type()),
            QwType::Fn(params, ret) => {
                let ps: Vec<String> = params.iter().map(|p| p.rust_type()).collect();
                if **ret == QwType::Void || **ret == QwType::Unknown {
                    format!("impl Fn({})", ps.join(", "))
                } else {
                    format!("impl Fn({}) -> {}", ps.join(", "), ret.rust_type())
                }
            }
            QwType::Null | QwType::Dyn | QwType::Unknown => "QwValue".to_string(),
            QwType::Range => "std::ops::Range<i64>".to_string(),
            QwType::Void => "()".to_string(),
        }
    }

    pub fn unify(a: &QwType, b: &QwType) -> QwType {
        if a == b {
            return a.clone();
        }
        match (a, b) {
            (QwType::Unknown, other) | (other, QwType::Unknown) => other.clone(),
            (QwType::Int, QwType::Float) | (QwType::Float, QwType::Int) => QwType::Float,
            (QwType::List(inner_a), QwType::List(inner_b)) => {
                QwType::List(Box::new(QwType::unify(inner_a, inner_b)))
            }
            _ => QwType::Dyn,
        }
    }
}

impl fmt::Display for QwType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QwType::Int => write!(f, "int"),
            QwType::Float => write!(f, "float"),
            QwType::Bool => write!(f, "bool"),
            QwType::Str => write!(f, "str"),
            QwType::List(inner) => write!(f, "list[{}]", inner),
            QwType::Dict(None) => write!(f, "dict"),
            QwType::Dict(Some(v)) => write!(f, "dict[str, {}]", v),
            QwType::Struct(name) | QwType::Enum(name) => write!(f, "{}", name),
            QwType::Task(inner) => write!(f, "task[{}]", inner),
            QwType::Fn(_, _) => write!(f, "fn"),
            QwType::Null => write!(f, "null"),
            QwType::Range => write!(f, "range"),
            QwType::Void => write!(f, "void"),
            QwType::Dyn => write!(f, "dyn"),
            QwType::Unknown => write!(f, "unknown"),
        }
    }
}
