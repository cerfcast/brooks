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

//! Assemble the bytecode for an analyzed/optimized MEL expression.

use std::fmt::{Debug, Display};
use std::sync::{Arc, RwLock};

use crate::logging::LogMsgs;
use crate::mel::isa::abi::Abi;
use crate::mel::isa::program::Program;

#[derive(Debug)]
pub enum AssembleError {
    InvalidIdentifier(String),
}

impl Display for AssembleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssembleError::InvalidIdentifier(i) => write!(f, "Identifier {i} is not in scope"),
        }
    }
}

impl std::error::Error for AssembleError {}

pub struct Assembler<A: Abi> {
    pub layout: Arc<RwLock<A::Layout>>,
    pub program: Program<A>,
    pub log: LogMsgs,
}
