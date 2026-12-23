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

//! Optimize a MEL expression

use std::{
    collections::HashMap,
    fmt::{Debug, Display},
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    vec,
};

use crate::{
    common::TextLocation,
    environment::scope::{Scope, Scopes},
    mel::{
        analysis::{Analyzed, MelAnalysisContext},
        ast::{ComparisonOperator::NIP, Literal, PrefixOperator, RealLiteral, RegexLiteral},
        builtins::{IpBuiltin, RegexBuiltin},
        error::{
            AnalysisAssertions::{self, ContextMissingExpr},
            AnalysisError, AnalysisLocatableError, AnalysisPreconditions,
        },
    },
};

use crate::mel::{
    ast::{
        self, Argument, ArgumentList, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr,
        BooleanLiteral, ComparisonOperator::IP, Expr, FunctionCall, IPAddressLiteral, Identifier,
        NumberLiteral, StringLiteral,
    },
    types::Type,
};

#[derive(Debug, Clone)]
pub enum CompiledConstant {
    Integer(i64),
    Real(f64),
    String(String),
    Boolean(bool),
    Regex(regex_lite::Regex),
    IPAddress((IpAddr, Option<u16>)),
}

impl Display for CompiledConstant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompiledConstant::Integer(i) => write!(f, "{i}"),
            CompiledConstant::Real(r) => write!(f, "{r}"),
            CompiledConstant::String(s) => write!(f, "{s}"),
            CompiledConstant::Boolean(b) => write!(f, "{b}"),
            CompiledConstant::Regex(r) => write!(f, "{r}"),
            CompiledConstant::IPAddress((ip_addr, maybe_nm)) => write!(
                f,
                "{ip_addr}{}",
                if let Some(nm) = maybe_nm {
                    format!("/{nm}")
                } else {
                    "".to_string()
                }
            ),
        }
    }
}

pub struct ConstPrefixEvaluator {}

impl ConstPrefixEvaluator {
    pub fn const_evaluatable(_: &ast::PrefixOperator) -> bool {
        true
    }

    fn evaluate_prefix_expr(
        right: &CompiledConstant,
        right_type: Type,
        op: ast::PrefixOperator,
    ) -> Result<CompiledConstant, Box<AnalysisError>> {
        match op {
            PrefixOperator::Negation(_) => match right {
                CompiledConstant::Boolean(b) => Ok(CompiledConstant::Boolean(!b)),
                _ => Err(AnalysisError::Mismatch(Type::Boolean, right_type).into()),
            },
        }
    }
}

pub struct ConstEvaluator {}

impl ConstEvaluator {
    pub fn const_evaluatable(op: &ast::BinaryInfixOperator) -> bool {
        matches!(op, ast::BinaryInfixOperator::Comparison(IP))
            || !matches!(op, ast::BinaryInfixOperator::Comparison(_))
    }

    fn evaluate_ip_comparison(
        left: &CompiledConstant,
        left_type: Type,
        right: &CompiledConstant,
        right_type: Type,
        equal: bool,
    ) -> Result<CompiledConstant, Box<AnalysisError>> {
        let left = if let CompiledConstant::IPAddress(l) = left {
            l
        } else {
            return Err(AnalysisError::Mismatch(Type::IPAddress, left_type).into());
        };
        let right = if let CompiledConstant::IPAddress(r) = right {
            r
        } else {
            return Err(AnalysisError::Mismatch(Type::IPAddress, right_type).into());
        };

        let (left, right) = match (left, right) {
            ((IpAddr::V4(left), left_nm), (IpAddr::V4(right), right_nm)) => {
                // Mask off the netmask bits from the right operand on both
                // IP addresses to the make the "in the network" comparison
                // a simple equality comparison.

                // Also, mask off the netmask bits from the left operand (first!)
                let left_bits = left.to_bits()
                    & (!(((1u64 << (32 - left_nm.unwrap_or(32))) - 1) as u32))
                    & (!(((1u64 << (32 - right_nm.unwrap_or(32))) - 1) as u32));

                let right_bits =
                    right.to_bits() & (!(((1u64 << (32 - right_nm.unwrap_or(32))) - 1) as u32));

                (
                    IpAddr::V4(Ipv4Addr::from_bits(left_bits)),
                    IpAddr::V4(Ipv4Addr::from_bits(right_bits)),
                )
            }
            ((IpAddr::V6(left), None), (IpAddr::V6(right), _)) => {
                (IpAddr::V6(*left), IpAddr::V6(*right))
            }
            _ => return Ok(CompiledConstant::Boolean(false)),
        };

        println!("left: {left}");
        println!("right: {right}");
        Ok(CompiledConstant::Boolean(if equal {
            left == right
        } else {
            left != right
        }))
    }

    fn evaluate_binary_expr(
        left: &CompiledConstant,
        left_type: Type,
        right: &CompiledConstant,
        right_type: Type,
        op: ast::BinaryInfixOperator,
    ) -> Result<CompiledConstant, Box<AnalysisError>> {
        match op {
            ast::BinaryInfixOperator::Comparison(IP) => {
                Self::evaluate_ip_comparison(left, left_type, right, right_type, true)
            }
            ast::BinaryInfixOperator::Comparison(NIP) => {
                Self::evaluate_ip_comparison(left, left_type, right, right_type, false)
            }
            ast::BinaryInfixOperator::Comparison(_) => {
                Err(AnalysisError::OptimizationNotSupported("Comparison operator".into()).into())
            }
            ast::BinaryInfixOperator::Logic(logic_operator) => {
                let left = if let CompiledConstant::Boolean(l) = left {
                    l
                } else {
                    return Err(AnalysisError::Mismatch(Type::Boolean, left_type).into());
                };
                let right = if let CompiledConstant::Boolean(r) = right {
                    r
                } else {
                    return Err(AnalysisError::Mismatch(Type::Boolean, right_type).into());
                };
                match logic_operator {
                    ast::LogicOperator::And => Ok(CompiledConstant::Boolean(*left && *right)),
                    ast::LogicOperator::Or => Ok(CompiledConstant::Boolean(*left || *right)),
                }
            }
            ast::BinaryInfixOperator::Math(math_operator) => match (left, right) {
                (CompiledConstant::Integer(left), CompiledConstant::Integer(right)) => {
                    match math_operator {
                        ast::MathOperator::Plus => Ok(CompiledConstant::Integer(left + right)),
                        ast::MathOperator::Minus => Ok(CompiledConstant::Integer(left - right)),
                        ast::MathOperator::Multiply => Ok(CompiledConstant::Integer(left * right)),
                        ast::MathOperator::Divide => Ok(CompiledConstant::Integer(left / right)),
                        ast::MathOperator::Modulo => Ok(CompiledConstant::Integer(left % right)),
                    }
                }
                (CompiledConstant::Real(left), CompiledConstant::Real(right)) => {
                    match math_operator {
                        ast::MathOperator::Plus => Ok(CompiledConstant::Real(left + right)),
                        ast::MathOperator::Minus => Ok(CompiledConstant::Real(left - right)),
                        ast::MathOperator::Multiply => Ok(CompiledConstant::Real(left * right)),
                        ast::MathOperator::Divide => Ok(CompiledConstant::Real(left / right)),
                        ast::MathOperator::Modulo => Ok(CompiledConstant::Real(left % right)),
                    }
                }
                (_, _) => Err(AnalysisError::Mismatch(left_type, right_type).into()),
            },
            ast::BinaryInfixOperator::Concat(_) => {
                let left = if let CompiledConstant::String(l) = left {
                    l
                } else {
                    return Err(AnalysisError::Mismatch(Type::String, left_type).into());
                };
                let right = if let CompiledConstant::String(r) = right {
                    r
                } else {
                    return Err(AnalysisError::Mismatch(Type::String, right_type).into());
                };
                Ok(CompiledConstant::String(left.to_owned() + right))
            }
            ast::BinaryInfixOperator::MemberAccess(c) => Err(AnalysisError::AssertionFailure(
                AnalysisAssertions::InvalidOperator(
                    c.to_string(),
                    "evaluate_binary_expr".to_string(),
                ),
            )
            .into()),
        }
    }
}

#[derive(Debug)]
pub enum BuiltinFunctionOptimizerError {}

/// What is required to optimize a call to a MEL builtin function.
pub trait BuiltinFunctionOptimizer<A: Debug + Clone> {
    fn optimize(&self, call: &FunctionCall<A>) -> Result<Expr<A>, BuiltinFunctionOptimizerError>;
}

/// A generator for something that implements [`ParamsStaticAnalyzer`].
pub type BuiltinFunctionOptimizerGenerator<A> =
    fn() -> Option<Box<dyn BuiltinFunctionOptimizer<A>>>;

/// Return a function that, when called, will (optionally) generate a static analyzer for a builtin function.
pub trait BuiltinFunctionStaticOptimizable<A: Debug + Clone> {
    fn params_static_optimizer(&self) -> BuiltinFunctionOptimizerGenerator<A> {
        || None
    }
}

impl BuiltinFunctionStaticOptimizable<Analyzed> for IpBuiltin {
    fn params_static_optimizer(&self) -> BuiltinFunctionOptimizerGenerator<Analyzed> {
        || Some(Box::new(IpBuiltinOptimizer {}))
    }
}

struct IpBuiltinOptimizer {}

/// Optimize a call to the MEL builtin IP function when the argument is a string literal.
impl BuiltinFunctionOptimizer<Analyzed> for IpBuiltinOptimizer {
    fn optimize(
        &self,
        call: &FunctionCall<Analyzed>,
    ) -> Result<Expr<Analyzed>, BuiltinFunctionOptimizerError> {
        match &call.arguments.arguments[0].expr {
            Expr::Literal(
                a @ Literal::IPAddress(IPAddressLiteral { literal, nm }),
                text_location,
                _,
            ) => Ok(Expr::Literal(
                a.clone(),
                text_location.clone(),
                Analyzed {
                    tipe: Type::IPAddress,
                    constant: Some(CompiledConstant::IPAddress((*literal, *nm))),
                },
            )),
            _ => Ok(Expr::FunctionCall(Arc::new(call.clone()))),
        }
    }
}

impl BuiltinFunctionStaticOptimizable<Analyzed> for RegexBuiltin {
    fn params_static_optimizer(&self) -> BuiltinFunctionOptimizerGenerator<Analyzed> {
        || Some(Box::new(RegexBuiltinOptimizer {}))
    }
}

struct RegexBuiltinOptimizer {}

/// Optimize a call to the MEL builtin IP function when the argument is a string literal.
impl BuiltinFunctionOptimizer<Analyzed> for RegexBuiltinOptimizer {
    fn optimize(
        &self,
        call: &FunctionCall<Analyzed>,
    ) -> Result<Expr<Analyzed>, BuiltinFunctionOptimizerError> {
        match &call.arguments.arguments[0].expr {
            Expr::Literal(r @ Literal::Regex(RegexLiteral { literal: re }), text_location, _) => {
                Ok(Expr::Literal(
                    r.clone(),
                    text_location.clone(),
                    Analyzed {
                        tipe: Type::Regex,
                        constant: Some(CompiledConstant::Regex(re.clone())),
                    },
                ))
            }
            _ => Ok(Expr::FunctionCall(Arc::new(call.clone()))),
        }
    }
}

pub struct MelOptimizer {
    builtin_function_optimizers: Scopes<BuiltinFunctionOptimizerGenerator<Analyzed>>,
}

impl Default for MelOptimizer {
    fn default() -> Self {
        Self {
            builtin_function_optimizers: Scopes { scopes: vec![] },
        }
    }
}

impl MelOptimizer {
    pub fn new_with_builtin_optimizers() -> Self {
        Self {
            builtin_function_optimizers: Scopes {
                scopes: vec![builtin_function_optimizers()],
            },
        }
    }
}

// Generate
pub fn builtin_function_optimizers() -> Scope<BuiltinFunctionOptimizerGenerator<Analyzed>> {
    let mut result: Scope<BuiltinFunctionOptimizerGenerator<Analyzed>> = Scope {
        items: HashMap::new(),
    };

    result = result.insert(
        "ip",
        (&IpBuiltin {} as &dyn BuiltinFunctionStaticOptimizable<Analyzed>)
            .params_static_optimizer(),
    );

    result = result.insert(
        "regex",
        (&RegexBuiltin {} as &dyn BuiltinFunctionStaticOptimizable<Analyzed>)
            .params_static_optimizer(),
    );

    result
}

impl AstVisitor<MelAnalysisContext, (), AnalysisLocatableError> for MelOptimizer {
    fn visit_function_call(
        &self,
        ast: &FunctionCall<()>,
        context: MelAnalysisContext,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let expr = context.expr.as_ref().ok_or(AnalysisLocatableError {
            error: AnalysisError::PreconditionFailure(AnalysisPreconditions::ContextMissingExpr(
                "visit_function_call".into(),
            ))
            .into(),
            location: ast.location.clone(),
        })?;

        let analyzed_function_call = match expr {
            Expr::FunctionCall(function_call) => (**function_call).clone(),
            _ => todo!(),
        };

        match &analyzed_function_call.callee {
            Expr::Identifier(identifier) => {
                if let Some(optimizer) = self
                    .builtin_function_optimizers
                    .lookup(&identifier.identifier)
                    && let Some(optimizer) = optimizer()
                {
                    let optimized = optimizer.optimize(&analyzed_function_call).unwrap();
                    Ok(context.update_expr(optimized))
                } else {
                    Ok(context.clone())
                }
            }
            _ => Ok(context.clone()),
        }
    }

    fn visit_identifier(
        &self,
        _ast: &Identifier<()>,
        context: MelAnalysisContext,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        Ok(context.clone())
    }

    fn visit_argument_list(
        &self,
        _ast: &ArgumentList<()>,
        context: MelAnalysisContext,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        Ok(context.clone())
    }

    fn visit_argument(
        &self,
        _: &Argument<()>,
        context: MelAnalysisContext,
        _: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        Ok(context.clone())
    }

    fn visit_binary_expr(
        &self,
        ast: &BinaryExpr<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let expr = context.expr.as_ref().ok_or(AnalysisLocatableError {
            error: AnalysisError::PreconditionFailure(AnalysisPreconditions::ContextMissingExpr(
                "visit_binary_expr".into(),
            ))
            .into(),
            location: ast.location.clone(),
        })?;

        let analyzed_binary_expr = match expr {
            Expr::BinaryExpr(binary_expr) => (**binary_expr).clone(),
            _ => todo!(),
        };

        let left = driver
            .visit(
                &ast.left,
                self,
                context.update_expr(analyzed_binary_expr.left),
            )?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_binary_expr".into(),
                ))
                .into(),
                location: ast.location.clone(),
            })?;

        let right = driver
            .visit(
                &ast.right,
                self,
                context.update_expr(analyzed_binary_expr.right),
            )?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_binary_expr".into(),
                ))
                .into(),
                location: ast.location.clone(),
            })?;

        let constant = match (left.constant(), right.constant()) {
            (Some(cl), Some(cr)) => {
                if ConstEvaluator::const_evaluatable(&ast.op) {
                    Some(
                        ConstEvaluator::evaluate_binary_expr(
                            &cl,
                            left.tipe(),
                            &cr,
                            right.tipe(),
                            ast.op.clone(),
                        )
                        .map_err(|e| AnalysisLocatableError {
                            error: e,
                            location: ast.location.clone(),
                        })?,
                    )
                } else {
                    None
                }
            }
            _ => None,
        };

        Ok(
            context.update_expr(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left,
                right,
                op: ast.op.clone(),
                location: ast.location.clone(),
                aug: Analyzed {
                    tipe: expr.tipe(),
                    constant,
                },
            }))),
        )
    }

    fn visit_literal(
        &self,
        _ast: (&ast::Literal, &TextLocation, &()),
        context: MelAnalysisContext,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        match _ast {
            (b @ ast::Literal::Boolean(v), location, _) => Ok(context.update_expr(Expr::Literal(
                b.clone(),
                location.clone(),
                Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(*v == BooleanLiteral::True)),
                },
            ))),
            (n @ ast::Literal::Number(NumberLiteral { literal: v }), location, _) => Ok(context
                .update_expr(Expr::Literal(
                    n.clone(),
                    location.clone(),
                    Analyzed {
                        tipe: Type::Integer,
                        constant: Some(CompiledConstant::Integer(*v)),
                    },
                ))),
            (n @ ast::Literal::Real(RealLiteral { literal: v }), location, _) => Ok(context
                .update_expr(Expr::Literal(
                    n.clone(),
                    location.clone(),
                    Analyzed {
                        tipe: Type::Real,
                        constant: Some(CompiledConstant::Real(*v)),
                    },
                ))),
            (s @ ast::Literal::String(StringLiteral { literal: v }), location, _) => Ok(context
                .update_expr(Expr::Literal(
                    s.clone(),
                    location.clone(),
                    Analyzed {
                        tipe: Type::String,
                        constant: Some(CompiledConstant::String(v.clone())),
                    },
                ))),
            (r @ ast::Literal::Regex(_), location, _) => Ok(context.update_expr(Expr::Literal(
                r.clone(),
                location.clone(),
                Analyzed {
                    tipe: Type::Regex,
                    constant: None,
                },
            ))),
            (
                ip @ ast::Literal::IPAddress(IPAddressLiteral {
                    literal: ipl,
                    nm: ip_nm,
                }),
                location,
                _,
            ) => Ok(context.update_expr(Expr::Literal(
                ip.clone(),
                location.clone(),
                Analyzed {
                    tipe: Type::IPAddress,
                    constant: Some(CompiledConstant::IPAddress((*ipl, *ip_nm))),
                },
            ))),
        }
    }

    fn visit_ternary_expr(
        &self,
        ast: &ast::TernaryExpr<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let expr = context.expr.as_ref().ok_or(AnalysisLocatableError {
            error: AnalysisError::PreconditionFailure(AnalysisPreconditions::ContextMissingExpr(
                "visit_ternary_expr".into(),
            ))
            .into(),
            location: ast.location.clone(),
        })?;

        let analyzed_binary_expr = match expr {
            Expr::TernaryExpr(ternary_expr) => (**ternary_expr).clone(),
            _ => todo!(),
        };

        let condition = driver
            .visit(
                &ast.condition,
                self,
                context.update_expr(analyzed_binary_expr.condition),
            )?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_ternary_expr".into(),
                ))
                .into(),
                location: ast.location.clone(),
            })?;
        let yes = driver
            .visit(
                &ast.yes,
                self,
                context.update_expr(analyzed_binary_expr.yes),
            )?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_ternary_expr".into(),
                ))
                .into(),
                location: ast.location.clone(),
            })?;

        let no = driver
            .visit(&ast.no, self, context.update_expr(analyzed_binary_expr.no))?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_ternary_expr".into(),
                ))
                .into(),
                location: ast.location.clone(),
            })?;

        let condition_c = match condition.constant() {
            Some(condition_c) => condition_c,
            None => {
                return Ok(
                    context.update_expr(Expr::TernaryExpr(Arc::new(ast::TernaryExpr {
                        condition,
                        yes,
                        no,
                        location: ast.location.clone(),
                        aug: Analyzed {
                            tipe: expr.tipe(),
                            constant: None,
                        },
                    }))),
                );
            }
        };

        let condition_c = match condition_c {
            CompiledConstant::Boolean(b) => b,
            e => {
                return Err(AnalysisLocatableError {
                    error: AnalysisError::AssertionFailure(
                        AnalysisAssertions::ContextWrongExprType(
                            "Boolean".to_string(),
                            e.to_string(),
                            "visit_ternary_expr".to_string(),
                        ),
                    )
                    .into(),
                    location: ast.location.clone(),
                });
            }
        };

        let constant_result = if condition_c { &yes } else { &no }.constant();

        Ok(
            context.update_expr(Expr::TernaryExpr(Arc::new(ast::TernaryExpr {
                condition,
                yes,
                no,
                location: ast.location.clone(),
                aug: Analyzed {
                    tipe: expr.tipe(),
                    constant: constant_result,
                },
            }))),
        )
    }

    fn visit_member_access_expr(
        &self,
        _ast: &ast::MemberAccessExpression<()>,
        context: MelAnalysisContext,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        Ok(context.clone())
    }

    fn visit_prefix_expr(
        &self,
        ast: &ast::PrefixExpr<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let expr = context.expr.as_ref().ok_or(AnalysisLocatableError {
            error: AnalysisError::PreconditionFailure(AnalysisPreconditions::ContextMissingExpr(
                "visit_prefix_expr".into(),
            ))
            .into(),
            location: ast.location.clone(),
        })?;

        let analyzed_prefix_expr = match expr {
            Expr::PrefixExpr(prefix_expr) => (**prefix_expr).clone(),
            _ => todo!(),
        };

        let right = driver
            .visit(
                &ast.right,
                self,
                context.update_expr(analyzed_prefix_expr.right),
            )?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_prefix_expr".into(),
                ))
                .into(),
                location: ast.location.clone(),
            })?;

        let constant = match right.constant() {
            Some(cr) => {
                if ConstPrefixEvaluator::const_evaluatable(&ast.op) {
                    Some(
                        ConstPrefixEvaluator::evaluate_prefix_expr(
                            &cr,
                            right.tipe(),
                            ast.op.clone(),
                        )
                        .map_err(|e| AnalysisLocatableError {
                            error: e,
                            location: ast.location.clone(),
                        })?,
                    )
                } else {
                    None
                }
            }
            _ => None,
        };

        Ok(
            context.update_expr(Expr::PrefixExpr(Arc::new(ast::PrefixExpr {
                right,
                op: ast.op.clone(),
                location: ast.location.clone(),
                aug: Analyzed {
                    tipe: expr.tipe(),
                    constant,
                },
            }))),
        )
    }
}

#[cfg(test)]
mod optimizer_tests {
    use crate::{
        environment::scope::Scope,
        mel::{
            analysis::{Analyzed, MelAnalysisContext, MelTypeChecker},
            ast::{AstVisitorDriver, BinaryExpr, Expr, PrefixExpr},
            compiler::compile,
            optimize::{CompiledConstant, MelOptimizer},
            types::{Type, builtin_function_types},
        },
    };
    use std::{assert_matches, net::Ipv4Addr};

    #[test]
    fn test_optimize_prefix_bang() {
        let expr = "!true";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let prefix_expr = match result {
            Expr::PrefixExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *prefix_expr,
            PrefixExpr::<Analyzed> {
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(false)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_prefix_bang_false() {
        let expr = "!false";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let prefix_expr = match result {
            Expr::PrefixExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *prefix_expr,
            PrefixExpr::<Analyzed> {
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(true)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_binary_expr() {
        let expr = "5 + 3";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Integer,
                    constant: Some(CompiledConstant::Integer(8)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr() {
        let expr = "5 + 3 + (8 * 11)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Integer,
                    constant: Some(CompiledConstant::Integer(96)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr2() {
        let expr = "(8 * 11) / 8";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Integer,
                    constant: Some(CompiledConstant::Integer(11)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr3() {
        let expr = "(8 * 11) % 2";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Integer,
                    constant: Some(CompiledConstant::Integer(0)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr4() {
        let expr = "\"testing\" . \"one\"";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            &*binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::String,
                    constant: Some(CompiledConstant::String(a)),
                }
            } if a == "testingone"
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr5() {
        let expr = "(\"testing\" . \"one\") . \"two\"";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            &*binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::String,
                    constant: Some(CompiledConstant::String(a)),
                }
            } if a == "testingonetwo"
        );
    }

    #[test]
    fn test_optimize_logical_binary_expr() {
        let expr = "true or false";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(true)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_logical_binary_expr2() {
        let expr = "true and false";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(false)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_comparison_expr() {
        let expr = "5 < 4";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: None,
                }
            }
        );
    }

    #[test]
    fn test_optimize_ip_builtin_call() {
        let expr = "ip(\"8.8.8.8\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let analyzed_expr = match result {
            Expr::Literal(_, _, analyzed) => analyzed,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed {
                tipe: Type::IPAddress,
                constant: Some(CompiledConstant::IPAddress((ipa, None)))
            }
            if ipa ==Ipv4Addr::from_octets([8,8,8,8])
        );
    }

    #[test]
    #[ignore = "Fix forthcoming"]
    fn test_optimize_ip_builtin_call_argument() {
        let expr = "string(ip(\"8.8.8.8\"))";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");

        println!("result: {result:?}");
        let analyzed_expr = match result {
            Expr::Literal(_, _, analyzed) => analyzed,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed {
                tipe: Type::IPAddress,
                constant: Some(CompiledConstant::IPAddress((ipa, None)))
            }
            if ipa ==Ipv4Addr::from_octets([8,8,8,8])
        );
    }

    #[test]
    fn test_wont_optimize_ip_builtin_call() {
        let expr = "ip(a)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();

        let mut variable_type_scope: Scope<Type> = Scope::default();
        variable_type_scope = variable_type_scope.insert("a", Type::String);

        let context =
            context.update_scopes(&(&builtin_function_types() + &variable_type_scope).into());

        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let analyzed_expr = match result {
            Expr::FunctionCall(analyzed) => analyzed.aug.clone(),
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed {
                tipe: Type::IPAddress,
                constant: None,
            }
        );
    }

    #[test]
    fn test_optimize_ip_builtin_call_with_netmask() {
        let expr = "ip(\"8.8.8.8/16\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let analyzed_expr = match result {
            Expr::Literal(_, _, analyzed) => analyzed,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed {
                tipe: Type::IPAddress,
                constant: Some(CompiledConstant::IPAddress((ipa, Some(16u16))))
            }
            if ipa ==Ipv4Addr::from_octets([8,8,8,8])
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr() {
        let expr = "ip(\"8.8.8.8\") ipmatch ip(\"5.5.5.5\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(false)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr2() {
        let expr = "ip(\"5.5.5.5\") ipmatch ip(\"5.5.5.5\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(true)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr3() {
        let expr = "ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\") ipmatch ip(\"5.5.5.5\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(false)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr4() {
        let expr = "ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\") ipmatch ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(true)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr5() {
        let expr = "ip(\"8.8.8.8\") ipmatch ip(\"8.8.5.5/16\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(true)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr6() {
        let expr = "ip(\"8.8.8.8/8\") ipmatch ip(\"8.0.5.5/16\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(true)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr7() {
        let expr = "ip(\"0.0.0.0\") ipmatch ip(\"255.5.5.5/4\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(false)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr8() {
        let expr = "ip(\"0.0.0.0\") ipmatch ip(\"255.5.5.5/0\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            BinaryExpr::<Analyzed> {
                left: _,
                right: _,
                op: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Boolean,
                    constant: Some(CompiledConstant::Boolean(true)),
                }
            }
        );
    }

    #[test]
    fn test_optimize_regex_builtin_call() {
        let expr = "regex(\"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let analyzed_expr = match result {
            Expr::Literal(_, _, analyzed) => analyzed,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed {
                tipe: Type::Regex,
                constant: Some(CompiledConstant::Regex(re))
            }
            if format!("{re}").contains("testing")
        );
    }

    #[test]
    fn test_optimize_regex_builtin_call2() {
        let expr = "regex(\"t[es]ting\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let analyzed_expr = match result {
            Expr::Literal(_, _, analyzed) => analyzed,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed {
                tipe: Type::Regex,
                constant: Some(CompiledConstant::Regex(re))
            }
            if format!("{re}").contains("t[es]ting")
        );
    }
}
