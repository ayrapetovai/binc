use crate::buffer::{BincBuffer, BincBufferType, BitIndex, BitsIndexRange};
use crate::operators::{HandlerResult, OperationResult};

#[derive(Clone, Copy, PartialEq)]
pub enum FloatOp {
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Root,
    Greater,
    Less,
    Equal,
}

pub enum Operand {
    Literal(String),
    Current,
    Default,
}

fn comparison(result: bool) -> OperationResult {
    let answer = if result { "yes" } else { "no" };
    Ok((HandlerResult::Nonhistorical, Some(answer.to_owned())))
}

impl FloatOp {
    pub fn execute(self, buffer: &mut BincBuffer, operand: Operand) -> OperationResult {
        use FloatOp::*;

        // Parse and calculate in the selected precision. Parsing via f64 first
        // can round an f32 literal twice.
        macro_rules! calculate {
            ($float:ty, $bits:ty, $signed:ty) => {{
                let bits = buffer.to_u128() as $bits;
                let lhs = if buffer.is_float() {
                    <$float>::from_bits(bits)
                } else if buffer.signed() {
                    bits as $signed as $float
                } else {
                    bits as $float
                };
                let rhs = match operand {
                    Operand::Current => lhs,
                    Operand::Default if matches!(self, Pow | Root) => 2.0,
                    Operand::Default => return Err("No second operand!".to_owned()),
                    Operand::Literal(s) if s == "eps" => <$float>::EPSILON,
                    Operand::Literal(s) => s
                        .parse::<$float>()
                        .map_err(|_| format!("Invalid floating-point number '{}'", s))?,
                };
                let value = match self {
                    Assign => rhs,
                    Add => lhs + rhs,
                    Sub => lhs - rhs,
                    Mul => lhs * rhs,
                    Div => lhs / rhs,
                    Rem => lhs % rhs,
                    Pow => lhs.powf(rhs),
                    Root if rhs == 2.0 => lhs.sqrt(),
                    Root if rhs == 3.0 => lhs.cbrt(),
                    Root => lhs.powf(1.0 / rhs),
                    Greater => return comparison(lhs > rhs),
                    Less => return comparison(lhs < rhs),
                    Equal => return comparison(lhs == rhs),
                };
                value.to_bits() as u128
            }};
        }

        let bits = match buffer.max_size() {
            32 => calculate!(f32, u32, i32),
            64 => calculate!(f64, u64, i64),
            _ => return Err("Floating-point values require float32 or float64".to_owned()),
        };
        buffer.convert(BincBufferType::Float, true, buffer.max_size());
        buffer.set_bits(
            BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit),
            bits,
        );
        Ok((HandlerResult::Historical, None))
    }
}
