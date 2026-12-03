use crate::objects::{Heap, ObjId};

#[derive(Debug, Clone, Copy)]
pub enum Value {
    Nil,
    Boolean(bool),
    Number(f64),
    Obj(ObjId),
}

impl Value {
    pub fn is_falsey(&self) -> bool {
        matches!(self, Value::Boolean(false) | Value::Nil)
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<ObjId> {
        match self {
            Value::Obj(id) => Some(*id),
            _ => None,
        }
    }

    pub fn format(&self, heap: &Heap) -> String {
        match self {
            Value::Nil => "nil".to_string(),
            Value::Boolean(b) => b.to_string(),
            Value::Number(n) => format_number(*n),
            Value::Obj(id) => heap.format_object(*id),
        }
    }
}

fn format_number(n: f64) -> String {
    if n == 0.0 {
        if n.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        }
    } else {
        n.to_string()
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Nil, Self::Nil) => true,
            (Self::Boolean(l), Self::Boolean(r)) => l == r,
            (Self::Number(l), Self::Number(r)) => l == r,
            // Because strings are interned on the heap, ObjId equality
            // handles both string value equality and object identity equality.
            (Self::Obj(l), Self::Obj(r)) => l == r,
            _ => false,
        }
    }
}
