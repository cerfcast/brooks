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

//! Version 1 of the MEL ISA program ABI.

use std::{
    collections::HashMap,
    fmt::{Debug, Display},
};

use crate::{
    common::TextLocation,
    environment::scope::Scope,
    logging::LogMsgs,
    mel::{
        analysis::Analyzed,
        ast::{
            self, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr, BinaryInfixOperator,
            Expr, FunctionCall, Identifier, TernaryExpr,
        },
        interpreter::values::Value,
        isa::{
            assemble::{AssembleError, Assembler},
            program::{
                Abi, Instruction, Layout, LayoutReference, Operand, OperandTypedValue, Operator,
                Program,
            },
        },
        optimize::CompiledConstant,
    },
};

#[derive(Debug, Clone, Default)]
pub struct AbiV1 {}

impl Abi for AbiV1 {
    type Layout = LayoutV1;
}

#[derive(Debug, Clone, Default)]
pub struct LayoutV1 {
    pub memory: Vec<u8>,
    pub hoffset: usize,
    pub refs: HashMap<String, usize>,
}

impl Display for LayoutV1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for b in &self.memory[0..self.hoffset] {
            write!(f, "{b:02x}")?
        }

        // TODO: Decide if this nicety is worthwhile.
        let mut sorted_refs = self.refs.clone().into_iter().collect::<Vec<_>>();
        sorted_refs.sort_by(|(l, _), (r, _)| l.cmp(r));

        for (id, offset) in &sorted_refs {
            writeln!(f)?;
            write!(f, "{id}: 0x{offset:x}")?;
        }
        write!(f, "")
    }
}

impl LayoutV1 {
    pub fn get_ref<'a>(&'a self, identifier: &str) -> Option<LayoutReferenceV1<'a>> {
        self.refs.get(identifier).map(|o| LayoutReferenceV1 {
            layout: self,
            offset: *o,
            identifier: identifier.to_string(),
        })
    }
    pub fn layout_value(offset: usize, value: &Value, mut memory: Vec<u8>) -> (usize, Vec<u8>) {
        match value {
            Value::Integer(i) => {
                let mut memory = if offset + 8 >= memory.len() {
                    memory.resize(memory.len() + offset + 8, 0u8);
                    memory
                } else {
                    memory
                };

                memory[offset..offset + 8].copy_from_slice(&i.to_be_bytes());
                (offset + 8, memory)
            }
            Value::Unsigned(u) => {
                let mut memory = if offset + 8 >= memory.len() {
                    memory.resize(memory.len() + offset + 8, 0u8);
                    memory
                } else {
                    memory
                };

                memory[offset..offset + 8].copy_from_slice(&u.to_be_bytes());
                (offset + 8, memory)
            }
            Value::Real(r) => {
                let mut memory = if offset + 8 >= memory.len() {
                    memory.resize(memory.len() + offset + 8, 0u8);
                    memory
                } else {
                    memory
                };

                memory[offset..offset + 8].copy_from_slice(&r.to_be_bytes());
                (offset + 8, memory)
            }
            Value::Boolean(b) => {
                let mut memory = if offset + 8 >= memory.len() {
                    memory.resize(memory.len() + offset + 8, 0u8);
                    memory
                } else {
                    memory
                };

                memory[offset..offset + 8].copy_from_slice(&[0u8; 8]);
                memory[offset] = *b as u8;
                (offset + 8, memory)
            }
            Value::String(s) => {
                let padded_s_len = ((s.len() + 8) / 8) * 8;
                let required_s_len = 8 + padded_s_len;

                let mut memory = if offset + required_s_len >= memory.len() {
                    memory.resize(memory.len() + offset + required_s_len, 0u8);
                    memory
                } else {
                    memory
                };

                memory[offset..offset + 8].copy_from_slice(&s.len().to_be_bytes());
                memory[offset + 8..offset + 8 + s.len()].copy_from_slice(s.as_bytes());
                (offset + required_s_len, memory)
            }
            Value::Tuple(t) => {
                // Reserve 8 bytes at the front for the total memory needed for all the
                // values in the tuple. We will write into it after we have laid out all the values.
                let original_offset = offset;
                let mut final_offset = offset;

                let mut memory = if offset + 8 >= memory.len() {
                    memory.resize(memory.len() + original_offset + 8, 0u8);
                    memory
                } else {
                    memory
                };

                final_offset += 8;

                for value in t {
                    (final_offset, memory) = Self::layout_value(final_offset, value, memory);
                }

                let total_size = final_offset - (original_offset + 8);
                memory[original_offset..original_offset + 8]
                    .copy_from_slice(&total_size.to_be_bytes());
                (final_offset, memory)
            }
            _ => todo!(),
        }
    }
}

impl From<Scope<Value>> for LayoutV1 {
    fn from(value: Scope<Value>) -> Self {
        let mut memory: Vec<u8> = vec![0u8; 5000];
        let mut coffset = 0usize;
        let mut refs: HashMap<String, usize> = HashMap::new();

        // TODO: Decide if this nicety is worthwhile.
        let mut sorted_items = value.items.into_iter().collect::<Vec<_>>();
        sorted_items.sort_by(|(l, _), (r, _)| l.cmp(r));

        for (name, value) in sorted_items {
            refs.insert(name, coffset);
            (coffset, memory) = LayoutV1::layout_value(coffset, &value, memory);
        }

        Self {
            memory,
            refs,
            hoffset: coffset,
        }
    }
}

/// A reference to a value that will be laid out in memory.
#[derive(Debug, Clone)]
pub struct LayoutReferenceV1<'a> {
    pub layout: &'a LayoutV1,
    pub offset: usize,
    pub identifier: String,
}

impl<'a> Display for LayoutReferenceV1<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "to {}", self.identifier)
    }
}

impl<'a> LayoutReference for LayoutReferenceV1<'a> {
    type Native = usize;

    fn to_native(&self) -> Self::Native {
        self.offset
    }
}

impl Layout for LayoutV1 {
    type MemoryReference<'a> = LayoutReferenceV1<'a>;
}

impl<'a> AstVisitor<(), Analyzed, Box<AssembleError>> for Assembler<'a, AbiV1> {
    fn visit_function_call(
        &mut self,
        _ast: &FunctionCall<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<(), Box<AssembleError>> {
        todo!()
    }

    fn visit_identifier(
        &mut self,
        _ast: &Identifier<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<(), Box<AssembleError>> {
        let r = self
            .program
            .layout
            .get_ref(&_ast.identifier)
            .ok_or(AssembleError::InvalidIdentifier(_ast.identifier.clone()))?;

        self.program = self.program.add(Instruction {
            opcode: Operator::Read,
            operand: Some(Operand::<LayoutV1> {
                value: OperandTypedValue::IdentifierRef(r),
            }),
        });

        Ok(())
    }

    fn visit_binary_expr(
        &mut self,
        ast: &BinaryExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<(), Box<AssembleError>> {
        driver.visit(&ast.left, self)?;
        driver.visit(&ast.right, self)?;

        self.program = match &ast.op {
            BinaryInfixOperator::Math(math_operator) => match math_operator {
                ast::MathOperator::Plus => self.program.add(Instruction::<LayoutV1> {
                    opcode: Operator::IntegerAdd,
                    operand: None,
                }),
                ast::MathOperator::Minus => todo!(),
                ast::MathOperator::Multiply => todo!(),
                ast::MathOperator::Divide => todo!(),
                ast::MathOperator::Modulo => todo!(),
            },
            _ => todo!(),
        };

        Ok(())
    }

    fn visit_constant(
        &mut self,
        ast: (&CompiledConstant, &TextLocation, &Analyzed),
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<(), Box<AssembleError>> {
        let constant = &ast.0;

        self.program = match constant {
            CompiledConstant::Integer(i) => self.program.add(Instruction::<LayoutV1> {
                opcode: Operator::Push,
                operand: Some(Operand::<LayoutV1> {
                    value: OperandTypedValue::Integer(*i),
                }),
            }),
            _ => todo!(),
        };
        Ok(())
    }

    fn visit_ternary_expr(
        &mut self,
        _ast: &TernaryExpr<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<(), Box<AssembleError>> {
        todo!()
    }

    fn visit_member_access_expr(
        &mut self,
        _ast: &ast::MemberAccessExpression<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<(), Box<AssembleError>> {
        todo!()
    }

    fn visit_prefix_expr(
        &mut self,
        _ast: &ast::PrefixExpr<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<(), Box<AssembleError>> {
        todo!()
    }
}

impl<'a> Program<'a, AbiV1> {
    /// TODO
    pub fn assemble(
        value: Expr<Analyzed>,
        layout: &'a LayoutV1,
    ) -> Result<Program<'a, AbiV1>, AssembleError> {
        let driver = AstVisitorDriver {};
        let mut assembler = Assembler {
            program: Program {
                layout,
                ops: Default::default(),
            },
            log: LogMsgs::default(),
        };

        driver.visit(&value, &mut assembler).map_err(|e| *e)?;

        Ok(assembler.program)
    }
}
