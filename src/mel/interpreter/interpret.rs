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

use std::{
    fmt::Debug,
    net::{IpAddr, Ipv4Addr},
};

use crate::{
    common::TextLocation,
    environment::scope::Scopes,
    mel::{
        analysis::BuiltinFunctionStaticAnalysis,
        ast::ComparisonOperator::NIP,
        interpreter::{
            error::{
                InterpAssertion::{self, TypeMismatch},
                InterpError::{self, UnknownIdentifier},
                InterpLocatableError,
            },
            values::Value,
        },
        optimize::CompiledConstant,
    },
};
use crate::{
    logging::{LogLevel, LogMsg, LogMsgs},
    mel::{interpreter::builtins::BuiltinFunctionInterpreter, types::BuiltinFunctionTypeCheckable},
};

use crate::mel::{
    analysis::Analyzed,
    ast::{
        self, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr, BinaryInfixOperator,
        ComparisonOperator::{self, IP, Re},
        FunctionCall, Identifier, TernaryExpr,
    },
    types::Type,
};

pub trait BuiltinInterpretableFunction:
    BuiltinFunctionTypeCheckable + BuiltinFunctionStaticAnalysis + BuiltinFunctionInterpreter
{
}

pub type MelInterpResult = Result<Value, Box<InterpLocatableError>>;

#[derive(Debug, Default)]
pub struct MelInterpContext {
    pub scopes: Scopes<Value>,
    pub log: LogMsgs,
}

impl MelInterpContext {
    pub fn update_scopes(self, new: &Scopes<Value>) -> Self {
        MelInterpContext {
            scopes: new.clone(),
            log: self.log,
        }
    }

    pub fn update_log(self, new: LogMsgs) -> Self {
        MelInterpContext {
            scopes: self.scopes,
            log: new,
        }
    }
}

#[derive(Debug, Default)]
pub struct MelInterp {
    pub context: MelInterpContext,
}

impl MelInterp {
    pub fn interp_ip_comparison(
        equal: bool,
        left: &Value,
        right: &Value,
    ) -> Result<Value, Box<InterpError>> {
        let left = if let Value::IPAddress(l) = left {
            l
        } else {
            return Err(InterpError::Assertion(
                InterpAssertion::TypeMismatch(Type::IPAddress, left.into()).into(),
            )
            .into());
        };
        let right = if let Value::IPAddress(r) = right {
            r
        } else {
            return Err(InterpError::Assertion(
                InterpAssertion::TypeMismatch(Type::IPAddress, right.into()).into(),
            )
            .into());
        };

        let (left, right) = match (left, right) {
            ((IpAddr::V4(left), left_nm), (IpAddr::V4(right), right_nm)) => {
                // Mask off the netmask bits from the right operand on both
                // IP addresses to the make the "in the network" comparison
                // a simple equality comparison.

                // Also, mask off the netmask bits from the left operand (first!)
                let left_bits = left.to_bits()
                    & (!((1u32 << (32 - left_nm.unwrap_or(32))) - 1))
                    & (!((1u32 << (32 - right_nm.unwrap_or(32))) - 1));

                let right_bits = right.to_bits() & (!((1u32 << (32 - right_nm.unwrap_or(32))) - 1));

                (
                    IpAddr::V4(Ipv4Addr::from_bits(left_bits)),
                    IpAddr::V4(Ipv4Addr::from_bits(right_bits)),
                )
            }
            ((IpAddr::V6(left), None), (IpAddr::V6(right), _)) => {
                (IpAddr::V6(*left), IpAddr::V6(*right))
            }
            _ => return Ok(Value::Boolean(false)),
        };

        Ok(Value::Boolean(if equal {
            left == right
        } else {
            left != right
        }))
    }

    pub fn interp_binary_expr(
        op: &BinaryInfixOperator,
        left: &Value,
        right: &Value,
    ) -> Result<Value, Box<InterpError>> {
        match op {
            ast::BinaryInfixOperator::Logic(logic_operator) => {
                let left = if let Value::Boolean(l) = left {
                    l
                } else {
                    return Err(InterpError::Assertion(
                        InterpAssertion::TypeMismatch(Type::Boolean, left.into()).into(),
                    )
                    .into());
                };
                let right = if let Value::Boolean(r) = right {
                    r
                } else {
                    return Err(InterpError::Assertion(
                        InterpAssertion::TypeMismatch(Type::Boolean, right.into()).into(),
                    )
                    .into());
                };
                match logic_operator {
                    ast::LogicOperator::And => Ok(Value::Boolean(*left && *right)),
                    ast::LogicOperator::Or => Ok(Value::Boolean(*left || *right)),
                }
            }
            ast::BinaryInfixOperator::Math(math_operator) => match (left, right) {
                (Value::Integer(left), Value::Integer(right)) => match math_operator {
                    ast::MathOperator::Plus => Ok(Value::Integer(left + right)),
                    ast::MathOperator::Minus => Ok(Value::Integer(left - right)),
                    ast::MathOperator::Multiply => Ok(Value::Integer(left * right)),
                    ast::MathOperator::Divide => Ok(Value::Integer(left / right)),
                    ast::MathOperator::Modulo => Ok(Value::Integer(left % right)),
                },
                (Value::Real(left), Value::Real(right)) => match math_operator {
                    ast::MathOperator::Plus => Ok(Value::Real(left + right)),
                    ast::MathOperator::Minus => Ok(Value::Real(left - right)),
                    ast::MathOperator::Multiply => Ok(Value::Real(left * right)),
                    ast::MathOperator::Divide => Ok(Value::Real(left / right)),
                    ast::MathOperator::Modulo => Ok(Value::Real(left % right)),
                },
                (_, _) => Err(InterpError::Assertion(
                    InterpAssertion::TypeMismatch(left.into(), right.into()).into(),
                )
                .into()),
            },
            ast::BinaryInfixOperator::Concat(_) => {
                let left = if let Value::String(l) = &left {
                    l
                } else {
                    return Err(InterpError::Assertion(
                        InterpAssertion::TypeMismatch(Type::String, left.into()).into(),
                    )
                    .into());
                };
                let right = if let Value::String(r) = &right {
                    r
                } else {
                    return Err(InterpError::Assertion(
                        InterpAssertion::TypeMismatch(Type::String, right.into()).into(),
                    )
                    .into());
                };
                Ok(Value::String(left.clone() + right))
            }
            ast::BinaryInfixOperator::Comparison(IP) => {
                Self::interp_ip_comparison(true, left, right)
            }
            ast::BinaryInfixOperator::Comparison(NIP) => {
                Self::interp_ip_comparison(false, left, right)
            }
            ast::BinaryInfixOperator::Comparison(Re) => {
                let left = if let Value::String(l) = &left {
                    l
                } else {
                    return Err(InterpError::Assertion(
                        InterpAssertion::TypeMismatch(Type::String, left.into()).into(),
                    )
                    .into());
                };
                let right = if let Value::Regex(r) = &right {
                    r
                } else {
                    return Err(InterpError::Assertion(
                        InterpAssertion::TypeMismatch(Type::Regex, right.into()).into(),
                    )
                    .into());
                };
                Ok(Value::Boolean(right.is_match(left)))
            }
            ast::BinaryInfixOperator::Comparison(cop) => match Into::<Type>::into(left) {
                Type::Boolean => {
                    let left = if let Value::Boolean(l) = left {
                        l
                    } else {
                        return Err(InterpError::Assertion(
                            InterpAssertion::TypeMismatch(Type::Boolean, left.into()).into(),
                        )
                        .into());
                    };
                    let right = if let Value::Boolean(r) = right {
                        r
                    } else {
                        return Err(InterpError::Assertion(
                            InterpAssertion::TypeMismatch(Type::Boolean, right.into()).into(),
                        )
                        .into());
                    };

                    match cop {
                        ComparisonOperator::Eq => Ok(Value::Boolean(left == right)),
                        #[allow(clippy::bool_comparison)]
                        ComparisonOperator::Lt => Ok(Value::Boolean(left < right)),
                        ComparisonOperator::Lte => Ok(Value::Boolean(left <= right)),
                        #[allow(clippy::bool_comparison)]
                        ComparisonOperator::Gt => Ok(Value::Boolean(left > right)),
                        ComparisonOperator::Gte => Ok(Value::Boolean(left >= right)),
                        _ => todo!(),
                    }
                }
                Type::Integer => {
                    let left = if let Value::Integer(l) = left {
                        l
                    } else {
                        return Err(InterpError::Assertion(
                            InterpAssertion::TypeMismatch(Type::Integer, left.into()).into(),
                        )
                        .into());
                    };
                    let right = if let Value::Integer(r) = right {
                        r
                    } else {
                        return Err(InterpError::Assertion(
                            InterpAssertion::TypeMismatch(Type::Integer, right.into()).into(),
                        )
                        .into());
                    };

                    match cop {
                        ComparisonOperator::Eq => Ok(Value::Boolean(left == right)),
                        ComparisonOperator::Lt => Ok(Value::Boolean(left < right)),
                        ComparisonOperator::Lte => Ok(Value::Boolean(left <= right)),
                        ComparisonOperator::Gt => Ok(Value::Boolean(left > right)),
                        ComparisonOperator::Gte => Ok(Value::Boolean(left >= right)),
                        ComparisonOperator::Ne => Ok(Value::Boolean(left != right)),
                        _ => todo!(),
                    }
                }
                Type::Real => {
                    let left = if let Value::Real(l) = left {
                        l
                    } else {
                        return Err(InterpError::Assertion(
                            InterpAssertion::TypeMismatch(Type::Real, left.into()).into(),
                        )
                        .into());
                    };
                    let right = if let Value::Real(r) = right {
                        r
                    } else {
                        return Err(InterpError::Assertion(
                            InterpAssertion::TypeMismatch(Type::Real, right.into()).into(),
                        )
                        .into());
                    };

                    match cop {
                        ComparisonOperator::Eq => Ok(Value::Boolean(left == right)),
                        ComparisonOperator::Lt => Ok(Value::Boolean(left < right)),
                        ComparisonOperator::Lte => Ok(Value::Boolean(left <= right)),
                        ComparisonOperator::Gt => Ok(Value::Boolean(left > right)),
                        ComparisonOperator::Gte => Ok(Value::Boolean(left >= right)),
                        _ => todo!(),
                    }
                }
                Type::String => {
                    let left = if let Value::String(l) = &left {
                        l
                    } else {
                        return Err(InterpError::Assertion(
                            InterpAssertion::TypeMismatch(Type::String, left.into()).into(),
                        )
                        .into());
                    };
                    let right = if let Value::String(r) = &right {
                        r
                    } else {
                        return Err(InterpError::Assertion(
                            InterpAssertion::TypeMismatch(Type::String, right.into()).into(),
                        )
                        .into());
                    };

                    match cop {
                        ComparisonOperator::Eq => Ok(Value::Boolean(left == right)),
                        ComparisonOperator::Lt => Ok(Value::Boolean(left < right)),
                        ComparisonOperator::Lte => Ok(Value::Boolean(left <= right)),
                        ComparisonOperator::Gt => Ok(Value::Boolean(left > right)),
                        ComparisonOperator::Gte => Ok(Value::Boolean(left >= right)),
                        _ => todo!(),
                    }
                }
                _ => todo!(),
            },
        }
    }
}

macro_rules! use_log {
    ($context:expr, $logx:expr) => {{
        let MelInterpContext { scopes, log } = &$context;
        let logp = $logx(log.clone());
        MelInterpContext {
            log: logp,
            scopes: scopes.clone(),
        }
    }};
}

#[macro_export]
macro_rules! use_constant {
    ($const:expr, $loc:expr, $context:ident) => {
        if let Some(constant) = &$const {
            let $context = use_log!($context, |log: LogMsgs| {
                trace_with_loc!(log, $loc.clone(), "Using constant")
            });

            return Ok($context.update_val(Some(constant.into())));
        }
    };
}

impl AstVisitor<Value, Analyzed, Box<InterpLocatableError>> for MelInterp {
    fn visit_function_call(
        &mut self,
        ast: &FunctionCall<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Value, Box<InterpLocatableError>> {
        self.context = use_log!(self.context, |log: LogMsgs| {
            trace_with_loc!(
                log,
                ast.location.clone(),
                "Evaluating function call expression"
            )
        });

        let callee = driver.visit(&ast.callee, self)?;

        let callee_value = match callee {
            Value::Function(f) => f,
            t => {
                return Err(InterpLocatableError {
                    error: InterpError::Assertion(
                        InterpAssertion::TypeMismatch(ast.callee.tipe(), (&t).into()).into(),
                    )
                    .into(),
                    location: ast.callee.location(),
                    logs: self.context.log.clone(),
                }
                .into());
            }
        };

        let mut evaluated_arguments: Vec<Value> = vec![];
        for arg in &ast.arguments.arguments {
            evaluated_arguments.push(driver.visit(&arg.expr, self)?);
        }

        let arguments = Value::Tuple(evaluated_arguments);

        let res = match (*callee_value).interpw(arguments.clone()) {
            Ok(res) => res,
            Err(e) => {
                return Err(InterpLocatableError {
                    error: InterpError::BuiltinError(e).into(),
                    location: ast.location.clone(),
                    logs: self.context.log.clone(),
                }
                .into());
            }
        };
        Ok(res)
    }

    fn visit_identifier(
        &mut self,
        ast: &Identifier<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Value, Box<InterpLocatableError>> {
        self.context = use_log!(self.context, |log: LogMsgs| {
            trace_with_loc!(
                log,
                ast.location.clone(),
                "Evaluating identifier expression"
            )
        });

        let found_id = match self.context.scopes.lookup(&ast.identifier) {
            Some(v) => v,
            None => {
                return Err(InterpLocatableError {
                    error: UnknownIdentifier(ast.identifier.clone()).into(),
                    location: ast.location.clone(),
                    logs: self.context.log.clone(),
                }
                .into());
            }
        };

        Ok(found_id)
    }

    fn visit_binary_expr(
        &mut self,
        ast: &BinaryExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Value, Box<InterpLocatableError>> {
        self.context = use_log!(self.context, |log: LogMsgs| {
            trace_with_loc!(log, ast.location.clone(), "Evaluating binary expression")
        });
        let left = driver.visit(&ast.left, self)?;
        let right = driver.visit(&ast.right, self)?;

        let result = match Self::interp_binary_expr(&ast.op, &left, &right) {
            Ok(o) => o,
            Err(e) => {
                return Err(InterpLocatableError {
                    error: e,
                    location: ast.location.clone(),
                    logs: self.context.log.clone(),
                }
                .into());
            }
        };

        Ok(result)
    }

    fn visit_constant(
        &mut self,
        ast: (&CompiledConstant, &TextLocation, &Analyzed),
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Value, Box<InterpLocatableError>> {
        self.context = use_log!(self.context, |log: LogMsgs| {
            trace_with_loc!(log, ast.1.clone(), "Evaluating constant expression")
        });

        Ok(ast.0.into())
    }

    fn visit_ternary_expr(
        &mut self,
        ast: &TernaryExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Value, Box<InterpLocatableError>> {
        self.context = use_log!(self.context, |log: LogMsgs| {
            trace_with_loc!(log, ast.location.clone(), "Evaluating ternary expression")
        });

        let condition = driver.visit(&ast.condition, self)?;

        let condition_value = match condition {
            Value::Boolean(b) => b,
            e => {
                return Err(InterpLocatableError {
                    error: InterpError::Assertion(
                        InterpAssertion::TypeMismatch(Type::Boolean, (&e).into()).into(),
                    )
                    .into(),
                    location: ast.location.clone(),
                    logs: self.context.log.clone(),
                }
                .into());
            }
        };

        let result = if condition_value {
            driver.visit(&ast.yes, self)?
        } else {
            driver.visit(&ast.no, self)?
        };

        if ast.aug.tipe != (&result).into() {
            return Err(InterpLocatableError {
                error: InterpError::Assertion(
                    InterpAssertion::TypeMismatch(ast.aug.tipe.clone(), (&result).into()).into(),
                )
                .into(),
                location: ast.location.clone(),
                logs: self.context.log.clone(),
            }
            .into());
        }

        Ok(result)
    }

    fn visit_member_access_expr(
        &mut self,
        ast: &ast::MemberAccessExpression<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Value, Box<InterpLocatableError>> {
        self.context = use_log!(self.context, |log: LogMsgs| {
            trace_with_loc!(
                log,
                ast.location.clone(),
                "Evaluating member access expression"
            )
        });

        let base = driver.visit(&ast.base, self)?;

        let (base_value, base_type) = match base {
            Value::Struct(sv) => (sv.clone(), sv.tpe),
            t => {
                return Err(InterpLocatableError {
                    error: InterpError::Assertion(
                        InterpAssertion::TypeMismatch(ast.base.tipe(), (&t).into()).into(),
                    )
                    .into(),
                    location: ast.base.location(),
                    logs: self.context.log.clone(),
                }
                .into());
            }
        };

        // Make sure that the evaluated type and the analyzed type are the same.
        if Type::Struct(base_type.clone()) != ast.base.tipe() {
            return Err(InterpLocatableError {
                error: InterpError::Assertion(
                    InterpAssertion::TypeMismatch(ast.base.tipe(), Type::Struct(base_type)).into(),
                )
                .into(),
                location: ast.base.location(),
                logs: self.context.log.clone(),
            }
            .into());
        }

        let member_type = match base_type.get_field(&ast.member.identifier) {
            Some(v) => v.clone(),
            None => {
                return Err(InterpLocatableError {
                    error: InterpError::UnknownField(ast.member.identifier.clone()).into(),
                    location: ast.member.location.clone(),
                    logs: self.context.log.clone(),
                })?;
            }
        };

        let member_value = match base_value.fields.get(&ast.member.identifier) {
            Some(v) => v.clone(),
            None => {
                return Err(InterpLocatableError {
                    error: InterpError::UnknownField(ast.member.identifier.clone()).into(),
                    location: ast.member.location.clone(),
                    logs: self.context.log.clone(),
                }
                .into());
            }
        };

        if member_type != (&member_value).into() {
            return Err(InterpLocatableError {
                error: InterpError::Assertion(
                    InterpAssertion::TypeMismatch(member_type.clone(), (&member_value).into())
                        .into(),
                )
                .into(),
                location: ast.member.location.clone(),
                logs: self.context.log.clone(),
            }
            .into());
        }

        Ok(member_value)
    }

    fn visit_prefix_expr(
        &mut self,
        ast: &ast::PrefixExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Value, Box<InterpLocatableError>> {
        self.context = use_log!(self.context, |log: LogMsgs| {
            trace_with_loc!(log, ast.location.clone(), "Evaluating prefix expression")
        });

        let right = driver.visit(&ast.right, self)?;

        let result = match ast.op {
            ast::PrefixOperator::Negation(_) => match right {
                Value::Boolean(b) => Value::Boolean(!b),
                _ => {
                    return Err(InterpLocatableError {
                        error: InterpError::Assertion(
                            TypeMismatch(Type::Boolean, (&right).into()).into(),
                        )
                        .into(),
                        location: ast.right.location(),
                        logs: self.context.log.clone(),
                    }
                    .into());
                }
            },
        };
        Ok(result)
    }
}
