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

//! Version 1 of the MEL ISA program ABI.
//!

use std::fmt::Debug;

use crate::mel::isa::program::{Abi, Layout};

#[derive(Debug, Clone, Default)]
pub struct AbiV1 {}

impl Abi for AbiV1 {}

#[derive(Debug, Clone, Default)]
pub struct LayoutV1 {}

impl Layout for LayoutV1 {
    type MemoryReference = usize;
}
