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

//! The ABI of a MEL ISA program.

use std::fmt::{Debug, Display};

#[derive(Debug, Clone)]
pub enum LayoutError {
    ValueNotInContext(String),
    NotSealed,
}

impl Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LayoutError::ValueNotInContext(s) => write!(f, "Value named {s} is not in context"),
            LayoutError::NotSealed => write!(
                f,
                "Performing an operation that requires layout but layout has not been done"
            ),
        }
    }
}

impl std::error::Error for LayoutError {}

pub trait LayoutReference: Debug + Display + Clone {
    type Native;
    fn to_native(&self) -> Self::Native;
}

pub trait Layout: Debug + Default + Clone {
    type MemoryReference: LayoutReference;
}

pub trait Abi: Debug + Default + Clone {
    type Layout: Layout;
}
