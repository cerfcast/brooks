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

//! MEL analysis, compilation and interpreter

#[allow(dead_code)]
pub mod analysis;
#[allow(dead_code)]
pub mod ast;
#[allow(dead_code)]
pub mod builtins;
#[allow(dead_code)]
pub mod compiler;
#[allow(dead_code)]
pub mod error;
#[allow(dead_code)]
pub mod grammar;
#[allow(dead_code)]
pub mod interpreter;
#[allow(dead_code)]
pub mod isa;
#[allow(dead_code)]
pub mod optimize;
#[allow(dead_code)]
pub mod serializer;
#[allow(dead_code)]
pub mod types;

pub static MEL_USER_SET_VARIABLE_STRUCT_NAME: &str = "var";

#[cfg(test)]
mod tests;

pub mod testsuite;
