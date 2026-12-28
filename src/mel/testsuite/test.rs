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

use std::path::Path;

use crate::{
    environment::scope::{Scope, Scopes},
    mel::{
        analysis::{MelAnalysisContext, MelOptimizer, MelTypeChecker},
        ast::AstVisitorDriver,
        compiler::compile,
        interpreter::{
            builtins::builtin_builtin_function_interpreters,
            interpret::{MelInterp, MelInterpContext},
            values::Value,
        },
        testsuite::{TestFailure, TestResult, verify},
        types::{Type, builtin_function_types},
    },
};

mod testsuite_value_equality {
    use crate::mel::interpreter::values::Value;
    impl PartialEq<Value> for Value {
        fn eq(&self, other: &Value) -> bool {
            match (self, other) {
                (Value::Integer(l), Value::Integer(r)) => l == r,
                (Value::Unsigned(l), Value::Unsigned(r)) => l == r,
                (Value::Real(l), Value::Real(r)) => l == r,
                (Value::String(l), Value::String(r)) => l == r,
                (Value::Boolean(l), Value::Boolean(r)) => l == r,
                (Value::Nil, Value::Nil) => true,
                (Value::Regex(_), Value::Regex(_)) => todo!(),
                (Value::IPAddress(_), Value::IPAddress(_)) => todo!(),
                (Value::Function(_), Value::Function(_)) => todo!(),
                (Value::Struct(_), Value::Struct(_)) => todo!(),
                (Value::Tuple(_), Value::Tuple(_)) => todo!(),
                (Value::Uninitialized, Value::Uninitialized) => true,
                _ => false,
            }
        }
    }
}

pub fn run_testsuite(path: &Path) {
    let suite = verify(path).unwrap();

    let declared_types = suite.types.clone();

    for test in suite.tests {
        let code = test.source.clone();

        let compile_result = compile(&code);
        let ast = match compile_result {
            Ok(o) => {
                println!("Success compiling {}", code);
                o
            }
            Err(e) => {
                if let TestResult::Failure(TestFailure::Syntax) = test.outcome {
                    println!("Successfully failed to compile {}", code);
                    continue;
                } else {
                    panic!("error: {e} on {code}")
                }
            }
        };

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let context = MelAnalysisContext::default();

        let mut context_ts = Scopes::<Type>::default();
        for (name, value) in &test.context.items {
            context_ts = context_ts.insert(name, value.into())
        }
        for (name, t) in builtin_function_types().items {
            context_ts = context_ts.insert(&name, t);
        }

        let context = context.update_scopes(&context_ts);

        let result = match driver.visit(&ast, &visitor, context) {
            Ok(result) => result,
            Err(e) => {
                if let TestResult::Failure(TestFailure::Semantics) = test.outcome {
                    println!("Successfully failed to analyze {}", code);
                    continue;
                } else {
                    panic!("error: {e} on {code}")
                }
            }
        };

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer {};
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let expr = result.expr.expect("Could not get analysed expression");

        let driver = AstVisitorDriver {};
        let visitor = MelInterp {};
        let context = MelInterpContext::default();
        let mut tv_scopes = Scopes::<Value> {
            scopes: vec![test.context],
        };

        for (name, t) in builtin_builtin_function_interpreters().items {
            tv_scopes = tv_scopes.insert(&name, t);
        }

        let context = context.update_scopes(&tv_scopes);

        let result = driver.visit(&expr, &visitor, context);

        match test.outcome {
            TestResult::Failure(test_failure) => {
                // If we expected an error but there was not an error, then that's a failure.
                if !result.is_err() {
                    panic!(
                        "Expected the test {} to fail with error {} but it succeeded",
                        if let Some(name) = test.name {
                            format!("named {name}")
                        } else {
                            "".to_string()
                        },
                        test_failure
                    )
                }
            }

            TestResult::Success(expected_value) => {
                // If we expected success, but did not get it, then that's a failure.
                if let Ok(MelInterpContext {
                    val: Some(actual_value),
                    scopes: _,
                    log: _,
                }) = result
                {
                    let success = expected_value == actual_value;
                    if !success {
                        panic!("Failed test: {}", test.source)
                    }
                } else {
                    panic!("Failed test: {}", test.source)
                }
            }
        }
    }
    panic!()
}

#[cfg(test)]
mod testsuite_runner {

    use std::path::PathBuf;

    use crate::mel::testsuite::test::run_testsuite;

    #[test]
    #[cfg(testsuite)]
    fn run_ts() {
        panic!("Skipped tests");
        if let Some(testsuite_filename) = option_env!("TESTSUITE_FILENAME") {
            run_testsuite(&PathBuf::from(testsuite_filename));
            eprint!("This is a test?")
        }
    }
}
