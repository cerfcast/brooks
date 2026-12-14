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

#[cfg(test)]
mod test_logging_record {
    use std::{assert_matches, path::Path};

    use crate::{
        cdni::logging::{
            self,
            record::{LogRecord, LogRecordType},
        },
        tests::read_test_file,
    };

    #[test]
    fn test_serialize_logging_record() {
        let r = LogRecord::default();

        let _serialized_record =
            serde_json::to_string_pretty(&r).expect("Could not serialize valid logging record");
    }

    #[test]
    fn test_parse_all_required_present_http_v1() {
        let json = read_test_file(Path::new(
            "./src/cdni/tests/logging/http-v1-all-required-present.json",
        ));
        let _r = LogRecord::parse(&json, &LogRecordType::cdni_http_request_v1())
            .expect("Could not parse valid serialized log record.");

        assert!(_r.of_type(&LogRecordType::cdni_http_request_v1()));
    }

    #[test]
    fn test_parse_all_required_and_optional_present_http_v1() {
        let json = read_test_file(Path::new(
            "./src/cdni/tests/logging/http-v1-required-and-optional-present.json",
        ));
        let _r = LogRecord::parse(&json, &LogRecordType::cdni_http_request_v1())
            .expect("Could not parse valid serialized log record.");

        for optional_key in LogRecordType::cdni_http_request_v1().optional_fields.keys() {
            assert!(_r.fields.contains_key(optional_key))
        }
    }

    #[test]
    fn test_parse_bad_value_http_v1() {
        let json = read_test_file(Path::new(
            "./src/cdni/tests/logging/http-v1-required-bad-raw-value.json",
        ));
        let _r = LogRecord::parse(&json, &LogRecordType::cdni_http_request_v1());

        assert_matches!(_r, Err(logging::Error::InvalidRawValue(field, error)) if field == "time" && error == "input contains invalid characters")
    }
}
