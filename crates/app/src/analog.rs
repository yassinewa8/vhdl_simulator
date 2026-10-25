//! Numbers for the analog display: a bus or real value as a number, and a
//! number as a height in its row. Like an oscilloscope trace of a DAC fed
//! with the bus.

use studio_core::{Logic, Value};

/// `value` as a number: a bit vector read as unsigned (or two's
/// complement when `signed`), or a real. `None` if it has no number,
/// e.g. a bus containing U, X or Z (weak L/H count as 0/1).
pub fn as_number(value: &Value, signed: bool) -> Option<f64> {
    match value {
        Value::Real(number) => Some(*number),
        Value::Text(_) => None,
        Value::Logic(bits) => {
            let mut number = 0.0_f64;
            for bit in bits {
                let digit = match bit {
                    Logic::Zero | Logic::L => 0.0,
                    Logic::One | Logic::H => 1.0,
                    _ => return None,
                };
                number = number * 2.0 + digit;
            }
            // Two's complement: a leading 1 means minus 2^width.
            let negative = signed && matches!(bits.first(), Some(Logic::One | Logic::H));
            if negative {
                number -= 2.0_f64.powi(bits.len() as i32);
            }
            Some(number)
        }
    }
}

/// The range of numbers a row shows, bottom to top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    pub low: f64,
    pub high: f64,
}

impl Scale {
    /// Just wide enough for `numbers`; `None` if there are none.
    pub fn of(numbers: impl IntoIterator<Item = f64>) -> Option<Scale> {
        numbers
            .into_iter()
            .filter(|number| number.is_finite())
            .fold(None, |scale: Option<Scale>, number| {
                Some(match scale {
                    None => Scale { low: number, high: number },
                    Some(scale) => Scale {
                        low: scale.low.min(number),
                        high: scale.high.max(number),
                    },
                })
            })
    }

    /// Where `number` goes between `bottom` and `top` (screen heights,
    /// `top` above `bottom`). A flat range sits in the middle.
    pub fn y(&self, number: f64, top: f32, bottom: f32) -> f32 {
        if self.high <= self.low {
            return (top + bottom) / 2.0;
        }
        let fraction = ((number - self.low) / (self.high - self.low)).clamp(0.0, 1.0);
        bottom - (fraction as f32) * (bottom - top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_core::parse_logic_vector;

    fn logic(text: &str) -> Value {
        Value::Logic(parse_logic_vector(text).unwrap())
    }

    #[test]
    fn values_as_numbers() {
        assert_eq!(as_number(&logic("00000101"), false), Some(5.0));
        assert_eq!(as_number(&logic("11111011"), false), Some(251.0));
        assert_eq!(as_number(&logic("11111011"), true), Some(-5.0), "two's complement");
        assert_eq!(as_number(&logic("01111111"), true), Some(127.0));
        assert_eq!(as_number(&logic("HL"), false), Some(2.0), "weak values count");
        assert_eq!(as_number(&logic("0X01"), false), None);
        assert_eq!(as_number(&logic("UUUU"), true), None);
        assert_eq!(as_number(&Value::Real(-1.5), false), Some(-1.5));
        assert_eq!(as_number(&Value::Text("idle".to_string()), false), None);
    }

    #[test]
    fn scaling_into_a_row() {
        let scale = Scale::of([3.0, -1.0, 7.0]).unwrap();
        assert_eq!(scale, Scale { low: -1.0, high: 7.0 });
        assert_eq!(scale.y(-1.0, 10.0, 90.0), 90.0, "lowest at the bottom");
        assert_eq!(scale.y(7.0, 10.0, 90.0), 10.0, "highest at the top");
        assert_eq!(scale.y(3.0, 10.0, 90.0), 50.0);
        assert_eq!(Scale::of([4.0, 4.0]).unwrap().y(4.0, 10.0, 90.0), 50.0, "flat: the middle");
        assert_eq!(Scale::of(std::iter::empty()), None);
        assert_eq!(Scale::of([f64::NAN]), None);
    }
}
