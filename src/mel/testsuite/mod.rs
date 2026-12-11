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

use serde::{Deserialize, Serialize};

use crate::{
    environment::scope::Scope,
    mel::{interpreter::values::Value, types::Type},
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
