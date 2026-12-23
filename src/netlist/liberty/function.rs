//! The Boolean expressions of Liberty: `function`, `next_state` and others.
//!
//! From the strongest to the weakest: `!a` and `a'`, then `a^b`, then `a&b`,
//! `a*b` and `a b`, then `a|b` and `a+b`. XOR is stronger than AND, unlike in C
//! and Verilog.

use std::{iter::Peekable, str::CharIndices};

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    op::Op,
    utils::apint::APInt,
    value::Value,
};

use crate::{hw::ConstantOp, netlist::PinKind, synth::AndInvOp};

/// The deepest that parentheses may be nested.
const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Expr {
    Constant(bool),
    Name(String),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Xor(Vec<Expr>),
}

impl Expr {
    pub fn parse(text: &str) -> Result<Expr, String> {
        let mut p = Parser {
            text,
            chars: text.char_indices().peekable(),
            depth: 0,
        };
        let expr = p.or()?;
        match p.next_char() {
            None => Ok(expr),
            Some(c) => Err(format!("unexpected '{c}' in '{text}'")),
        }
    }

    /// The name, and whether it is inverted, if this is only that.
    pub fn literal(&self) -> Option<(&str, bool)> {
        match self {
            Expr::Name(name) => Some((name, false)),
            Expr::Not(inner) => match inner.as_ref() {
                Expr::Name(name) => Some((name, true)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The first name for which `known` is false.
    pub fn unknown_name(&self, known: &dyn Fn(&str) -> bool) -> Option<&str> {
        match self {
            Expr::Constant(_) => None,
            Expr::Name(name) => (!known(name)).then_some(name),
            Expr::Not(inner) => inner.unknown_name(known),
            Expr::And(parts) | Expr::Or(parts) | Expr::Xor(parts) => {
                parts.iter().find_map(|p| p.unknown_name(known))
            }
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    chars: Peekable<CharIndices<'a>>,
    depth: usize,
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '[' | ']')
}

/// One operand alone, or the operation on all of them.
fn combine(first: Expr, mut rest: Vec<Expr>, operation: fn(Vec<Expr>) -> Expr) -> Expr {
    if rest.is_empty() {
        return first;
    }
    rest.insert(0, first);
    operation(rest)
}

fn invert(expr: Expr) -> Expr {
    match expr {
        Expr::Not(inner) => *inner,
        Expr::Constant(value) => Expr::Constant(!value),
        other => Expr::Not(Box::new(other)),
    }
}

impl Parser<'_> {
    /// The next character that is not a space, without taking it.
    fn next_char(&mut self) -> Option<char> {
        while self.chars.next_if(|(_, c)| c.is_whitespace()).is_some() {}
        self.chars.peek().map(|(_, c)| *c)
    }

    fn eat(&mut self, any: &str) -> bool {
        let found = self.next_char().is_some_and(|c| any.contains(c));
        if found {
            self.chars.next();
        }
        found
    }

    fn or(&mut self) -> Result<Expr, String> {
        let first = self.and()?;
        let mut rest = vec![];
        while self.eat("|+") {
            rest.push(self.and()?);
        }
        Ok(combine(first, rest, Expr::Or))
    }

    fn and(&mut self) -> Result<Expr, String> {
        let first = self.xor()?;
        let mut rest = vec![];
        // Two operands without an operator between them are an AND too.
        while self.eat("&*")
            || self
                .next_char()
                .is_some_and(|c| is_name(c) || matches!(c, '!' | '('))
        {
            rest.push(self.xor()?);
        }
        Ok(combine(first, rest, Expr::And))
    }

    fn xor(&mut self) -> Result<Expr, String> {
        let first = self.unary()?;
        let mut rest = vec![];
        while self.eat("^") {
            rest.push(self.unary()?);
        }
        Ok(combine(first, rest, Expr::Xor))
    }

    fn unary(&mut self) -> Result<Expr, String> {
        let mut inverted = false;
        while self.eat("!") {
            inverted = !inverted;
        }
        let expr = self.operand()?;
        while self.eat("'") {
            inverted = !inverted;
        }
        Ok(if inverted { invert(expr) } else { expr })
    }

    fn operand(&mut self) -> Result<Expr, String> {
        if self.eat("(") {
            self.depth = self.depth.saturating_add(1);
            if self.depth > MAX_DEPTH {
                return Err("the parentheses are nested too deeply".into());
            }
            let inner = self.or()?;
            if !self.eat(")") {
                return Err(format!("a ')' is missing in '{}'", self.text));
            }
            self.depth = self.depth.saturating_sub(1);
            return Ok(inner);
        }
        self.next_char();
        let mut name = String::new();
        while let Some((_, c)) = self.chars.next_if(|(_, c)| is_name(*c)) {
            name.push(c);
        }
        match name.as_str() {
            "" => Err(match self.next_char() {
                Some(c) => format!("unexpected '{c}' in '{}'", self.text),
                None => format!("an operand is missing in '{}'", self.text),
            }),
            "0" => Ok(Expr::Constant(false)),
            "1" => Ok(Expr::Constant(true)),
            _ => Ok(Expr::Name(name)),
        }
    }
}

/// A constant, or a value that may be inverted.
#[derive(Clone, Copy)]
pub(super) enum Signal {
    Constant(bool),
    Literal(Value, bool),
}

impl Signal {
    fn invert(self) -> Self {
        match self {
            Signal::Constant(value) => Signal::Constant(!value),
            Signal::Literal(value, inverted) => Signal::Literal(value, !inverted),
        }
    }
}

/// Appends the logic of expressions to a block.
pub(super) struct Builder<'a> {
    pub ctx: &'a mut Context,
    pub block: Ptr<BasicBlock>,
    /// What each name stands for.
    pub names: Vec<(String, Signal)>,
}

impl Builder<'_> {
    /// Build `expr`, and return its value.
    pub fn build(&mut self, expr: &Expr) -> Result<Value, String> {
        let signal = self.signal(expr)?;
        Ok(match signal {
            Signal::Literal(value, false) => value,
            Signal::Literal(value, true) => self.and_inv(&[(value, true)]),
            Signal::Constant(value) => {
                let i1 = IntegerType::get(self.ctx, 1, Signedness::Signless);
                let value = APInt::from_u32(u32::from(value), core::num::NonZero::<usize>::MIN);
                let op = ConstantOp::new(self.ctx, IntegerAttr::new(i1, value));
                op.get_operation().insert_at_back(self.block, self.ctx);
                op.result(self.ctx)
            }
        })
    }

    fn signal(&mut self, expr: &Expr) -> Result<Signal, String> {
        Ok(match expr {
            Expr::Constant(value) => Signal::Constant(*value),
            Expr::Name(name) => {
                let found = self.names.iter().find(|(n, _)| n == name);
                let (_, signal) = found.ok_or_else(|| format!("'{name}' is not known"))?;
                *signal
            }
            Expr::Not(inner) => self.signal(inner)?.invert(),
            Expr::And(parts) => {
                let parts = self.signals(parts)?;
                self.and(parts)
            }
            Expr::Or(parts) => {
                let parts = self.signals(parts)?;
                self.and(parts.into_iter().map(Signal::invert).collect())
                    .invert()
            }
            Expr::Xor(parts) => {
                let parts = self.signals(parts)?.into_iter();
                parts.fold(Signal::Constant(false), |a, b| self.xor(a, b))
            }
        })
    }

    fn signals(&mut self, parts: &[Expr]) -> Result<Vec<Signal>, String> {
        parts.iter().map(|p| self.signal(p)).collect()
    }

    fn and(&mut self, parts: Vec<Signal>) -> Signal {
        let mut literals = vec![];
        for part in parts {
            match part {
                Signal::Constant(false) => return Signal::Constant(false),
                Signal::Constant(true) => {}
                Signal::Literal(value, inverted) => literals.push((value, inverted)),
            }
        }
        match literals.as_slice() {
            [] => Signal::Constant(true),
            [(value, inverted)] => Signal::Literal(*value, *inverted),
            _ => Signal::Literal(self.and_inv(&literals), false),
        }
    }

    fn xor(&mut self, a: Signal, b: Signal) -> Signal {
        match (a, b) {
            (Signal::Constant(false), x) | (x, Signal::Constant(false)) => x,
            (Signal::Constant(true), x) | (x, Signal::Constant(true)) => x.invert(),
            _ => {
                let only_a = self.and(vec![a, b.invert()]);
                let only_b = self.and(vec![a.invert(), b]);
                self.and(vec![only_a.invert(), only_b.invert()]).invert()
            }
        }
    }

    fn and_inv(&mut self, literals: &[(Value, bool)]) -> Value {
        let i1 = PinKind::Data.net_type(self.ctx);
        let op = AndInvOp::new(self.ctx, literals, i1);
        op.get_operation().insert_at_back(self.block, self.ctx);
        op.result(self.ctx)
    }
}
