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

//! MEL values used by the interpreter

use std::{
    collections::HashMap,
    fmt::{Debug, Display},
    io,
    net::IpAddr,
    sync::Arc,
};

use regex_lite::Regex;
use serde::{Deserialize, Serialize};

use crate::{
    environment::scope::Scope,
    mel::{
        interpreter::{error::InterpError, interpret::BuiltinInterpretableFunction},
        optimize::CompiledConstant,
        types::{mel_empty_var_type, mel_header_type_from_req, mel_req_type, mel_uri_type},
    },
};

use crate::mel::types::{Struct, Type};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructValue {
    pub fields: HashMap<String, Value>,
    pub tpe: Struct,
}

impl StructValue {
    pub fn new(tpe: Struct) -> StructValue {
        StructValue {
            fields: HashMap::new(),
            tpe,
        }
    }

    pub fn insert_field(&mut self, name: &str, value: Value) -> Result<(), Box<InterpError>> {
        let ft = self
            .tpe
            .get_field(name)
            .ok_or(InterpError::UnknownField(name.to_string()))?;

        if ft != (&value).into() {
            return Err(
                InterpError::MistypedField(name.to_string(), ft.clone(), (&value).into()).into(),
            );
        }

        self.fields.insert(name.to_string(), value);
        Ok(())
    }
}

impl Display for StructValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut field_values = self
            .fields
            .iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>();
        field_values.sort();
        let field_values = field_values.join(", ");
        write!(
            f,
            "Type: {}, Field Values: {}",
            self.tpe.name,
            if !field_values.is_empty() {
                field_values
            } else {
                "None".to_string()
            }
        )
    }
}

#[derive(Default, Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Value {
    Integer(i64),
    Unsigned(u64),
    Real(f64),
    String(String),
    Boolean(bool),
    #[serde(skip)]
    Regex(Regex),
    IPAddress((IpAddr, Option<u16>)),
    #[serde(skip)]
    Function(Arc<dyn BuiltinInterpretableFunction>),
    Struct(StructValue),
    #[serde(skip)]
    Tuple(Vec<Value>),
    Nil,
    #[default]
    Uninitialized,
}

impl From<&Value> for Type {
    fn from(value: &Value) -> Self {
        match value {
            Value::Integer(_) => Type::Integer,
            Value::Unsigned(_) => Type::Unsigned,
            Value::Real(_) => Type::Real,
            Value::String(_) => Type::String,
            Value::Boolean(_) => Type::Boolean,
            Value::Regex(_) => Type::Regex,
            Value::IPAddress(_) => Type::IPAddress,
            Value::Function(builtin_function) => Type::Function(
                builtin_function.name(),
                builtin_function.return_type_calculator(),
                builtin_function.args_type_checker(),
                builtin_function.params_static_analyzer(),
            ),
            Value::Struct(struct_value) => Type::Struct(struct_value.tpe.clone()),
            Value::Tuple(_) => todo!(),
            Value::Nil => Type::Nil,
            Value::Uninitialized => Type::Nil,
        }
    }
}

impl Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self {
            Value::Nil => write!(f, "nil"),
            Value::Integer(i) => write!(f, "{i}"),
            Value::Unsigned(u) => write!(f, "{u}"),
            Value::Real(i) => write!(f, "{i}"),
            Value::String(s) => write!(f, "{s}"),
            Value::Boolean(b) => write!(f, "{b}"),
            Value::Regex(regex) => write!(f, "{regex}"),
            Value::IPAddress((ip_addr, maybe_nm)) => write!(
                f,
                "{ip_addr}{}",
                if let Some(nm) = maybe_nm {
                    format!("/{nm}")
                } else {
                    "".to_string()
                }
            ),
            Value::Function(bft) => write!(f, "Function: {}", bft.name()),
            Value::Struct(struct_value) => write!(f, "{}", struct_value),
            Value::Tuple(typed_values) => write!(
                f,
                "Argument List: {}",
                typed_values
                    .iter()
                    .map(|tv| { tv.to_string() })
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Value::Uninitialized => write!(f, "Uninitialized"),
        }
    }
}

impl From<&CompiledConstant> for Value {
    fn from(value: &CompiledConstant) -> Self {
        match value {
            CompiledConstant::Integer(i) => Value::Integer(*i),
            CompiledConstant::Real(r) => Value::Real(*r),
            CompiledConstant::String(s) => Value::String(s.clone()),
            CompiledConstant::Boolean(b) => Value::Boolean(*b),
            CompiledConstant::Regex(re) => Value::Regex(re.clone()),
            CompiledConstant::IPAddress(ip_and_nm) => Value::IPAddress(*ip_and_nm),
        }
    }
}

impl TryFrom<&http::Request<Vec<u8>>> for Scope<Value> {
    type Error = io::Error;
    fn try_from(value: &http::Request<Vec<u8>>) -> Result<Self, Self::Error> {
        let ht = mel_header_type_from_req(value);
        let urit = mel_uri_type();
        let reqt = mel_req_type(ht.clone(), urit.clone());

        // Set up the built-in variables for interpreting.
        let mut value_scope = Scope::<Value>::default();

        let mut reqv = StructValue::new(reqt.clone());

        let mut hv = StructValue::new(ht.clone());

        value.headers().iter().for_each(|header| {
            if let Ok(x) = header.1.to_str() {
                hv.insert_field(
                    &header.0.to_string().replace("-", "_").to_lowercase(),
                    Value::String(x.to_string()),
                )
                .expect("header field value is mistyped");
            }
        });

        let mut uriv = StructValue::new(urit.clone());

        uriv.insert_field("path", Value::String(value.uri().path().to_string()))
            .expect("path field value is mistyped.");

        uriv.insert_field(
            "query",
            Value::String(value.uri().query().unwrap_or_default().to_string()),
        )
        .expect("query field value is mistyped.");

        reqv.insert_field("h", Value::Struct(hv))
            .expect("h field value is mistyped.");

        reqv.insert_field("uri", Value::Struct(uriv))
            .expect("uri field value is mistyped.");

        reqv.insert_field("method", Value::String(value.method().to_string()))
            .expect("method field value is mistyped.");

        reqv.insert_field(
            "scheme",
            Value::String(value.uri().scheme().expect("Missing scheme").to_string()),
        )
        .expect("Header field value is mistyped.");

        value_scope = value_scope.insert("req", Value::Struct(reqv));

        Ok(value_scope)
    }
}

pub fn mel_empty_var_value() -> Value {
    let vart = mel_empty_var_type();

    Value::Struct(StructValue {
        fields: Default::default(),
        tpe: vart.clone(),
    })
}

pub fn mel_var_value_from_type(tpe: Struct) -> Value {
    Value::Struct(StructValue {
        fields: Default::default(),
        tpe: tpe.clone(),
    })
}
