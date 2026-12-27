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

use std::fmt::Debug;

use brooks_macros::builtin_function;

use crate::{
    mel::{
        analysis::{
            Analyzed, BuiltinFunctionCallArgsStaticAnalyzer,
            BuiltinFunctionCallArgsStaticAnalyzerError,
            BuiltinFunctionCallArgsStaticAnalyzerGenerator, BuiltinFunctionStaticAnalysis,
        },
        ast::{
            Argument,
            Expr::{self, Constant},
        },
        interpreter::interpret::BuiltinInterpretableFunction,
        optimize::CompiledConstant,
        types::{
            BuiltinFunctionCallArgsTypeCheckerGenerator,
            BuiltinFunctionCallPolymorphicArgsTypeChecker,
            BuiltinFunctionCallSimpleArgsTypeChecker, BuiltinFunctionCallTypelessArgsTypeChecker,
            BuiltinFunctionTypeCheckable, ReturnTypeCalculator, Tuple, Type,
        },
    },
    utils::{parse_ip_and_netmask, parse_regex},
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

    fn args_type_checker(&self) -> BuiltinFunctionCallArgsTypeCheckerGenerator {
        || Box::new(BuiltinFunctionCallTypelessArgsTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Boolean
    }
}
impl BuiltinFunctionStaticAnalysis for BooleanBuiltin {
    fn params_static_analyzer(&self) -> BuiltinFunctionCallArgsStaticAnalyzerGenerator {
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

    fn args_type_checker(&self) -> BuiltinFunctionCallArgsTypeCheckerGenerator {
        || Box::new(BuiltinFunctionCallTypelessArgsTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Integer
    }
}
impl BuiltinFunctionStaticAnalysis for IntegerBuiltin {
    fn params_static_analyzer(&self) -> BuiltinFunctionCallArgsStaticAnalyzerGenerator {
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

    fn args_type_checker(&self) -> BuiltinFunctionCallArgsTypeCheckerGenerator {
        || Box::new(BuiltinFunctionCallTypelessArgsTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Unsigned
    }
}
impl BuiltinFunctionStaticAnalysis for UnsignedBuiltin {
    fn params_static_analyzer(&self) -> BuiltinFunctionCallArgsStaticAnalyzerGenerator {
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

    fn args_type_checker(&self) -> BuiltinFunctionCallArgsTypeCheckerGenerator {
        || Box::new(BuiltinFunctionCallTypelessArgsTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Real
    }
}
impl BuiltinFunctionStaticAnalysis for RealBuiltin {
    fn params_static_analyzer(&self) -> BuiltinFunctionCallArgsStaticAnalyzerGenerator {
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

    fn args_type_checker(&self) -> BuiltinFunctionCallArgsTypeCheckerGenerator {
        || Box::new(BuiltinFunctionCallTypelessArgsTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::String
    }
}
impl BuiltinFunctionStaticAnalysis for StringBuiltin {
    fn params_static_analyzer(&self) -> BuiltinFunctionCallArgsStaticAnalyzerGenerator {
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

    fn args_type_checker(&self) -> BuiltinFunctionCallArgsTypeCheckerGenerator {
        || Box::new(BuiltinFunctionCallTypelessArgsTypeChecker { count: 1 })
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::IPAddress
    }
}

#[derive(Debug, Clone)]
pub(crate) struct BuiltinFunctionIpStaticAnalyzer {}

impl BuiltinFunctionCallArgsStaticAnalyzer for BuiltinFunctionIpStaticAnalyzer {
    fn analyze(
        &self,
        args: &[Argument<Analyzed>],
    ) -> Result<Vec<Argument<Analyzed>>, BuiltinFunctionCallArgsStaticAnalyzerError> {
        let mut args = args.to_vec();
        if let Expr::Constant(CompiledConstant::String(raw_ip_str), text_location, _) =
            &args[0].expr
        {
            let (parsed_ip, parsed_nm) = parse_ip_and_netmask(raw_ip_str).map_err(|e| {
                BuiltinFunctionCallArgsStaticAnalyzerError::Syntax(e.to_string().into())
            })?;

            args[0] = Argument {
                expr: Constant(
                    CompiledConstant::IPAddress((parsed_ip, parsed_nm)),
                    text_location.clone(),
                    Analyzed {
                        tipe: Type::IPAddress,
                    },
                ),
                aug: Analyzed {
                    tipe: Type::IPAddress,
                },
                location: text_location.clone(),
            };
        }
        Ok(args)
    }
}
impl BuiltinFunctionStaticAnalysis for IpBuiltin {
    fn params_static_analyzer(&self) -> BuiltinFunctionCallArgsStaticAnalyzerGenerator {
        || Some(Box::new(BuiltinFunctionIpStaticAnalyzer {}))
    }
}

#[derive(Clone, Default, Debug)]
pub struct RegexBuiltin {}
impl BuiltinInterpretableFunction for RegexBuiltin {}
impl BuiltinFunctionTypeCheckable for RegexBuiltin {
    fn name(&self) -> String {
        "regex".to_string()
    }

    fn args_type_checker(&self) -> BuiltinFunctionCallArgsTypeCheckerGenerator {
        || {
            Box::new(BuiltinFunctionCallPolymorphicArgsTypeChecker::new(&[
                Tuple {
                    params: vec![Type::Regex],
                },
                Tuple {
                    params: vec![Type::String],
                },
            ]))
        }
    }

    fn return_type_calculator(&self) -> ReturnTypeCalculator {
        || Type::Regex
    }
}

#[derive(Debug, Clone)]
pub(crate) struct BuiltinFunctionRegexStaticAnalyzer {}

impl BuiltinFunctionCallArgsStaticAnalyzer for BuiltinFunctionRegexStaticAnalyzer {
    fn analyze(
        &self,
        args: &[Argument<Analyzed>],
    ) -> Result<Vec<Argument<Analyzed>>, BuiltinFunctionCallArgsStaticAnalyzerError> {
        let mut args = args.to_vec();
        if let Expr::Constant(CompiledConstant::String(raw_regex_str), text_location, _) =
            &args[0].expr
        {
            let parsed_regex = parse_regex(raw_regex_str).map_err(|e| {
                BuiltinFunctionCallArgsStaticAnalyzerError::Syntax(
                    format!("Invalid regular expression literal: {e}").into(),
                )
            })?;

            args[0] = Argument {
                expr: Constant(
                    CompiledConstant::Regex(parsed_regex),
                    text_location.clone(),
                    Analyzed { tipe: Type::Regex },
                ),
                aug: Analyzed { tipe: Type::Regex },
                location: text_location.clone(),
            };
        }
        Ok(args)
    }
}
impl BuiltinFunctionStaticAnalysis for RegexBuiltin {
    fn params_static_analyzer(&self) -> BuiltinFunctionCallArgsStaticAnalyzerGenerator {
        || Some(Box::new(BuiltinFunctionRegexStaticAnalyzer {}))
    }
}
