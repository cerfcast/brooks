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

//! The Processing Stages Generic Metadata Processing Implementation

use std::error;
use std::fmt::{Debug, Display};
use std::str::FromStr;
use std::sync::Arc;

use http::{HeaderName, HeaderValue};

use crate::cdni::gmd::spec::TypedGenericMetadata;
use crate::cdni::ps::spec::{
    TypedClientRequestStage, TypedClientResponseStage, TypedExpressionMatch, TypedHeader,
    TypedHeaderTransform, TypedMatchGroup, TypedOriginRequestStage, TypedOriginResponseStage,
    TypedProcessingStages, TypedRequestTransform, TypedResponseTransform, TypedStage,
    TypedStageMetadata, TypedStageRules, TypedSyntheticResponse,
};
use crate::dcdn::imdi;
use crate::dcdn::interpret::Stages::{
    ClientRequest, ClientResponse, OriginRequest, OriginResponse,
};
use crate::dcdn::interpret::{
    Error, MetadataInformationResultElement, MetadataInformationResultElements, Stages,
};
use crate::dcdn::processors::SimpleProcessorsInterpreterContext;
use crate::environment::scope::Scopes;
use crate::logging::LogMsgs;
use crate::mel;
use crate::mel::analysis::Analyzed;
use crate::mel::ast::Expr;
use crate::mel::interpreter::error::{
    InterpAssertion as MelInterpAssertion, InterpError as MelInterpError,
    InterpLocatableError as MelInterpLocatableError,
};
use crate::mel::interpreter::interpret::MelInterpContext;
use crate::mel::interpreter::values::{TypedValue, Value};
use crate::mel::types::Type;
use crate::processing::interpret::{self, Interpreter};
use crate::utils::try_to_uri;
use crate::verifying::ps::verify::PsVerificationKey;
use crate::visitors::{PsVisitor, PsVisitorResult};

pub type PsInterpretResult = Result<
    (
        Box<http::request::Request<Vec<u8>>>,
        Option<Box<http::response::Response<Vec<u8>>>>,
        PsInterpretValue,
        MetadataInformationResultElements,
    ),
    Box<PsInterpretError>,
>;

#[derive(Debug, Clone)]
pub enum PsInterpretAssertionFailures {
    MissingAnalyzedExpression,
    MissingInterpreterExpressionValue,
    InvalidInterpreterMode,
    MissingResult,
    MissingResponse,
}

impl Display for PsInterpretAssertionFailures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PsInterpretAssertionFailures::MissingAnalyzedExpression => {
                write!(f, "Missing information about an analyzed expression")
            }
            PsInterpretAssertionFailures::MissingInterpreterExpressionValue => {
                write!(f, "Missing value from an interpreted expression")
            }
            PsInterpretAssertionFailures::InvalidInterpreterMode => {
                write!(f, "Invalid interpreter mode")
            }
            PsInterpretAssertionFailures::MissingResult => write!(f, "Missing result"),
            PsInterpretAssertionFailures::MissingResponse => write!(f, "Missing response"),
        }
    }
}

#[derive(Debug, Default)]
pub enum PsInterpretError {
    #[default]
    NoError,
    AssertionFailure(PsInterpretAssertionFailures),
    MelInterpreterError(Box<MelInterpLocatableError>),
    InvalidRequest,
    InvalidUri(url::ParseError),
    InvalidResponse(String),
    WrongType(PsInterpretValueType, PsInterpretValueType),
    WrongMatchGroupValueType(PsInterpretValueType),
    HttpError(Box<dyn std::error::Error>),
}

impl error::Error for PsInterpretError {}

impl Display for PsInterpretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PsInterpretError::NoError => write!(f, "No Error"),
            PsInterpretError::AssertionFailure(af) => {
                write!(f, "Assertion failure: {af}")
            }
            PsInterpretError::MelInterpreterError(meli) => {
                write!(f, "MEL Interpreter error: {}", meli)
            }
            PsInterpretError::InvalidRequest => write!(f, "Invalid HTTP request"),
            PsInterpretError::InvalidUri(iuri) => write!(f, "Invalid URI: {iuri}"),
            PsInterpretError::InvalidResponse(response) => {
                write!(f, "Invalid Response: {response}")
            }
            PsInterpretError::WrongType(expected, actual) => {
                write!(f, "Wrong type: expected: {expected} actual: {actual}",)
            }
            PsInterpretError::WrongMatchGroupValueType(actual) => {
                write!(f, "Match group value should not have {actual} type")
            }
            PsInterpretError::HttpError(http_error) => {
                write!(
                    f,
                    "Error occurred when modifying the request/response: {http_error}"
                )
            }
        }
    }
}

// CDNI Processing Stage Interpreter

pub(crate) struct PsInterpreter {
    pub req: Box<http::request::Request<Vec<u8>>>,
    pub res: Option<Box<http::response::Response<Vec<u8>>>>,
}

impl PsInterpreter {
    pub fn install_generic_visitors(&mut self) {}

    fn evaluate_mel_expr(
        &self,
        mel_scopes: Scopes<TypedValue>,
        expr: &Expr<Analyzed>,
        expected: Type,
    ) -> Result<TypedValue, PsInterpretError> {
        let expr_context = MelInterpContext {
            val: None,
            scopes: mel_scopes,
            log: LogMsgs::new(crate::logging::LogLevel::Trace),
        };

        let result_ctxt = mel::interpreter::interpret(expr, expr_context)
            .map_err(PsInterpretError::MelInterpreterError)?;

        let result_val = result_ctxt
            .val
            .as_ref()
            .ok_or(PsInterpretError::AssertionFailure(
                PsInterpretAssertionFailures::MissingInterpreterExpressionValue,
            ))?;

        if result_val.tpe == expected {
            Ok(result_val.clone())
        } else {
            Err(PsInterpretError::MelInterpreterError(
                MelInterpLocatableError {
                    error: MelInterpError::Assertion(
                        MelInterpAssertion::TypeMismatch(expected, result_val.tpe.clone()).into(),
                    )
                    .into(),
                    context: result_ctxt,
                    location: expr.location().clone(),
                }
                .into(),
            ))
        }
    }

    fn interpret_match_groups_in_stage(
        &mut self,
        mgs: &Vec<TypedMatchGroup<PsVerificationKey>>,
        mut c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        for mg in mgs {
            c = self.visit_match_group(mg, c)?;
            match c.result {
                Some(PsInterpretValue::Terminate | PsInterpretValue::SyntheticResponse(_)) => {
                    // This result stops processing.
                    break;
                }
                Some(PsInterpretValue::MatchYes | PsInterpretValue::MatchNo) => {
                    // This result continues processing.
                    continue;
                }
                Some(r) => {
                    return Err(PsInterpretError::WrongType(
                        PsInterpretValueType::Terminate,
                        r.into(),
                    ));
                }
                None => {
                    return Err(PsInterpretError::AssertionFailure(
                        PsInterpretAssertionFailures::MissingResult,
                    ));
                }
            }
        }
        if let Some(result) = c.result {
            Ok(PsInterpretContext {
                mode: c.mode,
                result: Some(result.clone()),
                metadata: c.metadata,
                mel_scopes: c.mel_scopes,
            })
        } else {
            Err(PsInterpretError::AssertionFailure(
                PsInterpretAssertionFailures::MissingResult,
            ))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PsInterpretMode {
    Request,
    Response,
}

#[derive(Debug, Clone)]
pub enum PsInterpretValueType {
    SyntheticResponse,
    Terminate,
    MatchResult,
    Header,
}

impl Display for PsInterpretValueType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self {
            PsInterpretValueType::SyntheticResponse => write!(f, "Synthetic response"),
            PsInterpretValueType::Terminate => write!(f, "Terminate"),
            PsInterpretValueType::MatchResult => write!(f, "Match result"),
            PsInterpretValueType::Header => write!(f, "Header"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum PsInterpretValue {
    SyntheticResponse(http::Response<Vec<u8>>),
    Terminate,
    MatchYes,
    MatchNo,
    Header(HeaderName, HeaderValue),
}

impl From<PsInterpretValue> for PsInterpretValueType {
    fn from(value: PsInterpretValue) -> Self {
        match value {
            PsInterpretValue::SyntheticResponse(_) => PsInterpretValueType::SyntheticResponse,
            PsInterpretValue::Terminate => PsInterpretValueType::Terminate,
            PsInterpretValue::MatchYes | PsInterpretValue::MatchNo => {
                PsInterpretValueType::MatchResult
            }
            PsInterpretValue::Header(_, _) => PsInterpretValueType::Header,
        }
    }
}

impl From<bool> for PsInterpretValue {
    fn from(value: bool) -> Self {
        if value {
            PsInterpretValue::MatchYes
        } else {
            PsInterpretValue::MatchNo
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PsInterpretContext {
    pub mode: PsInterpretMode,
    pub result: Option<PsInterpretValue>,
    pub metadata: MetadataInformationResultElements,
    pub mel_scopes: Scopes<TypedValue>,
}

impl PsInterpretContext {
    fn update_mode(self, new_mode: PsInterpretMode) -> PsInterpretContext {
        let mut nc = self;
        nc.mode = new_mode;
        nc
    }
    fn update_result(self, new_result: Option<PsInterpretValue>) -> PsInterpretContext {
        let mut nc = self;
        nc.result = new_result;
        nc
    }

    fn update_metadata_elements(
        self,
        new_element: Arc<dyn MetadataInformationResultElement>,
    ) -> PsInterpretContext {
        let mut nc = self;
        nc.metadata.elements.push(new_element);
        nc
    }
    fn replace_metadata_elements(
        self,
        new_elements: MetadataInformationResultElements,
    ) -> PsInterpretContext {
        let mut nc = self;
        nc.metadata = new_elements;
        nc
    }
}

impl PsVisitor<PsVerificationKey, PsInterpretContext, PsInterpretContext, PsInterpretError>
    for PsInterpreter
{
    fn visit_processing_stages(
        &mut self,
        _v: &TypedProcessingStages<PsVerificationKey>,
        _c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        todo!()
    }

    fn visit_stage_rules(
        &mut self,
        v: &TypedStageRules<PsVerificationKey>,
        c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        let doq = if let Some(mtch) = &v.value.mtch {
            let expr = match &mtch.value.aug {
                PsVerificationKey::Expr(expr) => expr,
                _ => {
                    return Err(PsInterpretError::AssertionFailure(
                        PsInterpretAssertionFailures::MissingAnalyzedExpression,
                    ));
                }
            };
            let result = self.evaluate_mel_expr(c.mel_scopes.clone(), expr, Type::Boolean)?;
            match result {
                TypedValue {
                    tpe: Type::Boolean,
                    value: Value::Boolean(v),
                } => v,
                _ => unreachable!(),
            }
        } else {
            true
        };

        if doq {
            self.visit_stage_metadata(&v.value.stage_metadata, c.update_result(Some(doq.into())))
        } else {
            Ok(c.update_result(Some(doq.into())))
        }
    }

    fn visit_expression_match(
        &mut self,
        _v: &TypedExpressionMatch<PsVerificationKey>,
        _c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        todo!()
    }

    fn visit_stage_metadata(
        &mut self,
        v: &TypedStageMetadata<PsVerificationKey>,
        mut c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        if let Some(generic) = &v.value.generic {
            for generic in generic {
                c = self.visit_generic_metadata(generic, c)?;
            }
        }

        match &c.mode {
            PsInterpretMode::Request => {
                if let Some(req_xform) = &v.value.request_xform {
                    return self.visit_request_transform(req_xform, c);
                }
            }
            PsInterpretMode::Response => {
                if let Some(res_xform) = &v.value.response_xform {
                    return self.visit_response_transform(res_xform, c);
                }
            }
        }
        Ok(c)
    }

    fn visit_request_transform(
        &mut self,
        v: &TypedRequestTransform<PsVerificationKey>,
        mut c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        if let Some(header_xform) = &v.value.xform {
            c = self.visit_header_transform(
                header_xform,
                PsInterpretContext {
                    mode: PsInterpretMode::Request,
                    metadata: c.metadata,
                    result: c.result.clone(),
                    mel_scopes: c.mel_scopes,
                },
            )?;
        }

        if let Some(new_uri) = &v.value.uri {
            let new_uri = if let Some(uri_is_expr) = &v.value.uri_is_expr
                && *uri_is_expr
            {
                let expr = match &v.value.aug {
                    PsVerificationKey::Expr(expr) => expr,
                    _ => {
                        return Err(PsInterpretError::AssertionFailure(
                            PsInterpretAssertionFailures::MissingAnalyzedExpression,
                        ));
                    }
                };
                let result = self.evaluate_mel_expr(c.mel_scopes.clone(), expr, Type::String)?;
                match result {
                    TypedValue {
                        tpe: Type::String,
                        value: Value::String(s),
                    } => url::Url::from_str(&s),
                    _ => unreachable!(),
                }
            } else {
                url::Url::from_str(&new_uri.clone())
            }
            .map_err(PsInterpretError::InvalidUri)?;

            *self.req.uri_mut() =
                try_to_uri(new_uri).map_err(|e| PsInterpretError::HttpError(e.into()))?;
        }

        Ok(c)
    }

    fn visit_response_transform(
        &mut self,
        v: &TypedResponseTransform<PsVerificationKey>,
        mut c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        if let Some(synthetic_response) = &v.value.synthetic {
            return self.visit_synthetic_response(synthetic_response, c);
        }

        if let Some(header_xform) = &v.value.xform {
            c = self
                .visit_header_transform(header_xform, c.update_mode(PsInterpretMode::Response))?;
        }

        if let Some(new_response) = &v.value.response_status {
            let new_response = if let Some(response_is_expr) = &v.value.response_status_expr
                && *response_is_expr
            {
                let expr = match &v.value.aug {
                    PsVerificationKey::Expr(expr) => expr,
                    _ => {
                        return Err(PsInterpretError::AssertionFailure(
                            PsInterpretAssertionFailures::MissingAnalyzedExpression,
                        ));
                    }
                };
                let result = self.evaluate_mel_expr(c.mel_scopes.clone(), expr, Type::Integer)?;
                match result {
                    TypedValue {
                        tpe: Type::Integer,
                        value: Value::Integer(i),
                    } => Ok(i),
                    _ => unreachable!(),
                }
            } else {
                new_response.parse::<i64>()
            }
            .map_err(|e| PsInterpretError::InvalidResponse(e.to_string()))?;
            let new_response = u16::try_from(new_response).map_err(|e| {
                PsInterpretError::InvalidResponse(format!(
                    "Could not convert {new_response} to unsigned 16-bit number: {e}"
                ))
            })?;

            if let Some(res) = &mut self.res {
                *res.status_mut() = http::StatusCode::from_u16(new_response)
                    .map_err(|e| PsInterpretError::HttpError(e.into()))?;
            } else {
                return Err(PsInterpretError::InvalidResponse("Missing Response".into()));
            }
        }

        Ok(c)
    }

    fn visit_generic_metadata(
        &mut self,
        _v: &TypedGenericMetadata<PsVerificationKey>,
        _c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        todo!()
    }

    fn visit_header_transform(
        &mut self,
        v: &TypedHeaderTransform<PsVerificationKey>,
        c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        if let Some(to_delete) = &v.value.delete {
            if c.mode == PsInterpretMode::Request {
                for htr in to_delete {
                    self.req.headers_mut().remove(htr);
                }
            } else {
                if let Some(res) = &mut self.res {
                    for htr in to_delete {
                        res.headers_mut().remove(htr);
                    }
                } else {
                    return Err(PsInterpretError::AssertionFailure(
                        PsInterpretAssertionFailures::MissingResponse,
                    ));
                }
            }
        }

        for htr in v.value.replace.iter().chain(&v.value.add).flatten() {
            let result = self.visit_header(htr, c.clone())?;

            let (header_name, header_value) = match result.result {
                Some(PsInterpretValue::Header(name, value)) => (name, value),
                Some(e) => {
                    return Err(PsInterpretError::WrongType(
                        PsInterpretValueType::Header,
                        e.into(),
                    ));
                }
                None => {
                    return Err(PsInterpretError::AssertionFailure(
                        PsInterpretAssertionFailures::MissingResponse,
                    ));
                }
            };

            if c.mode == PsInterpretMode::Request {
                self.req.headers_mut().insert(header_name, header_value);
            } else {
                if let Some(res) = self.res.as_mut() {
                    res.headers_mut().insert(header_name, header_value);
                } else {
                    return Err(PsInterpretError::AssertionFailure(
                        PsInterpretAssertionFailures::MissingResponse,
                    ));
                }
            }
        }

        Ok(c)
    }

    fn visit_header(
        &mut self,
        v: &TypedHeader<PsVerificationKey>,
        c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        let value = if let Some(expr) = &v.value.value_expr
            && *expr
        {
            let expr = match &v.value.aug {
                PsVerificationKey::Expr(expr) => expr,
                _ => {
                    return Err(PsInterpretError::AssertionFailure(
                        PsInterpretAssertionFailures::MissingAnalyzedExpression,
                    ));
                }
            };
            let result = self.evaluate_mel_expr(c.mel_scopes.clone(), expr, Type::String)?;
            match result {
                TypedValue {
                    tpe: Type::String,
                    value: Value::String(s),
                } => s,
                _ => unreachable!(),
            }
        } else {
            v.value.value.clone()
        };
        let header_name = HeaderName::from_str(&v.value.name)
            .map_err(|e| PsInterpretError::HttpError(e.into()))?;
        let header_value =
            HeaderValue::from_str(&value).map_err(|e| PsInterpretError::HttpError(e.into()))?;
        Ok(c.update_result(Some(PsInterpretValue::Header(header_name, header_value))))
    }

    fn visit_synthetic_response(
        &mut self,
        v: &TypedSyntheticResponse<PsVerificationKey>,
        mut c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        let mut response = http::Response::builder();

        if let Some(headers) = &v.value.headers {
            for header in headers {
                c = self.visit_header(header, c.clone())?;

                match &c.result {
                    Some(PsInterpretValue::Header(name, value)) => {
                        response = response.header(name, value);
                    }
                    Some(r) => {
                        return Err(PsInterpretError::WrongType(
                            PsInterpretValueType::Header,
                            r.clone().into(),
                        ));
                    }
                    None => {
                        return Err(PsInterpretError::AssertionFailure(
                            PsInterpretAssertionFailures::MissingAnalyzedExpression,
                        ));
                    }
                }
            }
        }

        response = response.status(if let Some(new_response) = &v.value.response_status {
            if let Some(response_is_expr) = &v.value.response_status_expr
                && *response_is_expr
            {
                let expr = match &v.value.aug {
                    PsVerificationKey::ExprPair(Some(expr), _) => expr,
                    _ => {
                        return Err(PsInterpretError::AssertionFailure(
                            PsInterpretAssertionFailures::MissingAnalyzedExpression,
                        ));
                    }
                };
                let result = self.evaluate_mel_expr(c.mel_scopes.clone(), expr, Type::Integer)?;
                match result {
                    TypedValue {
                        tpe: Type::Integer,
                        value: Value::Integer(i),
                    } => http::StatusCode::from_u16(i as u16),
                    _ => unreachable!(),
                }
            } else {
                new_response.parse::<http::StatusCode>()
            }
            .map_err(|e| PsInterpretError::InvalidResponse(e.to_string()))?
        } else {
            http::StatusCode::OK
        });

        let response = response
            .body(if let Some(body) = &v.value.body {
                if let Some(body_is_expr) = &v.value.body_expr
                    && *body_is_expr
                {
                    let expr = match &v.value.aug {
                        PsVerificationKey::ExprPair(_, Some(expr)) => expr,
                        _ => {
                            return Err(PsInterpretError::AssertionFailure(
                                PsInterpretAssertionFailures::MissingAnalyzedExpression,
                            ));
                        }
                    };
                    let result =
                        self.evaluate_mel_expr(c.mel_scopes.clone(), expr, Type::String)?;
                    match result {
                        TypedValue {
                            tpe: Type::String,
                            value: Value::String(s),
                        } => s.into_bytes(),
                        _ => unreachable!(),
                    }
                } else {
                    body.to_owned().into_bytes()
                }
            } else {
                "".to_string().into_bytes()
            })
            .expect("Could not create HTTP response");

        Ok(c.update_result(Some(PsInterpretValue::SyntheticResponse(response))))
    }

    fn visit_match_group(
        &mut self,
        v: &TypedMatchGroup<PsVerificationKey>,
        mut c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        let else_ifs = v
            .value
            .else_ifs
            .as_ref()
            .map(|else_ifs| else_ifs.iter())
            .unwrap_or([].iter());

        let rules = [&v.value.if_rule].into_iter().chain(else_ifs);
        for r in rules {
            c = self.visit_stage_rules(r, c)?;
            match &c.result {
                Some(PsInterpretValue::MatchNo) => {
                    continue; // do the next rule.
                }
                Some(_) => {
                    break; // do _not_ do the next rule in any other case.
                }
                None => {
                    return Err(PsInterpretError::AssertionFailure(
                        PsInterpretAssertionFailures::MissingResult,
                    ));
                }
            };
        }
        if let Some(result) = &c.result {
            Ok(PsInterpretContext {
                mode: c.mode,
                result: Some(result.clone()),
                metadata: c.metadata,
                mel_scopes: c.mel_scopes,
            })
        } else {
            Err(PsInterpretError::AssertionFailure(
                PsInterpretAssertionFailures::MissingResult,
            ))
        }
    }

    fn visit_client_request_stage(
        &mut self,
        v: &TypedClientRequestStage<PsVerificationKey>,
        c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        self.interpret_match_groups_in_stage(&v.value.match_groups, c)
    }

    fn visit_origin_request_stage(
        &mut self,
        v: &TypedOriginRequestStage<PsVerificationKey>,
        c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        self.interpret_match_groups_in_stage(&v.value.match_groups, c)
    }

    fn visit_client_response_stage(
        &mut self,
        v: &TypedClientResponseStage<PsVerificationKey>,
        c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        self.interpret_match_groups_in_stage(&v.value.match_groups, c)
    }

    fn visit_origin_response_stage(
        &mut self,
        v: &TypedOriginResponseStage<PsVerificationKey>,
        c: PsInterpretContext,
    ) -> PsVisitorResult<PsInterpretContext, PsInterpretError> {
        self.interpret_match_groups_in_stage(&v.value.match_groups, c)
    }
}

//TODO: Integrate with the [`Interpreter::interpret`] implementation for [`TypedStage`]
// so that what is tested is what is actually used.
fn interpret_stage(
    ts: &TypedStage<PsVerificationKey>,
    mel_scopes: &Scopes<TypedValue>,
    req: Box<http::request::Request<Vec<u8>>>,
    res: Option<Box<http::response::Response<Vec<u8>>>>,
    mode: PsInterpretMode,
) -> PsInterpretResult {
    let mut visitor = PsInterpreter { req, res };

    visitor.install_generic_visitors();

    let context = PsInterpretContext {
        mel_scopes: mel_scopes.clone(),
        mode,
        metadata: MetadataInformationResultElements { elements: vec![] },
        result: None,
    };

    let result = match ts {
        TypedStage::ClientRequest(typed_client_request_stage) => {
            visitor.visit_client_request_stage(typed_client_request_stage, context)
        }
        TypedStage::ClientResponse(typed_client_response_stage) => {
            visitor.visit_client_response_stage(typed_client_response_stage, context)
        }
        TypedStage::OriginRequest(typed_origin_request_stage) => {
            visitor.visit_origin_request_stage(typed_origin_request_stage, context)
        }
        TypedStage::OriginResponse(typed_origin_response_stage) => {
            visitor.visit_origin_response_stage(typed_origin_response_stage, context)
        }
    }?;

    let md = result.metadata;
    let result = result
        .result
        .ok_or(Box::new(PsInterpretError::AssertionFailure(
            PsInterpretAssertionFailures::MissingResult,
        )))?;
    Ok((visitor.req, visitor.res, result, md))
}

impl
    Interpreter<
        SimpleProcessorsInterpreterContext<'_>,
        (imdi::ResultValue, MetadataInformationResultElements),
        Stages,
        Error,
    > for TypedStage<PsVerificationKey>
{
    fn interpret<'a>(
        &self,
        input: SimpleProcessorsInterpreterContext<'a>,
    ) -> interpret::InterpretationResult<
        SimpleProcessorsInterpreterContext<'a>,
        (imdi::ResultValue, MetadataInformationResultElements),
        Error,
    > {
        let mut visitor = PsInterpreter {
            req: input.req,
            res: input.res,
        };

        visitor.install_generic_visitors();

        let context = PsInterpretContext {
            mode: if input.mode == imdi::InterpretMode::Request {
                PsInterpretMode::Request
            } else {
                PsInterpretMode::Response
            },
            mel_scopes: input.scopes.clone(),
            metadata: Default::default(),
            result: None,
        };

        let result = match self {
            TypedStage::ClientRequest(typed_client_request_stage) => {
                visitor.visit_client_request_stage(typed_client_request_stage, context)
            }
            TypedStage::ClientResponse(typed_client_response_stage) => {
                visitor.visit_client_response_stage(typed_client_response_stage, context)
            }
            TypedStage::OriginRequest(typed_origin_request_stage) => {
                visitor.visit_origin_request_stage(typed_origin_request_stage, context)
            }
            TypedStage::OriginResponse(typed_origin_response_stage) => {
                visitor.visit_origin_response_stage(typed_origin_response_stage, context)
            }
        }
        .map_err(|e| Error::RuntimeError(e.into()))?;

        let md = result.metadata;
        let result = result.result.ok_or(Error::RuntimeError(
            PsInterpretError::AssertionFailure(PsInterpretAssertionFailures::MissingResult).into(),
        ))?;

        // If there was a synthetic result, then that should be the result. Otherwise,
        // there is no result worth reporting.
        let result = match result {
            PsInterpretValue::SyntheticResponse(sr) => Some(sr),
            _ => None,
        };

        let updated_context = SimpleProcessorsInterpreterContext {
            scopes: input.scopes,
            mode: input.mode,
            runtime: input.runtime,
            req: visitor.req,
            surrogate: input.surrogate,
            res: visitor.res,
        };
        Ok((updated_context, (result, md)))
    }

    fn at(&self, stage: Stages) -> bool {
        match &self {
            // The [Origin|Client]RequestStage metadata can contain request and response transforms.
            TypedStage::ClientRequest(_) => stage == ClientRequest || stage == ClientResponse,
            TypedStage::OriginRequest(_) => stage == OriginRequest || stage == OriginResponse,
            TypedStage::ClientResponse(_) => stage == ClientResponse,
            TypedStage::OriginResponse(_) => stage == OriginResponse,
        }
    }
}

#[cfg(test)]
mod ps_interpreter_tests {
    use http::{HeaderValue, Uri};

    use crate::{
        cdni::{
            ps::spec::{Header, TypedGenericStage, TypedHeader, TypedStage},
            tests::test_helpers::{
                client_request_stage, expression_match, header_transform, match_group,
                request_transform, response_transform, stage_metadata, synthetic_response,
                typed_header, typed_stage_rule,
            },
        },
        dcdn::processors::ps::{PsInterpretMode, PsInterpretValue, interpret_stage},
        environment::scope::Scopes,
        mel::types::Type,
        tests::read_test_file,
        verifying::ps::verify::{PsVerifierContextValue, verifier, verify_ps_request_stage},
        visitors::PsVisitor,
    };
    use std::assert_matches;
    use std::path::Path;

    fn example_dot_com_request_builder() -> http::request::Builder {
        http::request::Request::builder().uri("http://www.example.com")
    }

    fn example_dot_com_response_builder() -> http::response::Builder {
        http::response::Response::builder()
    }

    #[test]
    fn test_interpret_client_request_stage() {
        let json = read_test_file(Path::new(
            "./tests/data/processing/client_request_stage/if.json",
        ));

        let result = serde_json::from_str::<TypedGenericStage>(&json)
            .expect("Could not deserialize simple client request stage JSON");

        let result = verify_ps_request_stage(&result, &Scopes::<Type>::default())
            .expect("Could not verify valid client request stage JSON");

        let req = example_dot_com_request_builder()
            .header("delete-me", "value")
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let result = interpret_stage(
            &result,
            &Scopes { scopes: vec![] },
            Box::new(req),
            None,
            PsInterpretMode::Request,
        )
        .expect("Could not interpret a valid client request");

        println!("Request: {result:?}");

        assert_eq!(result.0.headers().len(), 1);
        assert_eq!(
            result.0.headers().iter().next(),
            Some((
                &http::HeaderName::from_static("this-is-new"),
                &http::HeaderValue::from_static("thisisnew")
            ))
        );
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_request_response_header_transform() {
        let json = read_test_file(Path::new(
            "./tests/data/processing/client_request_stage/request_response_header_transform.json",
        ));

        let result = serde_json::from_str::<TypedGenericStage>(&json)
            .expect("Could not deserialize simple client request stage JSON");

        let result = verify_ps_request_stage(&result, &Scopes::<Type>::default())
            .expect("Could not verify valid client request stage JSON");

        let req = example_dot_com_request_builder()
            .header("delete-me", "value")
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let result = interpret_stage(
            &result,
            &Scopes { scopes: vec![] },
            Box::new(req),
            None,
            PsInterpretMode::Request,
        )
        .expect("Could not interpret a valid client request");

        assert_eq!(result.0.headers().len(), 1);
        assert_eq!(
            result.0.headers().iter().next(),
            Some((
                &http::HeaderName::from_static("this-is-new"),
                &http::HeaderValue::from_static("thisisnew")
            ))
        );
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_request_uri_transform() {
        let mut request_xform_stage = stage_metadata();

        let request_xform_match = expression_match("true");
        let request_xform = request_transform(
            None,
            Some("\"http://\" . \"somewhere-else.com\"".to_string()),
            Some(true),
        );

        request_xform_stage.value.request_xform = Some(request_xform);

        let request_xform_mg = match_group(
            typed_stage_rule(Some(request_xform_match), request_xform_stage),
            None,
        );

        let crs = client_request_stage(vec![request_xform_mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            None,
            PsInterpretMode::Request,
        )
        .expect("Could not interpret a valid client request");

        assert_eq!(
            *result.0.uri(),
            Uri::from_static("http://somewhere-else.com/")
        );
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_request_add_replace_header() {
        let mut request_xform_stage = stage_metadata();

        let header_xform = header_transform(
            None,
            Some(vec![
                TypedHeader {
                    tpe: TypedHeader::<()>::typed_cdni_metadata_name(),
                    value: Header {
                        name: "to-add1".to_string(),
                        value: "to-add-value1".to_string(),
                        value_expr: None,
                        aug: (),
                    },
                },
                TypedHeader {
                    tpe: TypedHeader::<()>::typed_cdni_metadata_name(),
                    value: Header {
                        name: "to-add2".to_string(),
                        value: "to-add-value2".to_string(),
                        value_expr: None,
                        aug: (),
                    },
                },
            ]),
            Some(vec![TypedHeader {
                tpe: TypedHeader::<()>::typed_cdni_metadata_name(),
                value: Header {
                    name: "to-replace1".to_string(),
                    value: "to-replace1-new-value1".to_string(),
                    value_expr: None,
                    aug: (),
                },
            }]),
        );

        let request_xform_match = expression_match("true");
        let request_xform = request_transform(Some(header_xform), None, None);

        request_xform_stage.value.request_xform = Some(request_xform);

        let request_xform_mg = match_group(
            typed_stage_rule(Some(request_xform_match), request_xform_stage),
            None,
        );

        let crs = client_request_stage(vec![request_xform_mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .header("to-replace1", "to-replace1-old-value1")
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            None,
            PsInterpretMode::Request,
        )
        .expect("Could not interpret a valid client request");

        assert_matches!(result.0.headers().get("to-add1"),Some(e) if e == HeaderValue::from_static("to-add-value1"));
        assert_matches!(result.0.headers().get("to-add2"),Some(e) if e == HeaderValue::from_static("to-add-value2"));
        assert_matches!(result.0.headers().get("to-replace1"),Some(e) if e == HeaderValue::from_static("to-replace1-new-value1"));
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_request_uri_transform_if() {
        let mut request_xform_false_stage = stage_metadata();
        let mut request_xform_true_stage = stage_metadata();

        let request_xform_false_match = expression_match("true");
        let request_xform_false = request_transform(
            None,
            Some("\"http://\" . \"somewhere-true.com\"".to_string()),
            Some(true),
        );
        request_xform_false_stage.value.request_xform = Some(request_xform_false);

        let request_xform_true_match = expression_match("true");
        let request_xform_true = request_transform(
            None,
            Some("\"http://\" . \"somewhere-false.com\"".to_string()),
            Some(true),
        );
        request_xform_true_stage.value.request_xform = Some(request_xform_true);

        let mg = match_group(
            typed_stage_rule(Some(request_xform_false_match), request_xform_false_stage),
            Some(vec![typed_stage_rule(
                Some(request_xform_true_match),
                request_xform_true_stage,
            )]),
        );
        let crs = client_request_stage(vec![mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            None,
            PsInterpretMode::Request,
        )
        .expect("Could not interpret a valid client request");

        assert_eq!(
            *result.0.uri(),
            Uri::from_static("http://somewhere-true.com/")
        );
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_request_uri_transform_else() {
        let mut request_xform_false_stage = stage_metadata();
        let mut request_xform_false_false_stage = stage_metadata();
        let mut request_xform_true_stage = stage_metadata();

        let request_xform_false_match = expression_match("false");
        let request_xform_false = request_transform(
            None,
            Some("\"http://\" . \"example.com\"".to_string()),
            Some(true),
        );
        request_xform_false_stage.value.request_xform = Some(request_xform_false);

        let request_xform_false_false_match = expression_match("true");
        let request_xform_false_false = request_transform(
            None,
            Some("\"http://\" . \"example1.com\"".to_string()),
            Some(true),
        );
        request_xform_false_false_stage.value.request_xform = Some(request_xform_false_false);

        let request_xform_true_match = expression_match("true");
        let request_xform_true = request_transform(
            None,
            Some("\"http://\" . \"example2.com\"".to_string()),
            Some(true),
        );

        request_xform_true_stage.value.request_xform = Some(request_xform_true);

        let mg = match_group(
            typed_stage_rule(Some(request_xform_false_match), request_xform_false_stage),
            Some(vec![
                typed_stage_rule(
                    Some(request_xform_false_false_match),
                    request_xform_false_false_stage,
                ),
                typed_stage_rule(Some(request_xform_true_match), request_xform_true_stage),
            ]),
        );
        let crs = client_request_stage(vec![mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            None,
            PsInterpretMode::Request,
        )
        .expect("Could not interpret a valid client request");

        assert_eq!(*result.0.uri(), Uri::from_static("http://example1.com/"));
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    fn test_interpret_client_request_stage_request_uri_transform_else_if() {
        let mut request_xform_false_stage = stage_metadata();
        let mut request_xform_false_false_stage = stage_metadata();
        let mut request_xform_true_stage = stage_metadata();

        let request_xform_false_match = expression_match("false");
        let request_xform_false = request_transform(
            None,
            Some("\"http://\" . \"example.com\"".to_string()),
            Some(true),
        );
        request_xform_false_stage.value.request_xform = Some(request_xform_false);

        let request_xform_false_false_match = expression_match("false");
        let request_xform_false_false = request_transform(
            None,
            Some("\"http://\" . \"example1.com\"".to_string()),
            Some(true),
        );
        request_xform_false_false_stage.value.request_xform = Some(request_xform_false_false);

        let request_xform_true_match = expression_match("true");
        let request_xform_true = request_transform(
            None,
            Some("\"http://\" . \"example2.com\"".to_string()),
            Some(true),
        );

        request_xform_true_stage.value.request_xform = Some(request_xform_true);

        let mg = match_group(
            typed_stage_rule(Some(request_xform_false_match), request_xform_false_stage),
            Some(vec![
                typed_stage_rule(
                    Some(request_xform_false_false_match),
                    request_xform_false_false_stage,
                ),
                typed_stage_rule(Some(request_xform_true_match), request_xform_true_stage),
            ]),
        );
        let crs = client_request_stage(vec![mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            None,
            PsInterpretMode::Request,
        )
        .expect("Could not interpret a valid client request");

        assert_eq!(*result.0.uri(), Uri::from_static("http://example2.com/"));
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_response_status_transform() {
        let mut response_xform_stage = stage_metadata();

        let response_xform_match = expression_match("true");
        let response_xform =
            response_transform(None, Some("196 + 4".to_string()), Some(true), None);
        response_xform_stage.value.response_xform = Some(response_xform);

        let response_xform_mg = match_group(
            typed_stage_rule(Some(response_xform_match), response_xform_stage),
            None,
        );

        let crs = client_request_stage(vec![response_xform_mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let res: http::response::Response<Vec<u8>> = example_dot_com_response_builder()
            .status(http::StatusCode::NOT_FOUND)
            .body(vec![])
            .expect("Could not create the test response from example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            Some(Box::new(res)),
            PsInterpretMode::Response,
        )
        .expect("Could not interpret a valid client request");

        let response = match result.1 {
            Some(response) => response,
            None => panic!("Missing expected response"),
        };
        assert_eq!(response.status(), http::StatusCode::OK);
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_response_status_transform_if() {
        let mut response_xform_false_stage = stage_metadata();
        let mut response_xform_true_stage = stage_metadata();

        let response_xform_false_match = expression_match("true");
        let response_xform_false =
            response_transform(None, Some("196 + 4".to_string()), Some(true), None);
        response_xform_false_stage.value.response_xform = Some(response_xform_false);

        let response_xform_true_match = expression_match("true");
        let response_xform_true =
            response_transform(None, Some("495 + 5".to_string()), Some(true), None);
        response_xform_true_stage.value.response_xform = Some(response_xform_true);

        let mg = match_group(
            typed_stage_rule(Some(response_xform_false_match), response_xform_false_stage),
            Some(vec![typed_stage_rule(
                Some(response_xform_true_match),
                response_xform_true_stage,
            )]),
        );
        let crs = client_request_stage(vec![mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let res: http::response::Response<Vec<u8>> = example_dot_com_response_builder()
            .status(http::StatusCode::NOT_FOUND)
            .body(vec![])
            .expect("Could not create the test response from example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            Some(Box::new(res)),
            PsInterpretMode::Response,
        )
        .expect("Could not interpret a valid client request");

        let response = match result.1 {
            Some(response) => response,
            None => panic!("Missing expected response"),
        };
        assert_eq!(response.status(), http::StatusCode::OK);
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_response_status_transform_else() {
        let mut response_xform_false_stage = stage_metadata();
        let mut response_xform_false_false_stage = stage_metadata();
        let mut response_xform_true_stage = stage_metadata();

        let response_xform_false_match = expression_match("false");
        let response_xform_false =
            response_transform(None, Some("196 + 6".to_string()), Some(true), None);
        response_xform_false_stage.value.response_xform = Some(response_xform_false);

        let response_xform_false_false_match = expression_match("true");
        let response_xform_false_false =
            response_transform(None, Some("196 + 4".to_string()), Some(true), None);
        response_xform_false_false_stage.value.response_xform = Some(response_xform_false_false);

        let response_xform_true_match = expression_match("true");
        let response_xform_true =
            response_transform(None, Some("196 + 5".to_string()), Some(true), None);

        response_xform_true_stage.value.response_xform = Some(response_xform_true);

        let mg = match_group(
            typed_stage_rule(Some(response_xform_false_match), response_xform_false_stage),
            Some(vec![
                typed_stage_rule(
                    Some(response_xform_false_false_match),
                    response_xform_false_false_stage,
                ),
                typed_stage_rule(Some(response_xform_true_match), response_xform_true_stage),
            ]),
        );
        let crs = client_request_stage(vec![mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let res: http::response::Response<Vec<u8>> = example_dot_com_response_builder()
            .status(http::StatusCode::NOT_FOUND)
            .body(vec![])
            .expect("Could not create the test response from example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            Some(Box::new(res)),
            PsInterpretMode::Response,
        )
        .expect("Could not interpret a valid client request");

        let response = match result.1 {
            Some(response) => response,
            None => panic!("Missing expected response"),
        };
        assert_eq!(response.status(), http::StatusCode::OK);
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_response_status_transform_else_if() {
        let mut response_xform_false_stage = stage_metadata();
        let mut response_xform_false_false_stage = stage_metadata();
        let mut response_xform_true_stage = stage_metadata();

        let response_xform_false_match = expression_match("false");
        let response_xform_false =
            response_transform(None, Some("196 + 6".to_string()), Some(true), None);
        response_xform_false_stage.value.response_xform = Some(response_xform_false);

        let response_xform_false_false_match = expression_match("false");
        let response_xform_false_false =
            response_transform(None, Some("196 + 4".to_string()), Some(true), None);
        response_xform_false_false_stage.value.response_xform = Some(response_xform_false_false);

        let response_xform_true_match = expression_match("true");
        let response_xform_true =
            response_transform(None, Some("196 + 5".to_string()), Some(true), None);

        response_xform_true_stage.value.response_xform = Some(response_xform_true);

        let mg = match_group(
            typed_stage_rule(Some(response_xform_false_match), response_xform_false_stage),
            Some(vec![
                typed_stage_rule(
                    Some(response_xform_false_false_match),
                    response_xform_false_false_stage,
                ),
                typed_stage_rule(Some(response_xform_true_match), response_xform_true_stage),
            ]),
        );
        let crs = client_request_stage(vec![mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let res: http::response::Response<Vec<u8>> = example_dot_com_response_builder()
            .status(http::StatusCode::NOT_FOUND)
            .body(vec![])
            .expect("Could not create the test response from example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            Some(Box::new(res)),
            PsInterpretMode::Response,
        )
        .expect("Could not interpret a valid client request");

        let response = match result.1 {
            Some(response) => response,
            None => panic!("Missing expected response"),
        };
        assert_eq!(response.status(), http::StatusCode::CREATED);
        assert_matches!(result.2, PsInterpretValue::MatchYes);
    }

    #[test]
    fn test_interpret_client_request_stage_response_synthetic() {
        let mut response_xform_true_stage = stage_metadata();

        let response_xform_true_match = expression_match("true");
        let response_xform_true = response_transform(
            None,
            None,
            None,
            Some(synthetic_response(
                Some(vec![
                    typed_header("X-custom1", "Custom value 1", None),
                    typed_header("X-custom2", "Custom value 2", None),
                ]),
                Some("400 + 4".to_string()),
                Some(true),
                Some("\"This \" . \"is \" . \"a \" . \"test.\"".to_string()),
                Some(true),
            )),
        );
        response_xform_true_stage.value.response_xform = Some(response_xform_true);

        let mg = match_group(
            typed_stage_rule(Some(response_xform_true_match), response_xform_true_stage),
            None,
        );
        let crs = client_request_stage(vec![mg]);

        let (mut verifier, context) = verifier();

        let result = verifier
            .visit_client_request_stage(&crs, context)
            .expect("Could not verify valid client request")
            .value
            .expect("Could not get value from verified client request");

        let value = match result {
            PsVerifierContextValue::ClientRequestStage(typed_client_request_stage) => {
                typed_client_request_stage
            }
            _ => todo!(),
        };

        let req = example_dot_com_request_builder()
            .body(vec![])
            .expect("Could not create the test request to example.com");

        let res: http::response::Response<Vec<u8>> = example_dot_com_response_builder()
            .status(http::StatusCode::NOT_FOUND)
            .body(vec![])
            .expect("Could not create the test response from example.com");

        let result = interpret_stage(
            &TypedStage::ClientRequest(value),
            &Scopes { scopes: vec![] },
            Box::new(req),
            Some(Box::new(res)),
            PsInterpretMode::Response,
        )
        .expect("Could not interpret a valid client request");

        assert_matches!(&result.2, PsInterpretValue::SyntheticResponse(r)
            if r.status() == 404 && r.body() == &"This is a test.".to_string().into_bytes() && r.headers().len() == 2);
    }
}
