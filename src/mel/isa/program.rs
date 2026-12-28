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

#[derive(Debug, Clone)]
pub enum OperandTypedValue<'a, L: Layout + 'a> {
    Integer(i64),
    StringRef(L::MemoryReference<'a>),
    IdentifierRef(L::MemoryReference<'a>),
}

impl<L: Layout> Display for OperandTypedValue<'_, L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OperandTypedValue::Integer(s) => write!(f, "Integer: {s}"),
            OperandTypedValue::IdentifierRef(s) => write!(f, "Identifier reference {s}"),
            OperandTypedValue::StringRef(sr) => write!(f, "String Reference: {sr}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Operand<'a, L: Layout + 'a> {
    pub value: OperandTypedValue<'a, L>,
}

impl<L: Layout> Display for Operand<'_, L> {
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
pub struct Instruction<'a, L: Layout + 'a> {
    pub opcode: Operator,
    pub operand: Option<Operand<'a, L>>,
}

impl<L: Layout> Display for Instruction<'_, L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.operand {
            Some(operand) => write!(f, "{}: {}", self.opcode, operand),
            None => write!(f, "{}", self.opcode),
        }
    }
}

pub trait LayoutReference: Debug + Display + Clone {
    type Native;
    fn to_native(&self) -> Self::Native;
}

pub trait Layout: Debug + Default + Clone {
    type MemoryReference<'a>: LayoutReference
    where
        Self: 'a;
}

pub trait Abi: Debug + Default + Clone {
    type Layout: Layout;
}

#[derive(Debug, Clone)]
pub struct Program<'a, A: Abi> {
    pub layout: &'a A::Layout,
    pub ops: Vec<Instruction<'a, A::Layout>>,
}

impl<'a, A: Abi> Program<'a, A> {
    #[allow(clippy::should_implement_trait)]
    pub fn add(&self, insn: Instruction<'a, A::Layout>) -> Self {
        let mut s = self.clone();
        s.ops.push(insn);
        s
    }
}

impl<'a, A: Abi> Display for Program<'a, A> {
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
