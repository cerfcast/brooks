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

use regex::RegexBuilder;
use std::collections::HashMap;
use std::fmt::Debug;
use std::net::IpAddr;
use std::sync::Arc;
use tree_sitter::{self, Node};

use crate::common::TextLocation;
use crate::mel::ast::Expr::BinaryExpr;
use crate::mel::ast::Expr::MemberAccess;
use crate::mel::ast::Expr::PrefixExpr;
use crate::mel::ast::Expr::TernaryExpr;
use crate::mel::ast::Literal::Real;
use crate::mel::ast::Literal::{Boolean, Number};
use crate::mel::ast::LogicOperator::{And, Or};
use crate::mel::ast::MathOperator::{Divide, Minus, Modulo, Multiply, Plus};
use crate::mel::ast::NegationOperator;
use crate::mel::ast::PrefixOperator;
use crate::mel::ast::{Argument, BinaryInfixOperator, StringConcatOperator};
use crate::mel::compiler::error::CompilerError;
use crate::mel::compiler::error::CompilerLocatableError;
use crate::mel::{
    ast::{self, ArgumentList, Expr, Identifier},
    grammar::GrammarNode,
};
use crate::utils;

pub type SyntaxVisitorResult<T> = Result<T, CompilerLocatableError>;

pub trait SyntaxVisitor<T>: Sized {
    fn visit_function_call(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_error(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> CompilerLocatableError;
    fn visit_expr(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T> {
        let node = syntax.named_child(0).ok_or(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })?;
        driver.visit(node, self, context)
    }
    fn visit_identifier(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_argument_list(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_argument(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_string_concat_operator(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_comparison_operator(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_logic_operator(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_negation_operator(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_prefix_expr(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_math_operator(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_member_access_expr(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_member_access_oper(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_binary_expr(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_ternary_operator(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_ternary_expr(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_literal(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_boolean_literal(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_number_literal(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_real_literal(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_string_literal(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_regex_literal(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_ipaddress_literal(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_mel(
        &self,
        syntax: Node,
        context: T,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
}

/// A context for compilation used when visiting the parse tree.
#[derive(Default, Debug, Clone)]
pub enum MELCompilerContext {
    Expr(ast::Expr<()>),
    PrefixOperator(ast::PrefixOperator),
    BinaryOperator(ast::BinaryInfixOperator),
    TernaryOperator(ast::TernaryOperator),
    #[default]
    Empty,
}

/// Expect that the [`MELCompilerContext`] has an Expr.
#[macro_export]
macro_rules! expect_expr {
    ( $t:ident, $x:expr ) => {{
        match $x {
            $t::Expr(e) => Some(e),
            _ => None,
        }
    }};
}

pub struct MELCompiler {
    source: String,
}

impl MELCompiler {
    pub fn new(source: &str) -> Self {
        MELCompiler {
            source: source.to_string(),
        }
    }

    pub fn find_error_node<'a>(&self, en: Node<'a>) -> Option<Node<'a>> {
        if en.is_error() || en.is_missing() || en.is_extra() {
            // In the case of an error node, it is actually in the child.
            if let Some(child) = en.child(0) {
                Some(child)
            } else {
                Some(en)
            }
        } else {
            let mut walker = en.walk();
            for child in en.children(&mut walker) {
                if let Some(error_node) = self.find_error_node(child) {
                    return Some(error_node);
                }
            }
            None
        }
    }

    pub fn extract_error(&self, en: &Node) -> CompilerLocatableError {
        let error_tok = en
            .utf8_text(self.source.as_bytes())
            .or::<String>(Ok(""))
            .expect("Could not get error token");

        let repr = en
            .to_string()
            .trim_start_matches("(")
            .trim_end_matches(")")
            .to_string();

        let msg = if repr.starts_with("UNEXPECTED") {
            format!("Unexpected token {error_tok}")
        } else if repr.starts_with("MISSING") {
            let msg = repr.trim_start_matches("MISSING ");
            format!("Missing: {msg}")
        } else {
            format!("Error: {repr}")
        };

        CompilerLocatableError {
            error: CompilerError::SyntaxError(msg),
            location: (*en).into(),
        }
    }
}

impl SyntaxVisitor<MELCompilerContext> for MELCompiler {
    fn visit_function_call(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        let callee = match _driver.visit(walker.node(), self, _context.clone())? {
            MELCompilerContext::Expr(callee) => {
                Result::<Expr<()>, CompilerLocatableError>::Ok(callee)
            }
            _ => Result::<Expr<()>, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::EmptyContext,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        let argument_list = match _driver.visit(walker.node(), self, _context.clone())? {
            MELCompilerContext::Expr(ast::Expr::ArgumentList(args)) => {
                Result::<Arc<ArgumentList<()>>, CompilerLocatableError>::Ok(args)
            }
            _ => Result::<Arc<ArgumentList<()>>, CompilerLocatableError>::Err(
                CompilerLocatableError {
                    error: CompilerError::EmptyContext,
                    location: syntax.into(),
                },
            ),
        }?;

        Ok(MELCompilerContext::Expr(Expr::FunctionCall(Arc::new(
            ast::FunctionCall::<()> {
                callee: callee.clone(),
                arguments: (*argument_list).clone(),
                location: syntax.into(),
                aug: (),
            },
        ))))
    }

    fn visit_mel(
        &self,
        syntax: Node,
        context: MELCompilerContext,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        // A mel is just a wrapper. Navigate deeper.
        let mut context = context;
        for child in syntax.children(&mut syntax.walk()) {
            context = driver.visit(child, self, context)?;
        }

        Ok(context)
    }

    fn visit_identifier(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let identifier =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;
        let id = Identifier {
            identifier: identifier.to_string(),
            location: syntax.into(),
            aug: (),
        };
        Ok(MELCompilerContext::Expr(Expr::Identifier(Arc::new(id))))
    }

    fn visit_argument(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        // An argument is just a wrapper around an expr!
        let mut walker = syntax.walk();
        walker.goto_first_child();

        match _driver.visit(walker.node(), self, _context.clone())? {
            MELCompilerContext::Expr(expr) => Ok(MELCompilerContext::Expr(Expr::Argument(
                Arc::new(ast::Argument {
                    expr,
                    location: syntax.into(),
                    aug: (),
                }),
            ))),
            _ => Err(CompilerLocatableError {
                error: CompilerError::EmptyContext,
                location: syntax.into(),
            }),
        }
    }

    fn visit_argument_list(
        &self,
        syntax: Node,
        context: MELCompilerContext,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        let mut args: Vec<Argument<()>> = vec![];
        for arg in syntax.named_children(&mut walker) {
            let argument = match driver.visit(arg, self, context.clone())? {
                MELCompilerContext::Expr(Expr::Argument(arg)) => {
                    Result::<Arc<Argument<()>>, CompilerLocatableError>::Ok(arg)
                }
                _ => Result::<Arc<Argument<()>>, CompilerLocatableError>::Err(
                    CompilerLocatableError {
                        error: CompilerError::EmptyContext,
                        location: syntax.into(),
                    },
                ),
            }?;
            args.push((*argument).clone());
        }

        Ok(MELCompilerContext::Expr(Expr::ArgumentList(Arc::new(
            ArgumentList {
                arguments: args,
                location: syntax.into(),
                aug: (),
            },
        ))))
    }

    fn visit_string_concat_operator(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "string_concat" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Concat(StringConcatOperator {}),
            ));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_negation_operator(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "bang" {
            return Ok(MELCompilerContext::PrefixOperator(
                PrefixOperator::Negation(NegationOperator::Bang),
            ));
        }
        if walker.node().grammar_name() == "not" {
            return Ok(MELCompilerContext::PrefixOperator(
                PrefixOperator::Negation(NegationOperator::Not),
            ));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_logic_operator(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "and" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Logic(And),
            ));
        } else if walker.node().grammar_name() == "or" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Logic(Or),
            ));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_math_operator(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "plus" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Math(Plus),
            ));
        } else if walker.node().grammar_name() == "minus" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Math(Minus),
            ));
        } else if walker.node().grammar_name() == "mul" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Math(Multiply),
            ));
        } else if walker.node().grammar_name() == "div" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Math(Divide),
            ));
        } else if walker.node().grammar_name() == "modulo" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Math(Modulo),
            ));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_binary_expr(
        &self,
        syntax: Node,
        context: MELCompilerContext,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();

        walker.goto_first_child();

        let left = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::Expr(left) => Result::<Expr<()>, CompilerLocatableError>::Ok(left),
            _ => Result::<Expr<()>, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::EmptyContext,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        let operator = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::BinaryOperator(oper) => {
                Result::<BinaryInfixOperator, CompilerLocatableError>::Ok(oper)
            }
            _ => {
                Result::<BinaryInfixOperator, CompilerLocatableError>::Err(CompilerLocatableError {
                    error: CompilerError::EmptyContext,
                    location: syntax.into(),
                })
            }
        }?;

        walker.goto_next_sibling();

        let right = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::Expr(right) => {
                Result::<Expr<()>, CompilerLocatableError>::Ok(right)
            }
            _ => Result::<Expr<()>, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::EmptyContext,
                location: syntax.into(),
            }),
        }?;

        Ok(MELCompilerContext::Expr(BinaryExpr(Arc::new(
            ast::BinaryExpr {
                left,
                op: operator,
                right,
                location: syntax.into(),
                aug: (),
            },
        ))))
    }

    fn visit_ternary_operator(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();
        if walker.node().grammar_name() == "ternary_question" {
            return Ok(MELCompilerContext::TernaryOperator(
                ast::TernaryOperator::Question,
            ));
        } else if walker.node().grammar_name() == "ternary_colon" {
            return Ok(MELCompilerContext::TernaryOperator(
                ast::TernaryOperator::Colon,
            ));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_ternary_expr(
        &self,
        syntax: Node,
        context: MELCompilerContext,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();

        walker.goto_first_child();

        let condition = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::Expr(condition) => {
                Result::<Expr<()>, CompilerLocatableError>::Ok(condition)
            }
            _ => Result::<Expr<()>, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::EmptyContext,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::TernaryOperator(ast::TernaryOperator::Question) => {
                Result::<(), CompilerLocatableError>::Ok(())
            }
            _ => Result::<(), CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        let yes = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::Expr(yes) => Result::<Expr<()>, CompilerLocatableError>::Ok(yes),
            _ => Result::<Expr<()>, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::TernaryOperator(ast::TernaryOperator::Colon) => {
                Result::<(), CompilerLocatableError>::Ok(())
            }
            _ => Result::<(), CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        let no = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::Expr(no) => Result::<Expr<()>, CompilerLocatableError>::Ok(no),
            _ => Result::<Expr<()>, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: syntax.into(),
            }),
        }?;

        Ok(MELCompilerContext::Expr(TernaryExpr(Arc::new(
            ast::TernaryExpr {
                condition,
                yes,
                no,
                location: syntax.into(),
                aug: (),
            },
        ))))
    }

    fn visit_literal(
        &self,
        syntax: Node,
        context: MELCompilerContext,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();
        driver.visit(walker.node(), self, context)
    }

    fn visit_boolean_literal(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let literal =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;
        if literal == "true" {
            return Ok(MELCompilerContext::Expr(Expr::Literal(
                Boolean(ast::BooleanLiteral::True),
                syntax.into(),
                (),
            )));
        } else if literal == "false" {
            return Ok(MELCompilerContext::Expr(Expr::Literal(
                Boolean(ast::BooleanLiteral::False),
                syntax.into(),
                (),
            )));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_real_literal(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let literal =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;
        let number: f64 = literal.parse::<f64>().map_err(|e| CompilerLocatableError {
            error: CompilerError::BadLiteral(e.to_string()),
            location: syntax.into(),
        })?;

        Ok(MELCompilerContext::Expr(Expr::Literal(
            Real(ast::RealLiteral { literal: number }),
            syntax.into(),
            (),
        )))
    }

    fn visit_number_literal(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let literal =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;
        let number: i64 = literal.parse::<i64>().map_err(|e| CompilerLocatableError {
            error: CompilerError::BadLiteral(e.to_string()),
            location: syntax.into(),
        })?;

        Ok(MELCompilerContext::Expr(Expr::Literal(
            Number(ast::NumberLiteral { literal: number }),
            syntax.into(),
            (),
        )))
    }

    fn visit_string_literal(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let literal =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;
        Ok(MELCompilerContext::Expr(Expr::Literal(
            ast::Literal::String(ast::StringLiteral {
                literal: utils::strip_quotes(literal),
            }),
            syntax.into(),
            (),
        )))
    }

    fn visit_comparison_operator(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "eq" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::Eq),
            ));
        } else if walker.node().grammar_name() == "lt" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::Lt),
            ));
        } else if walker.node().grammar_name() == "lte" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::Lte),
            ));
        } else if walker.node().grammar_name() == "gt" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::Gt),
            ));
        } else if walker.node().grammar_name() == "gte" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::Gte),
            ));
        } else if walker.node().grammar_name() == "ne" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::Ne),
            ));
        } else if walker.node().grammar_name() == "regex_eq" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::Re),
            ));
        } else if walker.node().grammar_name() == "ipmatch" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::IP),
            ));
        } else if walker.node().grammar_name() == "not_ipmatch" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::Comparison(ast::ComparisonOperator::NIP),
            ));
        }

        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_member_access_expr(
        &self,
        syntax: Node,
        context: MELCompilerContext,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();

        walker.goto_first_child();

        let base = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::Expr(base) => Result::<Expr<()>, CompilerLocatableError>::Ok(base),
            _ => Result::<Expr<()>, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::EmptyContext,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::BinaryOperator(BinaryInfixOperator::MemberAccess(_)) => {
                Result::<(), CompilerLocatableError>::Ok(())
            }
            _ => Result::<(), CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        let member = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::Expr(ast::Expr::Identifier(id)) => {
                Result::<Arc<Identifier<()>>, CompilerLocatableError>::Ok(id)
            }
            _ => {
                Result::<Arc<Identifier<()>>, CompilerLocatableError>::Err(CompilerLocatableError {
                    error: CompilerError::EmptyContext,
                    location: syntax.into(),
                })
            }
        }?;

        Ok(MELCompilerContext::Expr(MemberAccess(Arc::new(
            ast::MemberAccessExpression {
                base,
                member: (*member).clone(),
                oper: ast::MemberAccessOperator::MemberAccess,
                location: syntax.into(),
                aug: (),
            },
        ))))
    }

    fn visit_member_access_oper(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "member_access" {
            return Ok(MELCompilerContext::BinaryOperator(
                BinaryInfixOperator::MemberAccess(ast::MemberAccessOperator::MemberAccess),
            ));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_regex_literal(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let literal =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;

        let regex = match RegexBuilder::new(&utils::strip_slashes(literal)).build() {
            Ok(regex) => regex,
            Err(e) => {
                return Err(CompilerLocatableError {
                    error: CompilerError::BadLiteral(e.to_string()),
                    location: syntax.into(),
                });
            }
        };

        Ok(MELCompilerContext::Expr(Expr::Literal(
            ast::Literal::Regex(ast::RegexLiteral { literal: regex }),
            syntax.into(),
            (),
        )))
    }

    fn visit_ipaddress_literal(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let literal =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;

        let (ip_addr_literal, nm) = if let Some(nm_index) = literal.find("/") {
            let nm_literal = literal[nm_index + 1..].to_string();
            let nm: usize = nm_literal.parse().map_err(|e| CompilerLocatableError {
                error: CompilerError::BadLiteral(format!(
                    "Could not parse netmask from {}: {}",
                    nm_literal, e
                )),
                location: syntax.into(),
            })?;

            if nm > 32 {
                return Err(CompilerLocatableError {
                    error: CompilerError::BadLiteral(format!(
                        "Netmask cannot be greater than 32 ({nm})",
                    )),
                    location: syntax.into(),
                });
            }
            (literal[0..nm_index].to_string(), Some(nm))
        } else {
            (literal.to_string(), None)
        };

        let ip_addr: IpAddr =
            ip_addr_literal
                .parse::<IpAddr>()
                .map_err(|e| CompilerLocatableError {
                    error: CompilerError::BadLiteral(e.to_string()),
                    location: syntax.into(),
                })?;

        Ok(MELCompilerContext::Expr(Expr::Literal(
            ast::Literal::IPAddress(ast::IPAddressLiteral {
                literal: ip_addr,
                nm,
            }),
            syntax.into(),
            (),
        )))
    }

    fn visit_error(
        &self,
        syntax: Node,
        _context: MELCompilerContext,
        _driver: &SyntaxVisitorDriver,
    ) -> CompilerLocatableError {
        // if the node is an error, then the error is really in the child.

        if syntax.is_error()
            && let Some(child) = syntax.child(0)
        {
            self.extract_error(&child)
        // if the node is missing, then the error is right here.
        } else if syntax.is_missing() {
            self.extract_error(&syntax)
        } else {
            CompilerLocatableError {
                error: CompilerError::SyntaxError(
                    "Unknown syntax error (couldn't get token)".to_string(),
                ),
                location: syntax.into(),
            }
        }
    }

    fn visit_prefix_expr(
        &self,
        syntax: Node,
        context: MELCompilerContext,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<MELCompilerContext> {
        let mut walker = syntax.walk();

        walker.goto_first_child();

        let operator = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::PrefixOperator(oper) => {
                Result::<PrefixOperator, CompilerLocatableError>::Ok(oper)
            }
            _ => Result::<PrefixOperator, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::EmptyContext,
                location: syntax.into(),
            }),
        }?;

        walker.goto_next_sibling();

        let right = match driver.visit(walker.node(), self, context.clone())? {
            MELCompilerContext::Expr(right) => {
                Result::<Expr<()>, CompilerLocatableError>::Ok(right)
            }
            _ => Result::<Expr<()>, CompilerLocatableError>::Err(CompilerLocatableError {
                error: CompilerError::EmptyContext,
                location: syntax.into(),
            }),
        }?;

        Ok(MELCompilerContext::Expr(PrefixExpr(Arc::new(
            ast::PrefixExpr {
                op: operator,
                right,
                location: syntax.into(),
                aug: (),
            },
        ))))
    }
}

pub struct SyntaxVisitorDriver {}

impl SyntaxVisitorDriver {
    pub fn visit<T, U: SyntaxVisitor<T>>(
        &self,
        node: Node,
        visitor: &U,
        context: T,
    ) -> SyntaxVisitorResult<T> {
        type Visitor<T, U> = fn(&U, Node, T, &SyntaxVisitorDriver) -> SyntaxVisitorResult<T>;

        let mut hm: HashMap<String, Visitor<T, U>> = HashMap::new();

        // Register each of the appropriate visitor functions with the grammar nodes (as
        // defined by the grammar_node macro).
        ast::FunctionCall::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_function_call as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Expr::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_expr as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Mel::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_mel as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Identifier::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_identifier as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::ArgumentList::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_argument_list as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Argument::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_argument as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::LogicOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_logic_operator as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::NegationOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_negation_operator as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::PrefixExpr::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_prefix_expr as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::StringConcatOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_string_concat_operator as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::ComparisonOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_comparison_operator as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::BinaryExpr::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_binary_expr as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::MemberAccessExpression::<()>::name()
            .iter()
            .for_each(|name| {
                hm.insert(
                    name.clone(),
                    U::visit_member_access_expr as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
                );
            });
        ast::MemberAccessOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_member_access_oper as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::TernaryExpr::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_ternary_expr as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::MathOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_math_operator as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::TernaryOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_ternary_operator as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Literal::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_literal as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::RealLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_real_literal as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::BooleanLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_boolean_literal as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::NumberLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_number_literal as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::StringLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_string_literal as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::RegexLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_regex_literal as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::IPAddressLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_ipaddress_literal as fn(&U, Node, _, &Self) -> SyntaxVisitorResult<T>,
            );
        });

        // Special case for errors.
        if node.is_error() || node.is_missing() || node.is_extra() {
            Err(visitor.visit_error(node, context, self))
        } else {
            match hm.get(node.grammar_name()) {
                Some(callable) => (callable)(visitor, node, context, self),
                None => Err(CompilerLocatableError {
                    error: CompilerError::NoSuchVisitor(node.grammar_name().into()),
                    location: node.into(),
                }),
            }
        }
    }
}

impl From<Node<'_>> for TextLocation {
    fn from(value: Node) -> Self {
        TextLocation {
            start: value.start_byte(),
            extent: value.end_byte() - value.start_byte(),
        }
    }
}
