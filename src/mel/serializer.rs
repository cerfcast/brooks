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

//! Serialize a MEL AST

use std::fmt::Display;
use std::sync::Arc;

use crate::common::TextLocation;
use crate::mel::ast::{
    BinaryInfixOperator, ComparisonOperator, Expr, LogicOperator, MathOperator,
    MemberAccessOperator, NegationOperator, PrefixOperator, StringConcatOperator, TernaryOperator,
};
use crate::mel::{
    analysis::Analyzed,
    ast::{
        self, AstVisitor, AstVisitorDriver, AstVisitorResult, BinaryExpr, FunctionCall, Identifier,
    },
};

impl Display for MemberAccessOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, " . ")
    }
}

impl Display for BinaryInfixOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BinaryInfixOperator::Logic(logic_operator) => write!(f, "{logic_operator}"),
            BinaryInfixOperator::Comparison(comparison_operator) => {
                write!(f, "{comparison_operator}")
            }
            BinaryInfixOperator::Math(math_operator) => write!(f, "{math_operator}"),
            BinaryInfixOperator::Concat(string_concat_operator) => {
                write!(f, "{string_concat_operator}")
            }
        }
    }
}

impl Display for ComparisonOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ComparisonOperator::Eq => write!(f, "=="),
            ComparisonOperator::Ne => write!(f, "!="),
            ComparisonOperator::Lt => write!(f, "<"),
            ComparisonOperator::Lte => write!(f, "<="),
            ComparisonOperator::Gt => write!(f, ">"),
            ComparisonOperator::Gte => write!(f, ">="),
            ComparisonOperator::Re => write!(f, "~="),
            ComparisonOperator::IP => write!(f, "ipmatch"),
            ComparisonOperator::NIP => write!(f, "!ipmatch"),
        }
    }
}

impl Display for PrefixOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PrefixOperator::Negation(NegationOperator::Bang) => write!(f, "!"),
            PrefixOperator::Negation(NegationOperator::Not) => write!(f, "not"),
        }
    }
}

impl Display for LogicOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogicOperator::And => write!(f, "and"),
            LogicOperator::Or => write!(f, "or"),
        }
    }
}

impl Display for StringConcatOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "concat")
    }
}

impl Display for MathOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MathOperator::Plus => write!(f, "plus"),
            MathOperator::Minus => write!(f, "minus"),
            MathOperator::Multiply => write!(f, "multiply"),
            MathOperator::Divide => write!(f, "divide"),
            MathOperator::Modulo => write!(f, "modulo"),
        }
    }
}

impl Display for TernaryOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TernaryOperator::Question => write!(f, "?"),
            TernaryOperator::Colon => write!(f, ":"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AstTextSerializerError {}

#[derive(Default, Clone)]
pub struct AstTextSerializerContext {
    pub serialized: String,
    pub indent: usize,
}

impl AstTextSerializerContext {
    fn indent(&self) -> Self {
        AstTextSerializerContext {
            serialized: self.serialized.clone(),
            indent: self.indent + 1,
        }
    }
    fn unindent(&self) -> Self {
        AstTextSerializerContext {
            serialized: self.serialized.clone(),
            indent: self.indent - 1,
        }
    }
    fn append(&self, addition: String) -> Self {
        AstTextSerializerContext {
            serialized: self.serialized.clone() + &addition,
            indent: self.indent,
        }
    }
}

#[derive(Default, Clone)]
pub struct AstTextSerializer {
    context: AstTextSerializerContext,
}

impl AstVisitor<String, Analyzed, AstTextSerializerError> for AstTextSerializer {
    fn visit_function_call(
        &mut self,
        ast: &FunctionCall<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<String, AstTextSerializerError> {
        let mut current = self.clone();
        let mut result = ("\t".repeat(current.context.indent) + "Function Call:\n").to_string();

        current.context = current.context.indent();

        result += &("\t".repeat(current.context.indent).to_string() + "Callee:\n");

        let mut next = current.clone();
        next.context = next.context.indent();

        result += &driver.visit(&ast.callee, &mut next)?;
        result += "\n";

        result += &("\t".repeat(current.context.indent) + "Arguments:\n");

        let mut first = true;
        for arg in &ast.arguments.arguments {
            if !first {
                result += "\n";
            }

            let mut next = current.clone();
            next.context = next.context.indent();

            first = false;
            result += &driver.visit(&arg.expr, &mut next)?;
        }

        result += "\n";
        result +=
            &("\t".repeat(current.context.indent).to_string() + &format!("Type: {}", ast.aug.tipe));

        Ok(result)
    }

    fn visit_identifier(
        &mut self,
        ast: &Identifier<Analyzed>,
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<String, AstTextSerializerError> {
        Ok("\t".repeat(self.context.indent) + "Identifier: " + &ast.identifier)
    }

    fn visit_binary_expr(
        &mut self,
        ast: &BinaryExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<String, AstTextSerializerError> {
        let mut current = self.clone();
        let mut result = "\t".repeat(current.context.indent) + "Binary Expression:\n";

        current.context = current.context.indent();
        result += &("\t".repeat(current.context.indent).to_string() + "Left:\n");

        let mut next = current.clone();
        next.context = next.context.indent();
        result += &driver.visit(&ast.left, &mut next)?;

        result += "\n";

        result += &("\t".repeat(current.context.indent).to_string()
            + &format!("Operation: {}\n", ast.op));

        result += &("\t".repeat(current.context.indent).to_string() + "Right:\n");
        let mut next = current.clone();
        next.context = next.context.indent();
        result += &driver.visit(&ast.right, &mut next)?;

        result += "\n";

        result +=
            &("\t".repeat(current.context.indent).to_string() + &format!("Type: {}", ast.aug.tipe));

        Ok(result)
    }

    fn visit_ternary_expr(
        &mut self,
        ast: &ast::TernaryExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<String, AstTextSerializerError> {
        let mut current = self.clone();
        let mut result = "\t".repeat(current.context.indent) + "Ternary Expression:\n";

        current.context = self.context.indent();

        result += &("\t".repeat(current.context.indent) + "Condition:\n");

        let mut next = current.clone();
        next.context = next.context.indent();
        result += &driver.visit(&ast.condition, &mut next)?;

        result += "\n";

        result += &("\t".repeat(current.context.indent) + "Yes:\n");

        let mut next = current.clone();
        next.context = next.context.indent();
        result += &driver.visit(&ast.yes, &mut next)?;

        result += "\n";

        result += &("\t".repeat(current.context.indent) + "No:\n");
        let mut next = current.clone();
        next.context = next.context.indent();
        result += &driver.visit(&ast.no, &mut next)?;

        result += "\n";

        result +=
            &("\t".repeat(current.context.indent).to_string() + &format!("Type: {}", ast.aug.tipe));

        Ok(result)
    }

    fn visit_member_access_expr(
        &mut self,
        ast: &ast::MemberAccessExpression<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<String, AstTextSerializerError> {
        let mut current = self.clone();

        let mut result = "\t".repeat(current.context.indent) + "Member Access Expression:\n";

        current.context = self.context.indent();
        result += &("\t".repeat(current.context.indent) + "Base:\n");

        let mut next = current.clone();
        next.context = next.context.indent();
        result += &driver.visit(&ast.base, &mut next)?;

        result += "\n";

        result += &("\t".repeat(current.context.indent) + "Member:\n");

        let mut next = current.clone();
        next.context = next.context.indent();
        result += &driver.visit(&Expr::Identifier(Arc::new(ast.member.clone())), &mut next)?;

        result += "\n";

        result += &("\t".repeat(current.context.indent) + &format!("Type: {}", ast.aug.tipe));

        Ok(result)
    }

    fn visit_prefix_expr(
        &mut self,
        ast: &ast::PrefixExpr<Analyzed>,
        driver: &AstVisitorDriver,
    ) -> AstVisitorResult<String, AstTextSerializerError> {
        let mut current = self.clone();
        let mut result = "\t".repeat(current.context.indent) + "Prefix Expression:\n";

        current.context = current.context.indent();

        result += &("\t".repeat(current.context.indent) + &format!("Operation: {}\n", ast.op));

        current.context = current.context.indent();

        result += &("\t".repeat(current.context.indent) + "Right:\n");

        let mut next = current.clone();
        next.context = next.context.indent();
        result += &driver.visit(&ast.right, &mut next)?;
        result += "\n";

        current.context = current.context.unindent();

        result += &("\t".repeat(current.context.indent) + &format!("Type: {}", ast.aug.tipe));

        Ok(result)
    }

    fn visit_constant(
        &mut self,
        ast: (&super::optimize::CompiledConstant, &TextLocation, &Analyzed),
        _driver: &AstVisitorDriver,
    ) -> AstVisitorResult<String, AstTextSerializerError> {
        let mut current = self.clone();
        let mut result = "\t".repeat(current.context.indent).to_string() + "Constant:\n";

        current.context = current.context.indent();
        result +=
            &("\t".repeat(current.context.indent).to_string() + &format!("Value: {}\n", ast.0));

        result += &("\t".repeat(current.context.indent) + &format!("Type: {}", ast.2.tipe));

        Ok(result)
    }
}

#[cfg(test)]
mod analyzed_serializer_tests {
    use crate::mel::{
        analysis::MelTypeChecker,
        compiler::compile,
        optimize::MelOptimizer,
        serializer::{AstTextSerializer, AstVisitorDriver},
        types::BuiltinFunctionCallSimpleArgsTypeChecker,
    };
    use crate::{
        environment::scope::Scopes,
        mel::types::{
            self, Struct,
            Type::{self, Function},
            builtin_function_types,
        },
    };

    macro_rules! serializer_test {
        ($code:expr, $expected:expr, $tys:expr $(, $optimize:literal)?) => {{
            let compile_result = compile($code);
            let ast = compile_result.expect("Compilation error");

            let driver = AstVisitorDriver {};
            let mut visitor = MelTypeChecker { tys: $tys.clone() };

            #[allow(unused_mut)]
            let mut result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

            $(
                if $optimize {
                    let driver = AstVisitorDriver {};
                    let mut visitor = MelOptimizer::default();
                    result = driver
                        .visit(&result, &mut visitor)
                        .expect("Could not analyze");
                }
            )?
            let driver = AstVisitorDriver {};
            let mut visitor = AstTextSerializer::default();

            let result = driver
                .visit(&result, &mut visitor)
                .expect("Could not serialize");


            pretty_assertions::assert_eq!(result, $expected);
        }};
    }

    #[test]
    fn serialize_analyzed_prefix_bang_expression() {
        let code = "!false";
        let expected = "Prefix Expression:
\tOperation: !
\t\tRight:
\t\t\tConstant:
\t\t\t\tValue: false
\t\t\t\tType: Bool
\tType: Bool";
        serializer_test!(code, expected, &Scopes::default());
    }

    #[test]
    fn serialize_analyzed_prefix_not_expression() {
        let code = "not false";
        let expected = "Prefix Expression:
\tOperation: not
\t\tRight:
\t\t\tConstant:
\t\t\t\tValue: false
\t\t\t\tType: Bool
\tType: Bool";
        serializer_test!(code, expected, &Scopes::default());
    }

    #[test]
    fn serialize_analyzed_string_expression() {
        let code = "\"testing\" . \"one\"";
        let expected = "Binary Expression:
\tLeft:
\t\tConstant:
\t\t\tValue: testing
\t\t\tType: String
\tOperation: concat
\tRight:
\t\tConstant:
\t\t\tValue: one
\t\t\tType: String
\tType: String";
        serializer_test!(code, expected, &Scopes::default());
    }

    #[test]
    fn serialize_analyzed_function_call() {
        let code = "use(5)";
        let expected = "Function Call:
\tCallee:
\t\tIdentifier: use
\tArguments:
\t\tConstant:
\t\t\tValue: 5
\t\t\tType: Integer
\tType: Integer";

        let mut tys = Scopes::<Type>::default();

        tys = tys.insert(
            "use",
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

        serializer_test!(code, expected, &tys);
    }

    #[test]
    fn serialize_analyzed_comparison_expr() {
        let code = "5 < 4";
        let expected = "Binary Expression:
\tLeft:
\t\tConstant:
\t\t\tValue: 5
\t\t\tType: Integer
\tOperation: <
\tRight:
\t\tConstant:
\t\t\tValue: 4
\t\t\tType: Integer
\tType: Bool";

        serializer_test!(code, expected, &Scopes::default());
    }
    #[test]
    fn serialize_analyzed_ternary_expr() {
        let code = "true ? 1 : 5";
        let expected = "Ternary Expression:
\tCondition:
\t\tConstant:
\t\t\tValue: true
\t\t\tType: Bool
\tYes:
\t\tConstant:
\t\t\tValue: 1
\t\t\tType: Integer
\tNo:
\t\tConstant:
\t\t\tValue: 5
\t\t\tType: Integer
\tType: Integer";

        serializer_test!(code, expected, &Scopes::default());
    }

    #[test]
    fn serialize_analyzed_ternary_expr2() {
        let code = "false ? 1 : (5 + 2 + 3)";
        let expected = "Ternary Expression:
\tCondition:
\t\tConstant:
\t\t\tValue: false
\t\t\tType: Bool
\tYes:
\t\tConstant:
\t\t\tValue: 1
\t\t\tType: Integer
\tNo:
\t\tBinary Expression:
\t\t\tLeft:
\t\t\t\tBinary Expression:
\t\t\t\t\tLeft:
\t\t\t\t\t\tConstant:
\t\t\t\t\t\t\tValue: 5
\t\t\t\t\t\t\tType: Integer
\t\t\t\t\tOperation: plus
\t\t\t\t\tRight:
\t\t\t\t\t\tConstant:
\t\t\t\t\t\t\tValue: 2
\t\t\t\t\t\t\tType: Integer
\t\t\t\t\tType: Integer
\t\t\tOperation: plus
\t\t\tRight:
\t\t\t\tConstant:
\t\t\t\t\tValue: 3
\t\t\t\t\tType: Integer
\t\t\tType: Integer
\tType: Integer";

        serializer_test!(code, expected, &Scopes::default());
    }
    #[test]
    fn serialize_analyzed_member_access_binary_expr_nested() {
        let code = "req.incoming.headers . \"testing\"";
        let expected = "Binary Expression:
\tLeft:
\t\tMember Access Expression:
\t\t\tBase:
\t\t\t\tMember Access Expression:
\t\t\t\t\tBase:
\t\t\t\t\t\tIdentifier: req
\t\t\t\t\tMember:
\t\t\t\t\t\tIdentifier: incoming
\t\t\t\t\tType: Struct: Name: headers, Fields: headers
\t\t\tMember:
\t\t\t\tIdentifier: headers
\t\t\tType: String
\tOperation: concat
\tRight:
\t\tConstant:
\t\t\tValue: testing
\t\t\tType: String
\tType: String";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut headers = Struct::new("headers");
        headers.insert_field("headers", Type::String);

        let mut reqs = Struct::new("req");
        reqs.insert_field("incoming", Type::Struct(headers));

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert("req", Type::Struct(reqs));

        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = AstTextSerializer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not serialize");
        pretty_assertions::assert_eq!(result, expected);
    }

    #[test]
    fn serialize_analyzed_member_access_binary_expr() {
        let code = "req.incoming and true";
        let expected = "Binary Expression:
\tLeft:
\t\tMember Access Expression:
\t\t\tBase:
\t\t\t\tIdentifier: req
\t\t\tMember:
\t\t\t\tIdentifier: incoming
\t\t\tType: Bool
\tOperation: and
\tRight:
\t\tConstant:
\t\t\tValue: true
\t\t\tType: Bool
\tType: Bool";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut reqs = Struct::new("req");
        reqs.insert_field("incoming", Type::Boolean);

        let mut tys = Scopes::<Type>::default();
        tys = tys.insert("req", Type::Struct(reqs));

        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = AstTextSerializer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not serialize");

        pretty_assertions::assert_eq!(result, expected);
    }

    #[test]
    fn serialize_analyzed_member_access_function_call_expr() {
        let code = "req.callable(5)";
        let expected = "Function Call:
\tCallee:
\t\tMember Access Expression:
\t\t\tBase:
\t\t\t\tIdentifier: req
\t\t\tMember:
\t\t\t\tIdentifier: callable
\t\t\tType: Name: callable Return Type: Bool, Parameter Types: Integer
\tArguments:
\t\tConstant:
\t\t\tValue: 5
\t\t\tType: Integer
\tType: Bool";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut reqs = Struct::new("req");

        reqs.insert_field(
            "callable",
            Function(
                "callable".to_string(),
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
        let mut tys = Scopes::<Type>::default();
        tys = tys.insert("req", Type::Struct(reqs));
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = AstTextSerializer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not serialize");
        pretty_assertions::assert_eq!(result, expected);
    }

    #[test]
    fn serialize_analyzed_optimized_function_call_expr_ip_builtin() {
        let code = "ip(\"192.168.0.1/32\")";
        let expected = "Constant:
\tValue: 192.168.0.1/32
\tType: IPAddress";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker {
            tys: tys.clone().into(),
        };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = AstTextSerializer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not serialize");
        pretty_assertions::assert_eq!(result, expected);
    }

    #[test]
    fn serialize_analyzed_unoptimized_function_call_expr_ip_builtin() {
        let code = "ip(\"192.168.0.1\")";
        let expected = "Function Call:
\tCallee:
\t\tIdentifier: ip
\tArguments:
\t\tConstant:
\t\t\tValue: 192.168.0.1
\t\t\tType: IPAddress
\tType: IPAddress";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker {
            tys: tys.clone().into(),
        };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = AstTextSerializer::default();

        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not serialize");

        pretty_assertions::assert_eq!(result, expected);
    }
    #[test]
    fn serialize_analyzed_optimized_function_call_expr_regex_builtin() {
        let code = "regex(\"testing\")";
        let expected = "Constant:
\tValue: testing
\tType: Regex";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker {
            tys: tys.clone().into(),
        };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = AstTextSerializer::default();

        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not serialize");
        pretty_assertions::assert_eq!(result, expected);
    }
}
