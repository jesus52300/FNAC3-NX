//! Numbers and expression values as the Fusion event engine handles them.
//!
//! A value stays an integer until a floating-point number joins the
//! calculation: `7 / 2` is 3, `7 / 2.0` is 3.5.

use alloc::string::String;

/// Fusion 2.5 comparison codes.
pub const CMP_EQUAL: i16 = 0;
pub const CMP_DIFFERENT: i16 = 1;
pub const CMP_LOWER_OR_EQUAL: i16 = 2;
pub const CMP_LOWER: i16 = 3;
pub const CMP_GREATER_OR_EQUAL: i16 = 4;
pub const CMP_GREATER: i16 = 5;

/// Alterable values, counters and global values.
#[derive(Debug, Clone, Copy)]
pub enum Number {
    Int(i32),
    Float(f64),
}

/// Result of an expression.
#[derive(Debug, Clone)]
pub enum Value {
    Number(Number),
    Text(String),
}

impl Default for Number {
    fn default() -> Self {
        Number::Int(0)
    }
}

impl Number {
    /// Truncated to an integer, like a C cast.
    pub fn int(self) -> i32 {
        match self {
            Number::Int(v) => v,
            Number::Float(v) => v as i32,
        }
    }

    pub fn float(self) -> f64 {
        match self {
            Number::Int(v) => f64::from(v),
            Number::Float(v) => v,
        }
    }

    fn apply(self, other: Number, int: fn(i32, i32) -> i32, float: fn(f64, f64) -> f64) -> Number {
        match (self, other) {
            (Number::Int(a), Number::Int(b)) => Number::Int(int(a, b)),
            (a, b) => Number::Float(float(a.float(), b.float())),
        }
    }

    pub fn add(self, other: Number) -> Number {
        self.apply(other, i32::wrapping_add, |a, b| a + b)
    }

    pub fn sub(self, other: Number) -> Number {
        self.apply(other, i32::wrapping_sub, |a, b| a - b)
    }

    pub fn mul(self, other: Number) -> Number {
        self.apply(other, i32::wrapping_mul, |a, b| a * b)
    }

    /// Dividing by zero gives zero.
    pub fn div(self, other: Number) -> Number {
        self.apply(
            other,
            |a, b| if b == 0 { 0 } else { a.wrapping_div(b) },
            |a, b| if b == 0.0 { 0.0 } else { a / b },
        )
    }

    pub fn rem(self, other: Number) -> Number {
        self.apply(
            other,
            |a, b| if b == 0 { 0 } else { a.wrapping_rem(b) },
            |a, b| if b == 0.0 { 0.0 } else { a % b },
        )
    }

    pub fn pow(self, other: Number) -> Number {
        Number::Float(libm::pow(self.float(), other.float()))
    }

    pub fn abs(self) -> Number {
        match self {
            Number::Int(v) => Number::Int(v.wrapping_abs()),
            Number::Float(v) => Number::Float(libm::fabs(v)),
        }
    }

    pub fn floor(self) -> Number {
        match self {
            Number::Int(v) => Number::Int(v),
            Number::Float(v) => Number::Int(libm::floor(v) as i32),
        }
    }

    pub fn compare(self, other: Number, op: i16) -> bool {
        match (self, other) {
            (Number::Int(a), Number::Int(b)) => compare(&a, &b, op),
            (a, b) => compare(&a.float(), &b.float(), op),
        }
    }

    /// `Str$`: whole numbers have no decimal part.
    pub fn text(self) -> String {
        match self {
            Number::Int(v) => alloc::format!("{}", v),
            Number::Float(v) => alloc::format!("{}", v),
        }
    }
}

impl Value {
    /// Text counts as zero.
    pub fn number(&self) -> Number {
        match self {
            Value::Number(v) => *v,
            Value::Text(_) => Number::Int(0),
        }
    }

    pub fn into_text(self) -> String {
        match self {
            Value::Number(v) => v.text(),
            Value::Text(t) => t,
        }
    }

    pub fn compare(&self, other: &Value, op: i16) -> bool {
        match (self, other) {
            (Value::Text(a), Value::Text(b)) => compare(a, b, op),
            (a, b) => a.number().compare(b.number(), op),
        }
    }
}

pub fn compare<T: PartialOrd>(a: &T, b: &T, op: i16) -> bool {
    match op {
        CMP_EQUAL => a == b,
        CMP_DIFFERENT => a != b,
        CMP_LOWER_OR_EQUAL => a <= b,
        CMP_LOWER => a < b,
        CMP_GREATER_OR_EQUAL => a >= b,
        CMP_GREATER => a > b,
        _ => false,
    }
}

const DEGREES: f64 = 180.0 / core::f64::consts::PI;

pub fn sin_degrees(angle: f64) -> f64 {
    libm::sin(angle / DEGREES)
}

pub fn cos_degrees(angle: f64) -> f64 {
    libm::cos(angle / DEGREES)
}

pub fn atan2_degrees(y: f64, x: f64) -> f64 {
    libm::atan2(y, x) * DEGREES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_stay_integers() {
        let (seven, two) = (Number::Int(7), Number::Int(2));
        assert_eq!(seven.div(two).text(), "3");
        assert_eq!(seven.div(Number::Float(2.0)).text(), "3.5");
        assert_eq!(Number::Int(-7).div(two).int(), -3);
        assert_eq!(seven.div(Number::Int(0)).int(), 0);
        assert_eq!(Number::Float(4.0).text(), "4");
        assert_eq!(Number::Float(-1.5).floor().int(), -2);
        assert!(Number::Float(3.0).compare(Number::Int(3), CMP_EQUAL));
    }
}
