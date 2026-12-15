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

use tree_sitter;

use crate::common::TextLocation;
use crate::mel::ast::Expr;
use crate::mel::compiler::compile::MELCompiler;
use crate::mel::compiler::compile::MELCompilerContext;
use crate::mel::compiler::compile::SyntaxVisitorDriver;
use crate::mel::compiler::error::CompileResult;
use crate::mel::compiler::error::CompilerError;
use crate::mel::compiler::error::CompilerLocatableError;

pub mod compile;
pub mod error;

#[cfg(test)]
mod test;

pub fn compile(source: &str) -> CompileResult<Expr<()>> {
    let mut parser = tree_sitter::Parser::new();
    let language = tree_sitter_mel::LANGUAGE;
    parser
        .set_language(&language.into())
        .map_err(|e| CompilerLocatableError {
            error: CompilerError::SyntaxError(format!("Could not parse: {e}")),
            location: TextLocation {
                start: 0,
                extent: source.len(),
            },
        })?;
    let result = parser.parse(source, None).ok_or(CompilerLocatableError {
        error: CompilerError::SyntaxError("Could not parse.".to_string()),
        location: TextLocation {
            start: 0,
            extent: source.len(),
        },
    })?;

    let vd = SyntaxVisitorDriver {};
    let sd = MELCompiler::new(source);
    let cc = MELCompilerContext::default();

    if result.root_node().has_error() {
        if let Some(error_node) = sd.find_error_node(result.root_node()) {
            return Err(sd.extract_error(&error_node));
        } else {
            return Err(CompilerLocatableError {
                error: CompilerError::SyntaxError("Could not parse.".to_string()),
                location: TextLocation {
                    start: 0,
                    extent: source.len(),
                },
            });
        }
    }

    let result = vd.visit(result.root_node(), &sd, cc)?;

    match result {
        MELCompilerContext::Expr(expr) => Ok(expr),
        _ => Err(CompilerLocatableError {
            error: CompilerError::EmptyContext,
            location: TextLocation {
                start: 0,
                extent: source.len(),
            },
        }),
    }
}
