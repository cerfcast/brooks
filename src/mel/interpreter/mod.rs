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

//! MEL interpreter

pub mod builtins;
pub mod error;
pub mod interpret;
pub mod values;

#[cfg(test)]
pub mod tests;

use crate::{
    environment::scope::Scopes,
    logging::LogMsgs,
    mel::{
        analysis::Analyzed,
        ast::{AstVisitorDriver, Expr},
        interpreter::{
            error::InterpLocatableError,
            interpret::{MelInterp, MelInterpContext},
            values::Value,
        },
    },
};

/// Interpret analyzed MEL expression
pub fn interpret(
    expr: &Expr<Analyzed>,
    scopes: &Scopes<Value>,
    logs: &mut LogMsgs,
) -> Result<Value, Box<InterpLocatableError>> {
    let driver = AstVisitorDriver {};
    let mut visitor = MelInterp {
        context: MelInterpContext {
            scopes: scopes.clone(),
            log: LogMsgs::default(),
        },
    };

    let result = driver.visit(expr, &mut visitor)?;

    *logs = visitor.context.log;

    Ok(result)
}
