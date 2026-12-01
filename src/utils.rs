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

use std::str::FromStr;

pub fn strip_quotes(str: &str) -> String {
    let result = str.strip_prefix("\"").unwrap_or(str);
    result.strip_suffix("\"").unwrap_or(result).into()
}

/// Strip any /s that surround `str`.
///
/// Useful for removing the /s that are required in a MEL regular expression
/// that are not required in a Rust regular expression.
pub fn strip_slashes(str: &str) -> String {
    let result = str.strip_prefix("/").unwrap_or(str);
    result.strip_suffix("/").unwrap_or(result).into()
}

pub fn sanitize_error_message(str: &str) -> String {
    str.replace("\n", "")
}

pub fn try_to_url<A: ToString>(from: A) -> Result<url::Url, url::ParseError> {
    url::Url::from_str(&from.to_string())
}

pub fn try_to_uri<A: ToString>(from: A) -> Result<http::Uri, http::uri::InvalidUri> {
    http::Uri::from_str(&from.to_string())
}

/// If there is a port at the end of the hostname, strip it.
pub fn maybe_strip_port_from_hostname(hostname: &str) -> String {
    if let Some(colon_idx) = hostname.find(":") {
        hostname[0..colon_idx].to_string()
    } else {
        hostname.to_string()
    }
}
