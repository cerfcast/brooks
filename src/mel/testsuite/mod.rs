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

use std::{collections::HashMap, fs::OpenOptions, io::BufReader, path::Path};

//pub mod test;

use serde::{Deserialize, Serialize};

use crate::{
    environment::scope::Scope,
    mel::{
        interpreter::values::{StructValue, Value},
        types::{Struct, Type},
    },
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum TestFailure {
    Syntax,
    Semantics,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum TestResult {
    Failure(TestFailure),
    Success(Value),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Test {
    pub source: String,
    pub description: String,
    pub context: Scope<Value>,
    pub outcome: TestResult,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TestSuite {
    pub types: Scope<Type>,
    pub tests: Vec<Test>,
}

fn check_struct_value(
    fields: &HashMap<String, Value>,
    tpe: &Struct,
    tpes: &Scope<Type>,
) -> Result<(), std::io::Error> {
    let mut result_value = StructValue::new(tpe.clone());
    for (name, value) in fields {
        result_value
            .insert_field(name, value.clone())
            .map_err(|e| {
                std::io::Error::other(format!(
                    "Error setting field ({name}) from the value of type {tpe}: {e}."
                ))
            })?;
    }

    if let Some(found_type) = tpes.lookup(&tpe.name) {
        if found_type != Type::Struct(tpe.clone()) {
            return Err(std::io::Error::other(format!(
                "The type {found_type} of a value does not match the test suite's declared type {tpe}."
            )));
        }
    } else {
        return Err(std::io::Error::other(format!(
            "The type {} of a value is not declared in the test suite's types.",
            tpe.name
        )));
    }
    Ok(())
}

pub fn verify(path: &Path) -> Result<TestSuite, std::io::Error> {
    let test_file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|e| std::io::Error::other(format!("Error opening test file {:?}: {}", path, e)))?;

    let test_file_reader = BufReader::new(test_file);
    let suite: TestSuite = serde_json::from_reader(test_file_reader)?;

    let (tests, types) = (&suite.tests, &suite.types);

    for test in tests {
        if let TestResult::Success(Value::Struct(StructValue { fields, tpe })) = &test.outcome {
            check_struct_value(fields, tpe, types)?
        }

        for context_value in test.context.items.values() {
            if let Value::Struct(StructValue { fields, tpe }) = context_value {
                check_struct_value(fields, tpe, types)?
            }
        }
    }
    Ok(suite)
}
