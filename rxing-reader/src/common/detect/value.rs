#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Value {
    Invalid,
    White,
    Black,
}
impl Value {
    pub(crate) fn is_black(&self) -> bool {
        self == &Value::Black
    }
    pub(crate) fn is_valid(&self) -> bool {
        self != &Value::Invalid
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        match value {
            true => Value::Black,
            false => Value::White,
        }
    }
}

impl From<Value> for bool {
    fn from(value: Value) -> Self {
        match value {
            Value::Invalid => false,
            Value::White => false,
            Value::Black => true,
        }
    }
}
