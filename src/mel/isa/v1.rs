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
    sync::{Arc, RwLock},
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
            abi::{Abi, Layout, LayoutError, LayoutReference},
            assemble::{AssembleError, Assembler},
            program::{Instruction, Operand, OperandTypedValue, Operator, Program},
        },
        optimize::CompiledConstant,
        types::Type,
    },
};

#[derive(Debug, Clone, Default)]
pub struct AbiV1 {}

impl Abi for AbiV1 {
    type Layout = LayoutV1;
}

#[derive(Debug, Clone, Default)]
pub struct LayoutV1 {
    pub hoffset: usize,
    pub tys: Scope<(Type, bool)>,
    pub refs: HashMap<String, usize>,
    pub sealed: bool,
}

#[derive(Debug, Clone)]
pub struct LayoutV1Context(Vec<u8>);

impl Display for LayoutV1Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for b in &self.0 {
            write!(f, "{b:02x}")?
        }

        write!(f, "")
    }
}

impl Display for LayoutV1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
    fn layout_type(offset: usize, ty: &Type) -> usize {
        match ty {
            Type::Integer | Type::Real | Type::Boolean | Type::Unsigned => offset + 8,
            Type::Tuple(t) => {
                let mut final_offset = offset;
                // Reserve 8 bytes at the front for the total memory needed for all the
                // values in the tuple. We will write into it after we have laid out all the values.

                final_offset += 8;

                for ty in &t.params {
                    final_offset = Self::layout_type(final_offset, ty);
                }

                final_offset
            }
            _ => todo!(),
        }
    }

    fn contextualize_value_at_offset(
        context: &mut [u8],
        offset: usize,
        value: &Value,
    ) -> Result<(), LayoutError> {
        match value {
            Value::Integer(i) => context[offset..offset + 8].copy_from_slice(&i.to_be_bytes()),
            Value::Real(r) => context[offset..offset + 8].copy_from_slice(&r.to_be_bytes()),
            Value::Boolean(b) => {
                context[offset] = *b as u8;
            }
            Value::Tuple(t) => {
                let mut write_offset = offset;
                // Skip the 8 bytes that will hold the size of the total memory needed for all the
                // values in the tuple. We will write into it after we have contextualized all the values.

                write_offset += 8;

                for elem in t {
                    Self::contextualize_value_at_offset(context, write_offset, elem)?;
                    write_offset = Self::layout_type(write_offset, &Into::<Type>::into(elem));
                }

                // The size does _not_ include the size of the size field. Got that?
                let tuple_size: u64 = (write_offset - (offset + 8)) as u64;

                context[offset..offset + 8].copy_from_slice(&tuple_size.to_be_bytes());
            }
            _ => todo!(),
        }
        Ok(())
    }

    pub fn layout(&mut self) {
        if self.sealed {
            return;
        }

        self.sealed = true;

        // TODO: Decide if this nicety is worthwhile.
        let mut sorted_items = self.tys.items.clone().into_iter().collect::<Vec<_>>();
        sorted_items.sort_by_key(|(l, _)| l.clone());

        for (name, (ty, used)) in sorted_items {
            if !used {
                continue;
            }
            self.refs.insert(name, self.hoffset);
            self.hoffset = LayoutV1::layout_type(self.hoffset, &ty);
        }
    }

    pub fn contextualize_values(
        &self,
        values: Scope<Value>,
    ) -> Result<LayoutV1Context, LayoutError> {
        if !self.sealed {
            return Err(LayoutError::NotSealed);
        }

        let mut memory = vec![0u8; self.hoffset];

        for (name, value) in &values.items {
            if let Some(offset) = self.refs.get(name) {
                Self::contextualize_value_at_offset(&mut memory, *offset, value)?;
            }
        }

        Ok(LayoutV1Context(memory))
    }
}

impl From<Scope<Type>> for LayoutV1 {
    fn from(value: Scope<Type>) -> Self {
        let mut tys = Scope::<(Type, bool)>::default();

        for (name, ty) in value.items {
            tys = tys.insert(&name, (ty, false))
        }

        Self {
            hoffset: 0,
            tys,
            refs: HashMap::new(),
            sealed: false,
        }
    }
}

/// A reference to a value that will be laid out in memory.
#[derive(Debug, Clone)]
pub struct LayoutReferenceV1 {
    pub layout: Arc<RwLock<LayoutV1>>,
    pub identifier: String,
}

impl Display for LayoutReferenceV1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "to {}", self.identifier)
    }
}

impl LayoutReference for LayoutReferenceV1 {
    type Native = usize;

    fn to_native(&self) -> Self::Native {
        0usize
    }
}

impl Layout for LayoutV1 {
    type MemoryReference = LayoutReferenceV1;
}

impl AstVisitor<(), Analyzed, Box<AssembleError>> for Assembler<AbiV1> {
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
            .get_ref(&_ast.identifier)
            .ok_or(AssembleError::InvalidIdentifier(_ast.identifier.clone()))?;

        self.program.add(Instruction {
            opcode: Operator::Read,
            operand: Some(Operand {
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

        match &ast.op {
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

        match constant {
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

impl Assembler<AbiV1> {
    pub fn get_ref(&self, identifier: &str) -> Option<LayoutReferenceV1> {
        let mut locked = self
            .layout
            .write()
            .expect("Could not get write access to assembler's layout");
        if let Some((ty, _)) = locked.tys.lookup(identifier) {
            locked.tys = locked.tys.insert(identifier, (ty, true));

            Some(LayoutReferenceV1 {
                layout: self.layout.clone(),
                identifier: identifier.to_string(),
            })
        } else {
            None
        }
    }
}

impl Program<AbiV1> {
    /// TODO
    pub fn assemble(
        value: Expr<Analyzed>,
        layout: Arc<RwLock<LayoutV1>>,
    ) -> Result<Program<AbiV1>, AssembleError> {
        let driver = AstVisitorDriver {};

        let mut assembler = Assembler::<AbiV1> {
            layout,
            program: Program { ops: vec![] },
            log: LogMsgs::default(),
        };

        driver.visit(&value, &mut assembler).map_err(|e| *e)?;

        Ok(assembler.program)
    }
}
