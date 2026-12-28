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
        let result = Program::<AbiV1>::assemble(result, &layout)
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

        let result = Program::<AbiV1>::assemble(result, &layout)
            .expect("Could not assemble a valid, analyzed MEL expression");

        let expected = "Read: Identifier reference to a
Read: Identifier reference to b
Integer Add";

        pretty_assertions::assert_eq!(result.to_string(), expected);
        let actual = format!("{layout}");
        let expected = "000000000000000500000000000000ff
a: 0x0
b: 0x8";
        pretty_assertions::assert_eq!(actual, expected);
    }

    #[test]
    fn test_basic_v1_assembler_layout() {
        let mut vals = Scope::<Value>::default();
        vals = vals.insert("a", Value::Integer(5));
        vals = vals.insert("b", Value::Integer(255));
        vals = vals.insert("c", Value::Boolean(true));
        vals = vals.insert("d", Value::String("Hello, World.".to_string()));

        let layout = LayoutV1::from(vals);
        let actual = format!("{layout}");
        let expected = "000000000000000500000000000000ff0100000000000000000000000000000d48656c6c6f2c20576f726c642e000000
a: 0x0
b: 0x8
c: 0x10
d: 0x18";
        pretty_assertions::assert_eq!(actual, expected);
    }

    #[test]
    fn test_basic_v1_assembler_layout_tuple() {
        let mut vals = Scope::<Value>::default();
        let t = Value::Tuple(vec![
            Value::Integer(5),
            Value::Integer(255),
            Value::Boolean(true),
        ]);
        vals = vals.insert("a", t);

        let layout = LayoutV1::from(vals);
        let actual = format!("{layout}");
        let expected = "0000000000000018000000000000000500000000000000ff0100000000000000
a: 0x0";
        pretty_assertions::assert_eq!(actual, expected);
    }

    #[test]
    fn test_basic_v1_assembler_layout_reference() {
        let mut vals = Scope::<Value>::default();
        vals = vals.insert("a", Value::Integer(5));
        vals = vals.insert("b", Value::Integer(255));
        vals = vals.insert("c", Value::Boolean(true));
        vals = vals.insert("d", Value::String("Hello, World.".to_string()));
        vals = vals.insert("e", Value::Boolean(true));

        let layout = LayoutV1::from(vals);

        let ref_a = layout.get_ref("a").expect("Could not get reference");
        let ref_b = layout.get_ref("b").expect("Could not get reference");
        let ref_c = layout.get_ref("c").expect("Could not get reference");
        let ref_d = layout.get_ref("d").expect("Could not get reference");
        let ref_e = layout.get_ref("e").expect("Could not get reference");

        assert_eq!(ref_a.offset, 0x0);
        assert_eq!(ref_b.offset, 0x8);
        assert_eq!(ref_c.offset, 0x10);
        assert_eq!(ref_d.offset, 0x18);
        assert_eq!(ref_e.offset, 0x18 + 0x8 + 0x10);
    }
}
