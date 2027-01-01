// binc
// Copyright (C) 2022  Artem Ayrapetov
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

use std::fmt::{Display, Formatter};
use log::trace;
use std::mem::size_of;
use colored::{Colorize, Color};
use rand::prelude::SliceRandom;

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum BitIndex {
    HighestBit,
    LowestBit,
    IndexedBit(usize)
}

#[derive(Debug, Copy, Clone)]
pub struct BitsIndexRange(pub BitIndex, pub BitIndex);

#[derive(Debug, Copy, Clone)]
pub enum BincBufferType {
    Integer,
    Float,
    Fixed,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct FormatSpec {
    pub radix: u32,
    pub with_prefix: bool,
    pub prepend0: bool,
    pub uppercase: bool,
    pub as_char: bool,
}

impl FormatSpec {
    pub fn parse(spec: &str, default_prepend0: bool) -> Result<Self, String> {
        if spec == "c" {
            return Ok(Self {
                radix: 0,
                with_prefix: false,
                prepend0: false,
                uppercase: false,
                as_char: true,
            });
        }

        let mut with_prefix = false;
        let mut prepend0 = default_prepend0;
        let mut seen_p = false;
        let mut chars = spec.chars().peekable();

        while let Some(&c) = chars.peek() {
            match c {
                '0' if !with_prefix => {
                    with_prefix = true;
                    chars.next();
                }
                'p' if !seen_p => {
                    seen_p = true;
                    prepend0 = true;
                    chars.next();
                }
                _ => break,
            }
        }

        let format_char = match chars.next() {
            Some(c) if chars.peek().is_none() => c,
            _ => return Err(format!("Invalid format specifier '{}'. Expected [p][0](b|o|d|h|x|H|X) or c", spec)),
        };

        let (radix, uppercase) = match format_char {
            'b' => (2, false),
            'o' => (8, false),
            'd' => (10, false),
            'h' | 'x' => (16, false),
            'H' | 'X' => (16, true),
            _ => return Err(format!("Invalid format specifier '{}'. Expected [p][0](b|o|d|h|x|H|X) or c", spec)),
        };

        Ok(Self {
            radix,
            with_prefix,
            prepend0,
            uppercase,
            as_char: false,
        })
    }
}

// TODO user struct BitUint from crate 'num-bigint'
type BufferType = u128;

#[derive(Debug, Clone)]
pub struct BincBuffer {
    buffer: BufferType, // only right "effective_bits" are used
    effective_bits: usize,
    buffer_type: BincBufferType,
    is_signed: bool,
    carry: bool,
}

// impl Binary for BinaryStore {
// 
//     fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
//         for i in (0..self.bytes.len()).rev() {
//             let byte = self.bytes[i];
//             let mut bit_mask = 0x80;
//             while bit_mask > 0 {
//                 let c = if byte & bit_mask == 0 { '0' } else { '1' };
//                 if let Err(e) = f.write_char(c) {
//                     return Err(e);
//                 }
//                 bit_mask >>= 1;
//             }
//         }
//         Ok(())
//     }
// }

/// implementation for Booth's algorithm
// fn multiply(ref mut dest: &mut Vec<u8>, ref source: Vec<u8>) {
//     -- not ready
//     for i in 0..dest.len() {
//         let mut dest_byte = dest[i];
//         dest_byte |= dest[i] << source[i];
//         dest_byte |= dest[i] << 2;
//     }
// }

//    pub fn from_primitive(number: u128) -> Self {
//         let effective_bits = size_of::<u128>() * 8 - number.leading_zeros() as usize;
//         let mut bit_mask = 1u128;
//         let mut buffer: Vec<u8> = Vec::new();
//         let mut i = 0;
//         while i < effective_bits {
//             let index_in_byte = i % 8;
//             if index_in_byte == 0 {
//                 buffer.push(0);
//             }
//             let bit = number & bit_mask;
//             let shift = (i / 8) * 8;
//             buffer[i / 8] = buffer[i / 8] | (bit >> shift) as u8;
//             i += 1;
//             bit_mask <<= 1;
//         }
//
//         Self {
//             buffer,
//             effective_bits,
//             buffer_type: BincBufferType::Integer,
//             is_signed: false,
//             carry: false,
//         }
//     }

impl BincBuffer {

    pub fn new(buffer_type: BincBufferType, is_signed: bool, size: usize) -> Result<Self, String> {
        match next_power_of_two_rounded_up(size) {
            Ok(size) =>
                Ok(Self {
                    buffer: 0u128,
                    effective_bits: size,
                    buffer_type,
                    is_signed,
                    carry: false,
                }),
            Err(message) => Err(message)
        }
    }

    pub fn from_char(c: char) -> Result<Self, String> {
        Ok(
            Self {
                buffer: c.into(),
                effective_bits: c.len_utf8() * 8,
                buffer_type: BincBufferType::Integer,
                is_signed: false,
                carry: false,
            }
        )
    }

    pub fn from_str(number_literal: &str, radix: u32) -> Result<Self, String> {
        let radix= radix as u128;
        trace!("Number::from: parsing literal '{}', radix {}", number_literal, radix);
        let is_negative = number_literal.starts_with("-");

        let mut it = number_literal.chars();
        if is_negative {
            it.next();
        }

        // TODO use u128::from_str_radix() or BigUint::from_str_radix(...)
        let mut buffer = 0u128;
        while let Some(c) = it.next() {
            let n = match c {
                '0'..='9' => c as u32 - '0' as u32,
                'a'..='z' => c as u32 - 'a' as u32 + 10,
                'A'..='Z' => c as u32 - 'A' as u32 + 10,
                _ => return Err(format!("letter {} cannot represent a digit", c).to_owned())
            } as u128;
            if n < radix {
                buffer *= radix;
                buffer += n;
            } else {
                return Err(format!("Letter '{}' cannot be used for number notation in base {}", c, radix).to_owned());
            }
        }
        trace!("Number::from: parsed buffer 0b{:b}", buffer);

        let buffer_length = size_of::<BufferType>() * 8;
        let length_in_bits = match next_power_of_two_rounded_up(buffer_length - buffer.leading_zeros() as usize) {
            Ok(s) => s,
            Err(m) => return Err(m)
        };

        if is_negative && buffer != 0 {
            trace!("Number::from: negate {}", buffer);
            buffer = !buffer;
            buffer += 1;
        }

        Ok(
            Self {
                buffer: buffer & mask_n_ones_from_right(length_in_bits),
                effective_bits: length_in_bits,
                buffer_type: BincBufferType::Integer,
                is_signed: is_negative,
                carry: false,
            }
        )
    }

    fn with_range_do_arithmetics(&mut self, range: BitsIndexRange, arithmetic_operation: Box<dyn Fn(u128) -> u128>) {
        let high_order_bit_index = self.resolve_bit_index(range.0);
        let low_order_bit_index = self.resolve_bit_index(range.1);
        self.carry = false; // TODO set carry in compliance to arithmetic operation
        let mul = arithmetic_operation(self.get_bits(range));
        self.buffer = self.buffer & !mask_from_bit_to_bit(high_order_bit_index, low_order_bit_index);
        self.buffer = self.buffer | ((mul & mask_n_ones_from_right(high_order_bit_index - low_order_bit_index + 1)) << low_order_bit_index);
        self.buffer = self.buffer & mask_n_ones_from_right(self.effective_bits);
    }

    pub fn range_add_bits(&mut self, range: BitsIndexRange, additive: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a.wrapping_add(additive)));
    }

    pub fn range_subtract_bits(&mut self, range: BitsIndexRange, subtractive: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a.wrapping_sub(subtractive)));
    }

    pub fn range_multiply_bits(&mut self, range: BitsIndexRange, multiplayer: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a.wrapping_mul(multiplayer)));
    }

    pub fn range_div_bits(&mut self, range: BitsIndexRange, divisor: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a.wrapping_div(divisor)));
    }

    pub fn range_pow_bits(&mut self, range: BitsIndexRange, magnitude: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a.wrapping_pow(magnitude as u32)));
    }

    /// Find the number X, which powered to N is A.
    /// x^n = a;
    /// ln(x^n) = ln(a);
    /// n*ln(x) = ln(a);
    /// ln(x) = ln(a)/n;
    /// exp(ln(x)) = exp(ln(a)/n);
    /// x = exp(ln(a)/n);
    pub fn range_root_bits(&mut self, range: BitsIndexRange, power: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| ((a as f64).ln() / power as f64).exp() as u128))
    }

    pub fn range_mod_bits(&mut self, range: BitsIndexRange, divisor: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a.wrapping_rem(divisor)));
    }

    pub fn range_xor_bits(&mut self, range: BitsIndexRange, second_operand: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a ^ second_operand));
    }

    pub fn range_and_bits(&mut self, range: BitsIndexRange, second_operand: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a & second_operand));
    }

    pub fn range_or_bits(&mut self, range: BitsIndexRange, second_operand: u128) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a | second_operand));
    }

    pub fn signed_shift_left(&mut self, range: BitsIndexRange, count: usize) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a << count))
    }

    /// pools sign bit (leftmost to right)
    pub fn signed_shift_right(&mut self, range: BitsIndexRange, count: usize) {
        let high_index = self.resolve_bit_index(range.0);
        let low_index = self.resolve_bit_index(range.1);
        let bits_to_shift = (self.buffer & (mask_n_ones_from_right(high_index - low_index + 1) << low_index)) >> low_index;
        self.buffer = self.buffer & !(mask_n_ones_from_right(high_index - low_index + 1) << low_index);
        let left_bits = if bits_to_shift & mask_nth_bit(high_index - low_index) != 0 {
            mask_n_ones_from_right(count) << (high_index - low_index + 1 - count)
        } else {
            0
        };
        self.buffer = self.buffer | ((left_bits | (bits_to_shift >> count) & mask_n_ones_from_right(high_index - low_index + 1)) << low_index);
    }

    /// prepends with zeroes (leftmost)
    pub fn unsigned_shift_right(&mut self, range: BitsIndexRange, count: usize) {
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a >> count))
    }

    pub fn unsigned_cyclic_shift_left(&mut self, range: BitsIndexRange, count: usize) {
        let high_index = self.resolve_bit_index(range.0);
        let low_index = self.resolve_bit_index(range.1);
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| (a << count) | (a >> ((high_index - low_index + 1) - count))))
    }

    pub fn unsigned_cyclic_shift_right(&mut self, range: BitsIndexRange, count: usize) {
        let high_index = self.resolve_bit_index(range.0);
        let low_index = self.resolve_bit_index(range.1);
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| (a >> count) | (a << ((high_index - low_index + 1) - count))))
    }

    pub fn range_count_bits(&mut self, range: BitsIndexRange, one_or_zero: u8) -> usize {
        let high_index = self.resolve_bit_index(range.0);
        let low_index = self.resolve_bit_index(range.1);
        let bits = self.get_bits(range);
        return match one_or_zero {
            0 => (bits | mask_from_bit_to_bit(127, high_index + 1 - low_index)).count_zeros() as usize,
            1 => (bits & mask_n_ones_from_right(high_index + 1 - low_index)).count_ones() as usize,
            _ => usize::MAX
        }
    }

    pub fn range_reverse_bits(&mut self, range: BitsIndexRange) {
        let high_index = self.resolve_bit_index(range.0);
        let low_index = self.resolve_bit_index(range.1);
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| a.reverse_bits() >> (size_of::<BufferType>()*8 - (high_index + 1 - low_index))))
    }

    pub fn range_shuffle_bits(&mut self, range: BitsIndexRange) {
        let high_index = self.resolve_bit_index(range.0);
        let low_index = self.resolve_bit_index(range.1);
        let size = high_index + 1 - low_index;
        self.with_range_do_arithmetics(range, Box::new(move |a: u128| {
            let mut values: Vec<bool> = (0..size).map(|n| (a >> n) & 1 == 1).collect();

            let mut rng = rand::thread_rng();
            let size = values.len();
            values.partial_shuffle(&mut rng, size);

            let mut result = BufferType::default();
            for (i, &b) in values.iter().enumerate() {
                if b {
                    result = result | (1u128 << i);
                }
            }
            result
        }
        ))
    }

    pub fn is_float(&self) -> bool {
        matches!(self.buffer_type, BincBufferType::Float)
    }

    pub fn is_full_range(&self, range: BitsIndexRange) -> bool {
        self.resolve_bit_index(range.0) == self.effective_bits - 1
            && self.resolve_bit_index(range.1) == 0
    }

    pub fn negate(&mut self) {
        if self.is_float() {
            self.buffer ^= mask_nth_bit(self.effective_bits - 1);
            return;
        }
        self.is_signed = true;
        let num = self.get_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit)) as i128;
        self.buffer = (-num) as u128;
        self.buffer = self.buffer & mask_n_ones_from_right(self.effective_bits);
    }

    fn resolve_bit_index(&self, bit_index: BitIndex) -> usize {
        match bit_index {
            BitIndex::IndexedBit(i) => i,
            BitIndex::HighestBit => self.effective_bits - 1,
            BitIndex::LowestBit => 0
        }
    }

    pub fn get_bits(&self, range: BitsIndexRange) -> u128 {
        trace!("Number::get_bits: range {:?}", range);
        let high_order_bit_index = self.resolve_bit_index(range.0);
        let low_order_bit_index = self.resolve_bit_index(range.1);
        (self.buffer & mask_from_bit_to_bit(high_order_bit_index, low_order_bit_index)) >> low_order_bit_index
    }

    pub fn set_bits(&mut self, range: BitsIndexRange, source_bits: u128) {
        trace!("Number::set_bits: range {:?}, source {:b}", range, source_bits);
        let high_index = self.resolve_bit_index(range.0);
        let low_index = self.resolve_bit_index(range.1);
        self.buffer = (self.buffer & !mask_from_bit_to_bit(high_index, low_index)) | ((source_bits & mask_n_ones_from_right(high_index - low_index + 1)) << low_index)
    }

    pub fn max_size(&self) -> usize {
        self.effective_bits
    }

    pub fn signed_extend_to(&mut self, new_max_size: usize) {
        // if this is signed and negative
        if self.is_negative() {
            self.buffer = self.buffer | (mask_n_ones_from_right(self.buffer.leading_zeros() as usize) << (size_of::<BufferType>()*8 - self.buffer.leading_zeros() as usize));
        }
        self.effective_bits = new_max_size;
    }

    pub fn convert(&mut self, number_type: BincBufferType, signed: bool, size: usize) {
        trace!("Number::convert {:?}, signed {}, size {}", number_type, signed, size);
        self.buffer_type = number_type;
        self.is_signed = signed;
        self.effective_bits = size;
        self.buffer = self.buffer & mask_n_ones_from_right(size);
    }

    pub fn to_usize(&self) -> usize {
        self.buffer as usize
    }

    pub fn to_u128(&self) -> u128 {
        self.buffer
    }

    pub fn to_string_as_char(&self) -> String {
        char_from_u128(self.to_u128())
    }

    pub fn to_string_prefixed(&self, radix: u32) -> String {
        self.to_string(radix, true, false)
    }

    pub fn to_string(&self, radix: u32, with_prefix: bool, prepend0: bool) -> String {
        if !matches!(radix, 2 | 8 | 10 | 16) {
            panic!("cannot translate to number of radix {}", radix);
        }
        let spec = FormatSpec {
            radix,
            with_prefix,
            prepend0,
            uppercase: false,
            as_char: false,
        };
        self.format_full_buffer(&spec)
    }

    fn format_full_buffer(&self, spec: &FormatSpec) -> String {
        if spec.as_char {
            return self.to_string_as_char();
        }
        if self.is_float() {
            if spec.radix == 10 {
                let value = match self.effective_bits {
                    32 => f32::from_bits(self.buffer as u32).to_string(),
                    64 => f64::from_bits(self.buffer as u64).to_string(),
                    _ => unreachable!("invalid float width"),
                };
                if !spec.with_prefix {
                    return value;
                }
                return match value.strip_prefix('-') {
                    Some(digits) => format!("-0d{}", digits),
                    None => format!("0d{}", value),
                };
            }
            return format_unsigned(self.buffer, max_digits_for_bits(self.effective_bits, spec.radix), spec);
        }
        let value = if self.is_negative() {
            (!self.buffer).wrapping_add(1) & mask_n_ones_from_right(self.effective_bits.min(128))
        } else {
            self.buffer
        };

        let pad_digits = self.number_of_digits_in_radix(spec.radix).saturating_sub(1);
        let mut formatted = format_unsigned(value, pad_digits, spec);

        if self.is_negative() {
            formatted.insert(0, '-');
        }
        formatted
    }

    pub fn check_range(&self, range: BitsIndexRange) -> Result<(), String> {
        if self.effective_bits == 0 {
            return Err("Cannot access an empty buffer".to_owned());
        }
        let high = self.resolve_bit_index(range.0);
        let low = self.resolve_bit_index(range.1);
        if high >= self.effective_bits {
            return Err(format!("Bit index {} is out of bounds for {}-bit buffer", high, self.effective_bits));
        }
        if high < low {
            return Err(format!("Invalid bit range [{}:{}]: high index must be >= low index", high, low));
        }
        Ok(())
    }

    pub fn format_range(&self, range: BitsIndexRange, spec: &FormatSpec) -> Result<String, String> {
        self.check_range(range)?;
        let high = self.resolve_bit_index(range.0);
        let low = self.resolve_bit_index(range.1);
        if low == 0 && high == self.effective_bits - 1 {
            return Ok(self.format_full_buffer(spec));
        }
        let width = high - low + 1;
        if high >= 128 || width > 128 {
            return Err(format!("Bit range [{}:{}] exceeds 128-bit storage", high, low));
        }

        let bits = self.get_bits(range);
        if spec.as_char {
            return Ok(char_from_u128(bits));
        }
        let pad_digits = max_digits_for_bits(width, spec.radix);
        Ok(format_unsigned(bits, pad_digits, spec))
    }

    pub fn is_negative(&self) -> bool {
        self.is_signed && self.buffer & mask_nth_bit(self.effective_bits - 1) != 0
    }

    pub fn number_of_digits_in_radix(&self, radix: u32) -> usize {
        (self.effective_bits as f32 * 2f32.log2() / (radix as f32).log2() + 1f32) as usize
    }

    pub fn signed(&self) -> bool {
        self.is_signed
    }
}

fn char_from_u128(value: u128) -> String {
    if value <= u32::MAX as u128 {
        match char::from_u32(value as u32) {
            Some(c) if !c.is_control() => format!("'{}'", c),
            _ => " ? ".to_owned(),
        }
    } else {
        " ? ".to_owned()
    }
}

fn max_digits_for_bits(width: usize, radix: u32) -> usize {
    match radix {
        2 => width,
        8 => (width + 2) / 3,
        16 => (width + 3) / 4,
        10 => {
            let max_val = if width >= 128 { u128::MAX } else { (1u128 << width) - 1 };
            max_val.to_string().len()
        }
        _ => unreachable!("FormatSpec only allows radix 2, 8, 10, 16"),
    }
}

fn format_unsigned(value: u128, pad_digits: usize, spec: &FormatSpec) -> String {
    let mut formatted = match (spec.radix, spec.uppercase) {
        (2, _) => format!("{:b}", value),
        (8, _) => format!("{:o}", value),
        (10, _) => format!("{}", value),
        (16, false) => format!("{:x}", value),
        (16, true) => format!("{:X}", value),
        _ => unreachable!("FormatSpec only allows radix 2, 8, 10, 16"),
    };

    if spec.prepend0 {
        let zeroes_count = pad_digits.saturating_sub(formatted.len());
        if zeroes_count > 0 {
            trace!(
                "padding {} zeroes to {} digits of '{}' to make {} digits",
                zeroes_count,
                formatted.len(),
                formatted,
                pad_digits
            );
            let mut padded = String::with_capacity(zeroes_count + formatted.len());
            for _ in 0..zeroes_count {
                padded.push('0');
            }
            padded.push_str(&formatted);
            formatted = padded;
        }
    }

    if spec.with_prefix {
        let prefix = match spec.radix {
            2 => "0b",
            8 => "0o",
            10 => "0d",
            16 => "0x",
            _ => unreachable!("FormatSpec only allows radix 2, 8, 10, 16"),
        };
        formatted.insert_str(0, prefix);
    }

    formatted
}

fn mask_nth_bit(n: usize) -> u128 {
    match n {
        127 => 1u128 << 127,
        _ => (2i128).pow(n as u32) as u128
    }
}

fn mask_n_ones_from_right(n: usize) -> u128 {
    match n {
        127 => u128::MAX >> 1,
        128 => u128::MAX,
        _ => (!-(2i128).pow(n as u32)) as u128
    }
}

fn mask_from_bit_to_bit(high_inclusive: usize, low: usize) -> u128 {
    mask_n_ones_from_right(high_inclusive + 1 - low) << low
}

const NUMBER_OF_CONVEX_DELTAHEDRON: i32 = 8;
const NUMBER_OF_BLACK_PRESIDENTS_OF_US: i32 = 1;
const NUMBER_OF_DEADLY_SINS: i32 = 7;

/// # The Book Of Dark Wizardry Arts: Hacker's Delight 2nd Edition
/// ## Chapter 3. Power-of-2 Boundaries
/// ### 3.1 Rounding Up/Down to a Multiple of a Known Power of 2
/// ### 3.2 Rounding Up/Down to the Next Power of 2
fn next_power_of_two_rounded_up(n: usize) -> Result<usize, String> {
    if 0 == n {
        Ok(8)
    } else if n < 513 {
        let abra = (n as i32 - NUMBER_OF_BLACK_PRESIDENTS_OF_US).leading_zeros() as i32;
        let cadabra = (0x80_00_00_00u32 >> (abra - NUMBER_OF_BLACK_PRESIDENTS_OF_US)) as i32;
        Ok(((cadabra + NUMBER_OF_DEADLY_SINS) & -NUMBER_OF_CONVEX_DELTAHEDRON) as usize)
    } else {
        Err(format!("error, length too big; length cannot be zero, given {}", n).to_owned())
    }
}

impl Display for BincBuffer {
    // TODO colored output
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        // write first index line
        write!(f, "   ")?;
        let mut first_index_line = self.effective_bits as i32 - 1;
        while first_index_line >= 0 {
            write!(f, "{}", format!("{:<3}{:>6}  ", first_index_line, first_index_line - 7))?;
            first_index_line -= 8;
        }
        writeln!(f, "")?;

        // write bits
        let sign_char = if self.is_signed {
            if self.is_negative() { '-' } else { '+' }
        } else {
            'u'
        };
        write!(f, "{}  ", sign_char)?;

        let mut count = self.effective_bits as i32 - 1;
        let mut buffer = String::with_capacity(self.effective_bits + (self.effective_bits / 8) + (self.effective_bits / 4));
        while 0 <= count {
            buffer.push_str(format!("{}", (self.buffer & (1 << count)) >> count).as_str());

            if count % 4 == 0 {
                buffer.push_str(" ");
            }
            if count % 8 == 0 {
                buffer.push_str(" ");
            }
            count -= 1;
        }
        writeln!(f, "{}", buffer.color(Color::Red))?;

        // write second index line
        write!(f, "  {}", if self.carry { '1' } else { '0' })?;

        let mut second_index_line = self.effective_bits as i32 - 4;
        while second_index_line >= 0 {
            //  60 59
            write!(f, "{}", format!("{:>4} {:<4}  ", second_index_line, second_index_line - 1))?;
            second_index_line -= 8;
        }
        Ok(())
    }
}

#[test]
fn mask_n_ones_from_right_test() {
    assert_eq!(0, mask_n_ones_from_right(0));
    assert_eq!(1, mask_n_ones_from_right(1));
    assert_eq!(0b11, mask_n_ones_from_right(2));
    assert_eq!(0b111, mask_n_ones_from_right(3));
    assert_eq!(0b1111, mask_n_ones_from_right(4));
    assert_eq!(0b11111, mask_n_ones_from_right(5));
    assert_eq!(0xff_ff_ff_ff, mask_n_ones_from_right(32));
    assert_eq!(0x7f_ff_ff_ff_ff_ff_ff_ff, mask_n_ones_from_right(63));
    assert_eq!(0xff_ff_ff_ff_ff_ff_ff_ff, mask_n_ones_from_right(64));
    assert_eq!(0x3f_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff, mask_n_ones_from_right(126));
    assert_eq!(0x7f_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff, mask_n_ones_from_right(127));
    assert_eq!(0xff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff_ff, mask_n_ones_from_right(128));
}

#[test]
fn mask_from_bit_to_bit_test() {
    assert_eq!(0b1, mask_from_bit_to_bit(0, 0));
    assert_eq!(0b11, mask_from_bit_to_bit(1, 0));
    assert_eq!(0b111, mask_from_bit_to_bit(2, 0));
    assert_eq!(0b1111, mask_from_bit_to_bit(3, 0));
    assert_eq!(0b10, mask_from_bit_to_bit(1, 1));
    assert_eq!(0b110, mask_from_bit_to_bit(2, 1));
    assert_eq!(0b1110, mask_from_bit_to_bit(3, 1));
}

#[test]
fn from_char() {
    let n = BincBuffer::from_char('a').unwrap();
    assert_eq!(0b01100001u128, n.get_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit)));

    let n = BincBuffer::from_char('λ').unwrap();
    assert_eq!(0b0000001110111011, n.get_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit)));

    let n = BincBuffer::from_char('心').unwrap();
    assert_eq!(0b0101111111000011u128, n.get_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit)));
}

#[test]
fn from_negative_str_r10() {
    let n = BincBuffer::from_str("-0", 10).unwrap();
    assert_eq!(0, n.to_usize());

    let n = BincBuffer::from_str("-1", 10).unwrap();
    assert_eq!(0b11111111, n.to_usize());
}

#[test]
fn from_str_r10() {
    let n = BincBuffer::from_str("0", 10).unwrap();
    assert_eq!(0, n.to_usize());

    let n = BincBuffer::from_str("1", 10).unwrap();
    assert_eq!(1, n.to_usize());

    let n = BincBuffer::from_str("2", 10).unwrap();
    assert_eq!(0b10, n.to_usize());

    let n = BincBuffer::from_str("9", 10).unwrap();
    assert_eq!(0b1001, n.to_usize());

    let n = BincBuffer::from_str("10", 10).unwrap();
    assert_eq!(0b1010, n.to_usize());

    let n = BincBuffer::from_str("15", 10).unwrap();
    assert_eq!(0b1111, n.to_usize());

    let n = BincBuffer::from_str("16", 10).unwrap();
    assert_eq!(0b10000, n.to_usize());

    let n = BincBuffer::from_str(&*u8::MAX.to_string(), 10).unwrap();
    assert_eq!(0b11111111, n.to_usize());

    let n = BincBuffer::from_str(&*u32::MAX.to_string(), 10).unwrap();
    assert_eq!("0b11111111111111111111111111111111", n.to_string_prefixed(2));

    let n = BincBuffer::from_str("2147483648", 10).unwrap();
    assert_eq!("0b10000000000000000000000000000000", n.to_string_prefixed(2));
}

#[test]
fn from_str_r2() {
    let n = BincBuffer::from_str("10000000000000000000000000000000", 2).unwrap();
    assert_eq!("0b10000000000000000000000000000000", n.to_string_prefixed(2));

    let n = BincBuffer::from_str("0", 2).unwrap();
    assert_eq!(0, n.to_usize());

    let n = BincBuffer::from_str("1", 2).unwrap();
    assert_eq!(0b1, n.to_usize());

    let n = BincBuffer::from_str("10", 2).unwrap();
    assert_eq!(0b10, n.to_usize());

    let n = BincBuffer::from_str("1010", 2).unwrap();
    assert_eq!(0b1010, n.to_usize());

    let n = BincBuffer::from_str("1111", 2).unwrap();
    assert_eq!(0b1111, n.to_usize());

    let n = BincBuffer::from_str("11111", 2).unwrap();
    assert_eq!(0b11111, n.to_usize());

    let n = BincBuffer::from_str("1111111111111111111111111111111111111111", 2).unwrap();
    assert_eq!("0b1111111111111111111111111111111111111111", n.to_string_prefixed(2));
}

#[test]
fn from_str_r8() {
    let n = BincBuffer::from_str("1111", 8).unwrap();
    assert_eq!(0b1001001001, n.to_usize());
}

#[test]
fn from_str_r16() {
    let n = BincBuffer::from_str("F", 16).unwrap();
    assert_eq!(0b1111, n.to_usize());

    let n = BincBuffer::from_str("10", 16).unwrap();
    assert_eq!(0b10000, n.to_usize());

    let n = BincBuffer::from_str("1F", 16).unwrap();
    assert_eq!(0b11111, n.to_usize());

    let n = BincBuffer::from_str("AF", 16).unwrap();
    assert_eq!(0b10101111, n.to_usize());
}

#[test]
fn number_get_bits() {
    let n = BincBuffer::from_str("F", 16).unwrap();
    let bits = n.get_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit));
    assert_eq!(0xf, bits);

    let n = BincBuffer::from_str("1E", 16).unwrap();
    let bits = n.get_bits(BitsIndexRange(BitIndex::IndexedBit(3), BitIndex::IndexedBit(0)));
    assert_eq!(0b1110, bits);
    let bits = n.get_bits(BitsIndexRange(BitIndex::IndexedBit(4), BitIndex::IndexedBit(1)));
    assert_eq!(0xf, bits);
    let bits = n.get_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit));
    assert_eq!(0b00011110, bits);
}

#[test]
fn number_set_bits() {
    let mut n = BincBuffer::from_str("0", 16).unwrap();
    n.set_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), 0b11);
    assert_eq!(0b11, n.to_usize());
}

#[test]
fn number_to_usize() {
    let n = BincBuffer::from_str("0", 10).unwrap();
    assert_eq!(0, n.to_usize());

    let n = BincBuffer::from_str("1", 10).unwrap();
    assert_eq!(1, n.to_usize());

    let n = BincBuffer::from_str(&usize::MAX.to_string(), 10).unwrap();
    assert_eq!(usize::MAX, n.to_usize());
}

#[test]
fn number_range_add_bits() {
    let mut n = BincBuffer::from_str("0", 10).unwrap();
    assert_eq!(0, n.to_usize());
    n.range_add_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), 1);
    assert_eq!(1, n.to_usize());

    let mut n = BincBuffer::from_str("ffff00", 16).unwrap();
    n.range_add_bits(BitsIndexRange(BitIndex::IndexedBit(23), BitIndex::IndexedBit(8)), 1);
    assert_eq!(0x00_0000_00, n.to_usize());

    let mut n = BincBuffer::from_str("fffe00", 16).unwrap();
    n.range_add_bits(BitsIndexRange(BitIndex::IndexedBit(23), BitIndex::IndexedBit(8)), 1);
    assert_eq!(0xffff00, n.to_usize());

    let mut n = BincBuffer::from_str("0", 16).unwrap();
    n.range_add_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::IndexedBit(0)), 1);
    assert_eq!(1, n.to_usize());

    let mut n = BincBuffer::from_str("0", 16).unwrap();
    n.range_add_bits(BitsIndexRange(BitIndex::IndexedBit(7), BitIndex::IndexedBit(7)), 1);
    assert_eq!(0x80, n.to_usize());
}

#[test]
fn number_signed_shift_left() {
    let mut n = BincBuffer::from_str("1", 10).unwrap();
    assert_eq!(0b1, n.to_usize());
    n.signed_shift_left(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), 1);
    assert_eq!(0b10, n.to_usize());
    n.signed_shift_left(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), 1);
    assert_eq!(0b100, n.to_usize());

    let mut n = BincBuffer::new(BincBufferType::Integer, false, 32).unwrap();
    n.set_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::HighestBit), 1);
    n.signed_shift_left(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), 1);
    assert_eq!(0, n.to_usize());

    let mut n = BincBuffer::new(BincBufferType::Integer, false, 32).unwrap();
    n.set_bits(BitsIndexRange(BitIndex::IndexedBit(23), BitIndex::IndexedBit(12)), 0xfff);
    n.signed_shift_left(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), 1);
    assert_eq!(0x01_ff_e0_00, n.to_usize());

    n.signed_shift_left(BitsIndexRange(BitIndex::IndexedBit(24), BitIndex::IndexedBit(12)), 1);
    assert_eq!(0x01_ff_c0_00, n.to_usize());

    n.signed_shift_left(BitsIndexRange(BitIndex::IndexedBit(24), BitIndex::IndexedBit(12)), 1);
    assert_eq!(0x01_ff_80_00, n.to_usize());
}

#[test]
fn rounding_up_to_the_next_power_of_two() {
    assert_eq!(8, next_power_of_two_rounded_up(1).unwrap());
    assert_eq!(8, next_power_of_two_rounded_up(2).unwrap());
    assert_eq!(8, next_power_of_two_rounded_up(7).unwrap());
    assert_eq!(8, next_power_of_two_rounded_up(8).unwrap());
    assert_eq!(16, next_power_of_two_rounded_up(9).unwrap());
    assert_eq!(16, next_power_of_two_rounded_up(16).unwrap());
    assert_eq!(32, next_power_of_two_rounded_up(17).unwrap());
    assert_eq!(32, next_power_of_two_rounded_up(32).unwrap());
    assert_eq!(64, next_power_of_two_rounded_up(33).unwrap());
    assert_eq!(64, next_power_of_two_rounded_up(64).unwrap());
    assert_eq!(128, next_power_of_two_rounded_up(65).unwrap());
    assert_eq!(128, next_power_of_two_rounded_up(128).unwrap());
    assert_eq!(256, next_power_of_two_rounded_up(129).unwrap());
    assert_eq!(256, next_power_of_two_rounded_up(256).unwrap());
    assert_eq!(512, next_power_of_two_rounded_up(257).unwrap());
    assert_eq!(512, next_power_of_two_rounded_up(512).unwrap());
}

#[test]
fn format_spec_parsing() {
    assert_eq!(
        FormatSpec::parse("0x", false).unwrap(),
        FormatSpec { radix: 16, with_prefix: true, prepend0: false, uppercase: false, as_char: false }
    );
    assert_eq!(
        FormatSpec::parse("p0b", false).unwrap(),
        FormatSpec { radix: 2, with_prefix: true, prepend0: true, uppercase: false, as_char: false }
    );
    assert_eq!(
        FormatSpec::parse("0pX", false).unwrap(),
        FormatSpec { radix: 16, with_prefix: true, prepend0: true, uppercase: true, as_char: false }
    );
    assert_eq!(
        FormatSpec::parse("c", false).unwrap(),
        FormatSpec { radix: 0, with_prefix: false, prepend0: false, uppercase: false, as_char: true }
    );

    assert!(FormatSpec::parse("", false).is_err());
    assert!(FormatSpec::parse("0", false).is_err());
    assert!(FormatSpec::parse("p", false).is_err());
    assert!(FormatSpec::parse("00x", false).is_err());
    assert!(FormatSpec::parse("ppx", false).is_err());
    assert!(FormatSpec::parse("pc", false).is_err());
    assert!(FormatSpec::parse("z", false).is_err());
    assert!(FormatSpec::parse("xx", false).is_err());
}

#[test]
fn format_range_buffer_and_slices() {
    let mut buf = BincBuffer::new(BincBufferType::Integer, true, 32).unwrap();
    buf.set_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), 0x1234);

    assert_eq!("1234", buf.format_range(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), &FormatSpec::parse("x", false).unwrap()).unwrap());
    assert_eq!("0x00001234", buf.format_range(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), &FormatSpec::parse("p0x", false).unwrap()).unwrap());
    assert_eq!("123", buf.format_range(BitsIndexRange(BitIndex::IndexedBit(15), BitIndex::IndexedBit(4)), &FormatSpec::parse("x", false).unwrap()).unwrap());
    assert_eq!("000100100011", buf.format_range(BitsIndexRange(BitIndex::IndexedBit(15), BitIndex::IndexedBit(4)), &FormatSpec::parse("pb", false).unwrap()).unwrap());
    assert_eq!("'4'", buf.format_range(BitsIndexRange(BitIndex::IndexedBit(7), BitIndex::IndexedBit(0)), &FormatSpec::parse("c", false).unwrap()).unwrap());

    // Signed negative full buffer and sub-range
    buf.set_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), (-42i32) as u32 as u128);
    assert_eq!("-42", buf.format_range(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), &FormatSpec::parse("d", false).unwrap()).unwrap());
    assert_eq!("-0x2a", buf.format_range(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), &FormatSpec::parse("0x", false).unwrap()).unwrap());
    assert_eq!("255", buf.format_range(BitsIndexRange(BitIndex::IndexedBit(31), BitIndex::IndexedBit(24)), &FormatSpec::parse("d", false).unwrap()).unwrap());

    // Large unsigned value with prepend0 must not panic
    buf.convert(BincBufferType::Integer, false, 32);
    buf.set_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), u32::MAX as u128);
    assert_eq!("4294967295", buf.format_range(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), &FormatSpec::parse("pd", false).unwrap()).unwrap());
    assert_eq!("37777777777", buf.format_range(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit), &FormatSpec::parse("po", false).unwrap()).unwrap());

    // Out-of-bounds and inverted ranges return Err
    assert!(buf.format_range(BitsIndexRange(BitIndex::IndexedBit(32), BitIndex::IndexedBit(0)), &FormatSpec::parse("x", false).unwrap()).is_err());
    assert!(buf.format_range(BitsIndexRange(BitIndex::IndexedBit(3), BitIndex::IndexedBit(5)), &FormatSpec::parse("x", false).unwrap()).is_err());
}