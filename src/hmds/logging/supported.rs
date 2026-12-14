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

//! The CDNI Logging Interface

use core::net;
use std::{fmt::Debug, time::Duration};

use chrono::Utc;

use crate::{
    cdni::logging::record::LogRecord,
    hmds::logging::{
        error::Error,
        format::{Format, LoggingSerializable},
        session::{AddSessionRecord, Session, Span},
    },
};

/// Metadata object consistent with the format(s) in the Logging Interface specification.
#[derive(Debug, Clone, Default)]
pub struct LoggingMetadata {
    pub uuid: Option<uuid::Uuid>,
    pub author: Option<String>,
    pub generator: Option<String>,
    pub origin: Option<(Option<String>, Option<net::IpAddr>)>,
    pub start: Option<chrono::DateTime<Utc>>,
    pub stop: Option<chrono::DateTime<Utc>>,
}

pub type LoggingSession = Session<LoggingMetadata, LogRecord>;

impl AddSessionRecord<Error> for LoggingSession {
    fn add_record(&mut self, record: LogRecord) -> Result<(), Error> {
        self.current_span.records.push(record);
        Ok(())
    }
}

impl LoggingSerializable<Error, Span<LogRecord>> for LoggingSession {
    fn serialize(&self, span: &Span<LogRecord>, format: Format) -> Result<String, Error> {
        let mut result = "".to_string();
        result += &self.serialize_metadata(format.clone())?;
        result += &LoggingSession::serialize_span(span, format.clone())?;
        Ok(result)
    }

    fn supports_format(&self, format: Format) -> bool {
        // Only support CdniLf1 format now.
        if let Format::CdniLf1(_) = format {
            true
        } else {
            false
        }
    }
}

impl LoggingSession {
    fn serialize_metadata(&self, format: Format) -> Result<String, Error> {
        let Format::CdniLf1(cdnilfi) = format;

        let mut result = "".to_string();
        if let Some(origin) = &self.metadata.origin {
            let origin = match origin {
                (Some(hostname), None) => hostname.to_string(),
                (None, Some(addr)) => addr.to_string(),
                _ => unreachable!(),
            };
            result += &format!("#claimed-origin:\t{origin}\n");
        }

        if let Some(uuid) = &self.metadata.uuid {
            result += &format!("#uuid:\t{uuid}\n");
        }

        result += "#version:\tcdni/1.0\n";
        result += "#record-type:\tcdni_http_request_v1\n";
        result += "fields: ";
        result += &((cdnilfi
            .required_fields
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .join(","))
            + "\n");

        Ok(result)
    }

    fn serialize_span(span: &Span<LogRecord>, format: Format) -> Result<String, Error> {
        let mut result = "".to_string();
        let Format::CdniLf1(cdnilfi) = format;
        for record in &span.records {
            for name in cdnilfi.required_fields.keys() {
                if let Some(value) = record.fields.get(name) {
                    result += &format!("{value:?}");
                } else {
                    panic!("Missing {name}")
                }
            }
            result += "\n";
        }

        Ok(result)
    }
}
