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

use std::{
    collections::HashMap,
    fmt::{Debug, Display},
    marker::PhantomData,
};

use crate::{
    environment::scope::Scope,
    mel::{
        interpreter::values::Value,
        isa::program::{Abi, Layout, LayoutReference},
    },
};

#[derive(Debug, Clone, Default)]
pub struct AbiV1 {}

impl Abi for AbiV1 {}

#[derive(Debug, Clone, Default)]
pub struct LayoutV1<'a> {
    pub memory: Vec<u8>,
    pub hoffset: usize,
    pub refs: HashMap<String, usize>,
    pub _phantom: PhantomData<&'a ()>,
}

impl<'a> Display for LayoutV1<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for b in &self.memory[0..self.hoffset] {
            write!(f, "{b:x}")?
        }
        write!(f, "")
    }
}

impl<'a> LayoutV1<'a> {
    pub fn get_ref(&'a self, identifier: &str) -> LayoutReferenceV1<'a> {
        LayoutReferenceV1 {
            layout: self,
            identifier: identifier.to_string(),
        }
    }
    pub fn layout_value(offset: usize, value: &Value, mut memory: Vec<u8>) -> (usize, Vec<u8>) {
        match value {
            Value::Integer(i) => {
                let mut memory = if offset + 8 >= memory.len() {
                    memory.resize(memory.len() + offset + 8, 0u8);
                    memory
                } else {
                    memory
                };

                memory[offset..offset + 8].copy_from_slice(&i.to_be_bytes());
                (offset + 8, memory)
            }
            Value::Unsigned(u) => {
                let mut memory = if offset + 8 >= memory.len() {
                    memory.resize(memory.len() + offset + 8, 0u8);
                    memory
                } else {
                    memory
                };

                memory[offset..offset + 8].copy_from_slice(&u.to_be_bytes());
                (offset + 8, memory)
            }
            Value::Real(r) => {
                let mut memory = if offset + 8 >= memory.len() {
                    memory.resize(memory.len() + offset + 8, 0u8);
                    memory
                } else {
                    memory
                };

                memory[offset..offset + 8].copy_from_slice(&r.to_be_bytes());
                (offset + 8, memory)
            }
            Value::String(_) => todo!(),
            Value::Boolean(_) => todo!(),
            _ => todo!(),
        }
    }
}

impl<'a> From<Scope<Value>> for LayoutV1<'a> {
    fn from(value: Scope<Value>) -> Self {
        let mut memory: Vec<u8> = vec![0u8; 5000];
        let mut coffset = 0usize;
        let mut refs: HashMap<String, usize> = HashMap::new();

        for (name, value) in value.items {
            refs.insert(name, coffset);
            (coffset, memory) = LayoutV1::layout_value(coffset, &value, memory);
        }

        Self {
            memory,
            refs,
            hoffset: coffset,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct LayoutReferenceV1<'a> {
    pub layout: &'a LayoutV1<'a>,
    pub identifier: String,
}

impl<'a> Display for LayoutReferenceV1<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "to {}", self.identifier)
    }
}

impl<'a> LayoutReference for LayoutReferenceV1<'a> {
    type Native = usize;

    fn to_native(&self) -> Self::Native {
        todo!()
    }
}

impl<'a> Layout for LayoutV1<'a> {
    type MemoryReference = LayoutReferenceV1<'a>;
}
