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

//! Interpret CDNI Interconnection Metadata as a dCDN

use std::time::Instant;

use reqwest::ResponseBuilderExt;

use crate::cdni::logging::field::LoggingFieldValue;
use crate::cdni::logging::record::LogRecord;
use crate::dcdn::error::{ImdInterpretError, ImdInterpretResult};
use crate::dcdn::interpret::{Error, MetadataInformationResultElements, Stages, size_of_response};
use crate::dcdn::processors::SimpleProcessorsInterpreterContext;
use crate::environment::scope::Scopes;
use crate::logging::{LogLevel, LogMsg, LogMsgs};
use crate::mel::interpreter::values::Value;
use crate::processing::interpret::{InterpretationResult, Interpreter};
use crate::utils::try_to_url;
use crate::verifying::verify::CdniVerificationKey;

use crate::cdni::imd::spec::HostMetadata;

pub type ResultValue = Option<http::Response<Vec<u8>>>;

#[derive(Debug, Clone, PartialEq)]
pub enum InterpretMode {
    Request,
    Response,
}

// Generic implementation of `interpret::Interpreter` for CdniVerificationKey
// that simply redirects to the implementation of the underlying key.
impl
    Interpreter<
        SimpleProcessorsInterpreterContext<'_>,
        (ResultValue, MetadataInformationResultElements),
        Stages,
        Error,
    > for CdniVerificationKey
{
    fn interpret<'a>(
        &self,
        input: SimpleProcessorsInterpreterContext<'a>,
    ) -> InterpretationResult<
        SimpleProcessorsInterpreterContext<'a>,
        (ResultValue, MetadataInformationResultElements),
        Error,
    > {
        match &self {
            CdniVerificationKey::Stage(typed_stage) => typed_stage.interpret(input),
            CdniVerificationKey::Source(typed_source) => typed_source.interpret(input),
            CdniVerificationKey::SetVariable(typed_set_variable) => {
                typed_set_variable.interpret(input)
            }
            CdniVerificationKey::CrossoriginPolicy(typed_crossorigin_policy) => {
                typed_crossorigin_policy.interpret(input)
            }
            CdniVerificationKey::AllowCompress(typed_allow_compress) => {
                typed_allow_compress.interpret(input)
            }
            CdniVerificationKey::None => todo!(),
        }
    }

    fn at(&self, stage: Stages) -> bool {
        match &self {
            CdniVerificationKey::Stage(typed_stage) => typed_stage.at(stage),
            CdniVerificationKey::Source(typed_source) => typed_source.at(stage),
            CdniVerificationKey::SetVariable(typed_set_variable) => typed_set_variable.at(stage),
            CdniVerificationKey::AllowCompress(typed_allow_compress) => {
                typed_allow_compress.at(stage)
            }
            CdniVerificationKey::CrossoriginPolicy(typed_crossorigin_policy) => {
                typed_crossorigin_policy.at(stage)
            }
            CdniVerificationKey::None => todo!(),
        }
    }
}

/// Interpret given Host Metadata for the given request.
///
/// TODO: Make clear in the documentation that this function is a _major_ entry point for library clients.
pub fn interpret_interconnection_metadata(
    hmd: &HostMetadata<CdniVerificationKey>,
    mel_scopes: Scopes<Value>,
    request: Box<http::Request<Vec<u8>>>,
    runtime: &tokio::runtime::Handle,
    mut log: LogMsgs,
) -> ImdInterpretResult {
    // Calculate the time that it takes to service this request.
    let time_taken = Instant::now();

    let cs_uri: http::Uri = request.uri().clone();
    let cs_method: http::Method = request.method().clone();

    let protocol = request.version();

    let mut request_context = SimpleProcessorsInterpreterContext {
        scopes: mel_scopes,
        mode: InterpretMode::Request,
        runtime,
        req: request,
        surrogate: None,
        res: None,
    };

    // Pre -- processors that want to do something _before_ processing, per se, starts.
    for hmd in &hmd.metadata {
        if hmd.aug.at(Stages::Pre) {
            (request_context, _) = match hmd.aug.interpret(request_context) {
                Ok((c, r)) => (c, r),
                Err(e) => return Err((ImdInterpretError::MetadataProcessingError(e).into(), log)),
            };
        }
    }

    // ClientRequest
    for stage in &hmd.metadata {
        // TODO: Determine if/when/how processing will stop when there is a terminating metadata object.
        #[allow(clippy::collapsible_if)]
        if stage.aug.at(Stages::ClientRequest) {
            // TODO: Handle a stage that generates MI.
            (request_context, _) = match stage.aug.interpret(request_context) {
                Ok((c, r)) => (c, r),
                Err(e) => return Err((ImdInterpretError::MetadataProcessingError(e).into(), log)),
            };

            // There are no synthetic responses at this stage.
        }
    }

    // If there were a cache, we would access it here.
    if false {
        todo!("Implement caching.")
    }

    log = debug!(log, "Start: processing origin request stages.");

    // OriginRequest
    for stage in &hmd.metadata {
        // TODO: Determine if/when/how processing will stop when there is a terminating metadata object.
        if stage.aug.at(Stages::OriginRequest) {
            // TODO: Handle a stage that generates MI.
            (request_context, _) = match stage.aug.interpret(request_context) {
                Ok((c, r)) => (c, r),
                Err(e) => return Err((ImdInterpretError::MetadataProcessingError(e).into(), log)),
            };
        }
    }

    log = debug!(log, "Stop: processing origin request stages.");

    log = debug!(log, "Start: processing source stages.");

    let u_uri = request_context.req.uri().clone();

    let mut source_context = SimpleProcessorsInterpreterContext {
        scopes: request_context.scopes,
        mode: InterpretMode::Request,
        req: request_context.req,
        surrogate: request_context.surrogate,
        res: None,
        runtime: request_context.runtime,
    };

    let mut source_processor = false;

    for hmd in &hmd.metadata {
        // TODO: Determine if/when/how processing will stop when there is a terminating metadata object.
        if hmd.aug.at(Stages::Source) {
            source_processor = true;
            (source_context, _) = match hmd.aug.interpret(source_context) {
                Ok((c, r)) => (c, r),
                Err(e) => {
                    return Err((ImdInterpretError::MetadataProcessingError(e).into(), log));
                }
            };
            // There is only one Source processor allowed.
            break;
        }
    }

    let mut response_context = SimpleProcessorsInterpreterContext {
        scopes: source_context.scopes,
        mode: InterpretMode::Response,
        req: source_context.req,
        surrogate: source_context.surrogate,
        res: source_context.res,
        runtime: source_context.runtime,
    };

    let source_response = response_context.res.is_some();

    log = debug!(
        log,
        &format!(
            "There was{}a source processor available.",
            if source_processor { " " } else { " not " }
        )
    );

    log = debug!(
        log,
        &format!(
            "There was{}data retrieved by the source processor.",
            if source_response { " " } else { " not " }
        )
    );

    // If there was no response, make a 404 response.
    if !source_response {
        let response_404_url = response_context.req.uri();
        let mut response_404 =
            http::Response::builder().url(try_to_url(response_404_url).expect("TODO"));
        response_404 = response_404.status(http::StatusCode::NOT_FOUND);
        response_context.res = Some(Box::new(response_404.body(vec![]).expect("TODO")));
    }

    log = debug!(log, "Stop: processing source stages.");

    log = debug!(log, "Start: processing origin response stages.");
    // For any of the host metadata entries that are origin requests or origin responses,
    // do them now. Remember: The Request metadata objects can contain response transformations, too.
    for stage in &hmd.metadata {
        // TODO: Determine if/when/how processing will stop when there is a terminating metadata object.
        if stage.aug.at(Stages::OriginResponse) {
            let (updated_response_context, result) = match stage.aug.interpret(response_context) {
                Ok((c, r)) => (c, r),
                Err(e) => {
                    return Err((ImdInterpretError::MetadataProcessingError(e).into(), log));
                }
            };

            // Handle a result, if any.
            if let Some(result) = result.0 {
                log = debug!(log, "Got a response from an origin response stage.");
                return Ok((result.status(), result, log, None));
            }

            response_context = updated_response_context;

            // TODO: Handle other values from the PS Interpreter that indicate
            // that processing should stop.
        }
    }
    log = debug!(log, "Stop: processing origin response stages.");

    // If there were a cache, we would updated it here.
    if false {
        todo!("Implement caching.")
    }

    log = debug!(log, "Start: processing client response stages.");
    // For any of the host metadata entries that are client requests or client responses,
    // do them now. Remember: The *Client metadata objects can contain response transformations, too.
    // do them now.
    for stage in &hmd.metadata {
        // TODO: Determine if/when/how processing will stop when there is a terminating metadata object.
        if stage.aug.at(Stages::ClientResponse) {
            let (updated_response_context, result) = match stage.aug.interpret(response_context) {
                Ok((c, r)) => (c, r),
                Err(e) => return Err((ImdInterpretError::MetadataProcessingError(e).into(), log)),
            };

            // Handle a result, if any.
            if let Some(result) = result.0 {
                log = debug!(log, "Got a response from an origin response stage.");
                return Ok((result.status(), result, log, None));
            }

            // TODO: Handle other values from the PS Interpreter that indicate
            // that processing should stop.

            response_context = updated_response_context;
        }
    }

    log = debug!(log, "Stop: processing client response stages.");

    log = debug!(log, "Start: processing post stages.");

    // For any of the host metadata entries that are client requests or client responses,
    // do them now. Remember: The *Client metadata objects can contain response transformations, too.
    // do them now.
    for stage in &hmd.metadata {
        // TODO: Determine if/when/how processing will stop when there is a terminating metadata object.
        if stage.aug.at(Stages::Post) {
            let (updated_response_context, _) = match stage.aug.interpret(response_context) {
                Ok((c, r)) => (c, r),
                Err(e) => return Err((ImdInterpretError::MetadataProcessingError(e).into(), log)),
            };

            // TODO: Handle other values from the PS Interpreter that indicate
            // that processing should stop.

            response_context = updated_response_context;
        }
    }
    log = debug!(log, "Stop: processing post stages.");

    log = debug!(log, "Trying to convert a response into a response!");

    let response = match response_context.res {
        Some(res) => res,
        None => todo!(),
    };

    log = debug!(log, &format!("Response code: {}", response.status()));

    let sc_status = response.status();
    let sc_total_bytes = size_of_response(&response);
    let sc_entity_bytes = response.body().len();
    let c_groupid = "C_GROUPID_TODO".to_string();

    let (s_ip, s_port, s_hostname) = if let Some(surrogate) = response_context.surrogate {
        (surrogate.ip, surrogate.port, surrogate.host)
    } else {
        (None, None, None)
    };

    let lr = LogRecord::new();

    let lr = lr.add_field(
        "date",
        LoggingFieldValue::Date(chrono::Utc::now().date_naive()),
    );
    let lr = lr.add_field(
        "time-taken",
        LoggingFieldValue::Unsigned(time_taken.elapsed().as_secs() as usize),
    );
    let lr = lr.add_field("time", LoggingFieldValue::Time(chrono::Utc::now().time()));
    let lr = lr.add_field("c-groupid", LoggingFieldValue::String(c_groupid));
    let lr = if let Some(ip) = s_ip {
        lr.add_field("s-ip", LoggingFieldValue::Address(ip))
    } else {
        lr
    };
    let lr = if let Some(hostname) = s_hostname {
        lr.add_field("s-hostname", LoggingFieldValue::String(hostname))
    } else {
        lr
    };
    let lr = if let Some(port) = s_port {
        lr.add_field("s-port", LoggingFieldValue::Unsigned(port as usize))
    } else {
        lr
    };

    let lr = lr.add_field(
        "cs-method",
        LoggingFieldValue::String(cs_method.to_string()),
    );
    let lr = lr.add_field("cs-uri", LoggingFieldValue::String(cs_uri.to_string()));
    let lr = lr.add_field("u-uri", LoggingFieldValue::String(u_uri.to_string()));
    let lr = lr.add_field(
        "protocol",
        LoggingFieldValue::String(format!("{:?}", protocol)),
    );
    let lr = lr.add_field(
        "sc-status",
        LoggingFieldValue::Unsigned(sc_status.as_u16() as usize),
    );
    let lr = lr.add_field(
        "sc-total-bytes",
        LoggingFieldValue::Unsigned(sc_total_bytes),
    );
    let lr = lr.add_field(
        "sc-entity-bytes",
        LoggingFieldValue::Unsigned(sc_entity_bytes),
    );
    let lr = lr.add_field("s-cached", LoggingFieldValue::Bool(false));
    Ok((response.status(), *response, log, Some(lr)))
}
