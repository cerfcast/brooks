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

#[cfg(test)]
mod interpreter_test_macros {
    #[macro_export]
    macro_rules! mel_evaluation_type_check_erroring_test {
        ($interp:literal, $error:pat $(, $if:expr)*) => {{
            let expr = $interp;

            let compile_result = compile(expr);
            let ast = compile_result.expect("Compilation error");

            let driver = AstVisitorDriver {};
            let mut visitor = MelTypeChecker::default();
            let result = driver
                .visit(&ast, &mut visitor)
                .expect_err("Could analyze MEL expression with invalid types to binary operator");

            assert_matches!(*result.error, $error $(if $if).*);
        }};
    }

    #[macro_export]
    macro_rules! mel_evaluation_test {
        ($interp:literal, $output:pat $(, $if:expr)*) => {{
            let expr = $interp;

            let compile_result = compile(expr);
            let ast = compile_result.expect("Compilation error");

            let driver = AstVisitorDriver {};

        let tys = builtin_function_types();
        let mut visitor = MelTypeChecker{tys: tys.clone().into()};
        let result = driver
            .visit(&ast, &mut visitor)
            .expect("Could not analyze");


            let driver = AstVisitorDriver {};
            let mut visitor = MelOptimizer::new_with_builtin_optimizers();
            let result = driver
                .visit(&result, &mut visitor)
                .expect("Could not analyze");

            let driver = AstVisitorDriver {};
            let mut visitor = MelInterp{
                context: MelInterpContext{
                    scopes: builtin_builtin_function_interpreters().into(),
                    log: LogMsgs::default(),
                }
            };
            let result = driver
                .visit(&result, &mut visitor)
                .expect("Could not interpret");

            assert_matches!(result, $output $(if $if).*);
        }};
    }

    #[macro_export]
    macro_rules! mel_evaluate_to_result {
        ($interp:literal $(, $name:expr, $ty:expr, $v:expr)*) => {{
        let expr = $interp;

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        #[allow(unused_mut)]
        let mut tys = builtin_function_types();
        $(
            tys = tys.insert($name, $ty);
        )*

        let mut visitor = MelTypeChecker{tys: tys.clone().into()};
        let result = driver
            .visit(&ast, &mut visitor)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        #[allow(unused_mut)]
        let mut tv_scopes = builtin_builtin_function_interpreters();
        $(
            tv_scopes = tv_scopes.insert($name, $v);
        )*

        let driver = AstVisitorDriver {};
        let mut visitor = MelInterp{
                context: MelInterpContext{
                    scopes: tv_scopes.into(),
                    log: LogMsgs::default(),
                }
            };



        driver.visit(&result, &mut visitor)
    }}
    }
}

#[cfg(test)]
mod interpreter_tests {
    use crate::logging::LogMsgs;
    use crate::mel::error::AnalysisError;
    use crate::mel::interpreter::builtins::builtin_builtin_function_interpreters;
    use crate::mel::optimize::MelOptimizer;
    use crate::mel::types::Type::{Boolean, Integer, Real};
    use crate::{
        mel_evaluate_to_result, mel_evaluation_test, mel_evaluation_type_check_erroring_test,
    };

    use crate::{
        environment::scope::Scopes,
        mel::{
            analysis::MelTypeChecker,
            ast::AstVisitorDriver,
            compiler::compile,
            interpreter::{
                error::{InterpAssertion, InterpError},
                interpret::{MelInterp, MelInterpContext},
                values::{
                    StructValue,
                    Value::{self, Struct},
                },
            },
            types::{
                self,
                Type::{self},
                builtin_function_types,
            },
        },
    };
    use std::net::{IpAddr, Ipv4Addr};
    use std::{assert_matches, collections::HashMap};

    #[test]
    fn test_mel_evaluation() {
        mel_evaluation_test!("true or false and false", Value::Boolean(true));
        mel_evaluation_test!("5 < 5", Value::Boolean(false));
        mel_evaluation_test!("5 == 5", Value::Boolean(true));
        mel_evaluation_test!("5 + 5", Value::Integer(10));
        mel_evaluation_test!("5.0 < 10.0", Value::Boolean(true));
        mel_evaluation_test!("5.0 + 5.0", Value::Real(10.0));
        mel_evaluation_test!("5.0 - 5.0", Value::Real(0.0));
        mel_evaluation_test!("5.0 - -5.0", Value::Real(10.0));
        mel_evaluation_test!("5 - -5", Value::Integer(10));
        mel_evaluation_test!("-5.0 - -5.0", Value::Real(0.0));
        mel_evaluation_test!("-5 - -5", Value::Integer(0));
        mel_evaluation_test!("\"testing\" ~= regex(\"tes.*ng\")", Value::Boolean(true));
        mel_evaluation_test!("\"testing\" ~= regex(\"ts.*ng\")", Value::Boolean(false));
        mel_evaluation_test!("true ? 5 : 4", Value::Integer(5));
        mel_evaluation_test!("!true", Value::Boolean(false));
        mel_evaluation_test!("!false", Value::Boolean(true));
        mel_evaluation_test!("(not true) and false", Value::Boolean(false));
        mel_evaluation_test!("not (true and false)", Value::Boolean(true));
        mel_evaluation_test!("not true and false", Value::Boolean(false));
        mel_evaluation_test!(
            "string(ip(\"192.168.0.1\"))",
            Value::String(s),
            s == "192.168.0.1"
        );
        mel_evaluation_test!(
            "ip(\"192.168.1.1\") ipmatch ip(\"192.168.1.1\")",
            Value::Boolean(true)
        );
        mel_evaluation_test!(
            "ip(\"192.168.1.1\") ipmatch ip(\"192.168.1.1/32\")",
            Value::Boolean(true)
        );
        mel_evaluation_test!(
            "ip(\"192.168.1.1/32\") ipmatch ip(\"192.168.1.1/32\")",
            Value::Boolean(true)
        );
        mel_evaluation_test!(
            "ip(\"192.168.0.1\") ipmatch ip(\"192.168.5.5/8\")",
            Value::Boolean(true)
        );
        mel_evaluation_test!(
            "ip(\"192.168.0.1\") ipmatch ip(\"192.168.5.5/16\")",
            Value::Boolean(true)
        );
        mel_evaluation_test!(
            "ip(\"192.168.0.1\") ipmatch ip(\"192.168.5.5/24\")",
            Value::Boolean(false)
        );
        mel_evaluation_test!(
            "ip(\"192.168.1.85/16\") ipmatch ip(\"192.168.0.5/24\")",
            Value::Boolean(true)
        );
        mel_evaluation_test!(
            "ip(\"192.168.0.85/24\") ipmatch ip(\"192.168.0.5/24\")",
            Value::Boolean(true)
        );
        mel_evaluation_test!(
            "ip(\"192.168.0.85/32\") ipmatch ip(\"192.168.0.5\")",
            Value::Boolean(false)
        );
        mel_evaluation_test!("\"testing\" ~= regex(\"testing\")", Value::Boolean(true));
        mel_evaluation_test!("\"t3sting\" ~= regex(\"testing\")", Value::Boolean(false));
        mel_evaluation_test!(
            "string(regex(\"testing\"))",
            Value::String(s),
            s == "testing"
        );
    }

    #[test]
    fn test_mel_evaluation_error() {
        mel_evaluation_type_check_erroring_test!(
            "5 < false",
            AnalysisError::Mismatch(Integer, Boolean)
        );
        mel_evaluation_type_check_erroring_test!(
            "5.0 < false",
            AnalysisError::Mismatch(Real, Boolean)
        );
        mel_evaluation_type_check_erroring_test!(
            "!5",
            AnalysisError::InvalidType(x, Integer),
            x == vec![Boolean]
        );
        mel_evaluation_type_check_erroring_test!(
            "not 5",
            AnalysisError::InvalidType(x, Integer),
            x == vec![Boolean]
        );
    }

    #[test]
    fn test_interp_identifier() {
        let r = mel_evaluate_to_result!("a", "a", Type::String, Value::String("Hello".to_string()))
            .expect("Could not interpret");
        assert_matches!(
            r,
                Value::String(s)
            if s == "Hello");
    }

    #[test]
    fn test_boolean_logic_precedence_regression() {
        let r = mel_evaluate_to_result!(
            "a or false and false",
            "a",
            Type::Boolean,
            Value::Boolean(true)
        )
        .expect("Could not interpret");
        assert_matches!(r, Value::Boolean(true))
    }

    #[test]
    fn test_interp_member_access() {
        let code = "req.incoming";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();

        let mut reqs = types::Struct::new("req");

        reqs.insert_field("incoming", Type::String);
        tys = tys.insert("req", Type::Struct(reqs.clone()));
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let mut reqsv = StructValue {
            fields: HashMap::new(),
            tpe: reqs.clone(),
        };

        reqsv
            .fields
            .insert("incoming".to_string(), Value::String("X-".to_string()));

        let tv_scopes = Scopes::<Value>::default();

        let tv_scopes = tv_scopes.insert("req", Struct(reqsv));

        let driver = AstVisitorDriver {};
        let mut visitor = MelInterp {
            context: MelInterpContext {
                scopes: tv_scopes,
                log: LogMsgs::default(),
            },
        };

        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not interpret");

        assert_matches!(
            result,
                Value::String(s)
            if s == "X-"
        );
    }

    #[test]
    fn test_interp_member_access2() {
        let code = "req.incoming";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();

        let mut reqs = types::Struct::new("req");
        reqs.insert_field("incoming", Type::Boolean);
        tys = tys.insert("req", Type::Struct(reqs.clone()));
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let tv_scopes = Scopes::<Value>::default();

        let mut reqsv = StructValue {
            fields: HashMap::new(),
            tpe: reqs.clone(),
        };

        reqsv
            .fields
            .insert("incoming".to_string(), Value::String("X-".to_string()));
        let tv_scopes = tv_scopes.insert("req", Struct(reqsv));

        let driver = AstVisitorDriver {};
        let mut visitor = MelInterp {
            context: MelInterpContext {
                scopes: tv_scopes,
                log: LogMsgs::default(),
            },
        };

        let result = driver
            .visit(&result, &mut visitor)
            .expect_err("Could interpret");

        match *result.error {
            InterpError::Assertion(e) => assert_matches!(
                *e,
                InterpAssertion::TypeMismatch(Type::Boolean, Type::String)
            ),
            _ => panic!("Expected to find an assertion error, but did not"),
        }
    }
    #[test]
    fn test_interp_binary_operation_real_addition() {
        let r = mel_evaluate_to_result!("a + 5.0", "a", Type::Real, Value::Real(5.0))
            .expect("Could not interpret");

        assert_matches!(r, Value::Real(10.0));
    }

    #[test]
    fn test_interp_binary_operation_real_positive_negative_addition() {
        let r = mel_evaluate_to_result!("a + -5.0", "a", Type::Real, Value::Real(5.0))
            .expect("Could not interpret");

        assert_matches!(r, Value::Real(0.0));
    }

    #[test]
    fn test_interp_binary_operation_real_negative_positive_addition() {
        let r = mel_evaluate_to_result!("a + 5.0", "a", Type::Real, Value::Real(-5.0))
            .expect("Could not interpret");

        assert_matches!(r, Value::Real(0.0));
    }

    #[test]
    fn test_interp_binary_operation_real_negative_negative_addition() {
        let r = mel_evaluate_to_result!("a + -5.0", "a", Type::Real, Value::Real(-5.0))
            .expect("Could not interpret");

        assert_matches!(r, Value::Real(-10.0));
    }

    #[test]
    fn test_interp_binary_operation_integer_addition() {
        let r = mel_evaluate_to_result!("a + 5", "a", Type::Integer, Value::Integer(5))
            .expect("Could not interpret");

        assert_matches!(r, Value::Integer(10));
    }

    #[test]
    fn test_interp_binary_operation_integer_positive_negative_addition() {
        let r = mel_evaluate_to_result!("a + -5", "a", Type::Integer, Value::Integer(5))
            .expect("Could not interpret");

        assert_matches!(r, Value::Integer(0));
    }

    #[test]
    fn test_interp_binary_operation_integer_negative_positive_addition() {
        let r = mel_evaluate_to_result!("a + 5", "a", Type::Integer, Value::Integer(-5))
            .expect("Could not interpret");

        assert_matches!(r, Value::Integer(0));
    }

    #[test]
    fn test_interp_binary_operation_integer_negative_negative_addition() {
        let r = mel_evaluate_to_result!("a + -5", "a", Type::Integer, Value::Integer(-5))
            .expect("Could not interpret");

        assert_matches!(r, Value::Integer(-10));
    }

    #[test]
    fn test_interp_ip_address_comparison() {
        let r = mel_evaluate_to_result!(
            "a ipmatch ip(\"192.168.0.1/24\")",
            "a",
            Type::IPAddress,
            Value::IPAddress((IpAddr::V4(Ipv4Addr::from_octets([192, 168, 0, 5])), None))
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(true));
    }

    #[test]
    fn test_interp_ip_address_comparison_not() {
        let r = mel_evaluate_to_result!(
            "a !ipmatch ip(\"192.168.0.1/24\")",
            "a",
            Type::IPAddress,
            Value::IPAddress((IpAddr::V4(Ipv4Addr::from_octets([192, 168, 0, 5])), None))
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(false));
    }

    #[test]
    fn test_interp_ip_address_comparison_no_netmask_equal() {
        let r = mel_evaluate_to_result!(
            "a ipmatch ip(\"192.168.0.1\")",
            "a",
            Type::IPAddress,
            Value::IPAddress((IpAddr::V4(Ipv4Addr::from_octets([192, 168, 0, 1])), None))
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(true));
    }

    #[test]
    fn test_interp_ip_address_comparison_no_netmask_not_equal() {
        let r = mel_evaluate_to_result!(
            "a ipmatch ip(\"192.168.0.1\")",
            "a",
            Type::IPAddress,
            Value::IPAddress((IpAddr::V4(Ipv4Addr::from_octets([192, 168, 0, 5])), None))
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(false));
    }

    #[test]
    fn test_interp_ip_address_comparison_no_netmask_equal_not() {
        let r = mel_evaluate_to_result!(
            "a !ipmatch ip(\"192.168.0.1\")",
            "a",
            Type::IPAddress,
            Value::IPAddress((IpAddr::V4(Ipv4Addr::from_octets([192, 168, 0, 1])), None))
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(false));
    }

    #[test]
    fn test_interp_ip_address_comparison_no_netmask_not_equal_not() {
        let r = mel_evaluate_to_result!(
            "a !ipmatch ip(\"192.168.0.1\")",
            "a",
            Type::IPAddress,
            Value::IPAddress((IpAddr::V4(Ipv4Addr::from_octets([192, 168, 8, 5])), None))
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(true));
    }

    #[test]
    fn test_interp_ip_address_comparison_both_have_netmasks() {
        let r = mel_evaluate_to_result!(
            "a ipmatch ip(\"192.168.0.1/24\")",
            "a",
            Type::IPAddress,
            Value::IPAddress((
                IpAddr::V4(Ipv4Addr::from_octets([192, 168, 8, 5])),
                Some(16),
            ))
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(true));
    }

    #[test]
    fn test_interp_ip_address_comparison_left_operand_has_netmask() {
        let r = mel_evaluate_to_result!(
            "a ipmatch ip(\"192.168.0.0\")",
            "a",
            Type::IPAddress,
            Value::IPAddress((
                IpAddr::V4(Ipv4Addr::from_octets([192, 168, 8, 5])),
                Some(16),
            ))
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(true));
    }

    #[test]
    fn test_interp_regex_match() {
        let r = mel_evaluate_to_result!(
            "a ~= regex(\"testing\")",
            "a",
            Type::String,
            Value::String("testing".to_string())
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(true));
    }

    #[test]
    fn test_interp_regex_match_wildcard() {
        let r = mel_evaluate_to_result!(
            "a ~= regex(\".*\")",
            "a",
            Type::String,
            Value::String("testing".to_string())
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(true));
    }

    #[test]
    fn test_interp_regex_match_no_match() {
        let r = mel_evaluate_to_result!(
            "a ~= regex(\"^.$\")",
            "a",
            Type::String,
            Value::String("testing".to_string())
        )
        .expect("Could not interpret");

        assert_matches!(r, Value::Boolean(false));
    }
}

#[cfg(test)]
mod interpreter_logger_tests {
    use crate::{
        environment::scope::Scopes,
        logging::{LogLevel, LogMsgFormatter, LogMsgs},
        mel::{
            analysis::MelTypeChecker,
            ast::AstVisitorDriver,
            compiler::compile,
            interpreter::{
                interpret::{MelInterp, MelInterpContext},
                values::{
                    StructValue,
                    Value::{self, Struct},
                },
            },
            optimize::MelOptimizer,
            types::{self, Type},
        },
    };
    use std::collections::HashMap;

    #[test]
    fn test_trace_logging_binary_expression() {
        let code = "5 + 4";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let mut visitor = MelTypeChecker::default();

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelInterp {
            context: MelInterpContext {
                scopes: Default::default(),
                log: LogMsgs::new(LogLevel::Trace),
            },
        };

        driver
            .visit(&result, &mut visitor)
            .expect("Could not interpret");

        assert_eq!(visitor.context.log.count(), 1);
        assert_eq!(
            visitor.context.log.msgs(&LogMsgFormatter {
                newline: true,
                show_level: false
            }),
            "0 to 5: Evaluating constant expression"
        );
    }

    #[test]
    fn test_trace_logging() {
        let code = "req.incoming";

        let compile_result = compile(code);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = Scopes::<Type>::default();

        let mut reqs = types::Struct::new("req");
        reqs.insert_field("incoming", Type::String);
        tys = tys.insert("req", Type::Struct(reqs.clone()));
        let mut visitor = MelTypeChecker { tys: tys.clone() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::default();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let tv_scopes = Scopes::<Value>::default();

        let mut reqsv = StructValue {
            fields: HashMap::new(),
            tpe: reqs.clone(),
        };

        reqsv
            .fields
            .insert("incoming".to_string(), Value::String("X-".to_string()));
        let tv_scopes = tv_scopes.insert("req", Struct(reqsv));

        let driver = AstVisitorDriver {};
        let mut visitor = MelInterp {
            context: MelInterpContext {
                scopes: tv_scopes,
                log: LogMsgs::new(LogLevel::Trace),
            },
        };

        driver
            .visit(&result, &mut visitor)
            .expect("Could not interpret");

        assert_eq!(visitor.context.log.count(), 2);
        assert_eq!(
            visitor.context.log.msgs(&LogMsgFormatter {
                newline: true,
                show_level: false
            }),
            "0 to 12: Evaluating member access expression\n0 to 3: Evaluating identifier expression"
        );
    }
}

#[cfg(test)]
mod interpreter_value_tests {

    use std::assert_matches;

    use crate::mel::{
        interpreter::{
            error::InterpError,
            values::{StructValue, Value},
        },
        types::{Struct, Type},
    };

    #[test]
    fn test_typed_struct_field() {
        let mut st = Struct::new("st");

        st.insert_field("field1", Type::Integer);

        let mut sv = StructValue::new(st);

        assert_matches!(sv.insert_field("field1", Value::Integer(5),), Ok(_),)
    }

    #[test]
    fn test_mistyped_struct_field() {
        let mut st = Struct::new("st");

        st.insert_field("field1", Type::Integer);

        let mut sv = StructValue::new(st);

        let result = sv
            .insert_field("field1", Value::Boolean(false))
            .expect_err("Could insert mistyped value into field");

        assert_matches!(
            *result,
            InterpError::MistypedField(_, Type::Integer, Type::Boolean)
        )
    }
}

/// Test semantics and "checking" implementation of builtin conversion functions directly.
///
/// See the `type_check_tests` and `interpreter_tests` modules for similar tests in the context of analyzing a MEL expression.
#[cfg(test)]
mod builtin_conversion_function_interpreter_tests {
    use std::{
        assert_matches,
        net::{Ipv4Addr, Ipv6Addr},
    };

    use crate::mel::{
        builtins::{
            BooleanBuiltin, IntegerBuiltin, IpBuiltin, RealBuiltin, StringBuiltin, UnsignedBuiltin,
        },
        interpreter::{
            builtins::BuiltinFunctionInterpreter,
            error::BuiltinInterpError,
            values::Value::{self, Tuple},
        },
    };

    macro_rules! builtin_conversion_function_extended_test {
        ($interp:expr, $input:expr, $output:pat) => {
            let interpreter = $interp;
            let arg_values = Tuple(vec![$input]);
            assert_matches!(interpreter.interpw(arg_values), Ok($output));
        };
    }

    macro_rules! builtin_conversion_function_simple_test {
        ($interp:expr, $input_type:tt, $input:expr, $output_type:tt, $output:pat $(, $condition:expr)?) => {
            let interpreter = $interp;
            let arg_values = Tuple(vec![Value::$input_type($input),
            ]);

            assert_matches!(
                interpreter.interpw(arg_values),
                Ok(Value::$output_type($output),
                ) $(if $condition)?
            );
        };
    }

    #[test]
    fn test_interpret_builtin_function_ip() {
        builtin_conversion_function_simple_test!(
            IpBuiltin {},
            String,
            "192.168.0.1".to_string(),
            IPAddress,
            (addr, _),
            (addr == Ipv4Addr::from_octets([192, 168, 0, 1]))
        );

        builtin_conversion_function_simple_test!(
            IpBuiltin {},
            String,
            "192.168.0.1/32".to_string(),
            IPAddress,
            (addr, Some(32)),
            addr == Ipv4Addr::from_octets([192, 168, 0, 1])
        );

        builtin_conversion_function_simple_test!(
            IpBuiltin {},
            String,
            "::1".to_string(),
            IPAddress,
            (addr, None),
            addr == Ipv6Addr::LOCALHOST
        );

        builtin_conversion_function_simple_test!(
            IpBuiltin {},
            String,
            "::1/128".to_string(),
            IPAddress,
            (addr, Some(128)),
            addr == Ipv6Addr::LOCALHOST
        );

        assert_matches!(
            *IpBuiltin {}
                .interpw(Tuple(vec![Value::String("192.168.0.1/".to_string())]))
                .expect_err("Could interpret call to ip builtin function with invalid format"),
            BuiltinInterpError::RuntimeError(_)
        );

        assert_matches!(
            *IpBuiltin {}
                .interpw(Tuple(vec![Value::String("192.168.0.1/85".to_string())]))
                .expect_err("Could interpret call to ip builtin function with invalid format"),
            BuiltinInterpError::RuntimeError(_)
        );

        assert_matches!(
            *IpBuiltin {}
                .interpw(Tuple(vec![Value::String("::1/137".to_string())]))
                .expect_err("Could interpret call to ip builtin function with invalid format"),
            BuiltinInterpError::RuntimeError(_)
        );
    }

    #[test]
    fn test_interpret_builtin_function_boolean() {
        let bb = BooleanBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("5".to_string()),
            Value::String("5".to_string()),
        ]);

        assert_matches!(
            *bb.interpw(arg_values)
                .expect_err("Could interpret call to builtin function with wrong argument count"),
            BuiltinInterpError::ArgumentMiscount(1, 2)
        );

        builtin_conversion_function_simple_test!(
            BooleanBuiltin {},
            String,
            "".to_string(),
            Boolean,
            false
        );

        builtin_conversion_function_simple_test!(
            BooleanBuiltin {},
            String,
            "has something".to_string(),
            Boolean,
            true
        );

        builtin_conversion_function_simple_test!(BooleanBuiltin {}, Integer, 0, Boolean, false);
        builtin_conversion_function_simple_test!(BooleanBuiltin {}, Integer, 5, Boolean, true);
        builtin_conversion_function_simple_test!(BooleanBuiltin {}, Real, 0.0, Boolean, false);
        builtin_conversion_function_simple_test!(BooleanBuiltin {}, Real, 5.5, Boolean, true);
        builtin_conversion_function_simple_test!(BooleanBuiltin {}, Boolean, false, Boolean, false);
        builtin_conversion_function_simple_test!(BooleanBuiltin {}, Boolean, true, Boolean, true);
    }

    #[test]
    fn test_interpret_builtin_function_integer() {
        let ib = IntegerBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("5".to_string()),
            Value::String("5".to_string()),
        ]);

        assert_matches!(
            *ib.interpw(arg_values)
                .expect_err("Could interpret call to builtin function with wrong argument count"),
            BuiltinInterpError::ArgumentMiscount(1, 2)
        );

        builtin_conversion_function_simple_test!(
            IntegerBuiltin {},
            String,
            "5".to_string(),
            Integer,
            5
        );

        builtin_conversion_function_simple_test!(
            IntegerBuiltin {},
            String,
            "-505".to_string(),
            Integer,
            -505
        );

        builtin_conversion_function_extended_test!(
            IntegerBuiltin {},
            Value::String("abc".to_string()),
            Value::Integer(0)
        );

        builtin_conversion_function_simple_test!(IntegerBuiltin {}, Real, 5.5, Integer, 5);
        builtin_conversion_function_simple_test!(IntegerBuiltin {}, Real, -5.5, Integer, -5);
        builtin_conversion_function_simple_test!(IntegerBuiltin {}, Integer, 1, Integer, 1);
        builtin_conversion_function_simple_test!(IntegerBuiltin {}, Boolean, false, Integer, 0);
        builtin_conversion_function_simple_test!(IntegerBuiltin {}, Boolean, true, Integer, 1);
    }

    #[test]
    fn test_interpret_builtin_function_string() {
        let ib = StringBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("5".to_string()),
            Value::String("5".to_string()),
        ]);

        assert_matches!(
            *ib.interpw(arg_values)
                .expect_err("Could interpret call to builtin function with wrong argument count"),
            BuiltinInterpError::ArgumentMiscount(1, 2)
        );

        builtin_conversion_function_simple_test!(
            StringBuiltin {},
            String,
            "5".to_string(),
            String,
            s,
            s == "5"
        );

        builtin_conversion_function_simple_test!(
            StringBuiltin {},
            String,
            "asdf".to_string(),
            String,
            s,
            s == "asdf"
        );

        builtin_conversion_function_simple_test!(
            StringBuiltin {},
            Real,
            5.5,
            String,
            s,
            s == "5.5"
        );
        builtin_conversion_function_simple_test!(
            StringBuiltin {},
            Real,
            -5.5,
            String,
            s,
            s == "-5.5"
        );
        builtin_conversion_function_simple_test!(StringBuiltin {}, Integer, 1, String, s, s == "1");
        builtin_conversion_function_simple_test!(
            StringBuiltin {},
            Boolean,
            false,
            String,
            s,
            s == "false"
        );
        builtin_conversion_function_simple_test!(
            StringBuiltin {},
            Boolean,
            true,
            String,
            s,
            s == "true"
        );
    }

    #[test]
    fn test_interpret_builtin_function_unsigned() {
        let ib = UnsignedBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("5".to_string()),
            Value::String("5".to_string()),
        ]);

        assert_matches!(
            *ib.interpw(arg_values)
                .expect_err("Could interpret call to builtin function with wrong argument count"),
            BuiltinInterpError::ArgumentMiscount(1, 2)
        );

        builtin_conversion_function_simple_test!(
            UnsignedBuiltin {},
            String,
            "5".to_string(),
            Unsigned,
            5
        );

        builtin_conversion_function_simple_test!(
            UnsignedBuiltin {},
            String,
            "0xff".to_string(),
            Unsigned,
            255
        );

        builtin_conversion_function_extended_test!(
            UnsignedBuiltin {},
            Value::String("x05".to_string()),
            Value::Nil
        );

        builtin_conversion_function_extended_test!(
            UnsignedBuiltin {},
            Value::String("-505".to_string()),
            Value::Nil
        );

        builtin_conversion_function_extended_test!(
            UnsignedBuiltin {},
            Value::String("abc".to_string()),
            Value::Nil
        );

        builtin_conversion_function_simple_test!(UnsignedBuiltin {}, Real, 5.5, Unsigned, 5);
        builtin_conversion_function_simple_test!(UnsignedBuiltin {}, Real, -5.5, Unsigned, 0);
        builtin_conversion_function_simple_test!(UnsignedBuiltin {}, Integer, 1, Unsigned, 1);
        builtin_conversion_function_simple_test!(UnsignedBuiltin {}, Integer, -1, Unsigned, 0);
        builtin_conversion_function_simple_test!(UnsignedBuiltin {}, Boolean, false, Unsigned, 0);
        builtin_conversion_function_simple_test!(UnsignedBuiltin {}, Boolean, true, Unsigned, 1);
    }

    #[test]
    fn test_interpret_builtin_function_real() {
        let ib = RealBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("5".to_string()),
            Value::String("5".to_string()),
        ]);

        assert_matches!(
            *ib.interpw(arg_values)
                .expect_err("Could interpret call to builtin function with wrong argument count"),
            BuiltinInterpError::ArgumentMiscount(1, 2)
        );

        builtin_conversion_function_simple_test!(
            RealBuiltin {},
            String,
            "5.5".to_string(),
            Real,
            5.5
        );

        builtin_conversion_function_simple_test!(
            RealBuiltin {},
            String,
            "-505.5".to_string(),
            Real,
            -505.5
        );

        builtin_conversion_function_extended_test!(
            RealBuiltin {},
            Value::String("abc".to_string()),
            Value::Nil
        );

        builtin_conversion_function_simple_test!(RealBuiltin {}, Real, 5.5, Real, 5.5);
        builtin_conversion_function_simple_test!(RealBuiltin {}, Real, -5.5, Real, -5.5);
        builtin_conversion_function_simple_test!(RealBuiltin {}, Integer, 1, Real, 1.0);
        builtin_conversion_function_simple_test!(RealBuiltin {}, Integer, -21, Real, -21.0);
        builtin_conversion_function_simple_test!(RealBuiltin {}, Boolean, false, Real, 0.0);
        builtin_conversion_function_simple_test!(RealBuiltin {}, Boolean, true, Real, 1.0);
    }
}

/// Test semantics and "checking" implementation of builtin functions directly.
///
/// See `type_check_tests` for similar tests in the context of analyzing a MEL expression.
#[cfg(test)]
mod builtin_function_interpreter_tests {
    use std::assert_matches;

    use crate::logging::LogMsgs;
    use crate::{
        mel::{
            analysis::MelTypeChecker,
            ast::AstVisitorDriver,
            builtins::Add_Query_MultiBuiltin,
            compiler::compile,
            interpreter::{
                builtins::BuiltinFunctionInterpreter,
                builtins::builtin_builtin_function_interpreters,
                error::{BuiltinInterpError, InterpError},
                interpret::{MelInterp, MelInterpContext},
                values::Value::{self, Tuple},
            },
            optimize::MelOptimizer,
            types::{Type, builtin_function_types},
        },
        mel_evaluate_to_result,
    };

    #[test]
    fn test_interp_function_call_path_element() {
        let r = mel_evaluate_to_result!("path_element(\"one/two/three\", 1)")
            .expect("Could not interpret");
        assert_matches!(
            r, Value::String(s) if s == "two"
        );
    }

    #[test]
    fn test_interp_function_call_path_element_negative_one() {
        let r = mel_evaluate_to_result!("path_element(\"one/two/three\", -1)")
            .expect("Could not interpret");
        assert_matches!(
            r, Value::String(s) if s == "three"
        );
    }

    #[test]
    fn test_interp_function_call_path_element_out_of_bounds() {
        let r = mel_evaluate_to_result!("path_element(\"one/two/three\", 4)")
            .expect_err("Could interpret call to path_elements with invalid arguments");
        let runtime_error = match *r.error {
            InterpError::BuiltinError(be) => *be,
            _ => panic!("Expected BuiltinError, but didn't get one"),
        };

        assert_matches!(runtime_error,
                BuiltinInterpError::RuntimeError(s)
                if s == "Index 4 is out of bounds (max 3)")
    }

    #[test]
    fn test_interp_function_call_path_element_negative_two() {
        let r = mel_evaluate_to_result!("path_element(\"one/two/three\", -2)")
            .expect_err("Could interpret call to path_elements with invalid arguments");
        let runtime_error = match *r.error {
            InterpError::BuiltinError(be) => *be,
            _ => panic!("Expected BuiltinError, but didn't get one"),
        };

        assert_matches!(runtime_error,
                BuiltinInterpError::RuntimeError(s)
                if s == "Index -2 is less than 0 and not -1")
    }

    #[test]
    fn test_interp_function_call_path_elements_all() {
        let r = mel_evaluate_to_result!("path_elements(\"one/two/three\", 0, 3)")
            .expect("Could not interpret");
        assert_matches!(
            r,
            Value::String(s) if s == "one/two/three"
        )
    }

    #[test]
    fn test_interp_function_call_path_elements_some() {
        let r = mel_evaluate_to_result!("path_elements(\"one/two/three\", 1, 2)")
            .expect("Could not interpret");
        assert_matches!(
            r,
            Value::String(s) if s == "two/three"
        )
    }

    #[test]
    fn test_interp_function_call_path_elements_last() {
        let r = mel_evaluate_to_result!("path_elements(\"one/two/three\", 2, 2)")
            .expect("Could not interpret");

        assert_matches!(
            r,
            Value::String(s) if s == "three"
        );
    }

    #[test]
    fn test_interp_function_call_path_elements_error() {
        let r = mel_evaluate_to_result!("path_elements(\"one/two/three\", 3, 2)")
            .expect_err("Could not interpret");

        let runtime_error = match *r.error {
            InterpError::BuiltinError(be) => *be,
            _ => panic!("Expected BuiltinError, but didn't get one"),
        };

        assert_matches!(runtime_error,
                BuiltinInterpError::RuntimeError(s)
                if s == "Cannot access elements from 3 to 2 -- out of order")
    }

    #[test]
    fn test_interp_function_call_match_found() {
        let r = mel_evaluate_to_result!("match(\"testingable\", \"ti.*able\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
            Value::String(s) if s == "tingable"
        )
    }

    #[test]
    fn test_interp_function_call_match_not_found() {
        let r = mel_evaluate_to_result!("match(\"testingable\", \"ta.*able\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
            Value::String(s)
            if s.is_empty()
        );
    }

    #[test]
    fn test_interp_function_call_match_invalid_regular_expression() {
        let r = mel_evaluate_to_result!("match(\"testingable\", \"*able\")")
            .expect_err("Could interpret");

        let runtime_error = match *r.error {
            InterpError::BuiltinError(be) => *be,
            _ => panic!("Expected BuiltinError, but didn't get one"),
        };

        assert_matches!(runtime_error,
                BuiltinInterpError::RuntimeError(s)
                if s.ends_with("is not a valid regular expression"))
    }

    #[test]
    fn test_interp_function_call_match_replace_found() {
        let r =
            mel_evaluate_to_result!("match_replace(\"testingable\", \"ti.*able\", \"REPLACE\")")
                .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "tesREPLACE"
        );
    }

    #[test]
    fn test_interp_function_call_match_replace_not_found() {
        let r =
            mel_evaluate_to_result!("match_replace(\"testingable\", \"ta.*able\", \"REPLACE\")")
                .expect("Could not interpret");

        assert_matches!(
            r,
            Value::String(s)
            if s == "testingable"
        );
    }

    #[test]
    fn test_interp_function_call_match_replace_invalid_regular_expression() {
        let r = mel_evaluate_to_result!("match_replace(\"testingable\", \"*able\", \"REPLACE\")")
            .expect_err("Could interpret");

        let runtime_error = match *r.error {
            InterpError::BuiltinError(be) => *be,
            _ => panic!("Expected BuiltinError, but didn't get one"),
        };

        assert_matches!(runtime_error,
                BuiltinInterpError::RuntimeError(s)
                if s.ends_with("is not a valid regular expression"))
    }

    #[test]
    fn test_interp_function_call_add_query_add() {
        let r = mel_evaluate_to_result!("add_query(\"a=b&c\", \"d\", \"e\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "a=b&c&d=e"
        );
    }

    #[test]
    fn test_interp_function_call_add_query_update() {
        let r = mel_evaluate_to_result!("add_query(\"a=b&c&d=dee\", \"c\", \"xx\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "a=b&c=xx&d=dee"
        );
    }

    #[test]
    fn test_interp_function_call_add_query_update_empty() {
        let r = mel_evaluate_to_result!("add_query(\"a=b&c&d=dee\", \"a\", \"\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "a&c&d=dee"
        );
    }

    #[test]
    fn test_interp_function_call_add_query_multi_add() {
        let r = mel_evaluate_to_result!("add_query_multi(\"a=b&c&d=d\", \"a,c=,e=eee,f=ffff\")")
            .expect("Could not interpret");

        assert_matches!(
            r,

                Value::String(s)
            if s == "a=b&c&d=d&e=eee&f=ffff"
        );
    }

    #[test]
    fn test_interp_function_call_add_query_multi_update() {
        let r = mel_evaluate_to_result!("add_query_multi(\"a=b&c&d=d\", \"a=aa,c=cc,d=\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
           if s == "a=aa&c=cc&d=d"
        );
    }

    // add_query_multi("/p?a=1", "a=9,b=2")
    #[test]
    fn test_interp_function_call_add_query_multi_blockcast() {
        let r = mel_evaluate_to_result!("add_query_multi(\"a=1\", \"a=9,b=2\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
           if s == "a=9&b=2"
        );
    }

    #[test]
    fn test_interp_function_call_remove_query() {
        let r = mel_evaluate_to_result!("remove_query(\"a=b&c&d=d\", \"a\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "c&d=d"
        );
    }

    #[test]
    fn test_interp_function_call_remove_query_middle() {
        let r = mel_evaluate_to_result!("remove_query(\"a=b&c&d=d\", \"c\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "a=b&d=d"
        );
    }

    #[test]
    fn test_interp_function_call_remove_query_not_found() {
        let r = mel_evaluate_to_result!("remove_query(\"a=b&c&d=d\", \"f\")")
            .expect("Could not interpret");

        assert_matches!(
            r,

                Value::String(s)
            if s == "a=b&c&d=d"
        );
    }

    #[test]
    fn test_interp_function_call_remove_query_multi() {
        let r = mel_evaluate_to_result!("remove_query_multi(\"a=b&c&d=d\", \"a,c\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
            Value::String(s)
            if s == "d=d"
        );
    }

    #[test]
    fn test_interp_function_call_remove_query_multi_missing() {
        let r = mel_evaluate_to_result!("remove_query_multi(\"a=b&c&d=d\", \"a,c,e\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "d=d"
        );
    }

    #[test]
    fn test_interp_function_call_remove_query_multi_all() {
        let r = mel_evaluate_to_result!("remove_query_multi(\"a=b&c&d=d\", \"a,c,d\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s.is_empty()
        );
    }

    #[test]
    fn test_interp_function_call_keep_query_multi() {
        let r = mel_evaluate_to_result!("keep_query_multi(\"a=b&c&d=d\", \"a,c,d\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "a=b&c&d=d"
        );
    }

    #[test]
    fn test_interp_function_call_keep_query_multi_some() {
        let r = mel_evaluate_to_result!("keep_query_multi(\"a=b&c&d=d\", \"d,a\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "a=b&d=d"
        );
    }

    #[test]
    fn test_interp_function_call_keep_query_multi_none() {
        let r = mel_evaluate_to_result!("keep_query_multi(\"a=b&c&d=d\", \"\")")
            .expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s) if s.is_empty()
        );
    }

    #[test]
    fn test_interp_function_call_upper() {
        let r = mel_evaluate_to_result!("upper(\"abcd\")").expect("Could not interpret");

        assert_matches!(
            r,
             Value::String(s)
            if s == "ABCD"
        );
    }

    #[test]
    fn test_interp_function_call_lower() {
        let r = mel_evaluate_to_result!("lower(\"AbCd\")").expect("Could not interpret");

        assert_matches!(
            r,
                Value::String(s) if s == "abcd"
        );
    }

    #[test]
    fn test_interpret_builtin_function_query_path() {
        let b = Add_Query_MultiBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("a=b&c=d".to_string()),
            Value::String("n=v".to_string()),
        ]);

        assert_matches!(b.interpw(arg_values), Ok(Value::String(s)) if s == "a=b&c=d&n=v" );
    }

    #[test]
    fn test_interpret_builtin_function_query_path_trimmed_spaces() {
        let b = Add_Query_MultiBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("a=b&c=d&x=x".to_string()),
            Value::String("n=v, x=y".to_string()),
        ]);

        assert_matches!(b.interpw(arg_values), Ok(Value::String(s)) if s == "a=b&c=d&x=y&n=v" );
    }

    #[test]
    fn test_interpret_builtin_function_query_path_trimmed_spaces_in_value() {
        let b = Add_Query_MultiBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("a=b&c=d&x=x".to_string()),
            Value::String("n=v, x= y ".to_string()),
        ]);

        assert_matches!(b.interpw(arg_values), Ok(Value::String(s)) if s == "a=b&c=d&x=y&n=v" );
    }

    #[test]
    fn test_interpret_builtin_function_query_path_trimmed_spaces_in_value_embedded_in_value() {
        let b = Add_Query_MultiBuiltin {};

        let arg_values = Tuple(vec![
            Value::String("a=b&c=d&x=x".to_string()),
            Value::String("n=v, x= \"y is y\"".to_string()),
        ]);

        assert_matches!(b.interpw(arg_values), Ok(Value::String(s)) if s == "a=b&c=d&x=\"y is y\"&n=v" );
    }

    #[test]
    fn test_interpret_builtin_function_query_path_wrong_type_params() {
        let b = Add_Query_MultiBuiltin {};

        let arg_values = Tuple(vec![
            Value::Integer(5),
            Value::String("n=v, x= \"y is y\"".to_string()),
        ]);

        let error = match b.interpw(arg_values) {
            Ok(_) => {
                panic!("Could interpret call to builtin function with incorrectly typed arguments")
            }
            Err(e) => *e,
        };
        assert_matches!(
            error,
            BuiltinInterpError::ArgumentMismatch(0, Type::String, Type::Integer)
        );
    }
}

#[cfg(test)]
mod serde_typed_value_tests {
    use crate::mel::{
        interpreter::values::{
            StructValue,
            Value::{self, String},
        },
        types::{Struct, Type},
    };

    #[test]
    fn test_serialize_fundamental_value() {
        let i = Value::Integer(1);
        let is = serde_json::to_string_pretty(&i).expect("Could not serialize valid typed value");
        let expected = r#"{
  "integer": 1
}"#;
        pretty_assertions::assert_str_eq!(expected, is);
    }

    #[test]
    fn test_serialize_struct_value() {
        let mut s = Struct::new("s");
        s.insert_field("testing", Type::String);

        let mut sv = StructValue::new(s);

        sv.insert_field("testing", String("Hello".to_string()))
            .expect("Could not add field that is part of struct.");

        let svs = serde_json::to_string_pretty(&sv).expect("Could not serialize valid typed value");

        let expected = r#"{
  "fields": {
    "testing": {
      "string": "Hello"
    }
  },
  "tpe": {
    "name": "s",
    "fields": {
      "testing": "string"
    }
  }
}"#;
        pretty_assertions::assert_str_eq!(expected, svs);
    }
}
