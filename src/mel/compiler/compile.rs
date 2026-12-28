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

use std::collections::HashMap;
use std::sync::Arc;
use tree_sitter::{self, Node};

use crate::common::TextLocation;
use crate::mel::ast::ComparisonOperator::Eq;
use crate::mel::ast::ComparisonOperator::Gt;
use crate::mel::ast::ComparisonOperator::Gte;
use crate::mel::ast::ComparisonOperator::Lt;
use crate::mel::ast::ComparisonOperator::Lte;
use crate::mel::ast::ComparisonOperator::Ne;
use crate::mel::ast::Expr::BinaryExpr;
use crate::mel::ast::Expr::MemberAccess;
use crate::mel::ast::Expr::PrefixExpr;
use crate::mel::ast::Expr::TernaryExpr;
use crate::mel::ast::LogicOperator::{And, Or};
use crate::mel::ast::MathOperator::{Divide, Minus, Modulo, Multiply, Plus};
use crate::mel::ast::NegationOperator;
use crate::mel::ast::PrefixOperator;
use crate::mel::ast::{Argument, BinaryInfixOperator, StringConcatOperator};
use crate::mel::compiler::error::CompilerError;
use crate::mel::compiler::error::CompilerLocatableError;
use crate::mel::optimize::CompiledConstant;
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
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_expr(&self, syntax: Node, driver: &SyntaxVisitorDriver) -> SyntaxVisitorResult<T> {
        let node = syntax.named_child(0).ok_or(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })?;
        driver.visit(node, self)
    }
    fn visit_identifier(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_argument_list(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_argument(&self, syntax: Node, driver: &SyntaxVisitorDriver) -> SyntaxVisitorResult<T>;
    fn visit_string_concat_operator(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_comparison_operator(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_logic_operator(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_negation_operator(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_prefix_expr(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_math_operator(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_member_access_expr(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_binary_expr(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_ternary_expr(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_literal(&self, syntax: Node, driver: &SyntaxVisitorDriver) -> SyntaxVisitorResult<T>;
    fn visit_boolean_literal(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_number_literal(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_real_literal(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_string_literal(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<T>;
    fn visit_mel(&self, syntax: Node, driver: &SyntaxVisitorDriver) -> SyntaxVisitorResult<T>;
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
            format!("Incomplete expression at token {repr}")
        };

        CompilerLocatableError {
            error: CompilerError::SyntaxError(msg),
            location: (*en).into(),
        }
    }
}

impl SyntaxVisitor<ast::Expr<()>> for MELCompiler {
    fn visit_function_call(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        let callee = _driver.visit(walker.node(), self)?;

        walker.goto_next_sibling();

        let argument_list = match _driver.visit(walker.node(), self)? {
            Expr::ArgumentList(argument_list) => argument_list,
            t => {
                return Err(CompilerLocatableError {
                    error: CompilerError::UnexpectedExprType(
                        "ArgumentList".to_string(),
                        t.to_string(),
                    ),
                    location: syntax.into(),
                });
            }
        };

        Ok(Expr::FunctionCall(Arc::new(ast::FunctionCall::<()> {
            callee,
            arguments: (*argument_list).clone(),
            location: syntax.into(),
            aug: (),
        })))
    }

    fn visit_mel(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        if syntax.child_count() != 1 {
            return Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: syntax.into(),
            });
        }
        driver.visit(
            syntax.child(0).ok_or(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: syntax.into(),
            })?,
            self,
        )
    }

    fn visit_identifier(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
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
        Ok(Expr::Identifier(Arc::new(id)))
    }

    fn visit_argument(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        // An argument is just a wrapper around an expr!
        let mut walker = syntax.walk();
        walker.goto_first_child();

        driver.visit(walker.node(), self)
    }

    fn visit_argument_list(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();
        let mut args: Vec<Argument<()>> = vec![];
        for arg in syntax.named_children(&mut walker) {
            let expr = driver.visit(arg, self)?;
            let argument = Argument {
                expr: expr.clone(),
                aug: (),
                location: arg.into(),
            };
            args.push(argument);
        }

        Ok(Expr::ArgumentList(Arc::new(ArgumentList {
            arguments: args,
            location: syntax.into(),
            aug: (),
        })))
    }

    fn visit_string_concat_operator(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "string_concat" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Concat(StringConcatOperator {}),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_negation_operator(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "bang" {
            return Ok(Expr::PrefixExpr(Arc::new(ast::PrefixExpr {
                op: PrefixOperator::Negation(NegationOperator::Bang),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        }
        if walker.node().grammar_name() == "not" {
            return Ok(Expr::PrefixExpr(Arc::new(ast::PrefixExpr {
                op: PrefixOperator::Negation(NegationOperator::Not),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_logic_operator(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "and" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Logic(And),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "or" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Logic(Or),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_math_operator(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "plus" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Math(Plus),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "minus" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Math(Minus),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "mul" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Math(Multiply),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "div" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Math(Divide),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "modulo" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Math(Modulo),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_binary_expr(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();

        walker.goto_first_child();

        let left = driver.visit(walker.node(), self)?;
        walker.goto_next_sibling();

        let mut expr = match driver.visit(walker.node(), self)? {
            BinaryExpr(be) => (*be).clone(),
            t => {
                return Err(CompilerLocatableError {
                    error: CompilerError::UnexpectedExprType(
                        "BinaryExpr".to_string(),
                        t.to_string(),
                    ),
                    location: syntax.into(),
                });
            }
        };

        walker.goto_next_sibling();

        let right = driver.visit(walker.node(), self)?;
        expr.left = left;
        expr.right = right;
        expr.location = syntax.into();

        Ok(BinaryExpr(Arc::new(expr)))
    }

    fn visit_ternary_expr(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();

        walker.goto_first_child();

        let condition = driver.visit(walker.node(), self)?;

        walker.goto_next_sibling();

        if walker.node().grammar_name() != "ternary_question" {
            return Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: walker.node().into(),
            });
        }

        walker.goto_next_sibling();

        let yes = driver.visit(walker.node(), self)?;

        walker.goto_next_sibling();
        if walker.node().grammar_name() != "ternary_colon" {
            return Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: walker.node().into(),
            });
        }

        walker.goto_next_sibling();

        let no = driver.visit(walker.node(), self)?;

        Ok(TernaryExpr(Arc::new(ast::TernaryExpr {
            condition,
            yes,
            no,
            location: syntax.into(),
            aug: (),
        })))
    }

    fn visit_literal(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();
        walker.goto_first_child();
        driver.visit(walker.node(), self)
    }

    fn visit_boolean_literal(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let literal =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;
        if literal == "true" {
            return Ok(Expr::Constant(
                CompiledConstant::Boolean(true),
                syntax.into(),
                (),
            ));
        } else if literal == "false" {
            return Ok(Expr::Constant(
                CompiledConstant::Boolean(false),
                syntax.into(),
                (),
            ));
        }
        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_real_literal(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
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

        Ok(Expr::Constant(
            CompiledConstant::Real(number),
            syntax.into(),
            (),
        ))
    }

    fn visit_number_literal(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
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

        Ok(Expr::Constant(
            CompiledConstant::Integer(number),
            syntax.into(),
            (),
        ))
    }

    fn visit_string_literal(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let literal =
            syntax
                .utf8_text(self.source.as_bytes())
                .map_err(|_| CompilerLocatableError {
                    error: CompilerError::InvalidRange,
                    location: syntax.into(),
                })?;
        Ok(Expr::Constant(
            CompiledConstant::String(utils::strip_quotes(literal)),
            syntax.into(),
            (),
        ))
    }

    fn visit_comparison_operator(
        &self,
        syntax: Node,
        _driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();
        walker.goto_first_child();

        if walker.node().grammar_name() == "eq" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(Eq),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "lt" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(Lt),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "lte" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(Lte),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "gt" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(Gt),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "gte" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(Gte),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "ne" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(Ne),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "regex_eq" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(ast::ComparisonOperator::Re),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "ipmatch" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(ast::ComparisonOperator::IP),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        } else if walker.node().grammar_name() == "not_ipmatch" {
            return Ok(Expr::BinaryExpr(Arc::new(ast::BinaryExpr {
                left: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                op: BinaryInfixOperator::Comparison(ast::ComparisonOperator::NIP),
                right: Expr::Constant(CompiledConstant::Integer(0), syntax.into(), ()),
                aug: (),
                location: syntax.into(),
            })));
        }

        Err(CompilerLocatableError {
            error: CompilerError::BadGrammarElement,
            location: syntax.into(),
        })
    }

    fn visit_member_access_expr(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();

        walker.goto_first_child();

        let base = driver.visit(walker.node(), self)?;

        walker.goto_next_sibling();

        if walker.node().grammar_name() != "member_access" {
            return Err(CompilerLocatableError {
                error: CompilerError::BadGrammarElement,
                location: walker.node().into(),
            });
        }

        walker.goto_next_sibling();

        let member = match driver.visit(walker.node(), self)? {
            Expr::Identifier(id) => id,
            t => {
                return Err(CompilerLocatableError {
                    error: CompilerError::UnexpectedExprType(
                        "BinaryExpr".to_string(),
                        t.to_string(),
                    ),
                    location: syntax.into(),
                });
            }
        };

        Ok(MemberAccess(Arc::new(ast::MemberAccessExpression {
            base,
            member: (*member).clone(),
            oper: ast::MemberAccessOperator::MemberAccess,
            location: syntax.into(),
            aug: (),
        })))
    }

    fn visit_prefix_expr(
        &self,
        syntax: Node,
        driver: &SyntaxVisitorDriver,
    ) -> SyntaxVisitorResult<ast::Expr<()>> {
        let mut walker = syntax.walk();

        walker.goto_first_child();

        let mut expr = match driver.visit(walker.node(), self)? {
            PrefixExpr(pe) => (*pe).clone(),
            _ => {
                return Err(CompilerLocatableError {
                    error: CompilerError::BadGrammarElement,
                    location: syntax.into(),
                });
            }
        };

        walker.goto_next_sibling();

        let right = driver.visit(walker.node(), self)?;

        expr.right = right;
        expr.location = syntax.into();

        Ok(PrefixExpr(Arc::new(expr)))
    }
}

pub struct SyntaxVisitorDriver {}

impl SyntaxVisitorDriver {
    pub fn visit<T, U: SyntaxVisitor<T>>(&self, node: Node, visitor: &U) -> SyntaxVisitorResult<T> {
        type Visitor<T, U> = fn(&U, Node, &SyntaxVisitorDriver) -> SyntaxVisitorResult<T>;

        let mut hm: HashMap<String, Visitor<T, U>> = HashMap::new();

        // Register each of the appropriate visitor functions with the grammar nodes (as
        // defined by the grammar_node macro).
        ast::FunctionCall::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_function_call as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Expr::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_expr as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Mel::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_mel as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Identifier::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_identifier as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::ArgumentList::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_argument_list as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Argument::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_argument as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::LogicOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_logic_operator as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::NegationOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_negation_operator as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::PrefixExpr::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_prefix_expr as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::StringConcatOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_string_concat_operator as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::ComparisonOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_comparison_operator as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::BinaryExpr::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_binary_expr as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::MemberAccessExpression::<()>::name()
            .iter()
            .for_each(|name| {
                hm.insert(
                    name.clone(),
                    U::visit_member_access_expr as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
                );
            });
        ast::TernaryExpr::<()>::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_ternary_expr as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::MathOperator::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_math_operator as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::Literal::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_literal as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::RealLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_real_literal as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::BooleanLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_boolean_literal as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::NumberLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_number_literal as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        ast::StringLiteral::name().iter().for_each(|name| {
            hm.insert(
                name.clone(),
                U::visit_string_literal as fn(&U, Node, &Self) -> SyntaxVisitorResult<T>,
            );
        });
        // All error nodes should be handled before doing a walk.
        if node.is_error() || node.is_missing() || node.is_extra() {
            Err(CompilerLocatableError {
                error: CompilerError::NoSuchVisitor(node.grammar_name().into()),
                location: node.into(),
            })
        } else {
            match hm.get(node.grammar_name()) {
                Some(callable) => (callable)(visitor, node, self),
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
