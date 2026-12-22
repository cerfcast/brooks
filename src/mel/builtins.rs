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

//! Type and static analyzers of MEL builtin functions.

use std::{fmt::Debug, net::IpAddr};

use brooks_macros::builtin_function;

use crate::{
    environment::scope::Scope,
    mel::{
        analysis::{
            BuiltinFunctionStaticAnalysis, ParamsStaticAnalyzer, ParamsStaticAnalyzerError,
            ParamsStaticAnalyzerGenerator,
        },
        ast::{
            self, Argument,
            Expr::{self, Literal},
        },
        interpreter::interpret::BuiltinInterpretableFunction,
        types::{
            BuiltinFunctionTypeCheckable, ParamsTypeCheckerGenerator, ReturnTypeCalculator,
            SimpleParamTypeChecker, Tuple, Type, TypelessParamTypeChecker,
        },
    },
};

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
impl BuiltinInterpretableFunction for BooleanBuiltin {}
impl BuiltinFunctionTypeCheckable for BooleanBuiltin {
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
impl BuiltinFunctionStaticAnalysis for BooleanBuiltin {
    fn params_static_analyzer(&self) -> ParamsStaticAnalyzerGenerator {
        || None
    }
}

#[derive(Clone, Default, Debug)]
pub struct IntegerBuiltin {}
impl BuiltinInterpretableFunction for IntegerBuiltin {}
impl BuiltinFunctionTypeCheckable for IntegerBuiltin {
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
impl BuiltinFunctionStaticAnalysis for IntegerBuiltin {
    fn params_static_analyzer(&self) -> ParamsStaticAnalyzerGenerator {
        || None
    }
}

#[derive(Clone, Default, Debug)]
pub struct UnsignedBuiltin {}
impl BuiltinInterpretableFunction for UnsignedBuiltin {}
impl BuiltinFunctionTypeCheckable for UnsignedBuiltin {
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
impl BuiltinFunctionStaticAnalysis for UnsignedBuiltin {
    fn params_static_analyzer(&self) -> ParamsStaticAnalyzerGenerator {
        || None
    }
}

#[derive(Clone, Default, Debug)]
pub struct RealBuiltin {}
impl BuiltinInterpretableFunction for RealBuiltin {}
impl BuiltinFunctionTypeCheckable for RealBuiltin {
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
impl BuiltinFunctionStaticAnalysis for RealBuiltin {
    fn params_static_analyzer(&self) -> ParamsStaticAnalyzerGenerator {
        || None
    }
}

#[derive(Clone, Default, Debug)]
pub struct StringBuiltin {}
impl BuiltinInterpretableFunction for StringBuiltin {}
impl BuiltinFunctionTypeCheckable for StringBuiltin {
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
impl BuiltinFunctionStaticAnalysis for StringBuiltin {
    fn params_static_analyzer(&self) -> ParamsStaticAnalyzerGenerator {
        || None
    }
}

#[derive(Clone, Default, Debug)]
pub struct IpBuiltin {}
impl BuiltinInterpretableFunction for IpBuiltin {}
impl BuiltinFunctionTypeCheckable for IpBuiltin {
    fn name(&self) -> String {
        "ip".to_string()
    }

    fn params_type_checker(&self) -> ParamsTypeCheckerGenerator {
        || Box::new(TypelessParamTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::IPAddress
    }
}

#[derive(Debug, Clone)]
pub(crate) struct BuiltinFunctionIpStaticAnalyzer {}

impl ParamsStaticAnalyzer for BuiltinFunctionIpStaticAnalyzer {
    fn analyze(
        &self,
        args: &[Argument<()>],
    ) -> Result<Vec<Argument<()>>, ParamsStaticAnalyzerError> {
        let mut args = args.to_vec();
        if let Expr::Literal(ast::Literal::String(raw_ip_str), text_location, _) = &args[0].expr {
            let (raw_ip, raw_nm) = if let Some(nm_loc) = raw_ip_str.literal.find("/") {
                (
                    &raw_ip_str.literal[..nm_loc],
                    &raw_ip_str.literal[nm_loc + 1..],
                )
            } else {
                (raw_ip_str.literal.as_str(), "")
            };

            let parsed_ip = match raw_ip.parse::<IpAddr>() {
                Ok(parsed_ip) => parsed_ip,
                Err(e) => return Err(ParamsStaticAnalyzerError::Static(e.into())),
            };

            let parsed_nm = if !raw_nm.is_empty() {
                match raw_nm.parse::<u16>() {
                    Ok(parsed_nm) => Some(parsed_nm),
                    Err(e) => return Err(ParamsStaticAnalyzerError::Static(e.into())),
                }
            } else {
                None
            };

            args[0] = Argument {
                expr: Literal(
                    ast::Literal::IPAddress(ast::IPAddressLiteral {
                        literal: parsed_ip,
                        nm: parsed_nm,
                    }),
                    text_location.clone(),
                    (),
                ),
                aug: (),
                location: text_location.clone(),
            };
        }
        Ok(args)
    }
}
impl BuiltinFunctionStaticAnalysis for IpBuiltin {
    fn params_static_analyzer(&self) -> ParamsStaticAnalyzerGenerator {
        || Some(Box::new(BuiltinFunctionIpStaticAnalyzer {}))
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
                (&($builtin) as &dyn BuiltinFunctionStaticAnalysis).params_static_analyzer(),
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
    let ip = IpBuiltin {};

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
    scopes = add_builtin_function_type_to_scope!(scopes, ip);

    scopes
}
