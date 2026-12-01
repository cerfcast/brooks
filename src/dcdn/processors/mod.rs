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

//! Processors for Metadata Information.

use crate::{
    dcdn::{common::Surrogate, imdi},
    environment::scope::Scopes,
    mel::interpreter::values::TypedValue,
};

pub mod cors;
pub mod mel;
pub mod ps;
pub mod source;

#[derive(Debug)]
pub struct SimpleProcessorsInterpreterContext<'a> {
    pub scopes: Scopes<TypedValue>,
    pub mode: imdi::InterpretMode,
    pub runtime: &'a tokio::runtime::Handle,
    pub req: Box<http::Request<Vec<u8>>>,
    pub surrogate: Option<Surrogate>,
    pub res: Option<Box<http::Response<Vec<u8>>>>,
}

impl<'a> SimpleProcessorsInterpreterContext<'a> {
    /// Create an interpreter context based on an existing one, but with a new [`http::Response`].
    pub fn with_res(self, res: Box<http::Response<Vec<u8>>>) -> Self {
        Self {
            scopes: self.scopes,
            mode: self.mode,
            runtime: self.runtime,
            req: self.req,
            surrogate: self.surrogate,
            res: Some(res),
        }
    }

    /// Create an interpreter context based on an existing one, but with a new [`Surrogate`].
    pub fn with_surrogate(self, surrogate: Surrogate) -> Self {
        Self {
            scopes: self.scopes,
            mode: self.mode,
            runtime: self.runtime,
            req: self.req,
            surrogate: Some(surrogate),
            res: self.res,
        }
    }

    pub fn with_new_value_in_scope(self, name: &str, new_value: TypedValue) -> Self {
        Self {
            scopes: self.scopes.insert(name, new_value),
            mode: self.mode,
            runtime: self.runtime,
            req: self.req,
            surrogate: self.surrogate,
            res: self.res,
        }
    }
}
