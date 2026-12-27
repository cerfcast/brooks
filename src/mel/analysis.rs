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
        error::{AnalysisError, AnalysisLocatableError},
        optimize::{CompiledConstant, MelOptimizer},
        types::{ArgumentTypeList, BuiltinFunctionCallArgsTypeCheckerError},
    },
};

use crate::mel::{
    ast::{
        self, Argument, ArgumentList, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr,
        BinaryInfixOperator,
        ComparisonOperator::{IP, Re},
        Expr, FunctionCall, Identifier, MemberAccessExpression, TernaryExpr,
    },
    error::AnalysisError::{InvalidType, Mismatch, UnknownIdentifier},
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

/// What is required to statically analyze the arguments to a call of a MEL builtin function.
pub trait BuiltinFunctionCallArgsStaticAnalyzer {
    fn analyze(
        &self,
        args: &[Argument<Analyzed>],
    ) -> Result<Vec<Argument<Analyzed>>, BuiltinFunctionCallArgsStaticAnalyzerError>;
}

#[derive(Debug, Clone)]
pub struct Analyzed {
    pub tipe: Type,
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
            Expr::Constant(_, _, aug) => aug.tipe.clone(),
        }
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
            Expr::Constant(_, _, _) => write!(f, "Constant"),
        }
    }
}

#[derive(Default)]
pub struct MelTypeChecker {
    pub tys: Scopes<Type>,
}

impl AstVisitor<Expr<Analyzed>, (), AnalysisLocatableError> for MelTypeChecker {
    fn visit_function_call(
        &mut self,
        ast: &FunctionCall<()>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let callee = driver.visit(&ast.callee, self)?;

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

        let mut args: Vec<Argument<Analyzed>> = vec![];

        for arg in &ast.arguments.arguments {
            let analyzed_arg = driver.visit(&arg.expr, self)?;
            args.push(Argument {
                expr: analyzed_arg.clone(),
                aug: Analyzed {
                    tipe: analyzed_arg.tipe(),
                },
                location: arg.location.clone(),
            });
        }

        let ptc = fn_params.1();
        let psa = fn_params.2();

        ptc.check(ArgumentTypeList {
            args: args.clone().iter().map(|a| a.expr.tipe()).collect(),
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
                location: ast.arguments.location.clone(),
            }
        })?;

        let args = if let Some(psa) = psa {
            psa.analyze(&args)
                .map_err(AnalysisError::Static)
                .map_err(|e| AnalysisLocatableError {
                    error: e.into(),
                    location: ast.arguments.location.clone(),
                })?
        } else {
            args
        };

        let argument_tl = types::Tuple {
            params: args.clone().iter().map(|a| a.expr.tipe()).collect(),
        };

        Ok(Expr::FunctionCall(Arc::new(FunctionCall {
            callee,
            arguments: ArgumentList {
                arguments: args,
                aug: Analyzed {
                    tipe: Type::Tuple(argument_tl),
                },
                location: ast.location.clone(),
            },
            aug: Analyzed { tipe: fn_params.0 },
            location: ast.location.clone(),
        })))
    }

    fn visit_identifier(
        &mut self,
        ast: &Identifier<()>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let found_id = self
            .tys
            .lookup(&ast.identifier)
            .ok_or(AnalysisLocatableError {
                error: UnknownIdentifier(ast.identifier.clone()).into(),
                location: ast.location.clone(),
            })?;

        Ok(Expr::Identifier(Arc::new(Identifier {
            identifier: ast.identifier.clone(),
            location: ast.location.clone(),
            aug: Analyzed { tipe: found_id },
        })))
    }

    fn visit_binary_expr(
        &mut self,
        ast: &BinaryExpr<()>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let left = driver.visit(&ast.left, self)?;
        let right = driver.visit(&ast.right, self)?;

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
            return Ok(Expr::BinaryExpr(Arc::new(BinaryExpr {
                left,
                right,
                op: ast.op.clone(),
                location: ast.location.clone(),
                aug: Analyzed { tipe: result_type },
            })));
        }

        // Otherwise, the types just need to be equal!
        if left_type != right_type {
            return Err(AnalysisLocatableError {
                error: Mismatch(left_type, right_type).into(),
                location: right.location(),
            });
        }

        Ok(Expr::BinaryExpr(Arc::new(BinaryExpr {
            left,
            right,
            op: ast.op.clone(),
            location: ast.location.clone(),
            aug: Analyzed { tipe: result_type },
        })))
    }

    fn visit_constant(
        &mut self,
        ast: (&CompiledConstant, &TextLocation, &()),
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let constant = ast.0.clone();
        let location = ast.1.clone();
        Ok(Expr::Constant(
            constant.clone(),
            location,
            Analyzed {
                tipe: constant.into(),
            },
        ))
    }

    fn visit_ternary_expr(
        &mut self,
        ast: &TernaryExpr<()>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let condition = driver.visit(&ast.condition, self)?;
        let yes = driver.visit(&ast.yes, self)?;
        let no = driver.visit(&ast.no, self)?;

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

        Ok(Expr::TernaryExpr(Arc::new(TernaryExpr {
            condition,
            yes,
            no,
            location: ast.location.clone(),
            aug: Analyzed { tipe: yes_type },
        })))
    }

    fn visit_member_access_expr(
        &mut self,
        ast: &ast::MemberAccessExpression<()>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let base = driver.visit(&ast.base, self)?;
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

        Ok(Expr::MemberAccess(Arc::new(MemberAccessExpression {
            base,
            oper: ast.oper.clone(),
            member: Identifier {
                identifier: ast.member.identifier.clone(),
                aug: Analyzed {
                    tipe: types::Type::Nil,
                },
                location: ast.location.clone(),
            },
            location: ast.location.clone(),
            aug: Analyzed { tipe: member_type },
        })))
    }

    fn visit_prefix_expr(
        &mut self,
        ast: &ast::PrefixExpr<()>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let right = driver.visit(&ast.right, self)?;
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

        Ok(Expr::PrefixExpr(Arc::new(PrefixExpr {
            right,
            op: ast.op.clone(),
            location: ast.location.clone(),
            aug: Analyzed { tipe: result_type },
        })))
    }
}

#[cfg(test)]
mod type_check_tests {
    use crate::common::TextLocation;
    use crate::environment::scope::{Scope, Scopes};
    use crate::mel::MEL_USER_SET_VARIABLE_STRUCT_NAME;
    use crate::mel::analysis::BuiltinFunctionCallArgsStaticAnalyzerError;
    use crate::mel::builtins::{IntegerBuiltin, RealBuiltin, RegexBuiltin, StringBuiltin};
    use crate::mel::types::Type::{IPAddress, Real};
    use crate::mel::types::{
        BuiltinFunctionCallSimpleArgsTypeChecker, BuiltinFunctionTypeCheckable,
        builtin_function_types, minimal_core_variable_types,
    };
    use crate::mel::{
        analysis::{AnalysisError, Analyzed, MelTypeChecker},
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
        let mut visitor = MelTypeChecker::default();

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let aug = match result {
            Expr::Constant(_, _, c) => c,
            _ => todo!(),
        };

        assert_matches!(
            aug,
            Analyzed {
                tipe: Type::Integer,
            }
        )
    }

    #[test]
    fn test_type_check_binary_regex_expr() {
        let expr = "\"testing\" ~= regex(\"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();
        let b = RegexBuiltin {};
        tys = tys.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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

        let mut tys = Scopes::<Type>::default();
        let b = RegexBuiltin {};
        tys = tys.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut tys = Scopes::<Type>::default();
        let b = RegexBuiltin {};
        tys = tys.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut tys = Scopes::<Type>::default();
        let b = RegexBuiltin {};
        tys = tys.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut visitor = MelTypeChecker::default();
        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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
        let mut visitor = MelTypeChecker::default();
        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut visitor = MelTypeChecker::default();
        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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
        let mut visitor = MelTypeChecker::default();
        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut visitor = MelTypeChecker::default();
        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut tys = Scopes::<Type>::default();
        tys = tys.insert("a", Integer);
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert("a", Integer);
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut visitor = MelTypeChecker::default();

        let result = driver
            .visit(&ast, &mut visitor)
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

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert("a", Integer);
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let id_expr = match result {
            Expr::Identifier(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *id_expr,
            Identifier::<Analyzed> {
                identifier: _,
                location: _,
                aug: Analyzed {
                    tipe: Type::Integer,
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
        let mut tys = Scopes::<Type>::default();
        let b = IntegerBuiltin {};
        tys = tys.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect_err(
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

        let mut tys = Scopes::<Type>::default();
        let b = RealBuiltin {};
        tys = tys.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect_err(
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

        let mut tys = Scopes::<Type>::default();
        let b = StringBuiltin {};
        tys = tys.insert(
            &b.name(),
            Function(
                b.name(),
                b.return_type_calculator(),
                b.args_type_checker(),
                || None,
            ),
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect_err(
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

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert(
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
        );

        let mut visitor = MelTypeChecker { tys: tys.clone() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let fc_expr = match result {
            Expr::FunctionCall(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *fc_expr,
            FunctionCall::<Analyzed> {
                callee: _,
                location: _,
                arguments: _,
                aug: Analyzed { tipe: Integer }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_error() {
        let expr = "use_me(5)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert(
            "use_me",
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
        );

        let mut visitor = MelTypeChecker { tys: tys.clone() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let fc_expr = match result {
            Expr::FunctionCall(id) => id,
            _ => todo!(),
        };

        assert_matches!(
            *fc_expr,
            FunctionCall::<Analyzed> {
                callee: _,
                location: _,
                arguments: _,
                aug: Analyzed { tipe: Integer }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_error_wrong_argument_count() {
        let expr = "use(5)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert(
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
        );

        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver
            .visit(&ast, &mut visitor)
            .expect_err("Could analyze expression with miscounted params/args");

        assert_matches!(*result.error, AnalysisError::Miscount(2, 1))
    }

    #[test]
    fn test_type_check_function_call_in_expression() {
        let expr = "use_me(5)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert(
            "use_me",
            Function(
                "use".to_string(),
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
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };
        let result = driver
            .visit(&ast, &mut visitor)
            .expect("Could not analyze expression");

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
                aug: Analyzed { tipe: Integer }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_in_expression2() {
        let expr = "use_me(5, \"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert(
            "use_me",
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
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver
            .visit(&ast, &mut visitor)
            .expect("Could not analyze expression");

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
                aug: Analyzed { tipe: Integer }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_in_expression3() {
        let expr = "use_me(5, \"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert(
            "use_me",
            Function(
                "use".to_string(),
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
        );
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver
            .visit(&ast, &mut visitor)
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

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert(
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
        );

        let mut visitor = MelTypeChecker { tys: tys.clone() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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

                aug: Analyzed { tipe: Integer }
            }
        );
    }

    #[test]
    fn test_type_check_function_call_in_expression_mismatch() {
        let expr = "5 + (use_me(5) + 10)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert(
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
        );

        let mut visitor = MelTypeChecker { tys: tys.clone() };
        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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
        let mut visitor = MelTypeChecker::default();

        let result = driver
            .visit(&ast, &mut visitor)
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
        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver
            .visit(&ast, &mut visitor)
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

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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
        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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

        let mut tys = builtin_function_types();
        tys = tys.insert("a", Type::IPAddress);
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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

        let mut tys = Scope::<Type>::default();
        tys = tys.insert("a", Type::IPAddress);
        tys = tys.insert("b", Type::IPAddress);
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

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
        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver
            .visit(&ast, &mut visitor)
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

        let mut tys = builtin_function_types();
        tys = tys.insert("a", Type::String);
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver
            .visit(&ast, &mut visitor)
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

        let mut tys = Scope::<Type>::default();
        tys = tys.insert("a", Type::IPAddress);
        tys = tys.insert("b", Type::String);
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver
            .visit(&ast, &mut visitor)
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
        let mut visitor = MelTypeChecker {
            tys: builtin_function_types().into(),
        };

        let result = driver
            .visit(&ast, &mut visitor)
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
            "Builtin function call static analysis failed: Syntax error: Invalid regular expression literal: non-empty character class has no closing bracket"
        )
    }

    #[test]
    fn test_type_check_regex_builtin_bad_argument_type() {
        let expr = "regex(8)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker {
            tys: builtin_function_types().into(),
        };

        let result = driver
            .visit(&ast, &mut visitor)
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

#[allow(clippy::items_after_test_module)]
pub type MelAnalysisResult = Result<Expr<Analyzed>, Box<AnalysisLocatableError>>;

/// Analyze the source code of a MEL expression.
pub fn analyze(expr: &Expr<()>, scopes: &Scopes<Type>) -> MelAnalysisResult {
    let driver = AstVisitorDriver {};
    let mut visitor = MelTypeChecker {
        tys: scopes.clone(),
    };
    let result = driver.visit(expr, &mut visitor)?;

    let driver = AstVisitorDriver {};
    let mut visitor = MelOptimizer::default();
    let result = driver.visit(&result, &mut visitor)?;

    Ok(result)
}
