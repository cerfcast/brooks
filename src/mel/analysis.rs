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

//! Analyse a MEL expression

use std::{
    fmt::{Debug, Display},
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
};

use crate::{
    common::TextLocation,
    environment::scope::Scopes,
    mel::{
        ast::{ComparisonOperator::NIP, PrefixExpr, PrefixOperator, RealLiteral},
        error::{AnalysisAssertions, AnalysisError, AnalysisLocatableError, AnalysisPreconditions},
        types::{ArgumentTypeList, ParamsTypeCheckerError, ParamsTypeCheckerGenerator},
    },
};

use crate::mel::{
    analysis::AnalysisAssertions::{
        ContextMissingExpr, ContextMissingParams, ContextWrongExprType,
    },
    ast::{
        self, Argument, ArgumentList, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr,
        BinaryInfixOperator, BooleanLiteral,
        ComparisonOperator::{IP, Re},
        Expr, FunctionCall, IPAddressLiteral, Identifier, MemberAccessExpression, NumberLiteral,
        StringLiteral, TernaryExpr,
    },
    error::AnalysisError::{AssertionFailure, InvalidType, Mismatch, UnknownIdentifier},
    types::{
        self,
        Type::{self, Struct},
    },
};

#[derive(Debug, Clone)]
pub enum CompiledConstant {
    Integer(i64),
    Real(f64),
    String(String),
    Boolean(bool),
    IPAddress((IpAddr, Option<usize>)),
}

#[derive(Debug, Clone)]
pub struct Analyzed {
    pub tipe: Type,
    pub constant: Option<CompiledConstant>,
}

impl Expr<Analyzed> {
    pub fn tipe(&self) -> Type {
        match self {
            Expr::FunctionCall(function_call) => function_call.aug.tipe.clone(),
            Expr::BinaryExpr(binary_expr) => binary_expr.aug.tipe.clone(),
            Expr::PrefixExpr(prefix_expr) => prefix_expr.aug.tipe.clone(),
            Expr::TernaryExpr(ternary_expr) => ternary_expr.aug.tipe.clone(),
            Expr::Identifier(identifier) => identifier.aug.tipe.clone(),
            Expr::ArgumentList(argument_list) => argument_list.aug.tipe.clone(),
            Expr::Argument(argument) => argument.aug.tipe.clone(),
            Expr::MemberAccess(member) => member.aug.tipe.clone(),
            Expr::Literal(_, _, aug) => aug.tipe.clone(),
        }
    }

    pub fn constant(&self) -> Option<CompiledConstant> {
        let analyzed = match self {
            Expr::FunctionCall(function_call) => &function_call.aug,
            Expr::BinaryExpr(binary_expr) => &binary_expr.aug,
            Expr::PrefixExpr(prefix_expr) => &prefix_expr.aug,
            Expr::TernaryExpr(ternary_expr) => &ternary_expr.aug,
            Expr::Identifier(identifier) => &identifier.aug,
            Expr::ArgumentList(argument_list) => &argument_list.aug,
            Expr::Argument(argument) => &argument.aug,
            Expr::MemberAccess(member) => &member.aug,
            Expr::Literal(_, _, aug) => aug,
        };
        analyzed.constant.clone()
    }
}

impl<A: Clone + Debug> Display for Expr<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Expr::FunctionCall(_) => write!(f, "FunctionCall"),
            Expr::BinaryExpr(_) => write!(f, "BinaryExpr"),
            Expr::PrefixExpr(_) => write!(f, "PrefixExpr"),
            Expr::TernaryExpr(_) => write!(f, "TernaryExpr"),
            Expr::Identifier(_) => write!(f, "Identifier"),
            Expr::ArgumentList(_) => write!(f, "ArgumentList"),
            Expr::Argument(_) => write!(f, "Argument"),
            Expr::MemberAccess(_) => write!(f, "MemberAccess"),
            Expr::Literal(_, _, _) => write!(f, "Literal"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MelAnalysisContext {
    pub expr: Option<Expr<Analyzed>>,
    pub ptcg: Option<ParamsTypeCheckerGenerator>,
    pub scopes: Scopes<Type>,
}

impl MelAnalysisContext {
    pub fn update_expr(&self, new: Expr<Analyzed>) -> Self {
        MelAnalysisContext {
            expr: Some(new),
            ptcg: self.ptcg,
            scopes: self.scopes.clone(),
        }
    }
    pub fn update_scopes(&self, new: &Scopes<Type>) -> Self {
        MelAnalysisContext {
            expr: self.expr.clone(),
            ptcg: self.ptcg,
            scopes: new.clone(),
        }
    }
    pub fn update_param_type_checker_generator(&self, ptcg: ParamsTypeCheckerGenerator) -> Self {
        MelAnalysisContext {
            expr: self.expr.clone(),
            ptcg: Some(ptcg),
            scopes: self.scopes.clone(),
        }
    }
}

impl From<Vec<Argument<Analyzed>>> for ArgumentTypeList {
    fn from(value: Vec<Argument<Analyzed>>) -> Self {
        ArgumentTypeList {
            args: value.iter().map(|a| a.expr.tipe()).collect(),
        }
    }
}

pub struct MelTypeChecker {}

impl AstVisitor<MelAnalysisContext, (), AnalysisLocatableError> for MelTypeChecker {
    fn visit_function_call(
        &self,
        ast: &FunctionCall<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let callee = driver.visit(&ast.callee, self, context.clone())?;

        let callee = if let Some(callee) = callee.expr {
            callee
        } else {
            return Err(AnalysisLocatableError {
                error: AssertionFailure(AnalysisAssertions::ContextMissingExpr(
                    "visit_function_call".to_string(),
                ))
                .into(),
                location: ast.location.clone(),
            });
        };

        let fn_params = match callee.tipe() {
            Type::Function(_, return_type_generator, param_type_checker_generator) => {
                let return_type = return_type_generator();
                (return_type, param_type_checker_generator)
            }
            _ => unreachable!(), // TODO: Check whether this scenario is _really_ unreachable.
        };

        let context_with_params = context.update_param_type_checker_generator(fn_params.1);
        let args = self.visit_argument_list(&ast.arguments, context_with_params, driver)?;
        let args = match args.expr.unwrap() {
            Expr::ArgumentList(argument_list) => Ok(argument_list),
            e => Err(AssertionFailure(ContextWrongExprType(
                "ArgumentList".to_string(),
                e.to_string(),
                "visit_function_call".to_string(),
            ))
            .into()),
        }
        .map_err(|e| AnalysisLocatableError {
            error: e,
            location: ast.location.clone(),
        })?;

        Ok(
            context.update_expr(Expr::FunctionCall(Arc::new(FunctionCall {
                callee: callee.clone(),
                location: ast.location.clone(),
                arguments: (*args).clone(),
                aug: Analyzed {
                    tipe: fn_params.0.clone(),
                    constant: None,
                },
            }))),
        )
    }

    fn visit_identifier(
        &self,
        ast: &Identifier<()>,
        context: MelAnalysisContext,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let found_id = context
            .scopes
            .lookup(&ast.identifier)
            .ok_or(AnalysisLocatableError {
                error: UnknownIdentifier(ast.identifier.clone()).into(),
                location: ast.location.clone(),
            })?;

        Ok(context.update_expr(Expr::Identifier(Arc::new(Identifier {
            identifier: ast.identifier.clone(),
            location: ast.location.clone(),
            aug: Analyzed {
                tipe: found_id,
                constant: None,
            },
        }))))
    }

    fn visit_argument_list(
        &self,
        ast: &ArgumentList<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let ptcg = context.ptcg.ok_or(AnalysisLocatableError {
            error: AssertionFailure(ContextMissingParams).into(),
            location: ast.location.clone(),
        })?;

        let ptc = ptcg();

        let mut arg_types: Vec<Argument<Analyzed>> = vec![];
        for arg in &ast.arguments {
            let arg = self
                .visit_argument(arg, context.clone(), driver)?
                .expr
                .ok_or(AnalysisLocatableError {
                    error: AnalysisError::AssertionFailure(ContextMissingExpr(
                        "visit_argument_list".into(),
                    ))
                    .into(),
                    location: arg.location.clone(),
                })?;
            let arg = match arg {
                Expr::Argument(argument) => Ok(argument),
                e => Err(AssertionFailure(ContextWrongExprType(
                    "Argument".to_string(),
                    e.to_string(),
                    "visit_argument_list".to_string(),
                ))),
            }
            .map_err(|e| AnalysisLocatableError {
                error: e.into(),
                location: ast.location.clone(),
            })?;
            arg_types.push((*arg).clone());
        }

        ptc.check(arg_types.clone().into()).map_err(|e| {
            let error = match e {
                ParamsTypeCheckerError::Miscount(expected, actual) => {
                    AnalysisError::Miscount(expected, actual)
                }
                ParamsTypeCheckerError::Mismatch(expected, actual) => {
                    AnalysisError::Mismatch(expected, actual)
                }
            };
            AnalysisLocatableError {
                error: error.into(),
                location: ast.location.clone(),
            }
        })?;

        Ok(
            context.update_expr(Expr::ArgumentList(Arc::new(ArgumentList {
                arguments: arg_types,
                location: ast.location.clone(),
                aug: Analyzed {
                    tipe: Type::Nil,
                    constant: None,
                },
            }))),
        )
    }

    fn visit_argument(
        &self,
        ast: &Argument<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let arg =
            driver
                .visit(&ast.expr, self, context.clone())?
                .expr
                .ok_or(AnalysisLocatableError {
                    error: AnalysisError::AssertionFailure(ContextMissingExpr(
                        "visit_argument".into(),
                    ))
                    .into(),
                    location: ast.location.clone(),
                })?;

        let arg_type = arg.tipe();
        Ok(context.update_expr(Expr::Argument(Arc::new(Argument {
            expr: arg,
            location: ast.location.clone(),
            aug: Analyzed {
                tipe: arg_type,
                constant: None,
            },
        }))))
    }

    fn visit_binary_expr(
        &self,
        ast: &BinaryExpr<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let left =
            driver
                .visit(&ast.left, self, context.clone())?
                .expr
                .ok_or(AnalysisLocatableError {
                    error: AnalysisError::AssertionFailure(ContextMissingExpr(
                        "visit_binary_expr".into(),
                    ))
                    .into(),
                    location: ast.left.location(),
                })?;
        let right = driver
            .visit(&ast.right, self, context.clone())?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_binary_expr".into(),
                ))
                .into(),
                location: ast.right.location(),
            })?;

        let left_type = left.tipe();
        let right_type = right.tipe();

        let (valid_types, result_type) = match &ast.op {
            BinaryInfixOperator::Logic(_) => (vec![Type::Boolean], Type::Boolean),
            BinaryInfixOperator::Comparison(Re) => (vec![Type::Regex, Type::String], Type::Boolean),
            BinaryInfixOperator::Comparison(IP) => (vec![Type::IPAddress], Type::Boolean),
            BinaryInfixOperator::Comparison(NIP) => (vec![Type::IPAddress], Type::Boolean),
            BinaryInfixOperator::Comparison(_) => (
                vec![Type::Boolean, Type::String, Type::Integer, Type::Real],
                Type::Boolean,
            ),
            BinaryInfixOperator::Math(_) => {
                // If the left operand is real, then that takes priority.
                if left_type == Type::Real {
                    (vec![Type::Real], Type::Real)
                } else {
                    // Anything else should be an integer -- even if that means an error is discovered later.
                    // TODO: Determine how to give a better error message here.
                    (vec![Type::Integer], Type::Integer)
                }
            }
            BinaryInfixOperator::Concat(_) => (vec![Type::String], Type::String),
            BinaryInfixOperator::MemberAccess(e) => {
                return Err(AnalysisLocatableError {
                    error: AnalysisError::AssertionFailure(AnalysisAssertions::InvalidOperator(
                        e.to_string(),
                        "visit_binary_expr".to_string(),
                    ))
                    .into(),
                    location: ast.right.location(),
                });
            }
        };
        if !valid_types.contains(&left_type) {
            return Err(AnalysisLocatableError {
                error: InvalidType(valid_types, left_type).into(),
                location: left.location(),
            });
        }
        if !valid_types.contains(&right_type) {
            return Err(AnalysisLocatableError {
                error: InvalidType(valid_types, right_type).into(),
                location: right.location(),
            });
        }

        // If the operator is the regex operator, then there is special handling.
        if let BinaryInfixOperator::Comparison(Re) = ast.op {
            if left_type != Type::String {
                return Err(AnalysisLocatableError {
                    error: Mismatch(Type::String, left_type).into(),
                    location: left.location(),
                });
            }
            if right_type != Type::Regex {
                return Err(AnalysisLocatableError {
                    error: Mismatch(Type::Regex, right_type).into(),
                    location: right.location(),
                });
            }
            return Ok(context.update_expr(Expr::BinaryExpr(Arc::new(BinaryExpr {
                left,
                right,
                op: ast.op.clone(),
                location: ast.location.clone(),
                aug: Analyzed {
                    tipe: result_type,
                    constant: None,
                },
            }))));
        }

        // Otherwise, the types just need to be equal!
        if left_type != right_type {
            return Err(AnalysisLocatableError {
                error: Mismatch(left_type, right_type).into(),
                location: right.location(),
            });
        }

        Ok(context.update_expr(Expr::BinaryExpr(Arc::new(BinaryExpr {
            left,
            right,
            op: ast.op.clone(),
            location: ast.location.clone(),
            aug: Analyzed {
                tipe: result_type,
                constant: None,
            },
        }))))
    }

    fn visit_literal(
        &self,
        ast: (&ast::Literal, &TextLocation, &()),
        context: MelAnalysisContext,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        match ast {
            (b @ ast::Literal::Boolean(_), location, _) => Ok(context.update_expr(Expr::Literal(
                b.clone(),
                location.clone(),
                Analyzed {
                    tipe: Type::Boolean,
                    constant: None,
                },
            ))),
            (n @ ast::Literal::Number(_), location, _) => Ok(context.update_expr(Expr::Literal(
                n.clone(),
                location.clone(),
                Analyzed {
                    tipe: Type::Integer,
                    constant: None,
                },
            ))),
            (n @ ast::Literal::Real(_), location, _) => Ok(context.update_expr(Expr::Literal(
                n.clone(),
                location.clone(),
                Analyzed {
                    tipe: Type::Real,
                    constant: None,
                },
            ))),
            (s @ ast::Literal::String(_), location, _) => Ok(context.update_expr(Expr::Literal(
                s.clone(),
                location.clone(),
                Analyzed {
                    tipe: Type::String,
                    constant: None,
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
            (ip @ ast::Literal::IPAddress(_), location, _) => {
                Ok(context.update_expr(Expr::Literal(
                    ip.clone(),
                    location.clone(),
                    Analyzed {
                        tipe: Type::IPAddress,
                        constant: None,
                    },
                )))
            }
        }
    }

    fn visit_ternary_expr(
        &self,
        ast: &TernaryExpr<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let condition = driver
            .visit(&ast.condition, self, context.clone())?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_ternary_expr".into(),
                ))
                .into(),
                location: ast.condition.location(),
            })?;
        let yes =
            driver
                .visit(&ast.yes, self, context.clone())?
                .expr
                .ok_or(AnalysisLocatableError {
                    error: AnalysisError::AssertionFailure(ContextMissingExpr(
                        "visit_ternary_expr".into(),
                    ))
                    .into(),
                    location: ast.yes.location(),
                })?;

        let no =
            driver
                .visit(&ast.no, self, context.clone())?
                .expr
                .ok_or(AnalysisLocatableError {
                    error: AnalysisError::AssertionFailure(ContextMissingExpr(
                        "visit_ternary_expr".into(),
                    ))
                    .into(),
                    location: ast.no.location(),
                })?;

        let condition_type = condition.tipe();
        let yes_type = yes.tipe();
        let no_type = no.tipe();

        if condition_type != Type::Boolean {
            return Err(AnalysisLocatableError {
                error: Mismatch(Type::Boolean, condition_type).into(),
                location: ast.location.clone(),
            });
        }

        if yes_type != no_type {
            return Err(AnalysisLocatableError {
                error: Mismatch(yes_type, no_type).into(),
                location: ast.location.clone(),
            });
        }

        Ok(context.update_expr(Expr::TernaryExpr(Arc::new(TernaryExpr {
            condition,
            yes,
            no,
            location: ast.location.clone(),
            aug: Analyzed {
                tipe: yes_type,
                constant: None,
            },
        }))))
    }

    fn visit_member_access_expr(
        &self,
        ast: &ast::MemberAccessExpression<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let base =
            driver
                .visit(&ast.base, self, context.clone())?
                .expr
                .ok_or(AnalysisLocatableError {
                    error: AnalysisError::AssertionFailure(ContextMissingExpr(
                        "visit_member_access_expr".into(),
                    ))
                    .into(),
                    location: ast.base.location(),
                })?;

        let struct_type = match base.tipe() {
            Type::Struct(struct_type) => struct_type,
            t => {
                return Err(AnalysisLocatableError {
                    error: AnalysisError::Mismatch(Struct(types::Struct::new("TODO")), t).into(),
                    location: ast.base.location(),
                });
            }
        };

        let member_type =
            struct_type
                .type_for_field(&ast.member.identifier)
                .ok_or(AnalysisLocatableError {
                    error: AnalysisError::UnknownField(
                        struct_type.name,
                        ast.member.identifier.clone(),
                    )
                    .into(),
                    location: ast.base.location(),
                })?;

        Ok(
            context.update_expr(Expr::MemberAccess(Arc::new(MemberAccessExpression {
                base,
                oper: ast.oper.clone(),
                member: Identifier {
                    identifier: ast.member.identifier.clone(),
                    aug: Analyzed {
                        tipe: types::Type::Nil,
                        constant: None,
                    },
                    location: ast.location.clone(),
                },
                location: ast.location.clone(),
                aug: Analyzed {
                    tipe: member_type,
                    constant: None,
                },
            }))),
        )
    }

    fn visit_prefix_expr(
        &self,
        ast: &ast::PrefixExpr<()>,
        context: MelAnalysisContext,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        let right = driver
            .visit(&ast.right, self, context.clone())?
            .expr
            .ok_or(AnalysisLocatableError {
                error: AnalysisError::AssertionFailure(ContextMissingExpr(
                    "visit_prefix_expr".into(),
                ))
                .into(),
                location: ast.right.location(),
            })?;

        let right_type = right.tipe();

        let (valid_types, result_type) = match &ast.op {
            PrefixOperator::Negation(_) => (vec![Type::Boolean], Type::Boolean),
        };
        if !valid_types.contains(&right_type) {
            return Err(AnalysisLocatableError {
                error: InvalidType(valid_types, right_type).into(),
                location: right.location(),
            });
        }

        Ok(context.update_expr(Expr::PrefixExpr(Arc::new(PrefixExpr {
            right,
            op: ast.op.clone(),
            location: ast.location.clone(),
            aug: Analyzed {
                tipe: result_type,
                constant: None,
            },
        }))))
    }
}

#[cfg(test)]
mod type_check_tests {
    use crate::common::TextLocation;
    use crate::mel::MEL_USER_SET_VARIABLE_STRUCT_NAME;
    use crate::mel::types::Type::{IPAddress, Real};
    use crate::mel::types::{
        BuiltinFunctionType, IntegerBuiltin, RealBuiltin, SimpleParamTypeChecker, StringBuiltin,
        minimal_core_variable_types,
    };
    use crate::mel::{
        analysis::{AnalysisError, Analyzed, MelAnalysisContext, MelTypeChecker},
        ast::{AstVisitorDriver, BinaryExpr, Expr, FunctionCall, Identifier},
        compiler::compile,
        types::{
            self,
            Type::{self, Boolean, Function, Integer},
        },
    };
    use std::assert_matches;

    #[test]
    fn test_type_check_literal() {
        let expr = "5";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let aug = match result {
            Expr::Literal(_, _, c) => c,
            _ => todo!(),
        };

        assert_matches!(
            aug,
            Analyzed {
                tipe: Type::Integer,
                constant: None,
            }
        )
    }

    #[test]
    fn test_type_check_invalid_regex_expr() {
        let expr = "\"testing\" ~= /[tsting/";

        let compile_result = compile(expr);
        let _ =
            compile_result.expect_err("Could compile expression with invalid regular expression.");
    }

    #[test]
    fn test_type_check_binary_regex_expr() {
        let expr = "\"testing\" ~= /testing/";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(binary_expr) => binary_expr,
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
                    constant: _
                }
            }
        )
    }

    #[test]
    fn test_type_check_binary_regex_expr_error() {
        let expr = "5 ~= /testing/";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 0,
                extent: 1
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::InvalidType(i, Integer)
            if i == vec![Type::Regex, Type::String]
        )
    }

    #[test]
    fn test_type_check_binary_regex_expr_error_reverse() {
        let expr = "\"/testing/\" ~= false";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 15,
                extent: 5
            }
        );
        assert_matches!(*result.error,
            AnalysisError::InvalidType(i, Boolean)
            if i == vec![Type::Regex, Type::String]
        )
    }

    #[test]
    fn test_type_check_binary_regex_expr_error_two_res() {
        let expr = "/testing/ ~= /[\\W]/";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");
        assert_eq!(
            result.location,
            TextLocation {
                start: 0,
                extent: 9
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::Mismatch(Type::String, Type::Regex)
        )
    }

    #[test]
    fn test_type_check_binary_regex_expr_error_two_strings() {
        let expr = "\"testing\" ~= \"hello\"";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 13,
                extent: 7
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::Mismatch(Type::Regex, Type::String)
        )
    }

    #[test]
    fn test_type_check_binary_expr() {
        let expr = "5 + 3";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(binary_expr) => binary_expr,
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
                    constant: _
                }
            }
        )
    }

    #[test]
    fn test_type_check_binary_expr_mixed_precision() {
        let expr = "5 + 3.0";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with invalid types");

        assert_eq!(
            result.location,
            TextLocation {
                start: 4,
                extent: 3
            }
        );
        assert_matches!(
            *result.error,
                AnalysisError::InvalidType(x, types::Type::Real)
            if x == vec![Integer]
        )
    }

    #[test]
    fn test_type_check_binary_expr_mixed_precision_flip() {
        let expr = "5.0 + 8";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with invalid types");

        assert_eq!(
            result.location,
            TextLocation {
                start: 6,
                extent: 1
            }
        );
        assert_matches!(
            *result.error,
                AnalysisError::InvalidType(x, types::Type::Integer)
            if x == vec![Real]
        )
    }

    #[test]
    fn test_type_check_binary_expr_nested() {
        let expr = "5 + (3 * 8)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(binary_expr) => binary_expr,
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
                    constant: _
                }
            }
        );
    }

    #[test]
    fn test_type_check_binary_expr_error() {
        let expr = "5 + \"testing\"";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with invalid types");

        assert_eq!(
            result.location,
            TextLocation {
                start: 4,
                extent: 9
            }
        );
        assert_matches!(
            *result.error,
                AnalysisError::InvalidType(x, types::Type::String)
            if x == vec![Integer]
        )
    }

    #[test]
    fn test_type_check_identifier_missing() {
        let expr = "a";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with missing identifier");

        assert_eq!(
            result.location,
            TextLocation {
                start: 0,
                extent: 1
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::UnknownIdentifier(a)
            if a == "a"
        )
    }

    #[test]
    fn test_type_check_identifier_in_expression() {
        let expr = "5 + a";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert("a", Integer));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze expression with missing identifier");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(binary_expr) => binary_expr,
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
                    constant: _
                }
            }
        );
    }

    #[test]
    fn test_type_check_bool_to_math_operator() {
        let expr = "false + true";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert("a", Integer));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 0,
                extent: 5
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::InvalidType(a, Boolean)
        if a == vec![Integer]
        )
    }

    #[test]
    fn test_type_check_bool_to_math_operator2() {
        let expr = "5 + true";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert("a", Integer));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 4,
                extent: 4
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::InvalidType(a, Boolean)
        if a == vec![Integer]
        )
    }

    #[test]
    fn test_type_check_identifier() {
        let expr = "a";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert("a", Integer));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze expression with missing identifier");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::Identifier(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            Identifier::<Analyzed> {
                identifier: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Integer,
                    constant: _
                }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_integer_error() {
        let expr = "integer(0, 1)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        let b = IntegerBuiltin {};

        context = context.update_scopes(&context.scopes.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.params_type_checker(),
            ),
        ));

        let result = driver.visit(&ast, &visitor, context).expect_err(
            "Could analyze call of builtin function with incorrect number of parameters",
        );

        assert_eq!(
            result.location,
            TextLocation {
                start: 7,
                extent: 6
            }
        );
        assert_matches!(*result.error, AnalysisError::Miscount(1, 2))
    }

    #[test]
    fn test_type_check_function_call_real_error() {
        let expr = "real(0, 1)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        let b = RealBuiltin {};

        context = context.update_scopes(&context.scopes.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.params_type_checker(),
            ),
        ));

        let result = driver.visit(&ast, &visitor, context).expect_err(
            "Could analyze call of builtin function with incorrect number of parameters",
        );

        assert_eq!(
            result.location,
            TextLocation {
                start: 4,
                extent: 6
            }
        );
        assert_matches!(*result.error, AnalysisError::Miscount(1, 2))
    }

    #[test]
    fn test_type_check_function_call_string_error() {
        let expr = "string(0, 1)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        let b = StringBuiltin {};

        context = context.update_scopes(&context.scopes.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.params_type_checker(),
            ),
        ));

        let result = driver.visit(&ast, &visitor, context).expect_err(
            "Could analyze call of builtin function with incorrect number of parameters",
        );

        assert_eq!(
            result.location,
            TextLocation {
                start: 6,
                extent: 6
            }
        );
        assert_matches!(*result.error, AnalysisError::Miscount(1, 2))
    }

    #[test]
    fn test_type_check_function_call() {
        let expr = "testing(5)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert(
            "testing",
            Function(
                "testing".to_string(),
                || Type::Integer,
                || {
                    Box::new(SimpleParamTypeChecker {
                        p: types::ParameterTypesList {
                            params: vec![Type::Integer],
                        },
                    })
                },
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze expression with missing identifier");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::FunctionCall(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            FunctionCall::<Analyzed> {
                callee: _,
                location: _,
                arguments: _,
                aug: Analyzed {
                    tipe: Integer,
                    constant: _
                }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_error() {
        let expr = "use_me(5)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert(
            "use",
            Function(
                "testing".to_string(),
                || Type::Integer,
                || {
                    Box::new(SimpleParamTypeChecker {
                        p: types::ParameterTypesList {
                            params: vec![Type::Integer],
                        },
                    })
                },
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with missing identifier");

        assert_matches!(
            *result.error, AnalysisError::UnknownIdentifier(a)
            if a == "use_me"
        )
    }

    #[test]
    fn test_type_check_function_call_error_wrong_argument_count() {
        let expr = "use(5)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert(
            "use",
            Function(
                "use".to_string(),
                || Type::Integer,
                || {
                    Box::new(SimpleParamTypeChecker {
                        p: types::ParameterTypesList {
                            params: vec![Type::Integer, Type::String],
                        },
                    })
                },
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with miscounted params/args");

        assert_matches!(*result.error, AnalysisError::Miscount(2, 1))
    }

    #[test]
    fn test_type_check_function_call_in_expression() {
        let expr = "use_me(5)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert(
            "use_me",
            Function(
                "use_me".to_string(),
                || Type::Integer,
                || {
                    Box::new(SimpleParamTypeChecker {
                        p: types::ParameterTypesList {
                            params: vec![Type::Integer],
                        },
                    })
                },
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze expression");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::FunctionCall(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            FunctionCall::<Analyzed> {
                callee: _,
                arguments: _,
                location: _,
                aug: Analyzed {
                    tipe: Integer,
                    constant: _
                }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_in_expression2() {
        let expr = "use_me(5, \"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert(
            "use_me",
            Function(
                "use_me".to_string(),
                || Type::Integer,
                || {
                    Box::new(SimpleParamTypeChecker {
                        p: types::ParameterTypesList {
                            params: vec![Type::Integer, Type::String],
                        },
                    })
                },
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze expression");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::FunctionCall(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *binary_expr,
            FunctionCall::<Analyzed> {
                callee: _,
                arguments: _,
                location: _,
                aug: Analyzed {
                    tipe: Integer,
                    constant: _
                }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_in_expression3() {
        let expr = "use_me(5, \"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert(
            "use_me",
            Function(
                "use_me".to_string(),
                || Type::Integer,
                || {
                    Box::new(SimpleParamTypeChecker {
                        p: types::ParameterTypesList {
                            params: vec![Type::Integer, Type::Integer],
                        },
                    })
                },
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 6,
                extent: 14
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::Mismatch(Integer, Type::String),
        )
    }

    #[test]
    fn test_type_check_function_call_in_binary_expression() {
        let expr = "use_me(5) + 10";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert(
            "use_me",
            Function(
                "use_me".to_string(),
                || Type::Integer,
                || {
                    Box::new(SimpleParamTypeChecker {
                        p: types::ParameterTypesList {
                            params: vec![Type::Integer],
                        },
                    })
                },
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze expression");

        let result = result.expr.expect("Could not get the analyzed expression");
        let binary_expr = match result {
            Expr::BinaryExpr(bin) => bin,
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
                    tipe: Integer,
                    constant: _
                }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_in_expression_mismatch() {
        let expr = "5 + (use_me(5) + 10)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert(
            "use_me",
            Function(
                "use_me".to_string(),
                || Type::Boolean,
                || {
                    Box::new(SimpleParamTypeChecker {
                        p: types::ParameterTypesList {
                            params: vec![Type::Integer],
                        },
                    })
                },
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 5,
                extent: 9
            }
        );
        assert_matches!(
            *result.error, AnalysisError::InvalidType(i, Boolean)
            if i == vec![Integer]
        )
    }

    #[test]
    fn test_type_check_comparison_expr() {
        let expr = "5 < 4";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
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
    fn test_type_check_comparison_expr_mismatch() {
        let expr = "(5 < 4) + 5";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 1,
                extent: 5
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::InvalidType(i, Boolean) if i == vec![Integer]
        )
    }

    #[test]
    fn test_type_check_comparison_expr_ipliteral() {
        let expr = "8.8.8.8 ipmatch 10.1.9.2";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();

        let result = driver
            .visit(&ast, &visitor, context)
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
    fn test_type_check_comparison_expr_ipliteral2() {
        let expr = "2001:0db8:85a3:0000:0000:8a2e:0370:7334 ipmatch 2001:0db8:85a3:0000:0000:8a2e:0370:7334";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();

        let result = driver
            .visit(&ast, &visitor, context)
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
    fn test_type_check_comparison_expr_ipliteral3() {
        let expr = "2001:0db8:85a3:0000:0000:8a2e:0370:7334 ipmatch 8.8.8.8";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();

        let result = driver
            .visit(&ast, &visitor, context)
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
    fn test_type_check_comparison_expr_ipliteral4() {
        let expr = "2001:0db8:85a3:0000:0000:8a2e:0370:7334 ipmatch a";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert("a", IPAddress));

        let result = driver
            .visit(&ast, &visitor, context)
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
    fn test_type_check_comparison_expr_ip() {
        let expr = "a ipmatch b";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert("a", IPAddress));

        context = context.update_scopes(&context.scopes.insert("b", IPAddress));

        let result = driver
            .visit(&ast, &visitor, context)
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
    fn test_type_check_comparison_expr_ipliteral_mismatch() {
        let expr = "2001:0db8:85a3:0000:0000:8a2e:0370:7334 ipmatch 8";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 48,
                extent: 1
            }
        );
        assert_matches!(
            *result.error,
                AnalysisError::InvalidType(i, Integer)
            if i == vec![IPAddress]
        )
    }

    #[test]
    fn test_type_check_comparison_expr_ipliteral_mismatch2() {
        let expr = "2001:0db8:85a3:0000:0000:8a2e:0370:7334 ipmatch a";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert("a", Type::String));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 48,
                extent: 1
            }
        );
        assert_matches!(
            *result.error,
                AnalysisError::InvalidType(i, Type::String)
            if i == vec![IPAddress]
        )
    }

    #[test]
    fn test_type_check_comparison_expr_ip_mismatch() {
        let expr = "a ipmatch b";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        context = context.update_scopes(&context.scopes.insert("a", IPAddress));

        context = context.update_scopes(&context.scopes.insert("b", Type::String));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 10,
                extent: 1
            }
        );
        assert_matches!(
            *result.error,
                AnalysisError::InvalidType(i, Type::String)
            if i == vec![IPAddress]
        )
    }

    #[test]
    fn test_basic_scope_of_types_for_var_struct() {
        let sc = minimal_core_variable_types();
        let var = sc
            .lookup(MEL_USER_SET_VARIABLE_STRUCT_NAME)
            .expect("Could not get type of var from scope that should contain it.");
        assert_matches!(var, Type::Struct(s) if s.fields().count() == 0);
    }

    #[test]
    fn test_basic_scope_of_types_for_var_struct_updated() {
        let sc = minimal_core_variable_types();
        let var = sc
            .lookup(MEL_USER_SET_VARIABLE_STRUCT_NAME)
            .expect("Could not get type of var from scope that should contain it.");

        let new_var = match var {
            Type::Struct(mut s) => {
                s.insert_field("new_user_variable", Type::String);
                s
            }
            _ => panic!(),
        };

        let sc = sc.insert(MEL_USER_SET_VARIABLE_STRUCT_NAME, Type::Struct(new_var));
        let var = sc
            .lookup(MEL_USER_SET_VARIABLE_STRUCT_NAME)
            .expect("Could not get type of var from scope that should contain it.");

        assert_matches!(var, Type::Struct(s) if s.fields().count() == 1);
    }

    #[test]
    fn test_basic_scope_of_types_for_req_struct() {
        let sc = minimal_core_variable_types();
        let req = sc
            .lookup("req")
            .expect("Could not get type of req from scope that should contain it.");
        assert_matches!(req, Type::Struct(_));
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
            _ => return Ok(CompiledConstant::Boolean(false)),
        };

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
pub struct MelOptimizer {}

impl AstVisitor<MelAnalysisContext, (), AnalysisLocatableError> for MelOptimizer {
    fn visit_function_call(
        &self,
        _ast: &FunctionCall<()>,
        context: MelAnalysisContext,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<MelAnalysisContext, AnalysisLocatableError> {
        Ok(context.clone())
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
                        constant: Some(CompiledConstant::Integer(*v as i64)),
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
    use crate::mel::{
        analysis::{
            Analyzed, CompiledConstant, MelAnalysisContext, MelOptimizer, MelTypeChecker, ast::Expr,
        },
        ast::{AstVisitorDriver, BinaryExpr, PrefixExpr},
        compiler::compile,
        types::Type,
    };
    use std::assert_matches;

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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
        let visitor = MelOptimizer {};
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
    fn test_optimize_ipmatch_comparison_expr() {
        let expr = "8.8.8.8 ipmatch 5.5.5.5";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer {};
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
        let expr = "5.5.5.5 ipmatch 5.5.5.5";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer {};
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
        let expr = "2001:0db8:85a3:0000:0000:8a2e:0370:7334 ipmatch 5.5.5.5";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer {};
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
        let expr = "2001:0db8:85a3:0000:0000:8a2e:0370:7334 ipmatch 2001:0db8:85a3:0000:0000:8a2e:0370:7334";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer {};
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
}

#[cfg(test)]
mod analysis_error_tests {
    use crate::mel::{
        analysis::{AnalysisError, AnalysisPreconditions, MelAnalysisContext, MelOptimizer},
        ast::AstVisitorDriver,
        compiler::compile,
    };
    use std::assert_matches;

    #[test]
    fn test_invalid_context_error_binary_expr() {
        let expr = "5 < 4";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let context = MelAnalysisContext::default();
        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer {};

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with no context");
        assert_matches!(
            *result.error,
            AnalysisError::PreconditionFailure(AnalysisPreconditions::ContextMissingExpr(_))
        );
    }
}

pub type MelAnalysisResult = Result<Expr<Analyzed>, Box<AnalysisLocatableError>>;

/// Analyze the source code of a MEL expression.
pub fn analyze(expr: &Expr<()>, scopes: &Scopes<Type>) -> MelAnalysisResult {
    let driver = AstVisitorDriver {};
    let visitor = MelTypeChecker {};
    let mut context = MelAnalysisContext::default();

    context = context.update_scopes(scopes);
    let result = driver.visit(expr, &visitor, context)?;

    let driver = AstVisitorDriver {};
    let visitor = MelOptimizer {};
    let result = driver.visit(expr, &visitor, result)?;

    let result = result.expr.ok_or(AnalysisLocatableError {
        error: AnalysisError::Incalculable.into(),
        location: TextLocation {
            start: 0,
            extent: 0,
        },
    })?;

    Ok(result)
}
