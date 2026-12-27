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

use crate::mel::grammar::GrammarNode;
use crate::{common::TextLocation, mel::optimize::CompiledConstant};
use brooks_macros::{grammar_location, grammar_name};
use std::{fmt::Debug, sync::Arc};

#[grammar_name(mel)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct Mel<A: Debug + Clone> {
    pub testing: usize,
    pub aug: A,
}

#[grammar_name(function_call_expr)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct FunctionCall<A: Debug + Clone> {
    pub callee: Expr<A>,
    pub arguments: ArgumentList<A>,
    pub aug: A,
}

#[grammar_name(identifier)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct Identifier<A: Debug + Clone> {
    pub identifier: String,
    pub aug: A,
}

#[grammar_name(member_access)]
#[derive(Debug, Clone)]
pub enum MemberAccessOperator {
    MemberAccess,
}

#[grammar_name(member_access_expr)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct MemberAccessExpression<A: Debug + Clone> {
    pub base: Expr<A>,
    pub oper: MemberAccessOperator,
    pub member: Identifier<A>,
    pub aug: A,
}

#[grammar_name(argument)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct Argument<A: Debug + Clone> {
    pub expr: Expr<A>,
    pub aug: A,
}

#[grammar_name(argument_list)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct ArgumentList<A: Debug + Clone> {
    pub arguments: Vec<Argument<A>>,
    pub aug: A,
}

#[derive(Debug, Clone)]
pub enum BinaryInfixOperator {
    Logic(LogicOperator),
    Comparison(ComparisonOperator),
    Math(MathOperator),
    Concat(StringConcatOperator),
}

#[derive(Debug, Clone)]
pub enum PrefixOperator {
    Negation(NegationOperator),
}

#[grammar_name(prefix_expr)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct PrefixExpr<A: Debug + Clone> {
    pub op: PrefixOperator,
    pub right: Expr<A>,
    pub aug: A,
}

#[grammar_name(eq, ne, lt, lte, gt, gte, regex_eq, not_ipmatch, ipmatch)]
#[derive(Debug, Clone)]
pub enum ComparisonOperator {
    Eq,
    Ne,
    Lt,
    Lte,
    Gt,
    Gte,
    Re,
    IP,
    NIP,
}

#[grammar_name(bang, not)]
#[derive(Debug, Clone)]
pub enum NegationOperator {
    Not,
    Bang,
}

#[grammar_name(and, or)]
#[derive(Debug, Clone)]
pub enum LogicOperator {
    And,
    Or,
}

#[grammar_name(string_concat)]
#[derive(Debug, Clone)]
pub struct StringConcatOperator {}

#[grammar_name(plus, minus, mul, div, modulo)]
#[derive(Debug, Clone)]
pub enum MathOperator {
    Plus,
    Minus,
    Multiply,
    Divide,
    Modulo,
}

#[grammar_name(binary_expr)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct BinaryExpr<A: Debug + Clone> {
    pub left: Expr<A>,
    pub op: BinaryInfixOperator,
    pub right: Expr<A>,
    pub aug: A,
}

#[grammar_name(ternary_question, ternary_colon)]
#[derive(Debug, Clone)]
pub enum TernaryOperator {
    Question,
    Colon,
}

#[grammar_name(ternary_expr)]
#[grammar_location]
#[derive(Debug, Clone)]
pub struct TernaryExpr<A: Debug + Clone> {
    pub condition: Expr<A>,
    pub yes: Expr<A>,
    pub no: Expr<A>,
    pub aug: A,
}

#[grammar_name(expr)]
#[derive(Debug, Clone)]
pub enum Expr<A: Debug + Clone> {
    FunctionCall(Arc<FunctionCall<A>>),
    BinaryExpr(Arc<BinaryExpr<A>>),
    PrefixExpr(Arc<PrefixExpr<A>>),
    TernaryExpr(Arc<TernaryExpr<A>>),
    Identifier(Arc<Identifier<A>>),
    ArgumentList(Arc<ArgumentList<A>>),
    Argument(Arc<Argument<A>>),
    Constant(CompiledConstant, TextLocation, A),
    MemberAccess(Arc<MemberAccessExpression<A>>),
}

impl<A: Debug + Clone> Expr<A> {
    pub fn location(&self) -> TextLocation {
        match self {
            Expr::FunctionCall(function_call) => function_call.location.clone(),
            Expr::BinaryExpr(binary_expr) => binary_expr.location.clone(),
            Expr::PrefixExpr(prefix_expr) => prefix_expr.location.clone(),
            Expr::TernaryExpr(ternary_expr) => ternary_expr.location.clone(),
            Expr::Identifier(identifier) => identifier.location.clone(),
            Expr::ArgumentList(argument_list) => argument_list.location.clone(),
            Expr::Argument(argument) => argument.location.clone(),
            Expr::MemberAccess(member_access) => member_access.location.clone(),
            Expr::Constant(_, location, _) => location.clone(),
        }
    }
}

#[grammar_name(literal)]
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {}

#[grammar_name(boolean_literal)]
#[derive(Debug, Clone, PartialEq)]
pub enum BooleanLiteral {}

#[derive(Debug, Clone)]
#[grammar_name(real_literal)]
pub struct RealLiteral {}

#[derive(Debug, Clone)]
#[grammar_name(number_literal)]
pub struct NumberLiteral {}

#[derive(Debug, Clone)]
#[grammar_name(string_literal)]
pub struct StringLiteral {}

pub type AstVisitorResult<T, E> = Result<T, E>;

pub trait AstVisitor<T, A: Debug + Clone, E> {
    fn visit_function_call(
        &mut self,
        ast: &FunctionCall<A>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<T, E>;
    fn visit_identifier(
        &mut self,
        ast: &Identifier<A>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<T, E>;
    fn visit_member_access_expr(
        &mut self,
        ast: &MemberAccessExpression<A>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<T, E>;
    fn visit_binary_expr(
        &mut self,
        ast: &BinaryExpr<A>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<T, E>;
    fn visit_prefix_expr(
        &mut self,
        ast: &PrefixExpr<A>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<T, E>;
    fn visit_ternary_expr(
        &mut self,
        ast: &TernaryExpr<A>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<T, E>;
    fn visit_constant(
        &mut self,
        ast: (&CompiledConstant, &TextLocation, &A),
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<T, E>;
}

pub struct AstVisitorDriver {}

impl AstVisitorDriver {
    #[allow(dead_code)]
    pub fn visit<T, A: Debug + Clone, E>(
        &self,
        node: &Expr<A>,
        visitor: &mut impl AstVisitor<T, A, E>,
    ) -> AstVisitorResult<T, E> {
        match node {
            Expr::Identifier(identifier) => visitor.visit_identifier(identifier, self),
            Expr::FunctionCall(function_call) => visitor.visit_function_call(function_call, self),
            Expr::BinaryExpr(binary_expr) => visitor.visit_binary_expr(binary_expr, self),
            Expr::PrefixExpr(prefix_expr) => visitor.visit_prefix_expr(prefix_expr, self),
            Expr::MemberAccess(member_access_expr) => {
                visitor.visit_member_access_expr(member_access_expr, self)
            }
            Expr::TernaryExpr(ternary_expr) => visitor.visit_ternary_expr(ternary_expr, self),
            Expr::Constant(constant, location, aug) => {
                visitor.visit_constant((constant, location, aug), self)
            }
            _ => unreachable!(),
        }
    }
}
