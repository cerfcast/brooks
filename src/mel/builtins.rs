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

//! MEL types

use std::fmt::{Debug, Display};

use brooks_macros::builtin_function;

use crate::{
    environment::scope::Scope,
    mel::{
        interpreter::interpret::BuiltinFunction,
        types::{ArgumentTypeList, BuiltinFunctionType, Tuple, Type},
    },
};

//BEGIN: Simple MEL function parameter type checker.

pub struct SimpleParamTypeChecker {
    pub p: Tuple,
}

impl ParamsTypeChecker for SimpleParamTypeChecker {
    fn check(&self, a: ArgumentTypeList) -> Result<(), ParamsTypeCheckerError> {
        if self.p.params.len() != a.args.len() {
            return Err(ParamsTypeCheckerError::Miscount(
                self.p.params.len(),
                a.args.len(),
            ));
        }

        for (p, a) in self.p.params.iter().zip(&a.args) {
            if *p != *a {
                return Err(ParamsTypeCheckerError::Mismatch(p.clone(), a.clone()));
            }
        }

        Ok(())
    }
}

impl Display for SimpleParamTypeChecker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            self.p
                .params
                .iter()
                .map(|a| a.to_string())
                .collect::<Vec<_>>()
                .join(",")
        )
    }
}

//BEGIN: Simple MEL function parameter type checker for polymorphic functions.

pub struct TypelessParamTypeChecker {
    pub count: usize,
}

impl ParamsTypeChecker for TypelessParamTypeChecker {
    fn check(&self, a: ArgumentTypeList) -> Result<(), ParamsTypeCheckerError> {
        if self.count != a.args.len() {
            return Err(ParamsTypeCheckerError::Miscount(self.count, a.args.len()));
        }

        Ok(())
    }
}

impl Display for TypelessParamTypeChecker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", ["Any"].repeat(self.count).join(","))
    }
}

//BEGIN: BuiltinFunctionType trait

/// A function that, when called, will return the type of the return type of a MEL function.
pub type ReturnTypeCalculator = fn() -> Type;

//BEGIN: ParamsTypeChecker trait

#[derive(Debug, Clone)]
pub enum ParamsTypeCheckerError {
    Miscount(usize, usize),
    Mismatch(Type, Type),
}

#[allow(clippy::result_large_err)]
pub trait ParamsTypeChecker: Display {
    fn check(&self, args: ArgumentTypeList) -> Result<(), ParamsTypeCheckerError>;
}

/// A function that, when called, will return an object that can typecheck function parameters.
pub type ParamsTypeCheckerGenerator = fn() -> Box<dyn ParamsTypeChecker>;

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::Integer)]
pub struct Path_ElementBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::Integer, Type::Integer)]
pub struct Path_ElementsBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::String)]
pub struct MatchBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::String, Type::String)]
pub struct Match_ReplaceBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::String, Type::String)]
pub struct Add_QueryBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::String)]
pub struct Add_Query_MultiBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::String)]
pub struct Remove_QueryBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::String)]
pub struct Remove_Query_MultiBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String, Type::String)]
pub struct Keep_Query_MultiBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String)]
pub struct LowerBuiltin {}

#[allow(non_camel_case_types)]
#[derive(Clone, Default, Debug)]
#[builtin_function(Type::String, Type::String)]
pub struct UpperBuiltin {}

#[derive(Clone, Default, Debug)]
pub struct BooleanBuiltin {}
impl BuiltinFunction for BooleanBuiltin {}
impl BuiltinFunctionType for BooleanBuiltin {
    fn name(&self) -> String {
        "boolean".to_string()
    }

    fn params_type_checker(&self) -> ParamsTypeCheckerGenerator {
        || Box::new(TypelessParamTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Boolean
    }
}

#[derive(Clone, Default, Debug)]
pub struct IntegerBuiltin {}
impl BuiltinFunction for IntegerBuiltin {}
impl BuiltinFunctionType for IntegerBuiltin {
    fn name(&self) -> String {
        "integer".to_string()
    }

    fn params_type_checker(&self) -> ParamsTypeCheckerGenerator {
        || Box::new(TypelessParamTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Integer
    }
}

#[derive(Clone, Default, Debug)]
pub struct UnsignedBuiltin {}
impl BuiltinFunction for UnsignedBuiltin {}
impl BuiltinFunctionType for UnsignedBuiltin {
    fn name(&self) -> String {
        "unsigned".to_string()
    }

    fn params_type_checker(&self) -> ParamsTypeCheckerGenerator {
        || Box::new(TypelessParamTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Unsigned
    }
}

#[derive(Clone, Default, Debug)]
pub struct RealBuiltin {}
impl BuiltinFunction for RealBuiltin {}
impl BuiltinFunctionType for RealBuiltin {
    fn name(&self) -> String {
        "real".to_string()
    }

    fn params_type_checker(&self) -> ParamsTypeCheckerGenerator {
        || Box::new(TypelessParamTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Real
    }
}

#[derive(Clone, Default, Debug)]
pub struct StringBuiltin {}
impl BuiltinFunction for StringBuiltin {}
impl BuiltinFunctionType for StringBuiltin {
    fn name(&self) -> String {
        "string".to_string()
    }

    fn params_type_checker(&self) -> ParamsTypeCheckerGenerator {
        || Box::new(TypelessParamTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::String
    }
}

macro_rules! add_builtin_function_type_to_scope {
    ($scope:ident, $builtin:ident) => {
        $scope.insert(
            &$builtin.name(),
            Type::Function(
                $builtin.name(),
                $builtin.return_type_calculator(),
                $builtin.params_type_checker(),
            ),
        )
    };
}

/// Create a scope that contains the types of the MEL builtin functions.
pub fn builtin_function_types() -> Scope<Type> {
    let path_element = Path_ElementBuiltin {};
    let path_elements = Path_ElementsBuiltin {};
    let mtch = MatchBuiltin {};
    let match_replace = Match_ReplaceBuiltin {};
    let add_query = Add_QueryBuiltin {};
    let add_query_multi = Add_Query_MultiBuiltin {};
    let remove_query = Remove_QueryBuiltin {};
    let remove_query_multi = Remove_Query_MultiBuiltin {};
    let keep_query_multi = Keep_Query_MultiBuiltin {};
    let lower = LowerBuiltin {};
    let upper = UpperBuiltin {};

    // Builtin conversion functions.
    let boolean = BooleanBuiltin {};
    let integer = IntegerBuiltin {};
    let unsigned = UnsignedBuiltin {};
    let string = StringBuiltin {};
    let real = RealBuiltin {};

    let mut scopes = Scope::<Type>::default();
    scopes = add_builtin_function_type_to_scope!(scopes, path_element);
    scopes = add_builtin_function_type_to_scope!(scopes, path_elements);
    scopes = add_builtin_function_type_to_scope!(scopes, mtch);
    scopes = add_builtin_function_type_to_scope!(scopes, match_replace);
    scopes = add_builtin_function_type_to_scope!(scopes, add_query);
    scopes = add_builtin_function_type_to_scope!(scopes, add_query_multi);
    scopes = add_builtin_function_type_to_scope!(scopes, remove_query);
    scopes = add_builtin_function_type_to_scope!(scopes, remove_query_multi);
    scopes = add_builtin_function_type_to_scope!(scopes, keep_query_multi);
    scopes = add_builtin_function_type_to_scope!(scopes, lower);
    scopes = add_builtin_function_type_to_scope!(scopes, upper);

    scopes = add_builtin_function_type_to_scope!(scopes, boolean);
    scopes = add_builtin_function_type_to_scope!(scopes, integer);
    scopes = add_builtin_function_type_to_scope!(scopes, real);
    scopes = add_builtin_function_type_to_scope!(scopes, string);
    scopes = add_builtin_function_type_to_scope!(scopes, unsigned);
    scopes
}
