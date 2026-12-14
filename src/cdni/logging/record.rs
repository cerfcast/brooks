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

use chrono::Utc;
use http::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, net::IpAddr, str::FromStr};

use crate::cdni::logging::{
    self,
    Error::{self, InvalidRawValue},
    field::{LoggingFieldType, LoggingFieldValue},
};

#[derive(Debug, Clone)]
pub struct LogRecordType {
    pub required_fields: HashMap<String, LoggingFieldType>,
    pub optional_fields: HashMap<String, LoggingFieldType>,
}

impl LogRecordType {
    pub fn cdni_http_request_v1() -> Self {
        let mut required_fields: HashMap<String, LoggingFieldType> = HashMap::new();
        let mut optional_fields: HashMap<String, LoggingFieldType> = HashMap::new();

        required_fields.insert("date".to_string(), LoggingFieldType::Date);
        required_fields.insert("time".to_string(), LoggingFieldType::Time);
        required_fields.insert("time-taken".to_string(), LoggingFieldType::Decimal);
        required_fields.insert("c-groupid".to_string(), LoggingFieldType::String);
        required_fields.insert("cs-method".to_string(), LoggingFieldType::String);
        required_fields.insert("u-uri".to_string(), LoggingFieldType::String);
        required_fields.insert("protocol".to_string(), LoggingFieldType::String);
        required_fields.insert("sc-status".to_string(), LoggingFieldType::Unsigned);
        required_fields.insert("sc-total-bytes".to_string(), LoggingFieldType::Unsigned);
        required_fields.insert("sc-entity-bytes".to_string(), LoggingFieldType::Unsigned);

        optional_fields.insert("cs-uri".to_string(), LoggingFieldType::String);
        optional_fields.insert("s-cached".to_string(), LoggingFieldType::Bool);
        optional_fields.insert("s-ip".to_string(), LoggingFieldType::Address);
        optional_fields.insert("s-hostname".to_string(), LoggingFieldType::String);
        optional_fields.insert("s-port".to_string(), LoggingFieldType::Unsigned);
        optional_fields.insert("s-ccid".to_string(), LoggingFieldType::String);
        optional_fields.insert("s-sid".to_string(), LoggingFieldType::String);

        LogRecordType {
            required_fields,
            optional_fields,
        }
    }
}

pub struct LogRecordTypes {
    types: HashMap<String, LogRecordType>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct LogRecord {
    #[serde(flatten)]
    pub fields: HashMap<String, LoggingFieldValue>,
}

impl LogRecord {
    pub fn new() -> Self {
        LogRecord {
            fields: Default::default(),
        }
    }

    pub fn parse(source: &str, ty: &LogRecordType) -> Result<Self, logging::Error> {
        #[derive(Deserialize)]
        struct LogRecordOutline {
            #[serde(flatten)]
            pub fields: HashMap<String, Value>,
        }
        let outline = serde_json::from_str::<LogRecordOutline>(source)
            .expect("Could not parse JSON test file");

        let mut fields = HashMap::<String, LoggingFieldValue>::new();

        for (name, ty) in ty.required_fields.iter().chain(ty.optional_fields.iter()) {
            if let Some(json_value) = outline.fields.get(name) {
                let value = match ty {
                    LoggingFieldType::String => {
                        let rv: String = serde_json::from_value(json_value.clone())
                            .map_err(|e| InvalidRawValue(name.to_string(), e.to_string()))?;
                        LoggingFieldValue::String(rv)
                    }
                    LoggingFieldType::Bool => {
                        let rv: bool = serde_json::from_value(json_value.clone())
                            .map_err(|e| InvalidRawValue(name.to_string(), e.to_string()))?;
                        LoggingFieldValue::Bool(rv)
                    }
                    LoggingFieldType::Float => {
                        let rv: f64 = serde_json::from_value(json_value.clone())
                            .map_err(|e| InvalidRawValue(name.to_string(), e.to_string()))?;
                        LoggingFieldValue::Float(rv)
                    }
                    LoggingFieldType::Unsigned => {
                        let rv: usize = serde_json::from_value(json_value.clone())
                            .map_err(|e| InvalidRawValue(name.to_string(), e.to_string()))?;
                        LoggingFieldValue::Unsigned(rv)
                    }
                    LoggingFieldType::Address => {
                        let rv: IpAddr = serde_json::from_value(json_value.clone())
                            .map_err(|e| InvalidRawValue(name.to_string(), e.to_string()))?;
                        LoggingFieldValue::Address(rv)
                    }
                    LoggingFieldType::Date => {
                        let rv: chrono::prelude::NaiveDate =
                            serde_json::from_value(json_value.clone())
                                .map_err(|e| InvalidRawValue(name.to_string(), e.to_string()))?;
                        LoggingFieldValue::Date(rv)
                    }
                    LoggingFieldType::Time => {
                        let rv: chrono::prelude::NaiveTime =
                            serde_json::from_value(json_value.clone())
                                .map_err(|e| InvalidRawValue(name.to_string(), e.to_string()))?;
                        LoggingFieldValue::Time(rv)
                    }
                    LoggingFieldType::Decimal => {
                        let rv: f64 = serde_json::from_value(json_value.clone())
                            .map_err(|e| InvalidRawValue(name.to_string(), e.to_string()))?;
                        LoggingFieldValue::Decimal(rv)
                    }
                };
                fields.insert(name.to_string(), value);
            }
        }

        Ok(Self { fields })
    }

    pub fn add_field(mut self, name: &str, value: LoggingFieldValue) -> Self {
        self.fields.insert(name.to_string(), value);
        LogRecord {
            fields: self.fields,
        }
    }

    /// Whether the LogRecord meets the requirements of a given type.
    pub fn of_type(&self, ty: &LogRecordType) -> bool {
        ty.required_fields.iter().all(|(name, ty)| {
            if let Some(value) = self.fields.get(name) {
                &Into::<LoggingFieldType>::into(value) == ty
            } else {
                false
            }
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct LogRecordMetadata {
    pub complete: chrono::DateTime<Utc>,
    pub log: LogRecord,
}

struct ParsableHttpProtocol(http::Version);

impl FromStr for ParsableHttpProtocol {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let pieces = s.split("/").collect::<Vec<_>>();

        if pieces.len() != 2 {
            return Err(Error::InvalidRawValue(
                "protocol".to_string(),
                "Missing / delimiter".to_string(),
            ));
        }

        let http = pieces[0].trim();

        if http != "HTTP" {
            return Err(Error::InvalidRawValue(
                "protocol".to_string(),
                "Missing HTTP before the / delimiter".to_string(),
            ));
        }

        let number = pieces[1].trim();

        let number = match number.parse::<f64>() {
            Ok(number) => number,
            Err(e) => {
                return Err(Error::InvalidRawValue(
                    "protocol".to_string(),
                    format!("Could not parse {number} into a version number: {e}"),
                ));
            }
        };

        match number {
            0.9 => Ok(ParsableHttpProtocol(Version::HTTP_09)),
            1.0 => Ok(ParsableHttpProtocol(Version::HTTP_10)),
            1.1 => Ok(ParsableHttpProtocol(Version::HTTP_11)),
            2.0 => Ok(ParsableHttpProtocol(Version::HTTP_2)),
            v => Err(Error::InvalidRawValue(
                "protocol".to_string(),
                format!("{v} is not a valid HTTP version number"),
            )),
        }
    }
}
