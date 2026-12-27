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
            types::{Type, builtin_function_types},
        },
    };

    #[test]
    fn test_basic_v1_abi_assembler() {
        let expr = "5 + 4";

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

        let layout = LayoutV1::default();
        let result = Program::<AbiV1, LayoutV1>::assemble(result, &layout)
            .expect("Could not assemble a valid, analyzed MEL expression");

        let expected = "Push: Integer: 9";

        pretty_assertions::assert_eq!(result.to_string(), expected)
    }

    #[test]
    fn test_basic_v1_abi_assembler_layout() {
        let expr = "a + b";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};

        let mut tys = builtin_function_types();
        tys = tys.insert("a", Type::Integer);
        tys = tys.insert("b", Type::Integer);
        let mut visitor = MelTypeChecker { tys: tys.into() };

        let result = driver.visit(&ast, &mut visitor).expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let mut visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&result, &mut visitor)
            .expect("Could not analyze");

        let mut vals = Scope::<Value>::default();
        vals = vals.insert("a", Value::Integer(5));
        vals = vals.insert("b", Value::Integer(255));

        let layout = LayoutV1::from(vals);

        let result = Program::<AbiV1, LayoutV1>::assemble(result, &layout)
            .expect("Could not assemble a valid, analyzed MEL expression");

        let expected = "Read: Identifier reference to a
Read: Identifier reference to b
Integer Add";

        pretty_assertions::assert_eq!(result.to_string(), expected);

        let expected = "000000050000000ff";
        let expected_reverse = "0000000ff00000005";
        let actual = format!("{layout}");
        assert!(actual == expected || actual == expected_reverse);
    }
}
