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

use crate::buffer::{BincBuffer, BitsIndexRange, BitIndex};
use crate::operators::{Operator, OperationResult, operator_float_bits_width};
use crate::float::{FloatOp, Operand};
use crate::operators::operator_show_help;
use crate::operators::operator_assign;
use crate::operators::operator_sum;
use crate::operators::operator_sub;
use crate::operators::operator_mul;
use crate::operators::operator_div;
use crate::operators::operator_mod;
use crate::operators::operator_pow;
use crate::operators::operator_root;
use crate::operators::operator_xor;
use crate::operators::operator_and;
use crate::operators::operator_or;
use crate::operators::operator_not;
use crate::operators::operator_reverse;
use crate::operators::operator_random;
use crate::operators::operator_shuffle;
use crate::operators::operator_signed_shift_left;
use crate::operators::operator_signed_shift_right;
use crate::operators::operator_unsigned_shift_right;
use crate::operators::operator_unsigned_cyclic_shift_right;
use crate::operators::operator_unsigned_cyclic_shift_left;
use crate::operators::operator_int_bits_width;
use crate::operators::operator_count;
use crate::operators::operator_signed;
use crate::operators::operator_unsigned;
use crate::operators::operator_greater;
use crate::operators::operator_less;
use crate::operators::operator_equals;
use crate::operators::operator_swap;
use crate::operators::operator_negate;
use crate::operators::operator_undo;
use crate::operators::operator_redo;
use crate::operators::operator_printf;
use log::trace;
use std::iter::FromIterator;

#[derive(Debug)]
pub enum NamedAccess {
    Exponent,
    Fraction,
    Carry,
    None,
}

#[derive(Debug)]
pub enum LeftOperandSource {
    RangeSource(BitsIndexRange),
    NamedAccessSource(NamedAccess),
}

#[derive(Debug)]
pub enum RightOperandSource {
    RangeSource(BitsIndexRange),
    NamedAccessSource(NamedAccess),
    DirectSource(BincBuffer),
    FormatSource(String),
    Empty,
}

pub struct ParsingIterator {
    source: Vec<char>,
    offset: usize,
}

impl ParsingIterator {

    pub fn from(source_string: &str) -> Result<Self, &str> {
        let source: Vec<char> = source_string.chars().collect();
        // skip leading whitespaces
        let mut offset = 0;
        while offset < source.len() && (source[offset]).is_whitespace() {
            offset += 1;
        }
        Ok(Self { source, offset })
    }

    pub fn current(&self) -> Option<char> {
        if self.offset < self.source.len() {
            Some(self.source[self.offset])
        } else {
            None
        }
    }

    pub fn match_from_current(&self, sequence: &str) -> bool {
        let bytes: Vec<char> = sequence.chars().collect();
        for i in 0..sequence.len() {
            if self.offset + i >= self.source.len() || self.source[self.offset + i] != bytes[i] {
                trace!("match_from_current: no match");
                return false
            }
        }
        trace!("match_from_current: {}", sequence);
        true
    }

    pub fn next(&mut self) -> Option<char> {
        if self.offset < self.source.len() {
            self.offset += 1;
        }
        while self.offset < self.source.len() && (self.source[self.offset]).is_whitespace() {
            self.offset += 1;
        }
        self.current()
    }

    pub fn rewind(mut self, n: usize, skip_whitespaces: bool) -> Self {
        let mut skip_counter = 0;
        while self.offset < self.source.len() && skip_counter < n {
            self.offset += 1;
            if self.offset < self.source.len() && !(skip_whitespaces && (self.source[self.offset]).is_whitespace()) {
                skip_counter += 1;
            }
        }
        self
    }

    pub fn rewind_n(self, n: usize) -> Self {
        self.rewind(n, true)
    }
    pub fn rewind_n_include_whitespaces(self, n: usize) -> Self {
       self.rewind(n, false)
    }
    fn rest(&self) -> &[char] {
        &self.source[self.offset..]
    }
}

pub fn syntax_index(mut it: ParsingIterator) -> (ParsingIterator, Option<usize>) {
    let mut acc = 0usize;
    match it.current() {
        Some(c) => {
            if !('0'..='9').contains(&c) {
                return (it, None);
            }
        }
        None => return (it, None)
    }
    while let Some(c) = it.current() {
        match c {
            '0'..='9' => acc = acc * 10 + (c as usize - '0' as usize),
            _ => break
        }
        it.next();
    }
    (it, Some(acc))
}

fn syntax_range(it: ParsingIterator) -> (ParsingIterator, BitsIndexRange) {
    let (it_after_index, range_left_index) = match syntax_index(it) {
        (it, Some(i)) => (it, BitIndex::IndexedBit(i)),
        (it, None) => (it, BitIndex::HighestBit)
    };
    let (it_after_index, range_right_index) = if let Some(c) = it_after_index.current() {
        if c == ':' {
            match syntax_index(it_after_index.rewind_n(1)) {
                (it, Some(i)) => (it, BitIndex::IndexedBit(i)),
                (it, None) => (it, BitIndex::LowestBit)
            }
        } else if let (Some(']'), BitIndex::IndexedBit(_))  = (it_after_index.current(), range_left_index) {
            (it_after_index, range_left_index)
        } else {
            (it_after_index, BitIndex::LowestBit)
        }
    } else {
        (it_after_index, BitIndex::LowestBit)
    };
    trace!("syntax_range: resulting range ({:?}, {:?})", range_left_index, range_right_index);
    (it_after_index, BitsIndexRange(range_left_index, range_right_index))
}

fn syntax_accessor(it: ParsingIterator) -> Result<(ParsingIterator, Option<BitsIndexRange>), String> {
    trace!("syntax_accessor: {:?}", it.current());
    match it.current() {
        Some(c) => match c {
            '[' => {
                let (current_it, range) = syntax_range(it.rewind_n(1));
                if let Some(c) = current_it.current() {
                    if c == ']' {
                        Ok((current_it.rewind_n(1), Some(range)))
                    } else {
                        Err("Accessor [] is not closed with ']'".to_owned())
                    }
                } else {
                    Err("Command is not complete".to_owned())
                }
            }
            // TODO named ranges
            _ => Ok((it, None))
        }
        None => Ok((it, None))
    }
}

fn syntax_letter(it: ParsingIterator) -> Result<(ParsingIterator, RightOperandSource), String> {
    trace!("syntax_letter: {:?}", it.current());
    match it.current() {
        Some(c) => match c {
            '\'' => {
                // TODO support for emojis, which take more then 1 byte, need to check
                //  if the char ' is a part of emoji
                // TODO add support for unicode literals like '\x03BB' or '\u1132'
                let current_it = it.rewind_n_include_whitespaces(1);
                if let Some(c) = current_it.current() {
                    let number = BincBuffer::from_char(c).unwrap();
                    let current_it = current_it.rewind_n(1);
                    if let Some(c) = current_it.current() {
                        if c == '\'' {
                            Ok((current_it.rewind_n(1), RightOperandSource::DirectSource(number)))
                        } else {
                            Err("Letter is not closed with '\\'', only one letter allowed".to_owned())
                        }
                    } else {
                        Err("Command is not complete".to_owned())
                    }
                } else {
                    Err("Letter expected but no characters found".to_owned())
                }
            }
            _ => Err("Given input is not a letter literal".to_owned())
        }
        None => Err("No letter present in command as right operand".to_owned())
    }
}

enum ParsedOperator {
    Numeric(Operator, FloatOp),
    Value(Operator),
    Format(Operator),
}

fn syntax_operator(it: ParsingIterator) -> (ParsingIterator, Option<ParsedOperator>) {
    trace!("syntax_operator: rest {:?}", it.rest());
    match it.current() {
        Some('u') if it.match_from_current("unsigned") => (it.rewind_n(8), Some(ParsedOperator::Value(operator_unsigned as Operator))),
        Some('s') if it.match_from_current("signed") => (it.rewind_n(6), Some(ParsedOperator::Value(operator_signed as Operator))),
        Some('p') if it.match_from_current("printf") => (it.rewind_n(6), Some(ParsedOperator::Format(operator_printf as Operator))),
        Some('h') if it.match_from_current("help") => (it.rewind_n(4), Some(ParsedOperator::Value(operator_show_help as Operator))),
        Some('u') if it.match_from_current("undo") => (it.rewind_n(4), Some(ParsedOperator::Value(operator_undo as Operator))),
        Some('r') if it.match_from_current("redo") => (it.rewind_n(4), Some(ParsedOperator::Value(operator_redo as Operator))),
        Some('r') if it.match_from_current("root") => (it.rewind_n(4), Some(ParsedOperator::Numeric(operator_root, FloatOp::Root))),
        Some('r') if it.match_from_current("rnd") => (it.rewind_n(3), Some(ParsedOperator::Value(operator_random as Operator))),
        Some('s') if it.match_from_current("shf") => (it.rewind_n(3), Some(ParsedOperator::Value(operator_shuffle as Operator))),
        Some('r') if it.match_from_current("rev") => (it.rewind_n(3), Some(ParsedOperator::Value(operator_reverse as Operator))),
        Some('c') if it.match_from_current("cnt") => (it.rewind_n(3), Some(ParsedOperator::Value(operator_count as Operator))),
        Some('f') if it.match_from_current("float") => (it.rewind_n(5), Some(ParsedOperator::Format(operator_float_bits_width))),
        Some('i') if it.match_from_current("int") => (it.rewind_n(3), Some(ParsedOperator::Value(operator_int_bits_width as Operator))),
        Some('p') if it.match_from_current("pow") => (it.rewind_n(3), Some(ParsedOperator::Numeric(operator_pow, FloatOp::Pow))),
        Some('~') if it.match_from_current("~>>") => (it.rewind_n(3), Some(ParsedOperator::Value(operator_unsigned_cyclic_shift_right as Operator))),
        Some('<') if it.match_from_current("<<~") => (it.rewind_n(3), Some(ParsedOperator::Value(operator_unsigned_cyclic_shift_left as Operator))),
        Some('>') if it.match_from_current(">>>") => (it.rewind_n(3), Some(ParsedOperator::Value(operator_unsigned_shift_right as Operator))),
        Some('<') if it.match_from_current("<>") => (it.rewind_n(2), Some(ParsedOperator::Value(operator_swap as Operator))),
        Some('>') if it.match_from_current(">>") => (it.rewind_n(2), Some(ParsedOperator::Value(operator_signed_shift_right as Operator))),
        Some('<') if it.match_from_current("<<") => (it.rewind_n(2), Some(ParsedOperator::Value(operator_signed_shift_left as Operator))),
        Some('=') if it.match_from_current("==") => (it.rewind_n(2), Some(ParsedOperator::Numeric(operator_equals, FloatOp::Equal))),
        Some('?') => (it.rewind_n(1), Some(ParsedOperator::Value(operator_show_help as Operator))),
        Some('=') => (it.rewind_n(1), Some(ParsedOperator::Numeric(operator_assign, FloatOp::Assign))),
        Some('+') => (it.rewind_n(1), Some(ParsedOperator::Numeric(operator_sum, FloatOp::Add))),
        Some('-') => (it.rewind_n(1), Some(ParsedOperator::Numeric(operator_sub, FloatOp::Sub))),
        Some('*') => (it.rewind_n(1), Some(ParsedOperator::Numeric(operator_mul, FloatOp::Mul))),
        Some('/') => (it.rewind_n(1), Some(ParsedOperator::Numeric(operator_div, FloatOp::Div))),
        Some('%') => (it.rewind_n(1), Some(ParsedOperator::Numeric(operator_mod, FloatOp::Rem))),
        Some('>') => (it.rewind_n(1), Some(ParsedOperator::Numeric(operator_greater, FloatOp::Greater))),
        Some('<') => (it.rewind_n(1), Some(ParsedOperator::Numeric(operator_less, FloatOp::Less))),
        Some('^') => (it.rewind_n(1), Some(ParsedOperator::Value(operator_xor as Operator))),
        Some('&') => (it.rewind_n(1), Some(ParsedOperator::Value(operator_and as Operator))),
        Some('|') => (it.rewind_n(1), Some(ParsedOperator::Value(operator_or as Operator))),
        Some('~') => (it.rewind_n(1), Some(ParsedOperator::Value(operator_not as Operator))),
        Some('!') => (it.rewind_n(1), Some(ParsedOperator::Value(operator_negate as Operator))),
        _ => (it, None)
    }
}

fn syntax_format(mut it: ParsingIterator) -> Result<(ParsingIterator, RightOperandSource), String> {
    trace!("syntax_format: with current symbol '{:?}'", it.current());
    let mut format = String::new();
    while let Some(c) = it.current() {
        if c.is_ascii_alphanumeric() {
            format.push(c);
            it.next();
        } else {
            break;
        }
    }
    if format.is_empty() {
        Ok((it, RightOperandSource::Empty))
    } else {
        Ok((it, RightOperandSource::FormatSource(format)))
    }
}

fn syntax_negative_number(it: ParsingIterator) -> Result<(ParsingIterator, RightOperandSource), String> {
    match it.current() {
        Some(c) => match c {
            '1'..='9' => syntax_number(it, 10, true),
            '0' => syntax_radix_number(it.rewind_n(1), true),
            _ => Err("Bad number syntax".to_owned())
        }
        None => Err("Bad negative number syntax".to_owned())
    }
}

// TODO refactor number parsing
fn syntax_rvalue(it: ParsingIterator) -> Result<(ParsingIterator, RightOperandSource), String> {
    trace!("syntax_rvalue: with current symbol '{:?}'", it.current());
    match it.current() {
        Some(c) => match c {
            '[' => match syntax_accessor(it) {
                Ok((it, Some(ops))) => Ok((it, RightOperandSource::RangeSource(ops))),
                Ok((_, None)) => Err("Range access in right value must be correct".to_owned()),
                Err(message) => Err(message)
            },
            '1'..='9' => syntax_number(it, 10, false),
            '0' => syntax_radix_number(it.rewind_n(1), false),
            '-' => syntax_negative_number(it.rewind_n(1)),
            '\'' => syntax_letter(it),
            _ => Err(format!("number or range had been expected, but '{}' was found", String::from_iter(it.rest())).to_owned())
        }
        None => Ok((it, RightOperandSource::Empty))
    }
}

fn syntax_radix_number(it: ParsingIterator, is_negative: bool) -> Result<(ParsingIterator, RightOperandSource), String> {
    trace!("syntax_radix_number: with current symbol '{:?}'", it.current());
    match it.current() {
        Some(c) => match c {
            'b' | 'B' => syntax_number(it.rewind_n(1), 2, is_negative),
            'o' | 'O' => syntax_number(it.rewind_n(1), 8, is_negative),
            'd' | 'D' => syntax_number(it.rewind_n(1), 10, is_negative),
            'h' | 'H' | 'x' | 'X' => syntax_number(it.rewind_n(1), 16, is_negative),
            '(' =>
                if let (it_after_arbitrary_radix, Some(radix)) = syntax_index(it.rewind_n(1)) {
                    match it_after_arbitrary_radix.current() {
                        Some(')') => {
                            if radix > 37 { // length('0'..='9') + length('a'..='z')
                                return Err(format!("Arbitrary radix is too big - {}, must be small enough to write numbers in it with '0'..'9' + 'a'..'z'", { radix }))
                            }
                            syntax_number(it_after_arbitrary_radix.rewind_n(1), radix as u32, is_negative)
                        }
                        _ => Err("Arbitrary radix must be closed with ')'".to_owned())
                    }
                } else {
                    Err("Arbitrary radix must not be empty".to_owned())
                }
            _ => Err(format!("Bad radix letter '{}'", c))
        },
        None => Ok((it, RightOperandSource::DirectSource(BincBuffer::from_str("0", 10).unwrap())))
    }
}

fn syntax_number(mut it: ParsingIterator, radix: u32, is_negative: bool) -> Result<(ParsingIterator, RightOperandSource), String> {
    trace!("syntax_number: with current symbol {:?}, radix {}", it.current(), radix);
    let mut number_literal = String::with_capacity(64);
    if is_negative {
        number_literal.push('-')
    }
    while let Some(c) = it.current() {
        match c {
            '0'..='9' => number_literal.push(c),
            'a'..='f' | 'A'..='F' => number_literal.push(c),
            _ => break
        }
        it.next();
    }
    trace!("syntax_number: number literal '{}'", number_literal);
    match BincBuffer::from_str(&number_literal, radix) {
        Ok(number) => Ok((it, RightOperandSource::DirectSource(number))),
        Err(message) => Err(message)
    }
}

pub enum Command {
    Regular(Operator, LeftOperandSource, RightOperandSource),
    Float(FloatOp, Operand),
}

impl Command {
    pub fn execute(self, buffer: &mut BincBuffer) -> OperationResult {
        match self {
            Command::Regular(op, left, right) => op(buffer, left, right),
            Command::Float(op, operand) => op.execute(buffer, operand),
        }
    }
}

// Keep the sign of zero and parse decimal literals at the target precision.
// Other bases, ranges and character literals still use syntax_rvalue.
fn float_operand(it: &ParsingIterator, in_float_mode: bool) -> Option<Operand> {
    let text: String = it.rest().iter().filter(|c| !c.is_whitespace()).collect();
    let digits = text.trim_start_matches(&['-', '+'][..]);
    match digits.as_bytes() {
        [b'[' | b'\'', ..] => return None,
        [b'0', b'x' | b'X' | b'b' | b'B' | b'o' | b'O' | b'h' | b'H' | b'(', ..] => return None,
        _ => {}
    }
    if !in_float_mode && !digits.contains(&['.', 'e', 'E'][..])
        && !digits.eq_ignore_ascii_case("inf") && !digits.eq_ignore_ascii_case("nan") {
        return None;
    }
    if text.is_empty() {
        return Some(Operand::Default);
    }
    if digits.len() > 2 && (digits.starts_with("0d") || digits.starts_with("0D")) {
        let sign = &text[..text.len() - digits.len()];
        return Some(Operand::Literal(format!("{}{}", sign, &digits[2..])));
    }
    Some(Operand::Literal(text))
}

pub fn parse(cmd: &str, buffer: &BincBuffer) -> Result<Command, String> {
    trace!("parse: command '{}'", cmd);
    let it = ParsingIterator::from(cmd).map_err(|msg| msg.to_owned())?;
    let (it, range) = syntax_accessor(it)?;
    let range = range.unwrap_or(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit));
    buffer.check_range(range)?;
    let (it, op) = syntax_operator(it);
    let op = op.unwrap_or(ParsedOperator::Numeric(operator_assign, FloatOp::Assign));

    if let ParsedOperator::Numeric(_, float_op) = op {
        if buffer.is_full_range(range) {
            if let Some(value) = float_operand(&it, buffer.is_float()) {
                return Ok(Command::Float(float_op, value));
            }
        }
    }

    let (it, right) = match op {
        ParsedOperator::Format(_) => syntax_format(it)?,
        _ => syntax_rvalue(it)?,
    };
    if it.current().is_some() {
        return Err(format!("Could not parse all symbols in command, left '{}'", String::from_iter(it.rest())));
    }
    if let RightOperandSource::RangeSource(source) = right {
        buffer.check_range(source)?;
    }
    let handler = match op {
        // Non-decimal assignments write raw bits, including NaN payloads.
        ParsedOperator::Numeric(_, float_op) if float_op != FloatOp::Assign &&
                buffer.is_float() && buffer.is_full_range(range) => {
            let value = match right {
                RightOperandSource::RangeSource(source) if buffer.is_full_range(source) => Operand::Current,
                RightOperandSource::RangeSource(source) => Operand::Literal(buffer.get_bits(source).to_string()),
                RightOperandSource::DirectSource(number) => Operand::Literal(number.to_string(10, false, false)),
                _ => return Err("Expected a number or range".to_owned()),
            };
            return Ok(Command::Float(float_op, value));
        }
        ParsedOperator::Numeric(handler, _) | ParsedOperator::Format(handler) | ParsedOperator::Value(handler) => handler,
    };
    Ok(Command::Regular(handler, LeftOperandSource::RangeSource(range), right))
}

#[test]
fn parsing_iterator_from_non_ascii() {
    ParsingIterator::from("これは変な文です").unwrap();
}

#[test]
fn parsing_iterator_from() {
    let mut it = ParsingIterator::from("").unwrap();
    assert_eq!(0, it.offset);
    match it.current() {
        None => {}, // success
        _ => panic!("next value for iterator with empty string must be None")
    }
    assert_eq!(0, it.offset);
    match it.next() {
        None => {}, // success
        _ => panic!("next value for iterator with empty string must be None")
    }
    assert_eq!(0, it.offset);

    let mut it = ParsingIterator::from("abc").unwrap();
    assert_eq!(0, it.offset);
    match it.current() {
        Some('a') => {}, // success
        Some(_) => panic!("current value of fresh iterator must be the first letter in source string"),
        None => panic!("current value of fresh iterator with non-empty string must be Some letter")
    }
    match it.next() {
        Some('b') => {}, // success
        x => panic!("next value for iterator with empty string must be Some letter, was {:?}, index {}", x, it.offset)
    }
    assert_eq!(1, it.offset);
}

#[test]
fn parsing_iterator_match_from_current() {
    let mut it = ParsingIterator::from("abc").unwrap();
    assert_eq!(0, it.offset);
    assert!(it.match_from_current("a"));
    assert!(it.match_from_current("ab"));
    assert!(it.match_from_current("abc"));

    assert_eq!(Some('b'), it.next());
    assert_eq!(Some('b'), it.current());

    assert!(!it.match_from_current("a"));
    assert!(it.match_from_current("b"));
    assert!(it.match_from_current("bc"));

    assert_eq!(Some('c'), it.next());
    assert_eq!(Some('c'), it.current());

    assert!(!it.match_from_current("b"));
    assert!(it.match_from_current("c"));

    assert_eq!(None, it.next());
    assert_eq!(None, it.current());
    assert!(!it.match_from_current("c"));
    assert!(!it.match_from_current("abc"));

    let it = ParsingIterator::from(">> 2").unwrap();
    assert!(it.match_from_current(">>"));
    assert!(!it.match_from_current(">>>"));
}

#[test]
fn parsing_iterator_skip_whitespaces() {
    let mut it = ParsingIterator::from("   ").unwrap();
    assert_eq!(None, it.current());
    assert_eq!(None, it.next());

    let mut it = ParsingIterator::from("  a  ").unwrap();
    assert_eq!(Some('a'), it.current());
    assert_eq!(None, it.next());

    let mut it = ParsingIterator::from(" 12\t 3  ").unwrap();
    assert!(!it.match_from_current("123"));

    while let Some(c) = it.current() {
        assert_ne!(' ', c);
        assert_ne!('\t', c);
        it.next();
    }

    let mut it = ParsingIterator::from(" 12\t 3  ").unwrap();
    assert_ne!(Some(' '), it.current());
    while let Some(c) = it.next() {
        assert_ne!(' ', c);
        assert_ne!('\t', c);
    }
    let it = ParsingIterator::from(" 12\t 3abc").unwrap();
    let it = it.rewind_n(3);
    assert_eq!(6, it.offset);
    assert!(it.match_from_current("abc"));

    let mut it = ParsingIterator::from(" \t[ 0 ]   =  1").unwrap();
    let pat = "[0]=1".as_bytes();
    assert_eq!(Some(*pat.first().unwrap() as char), it.current());
    for i in 1..pat.len() {
        it = it.rewind_n(1);
        assert_eq!(Some(pat[i] as char), it.current());
    }
}

#[test]
fn syntax_index_test() {
    match syntax_index(ParsingIterator::from("").unwrap()) {
        (_, Some(_)) => panic!("syntax_index() must return no value if source string was empty"),
        (it, None) if it.current() == None => (), // success
        _ => panic!("syntax_index() must exhaust iterator with empty string")
    }
    match syntax_index(ParsingIterator::from("0").unwrap()) {
        (it, Some(parsed)) if it.current() == None => assert_eq!(0, parsed),
        (_, None) => panic!("syntax_index() must parse 0"),
        _ => panic!("syntax_index() must exhaust iterator with string containing one number")
    }
    match syntax_index(ParsingIterator::from(&usize::MAX.to_string()).unwrap()) {
        (it, Some(parsed)) if it.current() == None => assert_eq!(usize::MAX, parsed),
        (_, None) => panic!("syntax_index() must parse usize::MAX"),
        _ => panic!("syntax_index() must exhaust iterator with empty string")
    }
    let test_string = "a1fasd";
    match syntax_index(ParsingIterator::from(test_string).unwrap()) {
        (_, Some(_)) => panic!("syntax_index() must return no value if source string has no leading digits"),
        (mut it, None) => {
            let mut count = 0;
            while let Some(_) = it.next() {
                count += 1;
            }
            assert_eq!(test_string.len() - 1, count);
        }
    }
    match syntax_index(ParsingIterator::from("123adf").unwrap()) {
        (mut it, Some(parsed)) => {
            assert_eq!(123, parsed);
            assert_eq!(Some('a'), it.current());
            let mut count = 0;
            while let Some(_) = it.next() {
                count += 1;
            }
            assert_eq!("adf".len() - 1, count);
        },
        (_, None) => panic!("syntax_index() must return value if source string has leading digits")
    }
}

#[test]
fn syntax_letter_test() {
    match syntax_letter(ParsingIterator::from("'a'").unwrap()) {
        Ok((it, right_operand_source)) => {
            if let Some(_) = it.current() {
                panic!("syntax_letter() did not parse the whole string to the end")
            }
            match right_operand_source {
                RightOperandSource::DirectSource(n) => {
                    assert_eq!(0b01100001u128, n.get_bits(BitsIndexRange(BitIndex::HighestBit, BitIndex::LowestBit)))
                }
                _ => panic!("syntax_letter() returned not a DirectSource")
            }
        }
        Err(_) => panic!("syntax_letter() failed to parse letter literal")
    }

    match syntax_letter(ParsingIterator::from("'aa'").unwrap()) {
        Ok((_, _)) => {
            panic!("syntax_letter() failed to detect that there are several chars")
        }
        Err(_) => {} // OK
    }

    match syntax_letter(ParsingIterator::from("''").unwrap()) {
        Ok((_, _)) => {
            panic!("syntax_letter() failed to detect that there are no chars")
        }
        Err(_) => {} // OK
    }

    match syntax_letter(ParsingIterator::from("  ' '  ").unwrap()) {
        Ok((_, RightOperandSource::DirectSource(number))) => {
            if !number.to_string_as_char().eq("' '") {
                panic!("syntax_letter() cannot parse space character literal")
            }
        }
        Ok((_, _)) => {
            panic!("syntax_letter() wrong parsing")
        }
        Err(_) => {
            panic!("syntax_letter() failed to detect that there are several chars")
        }
    }
}

#[test]
fn syntax_accessor_test() {
    match syntax_accessor(ParsingIterator::from("[]").unwrap()) {
        Ok((_, Some(range))) => {
            if !(range.0 == BitIndex::HighestBit && range.1 == BitIndex::LowestBit) {
                panic!("syntax_accessor() parses wrong range, got {:?}", range)
            }
        }
        Ok(_) => panic!("syntax_accessor() cannot parse [] properly"),
        Err(_) => panic!("syntax_accessor() cannot parse")
    }

    match syntax_accessor(ParsingIterator::from("[:]").unwrap()) {
        Ok((_, Some(range))) => {
            if !(range.0 == BitIndex::HighestBit && range.1 == BitIndex::LowestBit) {
                panic!("syntax_accessor() parses wrong range")
            }
        }
        Ok(_) => panic!("syntax_accessor() cannot parse [:] properly"),
        Err(_) => panic!("syntax_accessor() cannot parse")
    }

    match syntax_accessor(ParsingIterator::from("[4]").unwrap()) {
        Ok((_, Some(BitsIndexRange(BitIndex::IndexedBit(left), BitIndex::IndexedBit(right))))) => {
            if !(left == 4 && right == 4) {
                panic!("syntax_accessor() parses wrong range")
            }
        }
        Ok(_) => panic!("syntax_accessor() cannot parse [i] properly"),
        Err(_) => panic!("syntax_accessor() cannot parse")
    }

    match syntax_accessor(ParsingIterator::from("[3:5]").unwrap()) {
        Ok((_, Some(BitsIndexRange(BitIndex::IndexedBit(left), BitIndex::IndexedBit(right))))) => {
            if !(left == 3 && right == 5) {
                panic!("syntax_accessor() parses wrong range")
            }
        }
        Ok(_) => panic!("syntax_accessor() cannot parse [i:j] properly"),
        Err(_) => panic!("syntax_accessor() cannot parse")
    }

    match syntax_accessor(ParsingIterator::from("[3:]").unwrap()) {
        Ok((_, Some(BitsIndexRange(BitIndex::IndexedBit(left), BitIndex::LowestBit)))) => {
            if !(left == 3) {
                panic!("syntax_accessor() parses wrong range")
            }
        }
        Ok(_) => panic!("syntax_accessor() cannot parse [i:] properly"),
        Err(_) => panic!("syntax_accessor() cannot parse")
    }

    match syntax_accessor(ParsingIterator::from("[:5]").unwrap()) {
        Ok((_, Some(BitsIndexRange(BitIndex::HighestBit, BitIndex::IndexedBit(right))))) => {
            if !(right == 5) {
                panic!("syntax_accessor() parses wrong range")
            }
        }
        Ok(_) => panic!("syntax_accessor() cannot parse [:j] properly"),
        Err(_) => panic!("syntax_accessor() cannot parse")
    }
}

#[test]
fn syntax_printf_test() {
    let mut buf = BincBuffer::from_str("1234", 16).unwrap();
    buf.convert(crate::buffer::BincBufferType::Integer, true, 32);

    let cmd = parse("[15:4] printf 0x", &buf).unwrap();
    let res = cmd.execute(&mut buf).unwrap();
    assert_eq!(res.1, Some("0x123".to_owned()));

    let cmd = parse("printf", &buf).unwrap();
    assert!(cmd.execute(&mut buf).is_err());

    assert!(parse("printf x + 1", &buf).is_err());
}
