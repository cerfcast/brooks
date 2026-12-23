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

//! Interpreter implementation for MEL builtins

use std::{
    collections::HashMap,
    fmt::{Debug, Display},
    sync::Arc,
};

use brooks_macros::builtin_function_interpreter;

use crate::{
    environment::scope::Scope,
    mel::{
        builtins::{
            Add_Query_MultiBuiltin, Add_QueryBuiltin, BooleanBuiltin, IntegerBuiltin, IpBuiltin,
            Keep_Query_MultiBuiltin, LowerBuiltin, Match_ReplaceBuiltin, MatchBuiltin,
            Path_ElementBuiltin, Path_ElementsBuiltin, RealBuiltin, RegexBuiltin,
            Remove_Query_MultiBuiltin, Remove_QueryBuiltin, StringBuiltin, UnsignedBuiltin,
            UpperBuiltin,
        },
        interpreter::{
            error::BuiltinInterpError, interpret::BuiltinInterpretableFunction, values::Value,
        },
        types::{BuiltinFunctionTypeCheckable, Type},
    },
    utils::{parse_ip_and_netmask, parse_regex},
};

type BuiltinInterpResult = Result<Value, Box<BuiltinInterpError>>;

pub trait BuiltinFunctionInterpreter: Debug {
    fn interpw(&self, args: Value) -> BuiltinInterpResult;
}

#[builtin_function_interpreter(Type::String, Type::String, Type::Integer)]
impl Path_ElementBuiltin {
    fn interp(&self, path: &str, element: &i64) -> BuiltinInterpResult {
        let parts = path.split("/");

        // If the index is < 0, it must be -1.
        if *element < 0 {
            return if *element == -1 {
                let last_part = parts
                    .clone()
                    .last()
                    .ok_or(BuiltinInterpError::RuntimeError(format!(
                        "Could not access the last path element in max {}",
                        path
                    )))?;
                Ok(Value::String(last_part.to_string()))
            } else {
                Err(BuiltinInterpError::RuntimeError(format!(
                    "Index {} is less than 0 and not -1",
                    element,
                ))
                .into())
            };
        }

        // Otherwise, the index must be less than the number of path elements.
        let part =
            parts
                .clone()
                .nth((*element) as usize)
                .ok_or(BuiltinInterpError::RuntimeError(format!(
                    "Index {} is out of bounds (max {})",
                    element,
                    parts.count()
                )))?;
        Ok(Value::String(part.to_string()))
    }
}

#[builtin_function_interpreter(Type::String, Type::String, Type::Integer, Type::Integer)]
impl Path_ElementsBuiltin {
    fn interp(&self, path: &str, element_n: &i64, element_m: &i64) -> BuiltinInterpResult {
        let parts = path.split("/");

        let element_n = *element_n as usize;
        let element_m = *element_m as usize;

        if element_m < element_n {
            return Err(BuiltinInterpError::RuntimeError(format!(
                "Cannot access elements from {element_n} to {element_m} -- out of order",
            ))
            .into());
        }

        let result = parts.skip(element_n).take(element_m - element_n + 1); // + 1 for inclusive.

        Ok(Value::String(result.collect::<Vec<_>>().join("/")))
    }
}

#[builtin_function_interpreter(Type::String, Type::String, Type::String)]
impl MatchBuiltin {
    fn interp(&self, input: &str, mtch: &str) -> BuiltinInterpResult {
        let re = regex_lite::RegexBuilder::new(mtch).build().map_err(|_| {
            // TODO: Figure out how to use regex error messages nicely.
            BuiltinInterpError::RuntimeError(format!("{mtch} is not a valid regular expression"))
        })?;

        let result = match re.find(input) {
            Some(found) => found.as_str().to_string(),
            None => "".to_string(),
        };
        Ok(Value::String(result))
    }
}

#[builtin_function_interpreter(Type::String, Type::String, Type::String, Type::String)]
impl Match_ReplaceBuiltin {
    fn interp(&self, input: &str, mtch: &str, replace: &str) -> BuiltinInterpResult {
        let re = regex_lite::RegexBuilder::new(mtch).build().map_err(|_| {
            // TODO: Figure out how to use regex error messages nicely.
            BuiltinInterpError::RuntimeError(format!("{mtch} is not a valid regular expression"))
        })?;

        let result = re.replace(input, replace);

        Ok(Value::String(result.to_string()))
    }
}

#[derive(Debug, Clone, Default)]
struct ParsedQuery {
    elems: HashMap<String, String>,
    order: Vec<String>,
}

impl TryFrom<&str> for ParsedQuery {
    type Error = BuiltinInterpError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        // Based on https://url.spec.whatwg.org/#urlencoded-parsing
        let sequences = value.split('&');
        let mut elems: HashMap<String, String> = HashMap::new();
        let mut order: Vec<String> = vec![];
        for bytes in sequences {
            if bytes.is_empty() {
                continue;
            }

            let (name, value) = match bytes.split_once('=') {
                None => (bytes.to_string(), "".to_string()),
                Some((n, v)) => (n.to_string(), v.to_string()),
            };

            elems.insert(name.clone(), value);
            order.push(name);
        }

        Ok(ParsedQuery { elems, order })
    }
}

impl Display for ParsedQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let res: Vec<_> = self
            .order
            .iter()
            .map(|e| {
                if let Some((k, v)) = self.elems.get_key_value(e) {
                    let rest = if !v.is_empty() {
                        format!("={v}")
                    } else {
                        "".to_string()
                    };
                    k.to_string() + &rest
                } else {
                    "".to_string()
                }
            })
            .filter(|e| !e.is_empty())
            .collect();

        write!(f, "{}", res.join("&"))
    }
}

#[builtin_function_interpreter(Type::String, Type::String, Type::String, Type::String)]
impl Add_QueryBuiltin {
    fn interp(&self, existing: &str, newq: &str, newv: &str) -> BuiltinInterpResult {
        let mut pq = ParsedQuery::try_from(existing)?;

        if pq
            .elems
            .insert(newq.to_string(), newv.to_string())
            .is_none()
        {
            pq.order.push(newq.to_string())
        }

        Ok(Value::String(pq.to_string()))
    }
}

fn parse_multi_kv(i: &str) -> Vec<(String, Option<String>)> {
    parse_multi_k(i)
        .into_iter()
        .map(|newi| {
            let newi = newi.trim();
            if let Some((n, v)) = newi.split_once('=') {
                let n = n.trim();
                let v = v.trim();
                Some((
                    n.to_owned(),
                    if v.is_empty() {
                        None
                    } else {
                        Some(v.to_owned())
                    },
                ))
            } else {
                None
            }
        })
        .filter(|f| f.is_some())
        .flatten()
        .collect()
}

fn parse_multi_k(i: &str) -> Vec<String> {
    i.split(',')
        .map(|newi| {
            let newi = newi.trim();
            if !newi.is_empty() {
                Some(newi.to_owned())
            } else {
                None
            }
        })
        .filter(|f| f.is_some())
        .flatten()
        .collect()
}

#[builtin_function_interpreter(Type::String, Type::String, Type::String)]
impl Add_Query_MultiBuiltin {
    fn interp(&self, existing: &str, news: &str) -> BuiltinInterpResult {
        let mut pq = ParsedQuery::try_from(existing)?;

        for (n, v) in parse_multi_kv(news) {
            if let Some(v) = v
                && pq.elems.insert(n.to_string(), v).is_none()
            {
                pq.order.push(n.to_string())
            };
        }

        Ok(Value::String(pq.to_string()))
    }
}

#[builtin_function_interpreter(Type::String, Type::String, Type::String)]
impl Remove_QueryBuiltin {
    fn interp(&self, existing: &str, oldq: &str) -> BuiltinInterpResult {
        let mut pq = ParsedQuery::try_from(existing)?;

        pq.elems.remove(oldq);

        Ok(Value::String(pq.to_string()))
    }
}

#[builtin_function_interpreter(Type::String, Type::String, Type::String)]
impl Remove_Query_MultiBuiltin {
    fn interp(&self, existing: &str, olds: &str) -> BuiltinInterpResult {
        let mut pq = ParsedQuery::try_from(existing)?;

        for oldi in parse_multi_k(olds) {
            pq.elems.remove(&oldi);
        }

        Ok(Value::String(pq.to_string()))
    }
}

#[builtin_function_interpreter(Type::String, Type::String, Type::String)]
impl Keep_Query_MultiBuiltin {
    fn interp(&self, existing: &str, keeps: &str) -> BuiltinInterpResult {
        let mut pq = ParsedQuery::try_from(existing)?;

        // TODO: This could be so much nicer.
        let keep: Vec<_> = parse_multi_k(keeps);
        let keys: Vec<_> = pq.elems.keys().cloned().collect();

        for k in keys {
            if !keep.contains(&k) {
                pq.elems.remove(&k);
            }
        }

        Ok(Value::String(pq.to_string()))
    }
}

#[builtin_function_interpreter(Type::String, Type::String)]
impl UpperBuiltin {
    fn interp(&self, s: &str) -> BuiltinInterpResult {
        Ok(Value::String(s.to_uppercase()))
    }
}

#[builtin_function_interpreter(Type::String, Type::String)]
impl LowerBuiltin {
    fn interp(&self, s: &str) -> BuiltinInterpResult {
        Ok(Value::String(s.to_lowercase()))
    }
}

impl BuiltinFunctionInterpreter for BooleanBuiltin {
    fn interpw(&self, args: Value) -> BuiltinInterpResult {
        let args = match args {
            Value::Tuple(args) => args,
            _ => return Err(BuiltinInterpError::ArgumentsInvalid.into()),
        };

        if args.len() != 1 {
            return Err(BuiltinInterpError::ArgumentMiscount(1, args.len()).into());
        }

        let arg = &args[0];

        let result = match arg {
            Value::Nil => Value::Boolean(false),
            Value::String(s) => Value::Boolean(!s.is_empty()),
            Value::Integer(i) => Value::Boolean(*i != 0),
            Value::Real(r) => Value::Boolean(*r != 0.0),
            b @ Value::Boolean(_) => b.clone(),
            t => {
                return Err(BuiltinInterpError::RuntimeError(format!(
                    "Semantics of calling boolean on an argument with type {} are undefined",
                    Into::<Type>::into(t)
                ))
                .into());
            }
        };
        Ok(result)
    }
}

impl BuiltinFunctionInterpreter for IntegerBuiltin {
    fn interpw(&self, args: Value) -> BuiltinInterpResult {
        let args = match args {
            Value::Tuple(args) => args,
            _ => return Err(BuiltinInterpError::ArgumentsInvalid.into()),
        };

        if args.len() != 1 {
            return Err(BuiltinInterpError::ArgumentMiscount(1, args.len()).into());
        }

        // Now, interpret!

        let arg = &args[0];

        let result = match arg {
            Value::Nil => Value::Integer(0),
            Value::String(s) => s.parse().map_or(Value::Integer(0), Value::Integer),
            v @ Value::Integer(_) => v.clone(),
            Value::Real(r) => Value::Integer(*r as i64),
            Value::Boolean(b) => Value::Integer(if *b { 1 } else { 0 }),
            t => {
                return Err(BuiltinInterpError::RuntimeError(format!(
                    "Semantics of calling integer on an argument with type {} are undefined",
                    Into::<Type>::into(t)
                ))
                .into());
            }
        };
        Ok(result)
    }
}

impl BuiltinFunctionInterpreter for UnsignedBuiltin {
    fn interpw(&self, args: Value) -> BuiltinInterpResult {
        let args = match args {
            Value::Tuple(args) => args,
            _ => return Err(BuiltinInterpError::ArgumentsInvalid.into()),
        };

        if args.len() != 1 {
            return Err(BuiltinInterpError::ArgumentMiscount(1, args.len()).into());
        }

        let arg = &args[0];

        let result = match arg {
            Value::Nil => Value::Unsigned(0),
            Value::String(s) => {
                if s.starts_with("0x") {
                    u64::from_str_radix(s.trim_start_matches("0x"), 16)
                        .map_or(Value::Nil, Value::Unsigned)
                } else {
                    s.parse().map_or(Value::Nil, Value::Unsigned)
                }
            }
            Value::Integer(value) => {
                if *value >= 0 {
                    Value::Unsigned(*value as u64)
                } else {
                    Value::Unsigned(0)
                }
            }
            Value::Real(r) => {
                if *r >= 0.0 {
                    Value::Unsigned(*r as u64)
                } else {
                    Value::Unsigned(0)
                }
            }

            Value::Boolean(b) => Value::Unsigned(if *b { 1 } else { 0 }),
            t => {
                return Err(BuiltinInterpError::RuntimeError(format!(
                    "Semantics of calling integer on an argument with type {} are undefined",
                    Into::<Type>::into(t)
                ))
                .into());
            }
        };
        Ok(result)
    }
}

impl BuiltinFunctionInterpreter for RealBuiltin {
    fn interpw(&self, args: Value) -> BuiltinInterpResult {
        let args = match args {
            Value::Tuple(args) => args,
            _ => return Err(BuiltinInterpError::ArgumentsInvalid.into()),
        };

        if args.len() != 1 {
            return Err(BuiltinInterpError::ArgumentMiscount(1, args.len()).into());
        }

        let arg = &args[0];

        let result = match arg {
            Value::Nil => Value::Real(0.0),
            Value::String(s) => s.parse().map_or(Value::Nil, Value::Real),
            Value::Integer(value) => Value::Real(*value as f64),
            r @ Value::Real(_) => r.clone(),
            Value::Boolean(b) => Value::Real(if *b { 1.0 } else { 0.0 }),
            t => {
                return Err(BuiltinInterpError::RuntimeError(format!(
                    "Semantics of calling integer on an argument with type {} are undefined",
                    Into::<Type>::into(t)
                ))
                .into());
            }
        };
        Ok(result)
    }
}

impl BuiltinFunctionInterpreter for StringBuiltin {
    fn interpw(&self, args: Value) -> BuiltinInterpResult {
        let args = match args {
            Value::Tuple(args) => args,
            _ => return Err(BuiltinInterpError::ArgumentsInvalid.into()),
        };

        if args.len() != 1 {
            return Err(BuiltinInterpError::ArgumentMiscount(1, args.len()).into());
        }

        Ok(Value::String(args[0].to_string()))
    }
}

impl BuiltinFunctionInterpreter for IpBuiltin {
    fn interpw(&self, args: Value) -> BuiltinInterpResult {
        let args = match args {
            Value::Tuple(args) => args,
            _ => return Err(BuiltinInterpError::ArgumentsInvalid.into()),
        };

        if args.len() != 1 {
            return Err(BuiltinInterpError::ArgumentMiscount(1, args.len()).into());
        }

        let arg = &args[0];

        let result = match arg {
            Value::String(value) => {
                let (ip, nm) = parse_ip_and_netmask(value)
                    .map_err(|e| BuiltinInterpError::RuntimeError(format!("{e}")))?;
                Value::IPAddress((ip, nm))
            }
            // TODO: If/when argument parameters are optimized, this branch will not be necessary.
            Value::IPAddress(value) => Value::IPAddress(*value),
            // All others are errors
            t => {
                return Err(BuiltinInterpError::RuntimeError(format!(
                    "Semantics of calling ip on an argument with type {} are undefined",
                    Into::<Type>::into(t)
                ))
                .into());
            }
        };

        Ok(result)
    }
}

impl BuiltinFunctionInterpreter for RegexBuiltin {
    fn interpw(&self, args: Value) -> BuiltinInterpResult {
        let args = match args {
            Value::Tuple(args) => args,
            _ => return Err(BuiltinInterpError::ArgumentsInvalid.into()),
        };

        if args.len() != 1 {
            return Err(BuiltinInterpError::ArgumentMiscount(1, args.len()).into());
        }

        let arg = &args[0];

        let result = match arg {
            Value::String(value) => {
                let re = parse_regex(value)
                    .map_err(|e| BuiltinInterpError::RuntimeError(format!("{e}")))?;
                Value::Regex(re)
            }
            // TODO: If/when argument parameters are optimized, this branch will not be necessary.
            Value::Regex(value) => Value::Regex(value.clone()),
            // All others are errors (or should have been optimized away!)
            t => {
                return Err(BuiltinInterpError::RuntimeError(format!(
                    "Semantics of calling regex on an argument with type {} are undefined",
                    Into::<Type>::into(t)
                ))
                .into());
            }
        };

        Ok(result)
    }
}

macro_rules! add_builtin_function_interpreter_to_scope {
    ($scope:ident, $builtin:ident) => {
        $scope.insert(
            &$builtin.name(),
            Value::Function(Arc::new($builtin.clone())),
        )
    };
}

/// Create a [`Scope<TypedValue>`] containing all the MEL builtin interpreters.
pub fn builtin_builtin_function_interpreters() -> Scope<Value> {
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

    // Conversion functions.
    let boolean = BooleanBuiltin {};
    let integer = IntegerBuiltin {};
    let unsigned = UnsignedBuiltin {};
    let string = StringBuiltin {};
    let real = RealBuiltin {};
    let ip = IpBuiltin {};
    let regex = RegexBuiltin {};

    let mut scopes = Scope::<Value>::default();

    scopes = add_builtin_function_interpreter_to_scope!(scopes, path_element);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, path_elements);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, mtch);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, match_replace);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, add_query);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, add_query_multi);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, remove_query);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, remove_query_multi);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, keep_query_multi);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, lower);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, upper);

    scopes = add_builtin_function_interpreter_to_scope!(scopes, boolean);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, integer);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, unsigned);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, string);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, real);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, ip);
    scopes = add_builtin_function_interpreter_to_scope!(scopes, regex);

    scopes
}
