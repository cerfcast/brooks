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

use std::fmt::Display;

use crate::{
    common::TextLocation,
    mel::{
        analysis::BuiltinFunctionCallArgsStaticAnalyzerError,
        compiler::error::CompilerLocatableError, optimize::BuiltinFunctionOptimizerError,
        types::Type,
    },
};

#[derive(Debug, Clone)]
pub enum AnalysisError {
    CompilerError(CompilerLocatableError),
    Mismatch(Type, Type),
    NoMatch(String, String),
    Static(BuiltinFunctionCallArgsStaticAnalyzerError),
    InvalidType(Vec<Type>, Type),
    Miscount(usize, usize),
    InvalidRegex(String),
    UnknownField(String, String),
    UnknownIdentifier(String),
    OptimizationNotSupported(String),
    OptimizationFailed(BuiltinFunctionOptimizerError),
    Incalculable,
}

impl Display for AnalysisError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Static(e) => write!(f, "Builtin function call static analysis failed: {e}"),
            Self::OptimizationFailed(o) => {
                write!(f, "Builtin function call optimization failed: {o}")
            }
            Self::CompilerError(e) => write!(f, "Compiler error: {:?}", e),
            Self::NoMatch(expected, got) => {
                write!(
                    f,
                    "Polymorphic type mismatch: expected {expected}, got: {got}"
                )
            }
            Self::Mismatch(expected, found) => {
                write!(f, "Expected {:?}, found {:?}", expected, found)
            }
            Self::Miscount(expected, found) => {
                write!(f, "Expected {expected} arguments, found {found}")
            }
            Self::UnknownIdentifier(i) => write!(f, "Unknown identifier {:?}", i),
            Self::UnknownField(strct, member) => write!(f, "No field named {member} in {strct}"),
            Self::Incalculable => write!(f, "Incalculable expression analysis"),
            Self::OptimizationNotSupported(o) => write!(f, "Optimization not supported: {o}"),
            Self::InvalidRegex(i) => write!(f, "Regular expression literal not valid: {i}"),
            Self::InvalidType(valids, actual) => write!(
                f,
                "{actual} is not one of the expected types ({})",
                valids
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnalysisLocatableError {
    pub error: Box<AnalysisError>,
    pub location: TextLocation,
}

impl Display for AnalysisLocatableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.error, self.location)
    }
}
