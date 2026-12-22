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

use std::{
    error::Error,
    fmt::Display,
    net::{AddrParseError, IpAddr},
    num::ParseIntError,
    str::FromStr,
};

use regex::Regex;

use crate::mel::ast::ComparisonOperator::Re;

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

#[derive(Debug)]
pub enum AddrAndNetmaskParseError {
    Addr(AddrParseError),
    Netmask(ParseIntError),
    Invalid(Box<dyn std::error::Error>),
}

impl Display for AddrAndNetmaskParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AddrAndNetmaskParseError::Addr(addr_parse_error) => {
                write!(f, "Error parsing IP address: {addr_parse_error}")
            }
            AddrAndNetmaskParseError::Netmask(parse_int_error) => {
                write!(f, "Error parsing netmask in IP address: {parse_int_error}")
            }
            AddrAndNetmaskParseError::Invalid(error) => {
                write!(f, "Error parsing IP address: {error}")
            }
        }
    }
}

impl Error for AddrAndNetmaskParseError {}

pub fn parse_ip_and_netmask(
    ip_and_netmask: &str,
) -> Result<(IpAddr, Option<u16>), AddrAndNetmaskParseError> {
    let (raw_ip, raw_nm) = if let Some(nm_loc) = ip_and_netmask.find("/") {
        let raw_nm = &ip_and_netmask[nm_loc + 1..];
        if raw_nm.is_empty() {
            return Err(AddrAndNetmaskParseError::Invalid(
                "Empty netmasks are not allowed".into(),
            ));
        }
        (&ip_and_netmask[..nm_loc], &ip_and_netmask[nm_loc + 1..])
    } else {
        (ip_and_netmask, "")
    };

    let ip: IpAddr = raw_ip.parse().map_err(AddrAndNetmaskParseError::Addr)?;

    let nm = if !raw_nm.is_empty() {
        Some(
            raw_nm
                .parse::<u16>()
                .map_err(AddrAndNetmaskParseError::Netmask)?,
        )
    } else {
        None
    };

    if ip.is_ipv4() {
        if let Some(nm) = nm
            && nm > 32
        {
            return Err(AddrAndNetmaskParseError::Invalid(
                "Netmasks greater than 32 are not allowed on IPv4 addresses".into(),
            ));
        }
    } else if ip.is_ipv6()
        && let Some(nm) = nm
        && nm > 128
    {
        return Err(AddrAndNetmaskParseError::Invalid(
            "Netmasks greater than 128 are not allowed on IPv6 addresses".into(),
        ));
    }

    Ok((ip, nm))
}

pub fn parse_regex(raw_regex: &str) -> Result<Regex, regex::Error> {
    Regex::new(raw_regex)
}
