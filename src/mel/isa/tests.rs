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
pub mod test_assembler {

    use std::sync::{Arc, RwLock};

    use crate::{
        environment::scope::Scope,
        mel::{
            analysis::MelTypeChecker,
            ast::AstVisitorDriver,
            compiler::compile,
            interpreter::values::Value,
            isa::{
                program::Program,
                v1::{AbiV1, LayoutV1},
            },
            optimize::MelOptimizer,
            types::{Tuple, Type, builtin_function_types},
        },
    };

    macro_rules! assembler_test {
        ($program:expr, $tys:expr, $assembled_output:expr $(, $vals:expr, $context_output:expr)?) => {{
            let compile_result = compile($program);
            let ast = compile_result.expect("Compilation error");

            let driver = AstVisitorDriver {};

            let mut visitor = MelTypeChecker {
                tys: $tys.clone().into(),
            };

            let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

            let driver = AstVisitorDriver {};
            let mut visitor = MelOptimizer::new_with_builtin_optimizers();
            let result = driver
                .visit(&result, &mut visitor)
                .expect("Could not analyze");

            let layout = Arc::<RwLock<LayoutV1>>::new(RwLock::new(LayoutV1::from($tys)));

            let result = Program::<AbiV1>::assemble(result, layout.clone())
                .expect("Could not assemble a valid, analyzed MEL expression");

            pretty_assertions::assert_eq!(result.to_string(), $assembled_output);

            $(

            let mut layout = layout.write().expect("TODO");
            layout.layout();

            let context = layout
                .contextualize_values($vals)
                .expect("Could not create a context from valid values");

            let actual = format!("{context}");
            pretty_assertions::assert_eq!(actual, $context_output);
            )?
        }};
    }

    #[test]
    fn test_basic_v1_abi_assembler_assemble() {
        let tys = builtin_function_types();
        let expected_assembled = "Push: Integer: 9";
        assembler_test!("5 + 4", tys, expected_assembled)
    }

    #[test]
    fn test_basic_v1_abi_assembler_assemble_and_layout() {
        let mut tys = builtin_function_types();
        tys = tys.insert("a", Type::Integer);
        tys = tys.insert("b", Type::Integer);

        let mut vals = Scope::<Value>::default();
        vals = vals.insert("a", Value::Integer(5));
        vals = vals.insert("b", Value::Integer(255));

        let expected_assembled = "Read: Identifier reference to a
Read: Identifier reference to b
Integer Add";

        let expected_context = "000000000000000500000000000000ff";
        assembler_test!("a + b", tys, expected_assembled, vals, expected_context)
    }

    #[test]
    fn test_basic_v1_abi_assembler_assemble_and_layout_tuple() {
        let mut tys = builtin_function_types();
        let t = Type::Tuple(Tuple {
            params: vec![Type::Integer, Type::Integer, Type::Boolean],
        });
        tys = tys.insert("a", t);

        let mut vals = Scope::<Value>::default();
        let t = Value::Tuple(vec![
            Value::Integer(5),
            Value::Integer(255),
            Value::Boolean(true),
        ]);
        vals = vals.insert("a", t);

        let expected_assembled = "Read: Identifier reference to a";
        let expected_context = "0000000000000018000000000000000500000000000000ff0100000000000000";
        assembler_test!("a", tys, expected_assembled, vals, expected_context)
    }
}

pub mod test_layout {

    use std::assert_matches;

    use crate::{
        environment::scope::Scope,
        mel::{
            interpreter::values::Value,
            isa::{abi::LayoutError, v1::LayoutV1},
            types::builtin_function_types,
        },
    };
    #[test]
    fn test_unsealed_layout_errors() {
        let tys = builtin_function_types();
        let layout = LayoutV1::from(tys);
        let vals = Scope::<Value>::default();
        assert_matches!(
            layout.contextualize_values(vals),
            Err(LayoutError::NotSealed)
        )
    }

    #[test]
    fn test_sealed_layout_no_errors() {
        let tys = builtin_function_types();
        let mut layout = LayoutV1::from(tys);
        let vals = Scope::<Value>::default();
        layout.layout();
        assert_matches!(layout.contextualize_values(vals), Ok(_))
    }
}
