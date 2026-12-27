// brooks, Copyright 2026, Will Hawkins
//
// This file is part of brooks.

// This file is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program. If not, see <https://www.gnu.org/licenses/>.

//! The ABI of a MEL ISA program.

use std::fmt::{Debug, Display};
use std::marker::PhantomData;

#[derive(Debug, Clone)]
pub enum OperandTypedValue<L: Layout> {
    Integer(i64),
    StringRef(L::MemoryReference),
    IdentifierRef(L::MemoryReference),
}

impl<L: Layout> Display for OperandTypedValue<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OperandTypedValue::Integer(s) => write!(f, "Integer: {s}"),
            OperandTypedValue::IdentifierRef(s) => write!(f, "Identifier reference {s}"),
            OperandTypedValue::StringRef(sr) => write!(f, "String Reference: {sr}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Operand<L: Layout> {
    pub value: OperandTypedValue<L>,
}

impl<L: Layout> Display for Operand<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.value)
    }
}

#[derive(Debug, Clone)]
pub enum Operator {
    Push,
    Read,
    IntegerAdd,
}

impl Display for Operator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Operator::Push => write!(f, "Push"),
            Operator::Read => write!(f, "Read"),
            Operator::IntegerAdd => write!(f, "Integer Add"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Instruction<L: Layout> {
    pub opcode: Operator,
    pub operand: Option<Operand<L>>,
}

impl<L: Layout> Display for Instruction<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.operand {
            Some(operand) => write!(f, "{}: {}", self.opcode, operand),
            None => write!(f, "{}", self.opcode),
        }
    }
}

pub trait Abi: Debug + Default + Clone {}

pub trait LayoutReference: Debug + Display + Clone {
    type Native;
    fn to_native(&self) -> Self::Native;
}

pub trait Layout: Debug + Default + Clone {
    type MemoryReference: LayoutReference;
}

#[derive(Debug, Clone)]
pub struct Program<A: Abi, L: Layout> {
    _a: PhantomData<A>,
    ops: Vec<Instruction<L>>,
}

impl<A: Abi, L: Layout> Program<A, L> {
    #[allow(clippy::should_implement_trait)]
    pub fn add(&self, insn: Instruction<L>) -> Self {
        let mut s = self.clone();
        s.ops.push(insn);
        s
    }
}

impl<A: Abi, L: Layout> Default for Program<A, L> {
    fn default() -> Self {
        Self {
            _a: Default::default(),
            ops: vec![],
        }
    }
}

impl<A: Abi, L: Layout> Display for Program<A, L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (idx, insn) in self.ops.iter().enumerate() {
            if idx != 0 {
                writeln!(f)?;
            }
            write!(f, "{insn}")?;
        }

        Ok(())
    }
}
