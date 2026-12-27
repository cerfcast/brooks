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
        analysis::Analyzed,
        ast::{ComparisonOperator::NIP, PrefixOperator},
        builtins::{IpBuiltin, RegexBuiltin},
        error::{AnalysisError, AnalysisLocatableError},
        types::Tuple,
    },
};

use crate::mel::{
    ast::{
        self, Argument, ArgumentList, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr,
        ComparisonOperator::IP, Expr, FunctionCall, Identifier,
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

impl From<&CompiledConstant> for Type {
    fn from(value: &CompiledConstant) -> Self {
        match value {
            CompiledConstant::Integer(_) => Type::Integer,
            CompiledConstant::Real(_) => Type::Real,
            CompiledConstant::String(_) => Type::String,
            CompiledConstant::Boolean(_) => Type::Boolean,
            CompiledConstant::Regex(_) => Type::Regex,
            CompiledConstant::IPAddress(_) => Type::IPAddress,
        }
    }
}

impl From<CompiledConstant> for Type {
    fn from(value: CompiledConstant) -> Self {
        From::from(&value)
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
        }
    }
}

#[derive(Debug, Clone)]
pub enum BuiltinFunctionOptimizerError {}

impl Display for BuiltinFunctionOptimizerError {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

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
            Expr::Constant(a @ CompiledConstant::IPAddress((_, _)), text_location, _) => {
                Ok(Expr::Constant(
                    a.clone(),
                    text_location.clone(),
                    Analyzed {
                        tipe: Type::IPAddress,
                    },
                ))
            }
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

impl BuiltinFunctionOptimizer<Analyzed> for RegexBuiltinOptimizer {
    fn optimize(
        &self,
        call: &FunctionCall<Analyzed>,
    ) -> Result<Expr<Analyzed>, BuiltinFunctionOptimizerError> {
        match &call.arguments.arguments[0].expr {
            Expr::Constant(r @ CompiledConstant::Regex(_), text_location, _) => Ok(Expr::Constant(
                r.clone(),
                text_location.clone(),
                Analyzed { tipe: Type::Regex },
            )),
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

impl AstVisitor<Expr<Analyzed>, Analyzed, AnalysisLocatableError> for MelOptimizer {
    fn visit_function_call(
        &mut self,
        ast: &FunctionCall<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let callee_name = match ast.callee.tipe() {
            Type::Function(name, _, _, _) => name,
            _ => todo!(),
        };

        let mut optimized_arguments: Vec<Expr<Analyzed>> = vec![];
        for arg in &ast.arguments.arguments {
            optimized_arguments.push(driver.visit(&arg.expr, self)?);
        }

        let semi_optimized_function_call = FunctionCall::<Analyzed> {
            callee: ast.callee.clone(),
            arguments: ArgumentList {
                arguments: optimized_arguments
                    .iter()
                    .map(|oae| Argument::<Analyzed> {
                        expr: oae.clone(),
                        aug: Analyzed { tipe: oae.tipe() },
                        location: oae.location(),
                    })
                    .collect(),
                aug: Analyzed {
                    tipe: Type::Tuple(Tuple {
                        params: optimized_arguments.iter().map(|a| a.tipe()).collect(),
                    }),
                },
                location: ast.arguments.location.clone(),
            },
            aug: ast.aug.clone(),
            location: ast.location.clone(),
        };

        if let Some(optimizer) = self.builtin_function_optimizers.lookup(&callee_name)
            && let Some(optimizer) = optimizer()
        {
            optimizer
                .optimize(&semi_optimized_function_call)
                .map_err(AnalysisError::OptimizationFailed)
                .map_err(|e| AnalysisLocatableError {
                    error: e.into(),
                    location: ast.location.clone(),
                })
        } else {
            Ok(Expr::FunctionCall(Arc::new(semi_optimized_function_call)))
        }
    }

    fn visit_identifier(
        &mut self,
        _ast: &Identifier<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        Ok(Expr::Identifier(Arc::new(_ast.clone())))
    }

    fn visit_binary_expr(
        &mut self,
        ast: &BinaryExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let left = driver.visit(&ast.left, self)?;
        let right = driver.visit(&ast.right, self)?;

        let semi_optimized_binary_expr = BinaryExpr::<Analyzed> {
            left: left.clone(),
            op: ast.op.clone(),
            right: right.clone(),
            aug: ast.aug.clone(),
            location: ast.location.clone(),
        };

        match (&left, &right) {
            (Expr::Constant(cl, _, _), Expr::Constant(cr, _, _)) => {
                if ConstEvaluator::const_evaluatable(&ast.op) {
                    let const_result = ConstEvaluator::evaluate_binary_expr(
                        cl,
                        left.tipe(),
                        cr,
                        right.tipe(),
                        ast.op.clone(),
                    )
                    .map_err(|e| AnalysisLocatableError {
                        error: e,
                        location: ast.location.clone(),
                    })?;
                    Ok(Expr::Constant(
                        const_result.clone(),
                        ast.location.clone(),
                        Analyzed {
                            tipe: const_result.into(),
                        },
                    ))
                } else {
                    Ok(Expr::BinaryExpr(Arc::new(semi_optimized_binary_expr)))
                }
            }
            _ => Ok(Expr::BinaryExpr(Arc::new(semi_optimized_binary_expr))),
        }
    }

    fn visit_ternary_expr(
        &mut self,
        ast: &ast::TernaryExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let condition = driver.visit(&ast.condition, self)?;
        let yes = driver.visit(&ast.yes, self)?;
        let no = driver.visit(&ast.no, self)?;

        let condition_c = match condition {
            Expr::Constant(CompiledConstant::Boolean(b), _, _) => b,
            _ => {
                return Ok(Expr::TernaryExpr(Arc::new(ast.clone())));
            }
        };

        if condition_c { Ok(yes) } else { Ok(no) }
    }

    fn visit_member_access_expr(
        &mut self,
        _ast: &ast::MemberAccessExpression<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        Ok(Expr::MemberAccess(Arc::new(_ast.clone())))
    }

    fn visit_prefix_expr(
        &mut self,
        ast: &ast::PrefixExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        let right = driver.visit(&ast.right, self)?;

        if let Some(constant) = match right {
            Expr::Constant(cr, _, crt) => {
                if ConstPrefixEvaluator::const_evaluatable(&ast.op) {
                    Some(
                        ConstPrefixEvaluator::evaluate_prefix_expr(&cr, crt.tipe, ast.op.clone())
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
        } {
            Ok(Expr::Constant(
                constant.clone(),
                ast.location.clone(),
                Analyzed {
                    tipe: constant.into(),
                },
            ))
        } else {
            Ok(Expr::PrefixExpr(Arc::new(ast.clone())))
        }
    }

    fn visit_constant(
        &mut self,
        ast: (&CompiledConstant, &TextLocation, &Analyzed),
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<Expr<Analyzed>, AnalysisLocatableError> {
        Ok(Expr::Constant(ast.0.clone(), ast.1.clone(), ast.2.clone()))
    }
}

#[cfg(test)]
mod optimizer_tests {
    use crate::{
        environment::scope::Scope,
        mel::{
            analysis::{Analyzed, MelTypeChecker},
            ast::{AstVisitorDriver, BinaryExpr, Expr},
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
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(false))
    }

    #[test]
    fn test_optimize_prefix_bang_false() {
        let expr = "!false";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(true))
    }

    #[test]
    fn test_optimize_binary_expr() {
        let expr = "5 + 3";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let binary_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => panic!(),
        };

        assert_matches!(
            binary_expr,
            CompiledConstant::Integer(c)
            if c == 8
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr() {
        let expr = "5 + 3 + (8 * 11)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let binary_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => panic!(),
        };

        assert_matches!(
            binary_expr,
            CompiledConstant::Integer(c)
            if c == 96
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr2() {
        let expr = "(8 * 11) / 8";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let binary_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => panic!(),
        };

        assert_matches!(
            binary_expr,
            CompiledConstant::Integer(c)
            if c == 11
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr3() {
        let expr = "(8 * 11) % 2";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let binary_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => panic!(),
        };

        assert_matches!(
            binary_expr,
            CompiledConstant::Integer(c)
            if c == 0
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr4() {
        let expr = "\"testing\" . \"one\"";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            CompiledConstant::String(s)
            if s == "testingone"
        );
    }

    #[test]
    fn test_optimize_nested_binary_expr5() {
        let expr = "(\"testing\" . \"one\") . \"two\"";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            CompiledConstant::String(s)
            if s == "testingonetwo"
        );
    }

    #[test]
    fn test_optimize_ternary_expr() {
        let expr = "true ? 5 : a";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut variable_type_scope: Scope<Type> = Scope::default();
        variable_type_scope = variable_type_scope.insert("a", Type::Integer);
        let mut visitor = MelTypeChecker {
            tys: variable_type_scope.clone().into(),
        };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let binary_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => panic!(),
        };

        assert_matches!(binary_expr, CompiledConstant::Integer(5))
    }

    #[test]
    fn test_optimize_logical_binary_expr() {
        let expr = "true or false";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let binary_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(binary_expr, CompiledConstant::Boolean(true))
    }

    #[test]
    fn test_optimize_logical_binary_expr2() {
        let expr = "true and false";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let binary_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(binary_expr, CompiledConstant::Boolean(false))
    }

    #[test]
    #[ignore = "Optimization of comparison operators is not yet implemented"]
    fn test_optimize_comparison_expr() {
        let expr = "5 < 4";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let binary_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(binary_expr, CompiledConstant::Boolean(false))
    }

    #[test]
    fn test_optimize_ip_builtin_call() {
        let expr = "ip(\"8.8.8.8\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(analyzed, _, _) => analyzed,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            CompiledConstant::IPAddress((a, _))
            if a == Ipv4Addr::from_octets([8,8,8,8])
        );
    }

    #[test]
    fn test_optimize_ip_builtin_call_argument() {
        let expr = "string(ip(\"8.8.8.8\"))";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_fc = match result {
            Expr::FunctionCall(fc) => fc,
            _ => todo!(),
        };
        assert_matches!(analyzed_fc.arguments.arguments[0].expr,
            Expr::Constant(CompiledConstant::IPAddress((ipa, _)), _, _)
            if ipa == Ipv4Addr::from_octets([8,8,8,8])
        )
    }

    #[test]
    fn test_wont_optimize_ip_builtin_call() {
        let expr = "ip(a)";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut variable_type_scope: Scope<Type> = Scope::default();
        variable_type_scope = variable_type_scope.insert("a", Type::String);
        let tys = &builtin_function_types() + &variable_type_scope;
        let mut visitor = MelTypeChecker {
            tys: tys.clone().into(),
        };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::FunctionCall(analyzed) => analyzed.aug.clone(),
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed {
                tipe: Type::IPAddress,
            }
        );
    }

    #[test]
    fn test_optimize_ip_builtin_call_with_netmask() {
        let expr = "ip(\"8.8.8.8/16\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            CompiledConstant::IPAddress((a, Some(nm)))
            if a ==Ipv4Addr::from_octets([8,8,8,8]) && nm == 16
        );
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr() {
        let expr = "ip(\"8.8.8.8\") ipmatch ip(\"5.5.5.5\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(false))
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr2() {
        let expr = "ip(\"5.5.5.5\") ipmatch ip(\"5.5.5.5\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(true))
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr3() {
        let expr = "ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\") ipmatch ip(\"5.5.5.5\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(false))
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr4() {
        let expr = "ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\") ipmatch ip(\"2001:0db8:85a3:0000:0000:8a2e:0370:7334\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(true))
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr5() {
        let expr = "ip(\"8.8.8.8\") ipmatch ip(\"8.8.5.5/16\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(true))
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr6() {
        let expr = "ip(\"8.8.8.8/8\") ipmatch ip(\"8.0.5.5/16\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(true))
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr7() {
        let expr = "ip(\"240.0.0.0\") ipmatch ip(\"255.5.5.5/4\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(true))
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr8() {
        let expr = "ip(\"0.0.0.0\") ipmatch ip(\"255.5.5.5/0\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(true))
    }

    #[test]
    fn test_optimize_ipmatch_comparison_expr9() {
        let expr = "ip(\"128.0.0.0\") ipmatch ip(\"255.5.5.5/1\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(c, _, _) => c,
            _ => todo!(),
        };

        assert_matches!(analyzed_expr, CompiledConstant::Boolean(true))
    }
    #[test]
    fn test_optimize_regex_builtin_call() {
        let expr = "regex(\"testing\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(_, _, analyzed) => analyzed,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed { tipe: Type::Regex } /*if format!("{re}").contains("testing")*/
        );
    }

    #[test]
    fn test_optimize_regex_builtin_call2() {
        let expr = "regex(\"t[es]ting\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::Constant(_, _, analyzed) => analyzed,
            _ => todo!(),
        };

        assert_matches!(
            analyzed_expr,
            Analyzed { tipe: Type::Regex } /*if format!("{re}").contains("t[es]ting")*/
        );
    }

    #[test]
    fn test_semi_optimize_regex_builtin_call_in_binary_expr() {
        let expr = "\"testing\" ~= regex(\"t[es]ting\")";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker { tys: tys.into() };
        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let analyzed_expr = match result {
            Expr::BinaryExpr(bin_expr) => bin_expr,
            _ => todo!(),
        };

        assert_matches!(
            &*analyzed_expr,
            BinaryExpr {
                left: Expr::Constant(CompiledConstant::String(s), _, _),
                op: _,
                right: Expr::Constant(CompiledConstant::Regex(r), _, _),
                aug: _,
                location: _
            }
            if s == "testing" && r.to_string() == "t[es]ting"
        );
    }
}
