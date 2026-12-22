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
        self, Argument, ArgumentList, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr,
        FunctionCall, Identifier, NumberLiteral, TernaryExpr,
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

#[derive(Debug)]
struct ISAContext<A: Abi, L: Layout> {
    pub program: Program<A, L>,
    pub log: LogMsgs,
}

struct Assembler {}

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

impl<A: Abi, L: Layout> AstVisitor<ISAContext<A, L>, Analyzed, Box<AssembleError>> for Assembler {
    fn visit_function_call(
        &self,
        _ast: &FunctionCall<Analyzed>,
        _context: ISAContext<A, L>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        todo!()
    }

    fn visit_identifier(
        &self,
        _ast: &Identifier<Analyzed>,
        _context: ISAContext<A, L>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        todo!()
    }

    fn visit_argument_list(
        &self,
        _ast: &ArgumentList<Analyzed>,
        _context: ISAContext<A, L>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        todo!()
    }

    fn visit_argument(
        &self,
        _ast: &Argument<Analyzed>,
        _context: ISAContext<A, L>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        todo!()
    }

    fn visit_binary_expr(
        &self,
        ast: &BinaryExpr<Analyzed>,
        context: ISAContext<A, L>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        let context = driver.visit(&ast.left, self, context)?;
        let context = driver.visit(&ast.right, self, context)?;

        let program = context.program;
        let program = match &ast.op {
            BinaryInfixOperator::Math(math_operator) => match math_operator {
                ast::MathOperator::Plus => program.add(Instruction::<L> {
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

        Ok(ISAContext {
            program,
            log: context.log,
        })
    }

    fn visit_literal(
        &self,
        ast: (&ast::Literal, &TextLocation, &Analyzed),
        context: ISAContext<A, L>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        let ast_literal = &ast.0;

        let mut program = context.program;
        program = match ast_literal {
            ast::Literal::Number(NumberLiteral { literal }) => program.add(Instruction::<L> {
                opcode: Operator::Push,
                operand: Some(Operand::<L> {
                    value: OperandTypedValue::Integer(*literal),
                }),
            }),
            _ => todo!(),
        };

        Ok(ISAContext {
            program,
            log: context.log,
        })
    }

    fn visit_ternary_expr(
        &self,
        _ast: &TernaryExpr<Analyzed>,
        _context: ISAContext<A, L>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        todo!()
    }

    fn visit_member_access_expr(
        &self,
        _ast: &ast::MemberAccessExpression<Analyzed>,
        _context: ISAContext<A, L>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        todo!()
    }

    fn visit_prefix_expr(
        &self,
        _ast: &ast::PrefixExpr<Analyzed>,
        _context: ISAContext<A, L>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<ISAContext<A, L>, Box<AssembleError>> {
        todo!()
    }
}

impl<A: Abi, L: Layout> Program<A, L> {
    /// TODO
    pub fn assemble(value: Expr<Analyzed>) -> Result<Self, AssembleError> {
        let driver = AstVisitorDriver {};
        let assembler = Assembler {};

        let result = driver
            .visit(
                &value,
                &assembler,
                ISAContext {
                    program: Program::<A, L>::default(),
                    log: LogMsgs::default(),
                },
            )
            .map_err(|e| *e)?;

        Ok(result.program)
    }
}
