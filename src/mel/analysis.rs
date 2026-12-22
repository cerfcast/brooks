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
    sync::Arc,
};

use crate::{
    common::TextLocation,
    environment::scope::Scopes,
    mel::{
        ast::{ComparisonOperator::NIP, PrefixExpr, PrefixOperator},
        error::{AnalysisAssertions, AnalysisError, AnalysisLocatableError},
        optimize::{CompiledConstant, MelOptimizer},
        types::{
            ArgumentTypeList, BuiltinFunctionCallArgsTypeCheckerError,
            BuiltinFunctionCallArgsTypeCheckerGenerator,
        },
    },
};

use crate::mel::{
    analysis::AnalysisAssertions::{
        ContextMissingExpr, ContextMissingParams, ContextWrongExprType,
    },
    ast::{
        self, Argument, ArgumentList, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr,
        BinaryInfixOperator,
        ComparisonOperator::{IP, Re},
        Expr, FunctionCall, Identifier, MemberAccessExpression, TernaryExpr,
    },
    error::AnalysisError::{AssertionFailure, InvalidType, Mismatch, UnknownIdentifier},
    types::{
        self,
        Type::{self, Struct},
    },
};

/// A generator for something that implements [`ParamsStaticAnalyzer`].
pub type BuiltinFunctionCallArgsStaticAnalyzerGenerator =
    fn() -> Option<Box<dyn BuiltinFunctionCallArgsStaticAnalyzer>>;

/// Return a function that, when called, will (optionally) generate a static analyzer for a builtin function.
pub trait BuiltinFunctionStaticAnalysis: Debug {
    fn params_static_analyzer(&self) -> BuiltinFunctionCallArgsStaticAnalyzerGenerator {
        || None
    }
}

#[derive(Debug, Clone)]
pub enum BuiltinFunctionCallArgsStaticAnalyzerError {
    Syntax(Box<String>),
}

impl Display for BuiltinFunctionCallArgsStaticAnalyzerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuiltinFunctionCallArgsStaticAnalyzerError::Syntax(error) => {
                write!(f, "Syntax error: {error}")
            }
        }
    }
}

/// What is required do statically analyze the arguments to a call of a MEL builtin function.
pub trait BuiltinFunctionCallArgsStaticAnalyzer {
    fn analyze(
        &self,
        args: &[Argument<()>],
    ) -> Result<Vec<Argument<()>>, BuiltinFunctionCallArgsStaticAnalyzerError>;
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
    pub ptcg: Option<BuiltinFunctionCallArgsTypeCheckerGenerator>,
    pub psag: Option<BuiltinFunctionCallArgsStaticAnalyzerGenerator>,
    pub scopes: Scopes<Type>,
}

impl MelAnalysisContext {
    pub fn update_expr(&self, new: Expr<Analyzed>) -> Self {
        MelAnalysisContext {
            expr: Some(new),
            ptcg: self.ptcg,
            psag: self.psag,
            scopes: self.scopes.clone(),
        }
    }
    pub fn update_scopes(&self, new: &Scopes<Type>) -> Self {
        MelAnalysisContext {
            expr: self.expr.clone(),
            ptcg: self.ptcg,
            psag: self.psag,
            scopes: new.clone(),
        }
    }
    pub fn update_param_type_checker_generator(
        &self,
        ptcg: BuiltinFunctionCallArgsTypeCheckerGenerator,
    ) -> Self {
        MelAnalysisContext {
            expr: self.expr.clone(),
            ptcg: Some(ptcg),
            psag: self.psag,
            scopes: self.scopes.clone(),
        }
    }
    pub fn update_param_static_analyzer_generator(
        &self,
        psag: BuiltinFunctionCallArgsStaticAnalyzerGenerator,
    ) -> Self {
        MelAnalysisContext {
            expr: self.expr.clone(),
            ptcg: self.ptcg,
            psag: Some(psag),
            scopes: self.scopes.clone(),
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
            Type::Function(
                _,
                return_type_generator,
                param_type_checker_generator,
                param_static_analysis_generator,
            ) => {
                let return_type = return_type_generator();
                (
                    return_type,
                    param_type_checker_generator,
                    param_static_analysis_generator,
                )
            }
            _ => unreachable!(), // TODO: Check whether this scenario is _really_ unreachable.
        };

        let context_with_params = context
            .update_param_type_checker_generator(fn_params.1)
            .update_param_static_analyzer_generator(fn_params.2);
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

        let psag = context.psag.ok_or(AnalysisLocatableError {
            error: AssertionFailure(ContextMissingParams).into(),
            location: ast.location.clone(),
        })?;

        let ptc = ptcg();
        let psa = psag();

        let mut analyzed_args: Vec<Argument<Analyzed>> = vec![];

        let unanalyzed_args = if let Some(static_analyzer) = psa {
            static_analyzer
                .analyze(&ast.arguments)
                .map_err(|e| AnalysisLocatableError {
                    error: AnalysisError::Static(e).into(),
                    location: ast.location.clone(),
                })?
        } else {
            ast.arguments.clone()
        };

        for arg in &unanalyzed_args {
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
            analyzed_args.push((*arg).clone());
        }

        ptc.check(ArgumentTypeList {
            args: analyzed_args
                .clone()
                .iter()
                .map(|a| a.expr.tipe())
                .collect(),
        })
        .map_err(|e| {
            let error = match e {
                BuiltinFunctionCallArgsTypeCheckerError::Miscount(expected, actual) => {
                    AnalysisError::Miscount(expected, actual)
                }
                BuiltinFunctionCallArgsTypeCheckerError::Mismatch(expected, actual) => {
                    AnalysisError::Mismatch(expected, actual)
                }
                BuiltinFunctionCallArgsTypeCheckerError::NoMatch(expected, actual) => {
                    AnalysisError::NoMatch(expected, actual)
                }
            };
            AnalysisLocatableError {
                error: error.into(),
                location: ast.location.clone(),
            }
        })?;

        Ok(
            context.update_expr(Expr::ArgumentList(Arc::new(ArgumentList {
                arguments: analyzed_args,
                location: ast.location.clone(),
                aug: Analyzed {
                    // TODO: Convert the analyzed arguments into a tuple.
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
    use crate::mel::analysis::BuiltinFunctionCallArgsStaticAnalyzerError;
    use crate::mel::builtins::{IntegerBuiltin, RealBuiltin, RegexBuiltin, StringBuiltin};
    use crate::mel::types::Type::{IPAddress, Real};
    use crate::mel::types::{
        BuiltinFunctionCallSimpleArgsTypeChecker, BuiltinFunctionTypeCheckable,
        builtin_function_types, minimal_core_variable_types,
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
        let expr = "\"testing\" ~= regex(\"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        let b = RegexBuiltin {};
        context = context.update_scopes(&context.scopes.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        ));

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
        let expr = "5 ~= regex(\"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        let b = RegexBuiltin {};
        context = context.update_scopes(&context.scopes.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        ));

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
        let expr = "regex(\"testing\") ~= false";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();

        let b = RegexBuiltin {};
        context = context.update_scopes(&context.scopes.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 20,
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
        let expr = "regex(\"testing\") ~= regex(\"[\\W]\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();
        let b = RegexBuiltin {};

        context = context.update_scopes(&context.scopes.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        ));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");
        assert_eq!(
            result.location,
            TextLocation {
                start: 0,
                extent: 16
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
                b.args_type_checker(),
                || None,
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
                b.args_type_checker(),
                || None,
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
                b.args_type_checker(),
                || None,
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
                    Box::new(BuiltinFunctionCallSimpleArgsTypeChecker {
                        p: types::Tuple {
                            params: vec![Type::Integer],
                        },
                    })
                },
                || None,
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
                    Box::new(BuiltinFunctionCallSimpleArgsTypeChecker {
                        p: types::Tuple {
                            params: vec![Type::Integer],
                        },
                    })
                },
                || None,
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
                    Box::new(BuiltinFunctionCallSimpleArgsTypeChecker {
                        p: types::Tuple {
                            params: vec![Type::Integer, Type::String],
                        },
                    })
                },
                || None,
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
                    Box::new(BuiltinFunctionCallSimpleArgsTypeChecker {
                        p: types::Tuple {
                            params: vec![Type::Integer],
                        },
                    })
                },
                || None,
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
                    Box::new(BuiltinFunctionCallSimpleArgsTypeChecker {
                        p: types::Tuple {
                            params: vec![Type::Integer, Type::String],
                        },
                    })
                },
                || None,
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
                    Box::new(BuiltinFunctionCallSimpleArgsTypeChecker {
                        p: types::Tuple {
                            params: vec![Type::Integer, Type::Integer],
                        },
                    })
                },
                || None,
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
                    Box::new(BuiltinFunctionCallSimpleArgsTypeChecker {
                        p: types::Tuple {
                            params: vec![Type::Integer],
                        },
                    })
                },
                || None,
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
                    Box::new(BuiltinFunctionCallSimpleArgsTypeChecker {
                        p: types::Tuple {
                            params: vec![Type::Integer],
                        },
                    })
                },
                || None,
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
    fn test_type_check_ip_builtin_invalid_literal() {
        let expr = "ip(\"8.8\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 2,
                extent: 7
            }
        );
        assert_matches!(
            *result.error,
            AnalysisError::Static(BuiltinFunctionCallArgsStaticAnalyzerError::Syntax(i)) if (*i).contains("invalid IP address syntax")
        )
    }

    #[test]
    fn test_type_check_comparison_expr_ipliteral() {
        let expr = "ip(\"8.8.8.8\") ipmatch ip(\"10.1.9.2\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());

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
        let expr = "ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\") ipmatch ip(\"8.8.8.8\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());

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
        let expr = "ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\") ipmatch a";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();
        context = context.update_scopes(&builtin_function_types().into());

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
        let expr = "ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\") ipmatch 8";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 54,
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
        let expr = "ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\") ipmatch a";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();
        context = context.update_scopes(&builtin_function_types().into());

        context = context.update_scopes(&context.scopes.insert("a", Type::String));

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 54,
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
    fn test_type_check_regex_builtin_invalid_literal() {
        let expr = "regex(\"8[8\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 5,
                extent: 7
            }
        );
        assert_eq!(
            &*result.error.to_string(),
            "Syntax error: Invalid regular expression literal: non-empty character class has no closing bracket"
        )
    }

    #[test]
    fn test_type_check_regex_builtin_bad_argument_type() {
        let expr = "regex(8)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();
        let context = context.update_scopes(&builtin_function_types().into());

        let result = driver
            .visit(&ast, &visitor, context)
            .expect_err("Could analyze expression with type error");

        assert_eq!(
            result.location,
            TextLocation {
                start: 5,
                extent: 3
            }
        );
        assert_eq!(
            &*result.error.to_string(),
            "Polymorphic type mismatch: expected (Regex) or (String), got: (Integer)"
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

#[cfg(test)]
mod analysis_error_tests {
    use crate::mel::{
        analysis::MelAnalysisContext,
        ast::AstVisitorDriver,
        compiler::compile,
        error::{AnalysisError, AnalysisPreconditions},
        optimize::MelOptimizer,
    };
    use std::assert_matches;

    #[test]
    fn test_invalid_context_error_binary_expr() {
        let expr = "5 < 4";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let context = MelAnalysisContext::default();
        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::default();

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
    let visitor = MelOptimizer::default();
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
