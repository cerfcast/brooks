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

//! Assemble the bytecode for an analyzed/optimized MEL expression.

use std::fmt::{Debug, Display};

use crate::logging::LogMsgs;
use crate::mel::optimize::CompiledConstant;
use crate::{
    common::TextLocation,
    mel::{
        ast::{BinaryInfixOperator, Expr},
        isa::program::{Abi, Instruction, Layout, Operand, OperandTypedValue, Operator, Program},
    },
};

use crate::mel::{
    analysis::Analyzed,
    ast::{
        self, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr, FunctionCall, Identifier,
        TernaryExpr,
    },
};

#[derive(Debug)]
pub enum AssembleError {}

impl Display for AssembleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "")
    }
}

impl std::error::Error for AssembleError {}

type AssembleResult<A, L> = Result<ISAContext<A, L>, Box<AssembleError>>;

#[derive(Debug, Default)]
struct ISAContext<A: Abi, L: Layout> {
    pub program: Program<A, L>,
    pub log: LogMsgs,
}

#[derive(Debug, Default)]
struct Assembler<A: Abi, L: Layout> {
    pub context: ISAContext<A, L>,
}

macro_rules! _use_log {
    ($context:ident, $logx:expr) => {
        match $context {
            ISAContext { log } => {
                let logp = $logx(log);
                ISAContext { log: logp }
            }
        }
    };
}

impl<A: Abi, L: Layout> AstVisitor<(), Analyzed, Box<AssembleError>> for Assembler<A, L> {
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
        todo!()
    }

    fn visit_binary_expr(
        &mut self,
        ast: &BinaryExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<(), Box<AssembleError>> {
        driver.visit(&ast.left, self)?;
        driver.visit(&ast.right, self)?;

        self.context.program = match &ast.op {
            BinaryInfixOperator::Math(math_operator) => match math_operator {
                ast::MathOperator::Plus => self.context.program.add(Instruction::<L> {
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

        self.context.program = match constant {
            CompiledConstant::Integer(i) => self.context.program.add(Instruction::<L> {
                opcode: Operator::Push,
                operand: Some(Operand::<L> {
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

impl<A: Abi, L: Layout> Program<A, L> {
    /// TODO
    pub fn assemble(value: Expr<Analyzed>) -> Result<Self, AssembleError> {
        let driver = AstVisitorDriver {};
        let mut assembler = Assembler::default();

        driver.visit(&value, &mut assembler).map_err(|e| *e)?;

        Ok(assembler.context.program)
    }
}
