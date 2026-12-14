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

//! Logging Fields

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LoggingFieldValue {
    String(String),
    Bool(bool),
    Float(f64),
    Unsigned(usize),
    Decimal(f64),
    Address(IpAddr),
    Date(chrono::NaiveDate),
    Time(chrono::NaiveTime),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum LoggingFieldType {
    String,
    Bool,
    Float,
    Unsigned,
    Decimal,
    Address,
    Date,
    Time,
}

impl From<LoggingFieldValue> for LoggingFieldType {
    fn from(value: LoggingFieldValue) -> Self {
        From::<&LoggingFieldValue>::from(&value)
    }
}

impl From<&LoggingFieldValue> for LoggingFieldType {
    fn from(value: &LoggingFieldValue) -> Self {
        match value {
            LoggingFieldValue::String(_) => LoggingFieldType::String,
            LoggingFieldValue::Bool(_) => LoggingFieldType::Bool,
            LoggingFieldValue::Float(_) => LoggingFieldType::Float,
            LoggingFieldValue::Unsigned(_) => LoggingFieldType::Unsigned,
            LoggingFieldValue::Decimal(_) => LoggingFieldType::Decimal,
            LoggingFieldValue::Address(_) => LoggingFieldType::Address,
            LoggingFieldValue::Date(_) => LoggingFieldType::Date,
            LoggingFieldValue::Time(_) => LoggingFieldType::Time,
        }
    }
}
