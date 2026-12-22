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
    use crate::mel::{
        analysis::{MelAnalysisContext, MelTypeChecker},
        ast::AstVisitorDriver,
        compiler::compile,
        isa::program::Program,
        isa::v1::{AbiV1, LayoutV1},
        optimize::MelOptimizer,
        types::builtin_function_types,
    };

    #[test]
    fn test_basic_v1_abi_assembler() {
        let expr = "5 + 4";

        let compile_result = compile(expr);
        let ast = compile_result.expect("Compilation error");

        let driver = AstVisitorDriver {};
        let visitor = MelTypeChecker {};
        let mut context = MelAnalysisContext::default();
        context = context.update_scopes(&builtin_function_types().into());

        let result = driver
            .visit(&ast, &visitor, context)
            .expect("Could not analyze");

        let driver = AstVisitorDriver {};
        let visitor = MelOptimizer::new_with_builtin_optimizers();
        let result = driver
            .visit(&ast, &visitor, result)
            .expect("Could not analyze");

        let expr = result.expr.expect("Could not get analysed expression");

        let result = Program::<AbiV1, LayoutV1>::assemble(expr)
            .expect("Could not assemble a valid, analyzed MEL expression");

        let expected = "Push: Integer: 5
Push: Integer: 4
Integer Add
";

        pretty_assertions::assert_eq!(result.to_string(), expected)
    }
}
