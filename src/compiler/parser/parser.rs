use crate::compiler::lexer::lexer::Lexer;
use crate::compiler::lexer::token::{Token, TokenKind, Span};
use crate::compiler::parser::ast::*;
use crate::compiler::parser::error::ParseError;

/// Parser for Tetra source code
pub struct Parser<'a> {
    lexer: Lexer,
    current_token: Token,
    errors: Vec<ParseError>,
    _marker: std::marker::PhantomData<&'a str>,
}

impl<'a> Parser<'a> {
    /// Create a new parser from source code
    pub fn new(source: &'a str) -> Self {
        let mut lexer = Lexer::new(source);
        let current_token = match lexer.next_token() {
            Ok(Some(token)) => token,
            Ok(None) => {
                // Create EOF token if lexer returns None
                Token::new(TokenKind::_EOF, Span::new(0, 0, source.len()))
            },
            Err(_) => {
                // Create EOF token if lexer fails
                Token::new(TokenKind::_EOF, Span::new(0, 0, source.len()))
            }
        };
        
        Self {
            lexer,
            current_token,
            errors: Vec::new(),
            _marker: std::marker::PhantomData,
        }
    }

    /// Parse the entire program
    pub fn parse_program(&mut self) -> Result<Program, Vec<ParseError>> {
        let mut items = Vec::new();
        
        while !self.check(TokenKind::_EOF) {
            match self.parse_item() {
                Ok(item) => items.push(item),
                Err(e) => {
                    self.errors.push(e);
                    self.synchronize(); // Try to recover from error
                }
            }
        }
        
        if self.errors.is_empty() {
            Ok(Program { items })
        } else {
            Err(self.errors.clone())
        }
    }

    /// Parse a top-level item
    fn parse_item(&mut self) -> Result<Node<Item>, ParseError> {
        let start_span = self.current_token.span.clone();
        
        // Check for visibility modifiers
        let visibility = if self.check(TokenKind::KwPub) {
            self.advance();
            Visibility::Public
        } else {
            Visibility::Private
        };

        // Parse different kinds of items
        let item = match self.current_token.kind {
            TokenKind::KwModule => self.parse_module()?,
            TokenKind::KwImport => self.parse_import()?,
            TokenKind::KwFn => self.parse_function(visibility)?,
            TokenKind::KwStruct | TokenKind::StructAtPhase(_) => self.parse_struct_with_visibility(visibility)?,
            TokenKind::KwEnum => self.parse_enum(visibility)?,
            TokenKind::KwImpl => self.parse_impl()?,
            TokenKind::KwConst => self.parse_const(visibility)?,
            TokenKind::KwUse => self.parse_use()?,
            TokenKind::KwTransition => self.parse_transition()?,
            _ => {
                return Err(ParseError::UnexpectedToken {
                    expected: vec![
                        "module".to_string(),
                        "import".to_string(),
                        "fn".to_string(),
                        "struct".to_string(),
                        "enum".to_string(),
                        "impl".to_string(),
                        "const".to_string(),
                        "use".to_string(),
                        "transition".to_string(),
                    ],
                    found: format!("{:?}", self.current_token.kind),
                    span: self.current_token.span.clone(),
                });
            }
        };

        Ok(Node::new(item, start_span))
    }

    /// Parse a module declaration
    fn parse_module(&mut self) -> Result<Item, ParseError> {
        self.expect(TokenKind::KwModule)?;
        let name = self.parse_identifier()?;
        self.expect(TokenKind::Semi)?;
        
        // For now, we'll just create an empty module
        // In a full implementation, we'd parse the module body
        Ok(Item::Module(ModuleDecl {
            name,
            items: vec![],
        }))
    }

    /// Parse an import declaration
    fn parse_import(&mut self) -> Result<Item, ParseError> {
        self.expect(TokenKind::KwImport)?;
        
        let mut path = Vec::new();
        
        // Parse path segments
        loop {
            let ident = self.parse_identifier()?;
            path.push(ident);
            
            if !self.check(TokenKind::ColonColon) {
                break;
            }
            
            self.advance(); // consume ::
        }
        
        // No alias support in this version
        self.expect(TokenKind::Semi)?;
        
        Ok(Item::Import(ImportDecl { path, alias: None }))
    }

    /// Parse a function declaration
    fn parse_function(&mut self, visibility: Visibility) -> Result<Item, ParseError> {
        self.expect(TokenKind::KwFn)?;
        let name = self.parse_identifier()?;
        
        // Parse generic type parameters if they exist
        let generic_params = if self.check(TokenKind::Lt) {
            self.parse_generic_params()?
        } else {
            Vec::new()
        };
        
        self.expect(TokenKind::LParen)?;
        let params = self.parse_parameters()?;
        self.expect(TokenKind::RParen)?;
        
        // Optional return type
        let return_type = if self.check(TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        
        // Optional requires clause (4D-specific): `requires Phase4D`
        let requires = if self.check(TokenKind::KwRequires) {
            Some(self.parse_requires_clause()?)
        } else {
            None
        };
        
        let body = self.parse_block()?;
        
        Ok(Item::Fn(FnDecl {
            name,
            generic_params,
            params,
            return_type,
            body,
            visibility,
            requires,
        }))
    }
    
    /// Parse a requires clause: `requires Phase4D` or `requires (Phase4D, Send)`
    fn parse_requires_clause(&mut self) -> Result<RequiresClause, ParseError> {
        self.expect(TokenKind::KwRequires)?;
        
        let mut requirements = Vec::new();
        
        // Check for parenthesized list: requires (A, B, C)
        if self.check(TokenKind::LParen) {
            self.advance(); // consume '('
            loop {
                requirements.push(self.parse_identifier()?);
                if !self.check(TokenKind::Comma) {
                    break;
                }
                self.advance(); // consume ','
            }
            self.expect(TokenKind::RParen)?;
        } else {
            // Single requirement: requires Phase4D
            requirements.push(self.parse_identifier()?);
        }
        
        Ok(RequiresClause { requirements })
    }

    /// Parse a struct declaration with visibility
    fn parse_struct_with_visibility(&mut self, visibility: Visibility) -> Result<Item, ParseError> {
        // Check for phase annotation - if we have StructAtPhase, we don't expect KwStruct first
        let (name, phase, generic_params) = if matches!(self.current_token.kind, TokenKind::StructAtPhase(_)) {
            // Handle struct@Phase(n) syntax
            let phase_num = match self.current_token.kind {
                TokenKind::StructAtPhase(num) => num,
                _ => unreachable!(),
            };
            self.advance();
            let name = self.parse_identifier()?;
            
            // Parse generic type parameters if they exist
            let generic_params = if self.check(TokenKind::Lt) {
                self.parse_generic_params()?
            } else {
                Vec::new()
            };
            
            let phase = PhaseId::Single(phase_num);
            // Validate the phase
            if let Err(msg) = phase.validate() {
                self.errors.push(ParseError::SyntaxError {
                    message: format!("Invalid phase in struct@Phase: {}", msg),
                    span: self.current_token.span.clone(),
                });
            }
            (name, Some(phase), generic_params)
        } else {
            // Regular struct - expect KwStruct first
            self.expect(TokenKind::KwStruct)?;
            let name = self.parse_identifier()?;
            
            // Parse generic type parameters if they exist
            let generic_params = if self.check(TokenKind::Lt) {
                self.parse_generic_params()?
            } else {
                Vec::new()
            };
            
            (name, None, generic_params)
        };
        
        self.expect(TokenKind::LBrace)?;
        
        let mut fields = Vec::new();
        while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
            fields.push(self.parse_field()?);
            
            // Optional comma
            if self.check(TokenKind::Comma) {
                self.advance();
            }
        }
        
        self.expect(TokenKind::RBrace)?;
        self.expect(TokenKind::Semi)?; // struct declarations end with semicolon
        
        Ok(Item::Struct(StructDecl {
            name,
            generic_params,
            phase,
            fields,
            visibility,
        }))
    }

    /// Parse a field declaration
    fn parse_field(&mut self) -> Result<Node<FieldDecl>, ParseError> {
        let start_span = self.current_token.span.clone();
        
        // Optional visibility
        let visibility = if self.check(TokenKind::KwPub) {
            self.advance();
            Visibility::Public
        } else {
            Visibility::Private
        };
        
        let name = self.parse_identifier()?;
        self.expect(TokenKind::Colon)?;
        let typ = self.parse_type()?;
        
        Ok(Node::new(FieldDecl {
            name,
            typ,
            visibility,
        }, start_span))
    }

    /// Parse an enum declaration.
    fn parse_enum(&mut self, visibility: Visibility) -> Result<Item, ParseError> {
        self.expect(TokenKind::KwEnum)?;
        let name = self.parse_identifier()?;
        let generic_params = if self.check(TokenKind::Lt) {
            self.parse_generic_params()?
        } else {
            Vec::new()
        };
        self.expect(TokenKind::LBrace)?;
        let mut variants = Vec::new();
        while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
            let start_span = self.current_token.span.clone();
            let vname = self.parse_identifier()?;
            let variant = if self.check(TokenKind::LParen) {
                self.advance();
                let mut types = Vec::new();
                if !self.check(TokenKind::RParen) {
                    loop {
                        types.push(self.parse_type()?);
                        if !self.check(TokenKind::Comma) {
                            break;
                        }
                        self.advance();
                        if self.check(TokenKind::RParen) {
                            break;
                        }
                    }
                }
                self.expect(TokenKind::RParen)?;
                EnumVariant::Tuple(vname, types)
            } else if self.check(TokenKind::LBrace) {
                self.advance();
                let mut fields = Vec::new();
                while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
                    fields.push(self.parse_field()?);
                    if self.check(TokenKind::Comma) {
                        self.advance();
                    }
                }
                self.expect(TokenKind::RBrace)?;
                EnumVariant::Struct(vname, fields)
            } else {
                EnumVariant::Simple(vname)
            };
            variants.push(Node::new(variant, start_span));
            if self.check(TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RBrace)?;
        if self.check(TokenKind::Semi) {
            self.advance();
        }
        Ok(Item::Enum(EnumDecl {
            name,
            generic_params,
            variants,
            visibility,
        }))
    }

    /// Parse a constant declaration.
    fn parse_const(&mut self, visibility: Visibility) -> Result<Item, ParseError> {
        self.expect(TokenKind::KwConst)?;
        let name = self.parse_identifier()?;
        let typ = if self.check(TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Equal)?;
        let value = self.parse_expression()?;
        self.expect(TokenKind::Semi)?;
        Ok(Item::Const(ConstDecl {
            name,
            typ,
            value,
            visibility,
        }))
    }

    /// Parse an impl block.
    fn parse_impl(&mut self) -> Result<Item, ParseError> {
        self.expect(TokenKind::KwImpl)?;
        let first = self.parse_identifier()?;
        let (trait_name, type_name) = if self.check(TokenKind::KwFor) {
            self.advance();
            let type_name = self.parse_identifier()?;
            (Some(first), type_name)
        } else {
            (None, first)
        };
        self.expect(TokenKind::LBrace)?;
        let mut items = Vec::new();
        while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
            let start_span = self.current_token.span.clone();
            let visibility = if self.check(TokenKind::KwPub) {
                self.advance();
                Visibility::Public
            } else {
                Visibility::Private
            };
            let item = match self.current_token.kind {
                TokenKind::KwFn => match self.parse_function(visibility)? {
                    Item::Fn(f) => ImplItem::Fn(f),
                    _ => unreachable!(),
                },
                TokenKind::KwConst => match self.parse_const(visibility)? {
                    Item::Const(c) => ImplItem::Const(c),
                    _ => unreachable!(),
                },
                _ => {
                    return Err(ParseError::UnexpectedToken {
                        expected: vec!["fn".to_string(), "const".to_string()],
                        found: format!("{:?}", self.current_token.kind),
                        span: self.current_token.span.clone(),
                    });
                }
            };
            items.push(Node::new(item, start_span));
        }
        self.expect(TokenKind::RBrace)?;
        Ok(Item::Impl(ImplDecl {
            trait_name,
            type_name,
            items,
        }))
    }

    /// Parse a use declaration.
    fn parse_use(&mut self) -> Result<Item, ParseError> {
        self.expect(TokenKind::KwUse)?;
        let mut path = Vec::new();
        let mut items = None;
        loop {
            path.push(self.parse_identifier()?);
            if !self.check(TokenKind::ColonColon) {
                break;
            }
            self.advance();
            if self.check(TokenKind::LBrace) {
                self.advance();
                let mut list = Vec::new();
                while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
                    if self.check(TokenKind::Star) {
                        self.advance();
                        list.push(UseItem::Star);
                    } else if let TokenKind::Identifier(ref n) = self.current_token.kind {
                        if n == "self" {
                            self.advance();
                            list.push(UseItem::Self_);
                        } else {
                            let id = self.parse_identifier()?;
                            list.push(UseItem::Name(id));
                        }
                    } else {
                        return Err(ParseError::UnexpectedToken {
                            expected: vec!["identifier".to_string(), "*".to_string()],
                            found: format!("{:?}", self.current_token.kind),
                            span: self.current_token.span.clone(),
                        });
                    }
                    if self.check(TokenKind::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::RBrace)?;
                items = Some(list);
                break;
            }
        }
        self.expect(TokenKind::Semi)?;
        Ok(Item::Use(UseDecl { path, items }))
    }

    /// Parse a transition declaration
    fn parse_transition(&mut self) -> Result<Item, ParseError> {
        self.expect(TokenKind::KwTransition)?;
        let name = self.parse_identifier()?;
        
        // Parse phase annotation - could be @Phase(n) or PhaseAnnotation(n)
        let from_phase = match self.current_token.kind {
            TokenKind::PhaseAnnotation(n) => {
                let phase = PhaseId::Single(n);
                self.advance(); // consume PhaseAnnotation
                phase
            },
            TokenKind::At => {
                self.advance(); // consume @
                self.parse_phase_id()?
            },
            _ => {
                return Err(ParseError::UnexpectedToken {
                    expected: vec!["@".to_string(), "PhaseAnnotation".to_string()],
                    found: format!("{:?}", self.current_token.kind),
                    span: self.current_token.span.clone(),
                });
            }
        };
        
        // Parse arrow and target phase
        self.expect(TokenKind::Arrow)?;
        let to_phase = self.parse_phase_id_after_arrow()?;
        
        // Parse parameters
        self.expect(TokenKind::LParen)?;
        let params = self.parse_parameters()?;
        self.expect(TokenKind::RParen)?;
        
        // Optional return type
        let return_type = if self.check(TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        
        // Validate that the from and to phases form a valid transition
        let transition_span = self.current_token.span.clone();
        match (&from_phase, &to_phase) {
            (PhaseId::Single(from), PhaseId::Single(to)) if from == to => {
                self.errors.push(ParseError::SyntaxError {
                    message: format!(
                        "Transition '{}' has identical source and target phase {}, which is a no-op",
                        name.name,
                        from
                    ),
                    span: transition_span,
                });
            },
            (PhaseId::Range(fs, fe), PhaseId::Single(to))
            | (PhaseId::Single(to), PhaseId::Range(fs, fe))
                if *fs <= *to && *to <= *fe => {
                self.errors.push(ParseError::SyntaxError {
                    message: format!(
                        "Transition '{}' target phase {} lies within source range {}..{}", 
                        name.name,
                        to,
                        fs,
                        fe
                    ),
                    span: transition_span,
                });
            },
            (PhaseId::Range(fs, fe), PhaseId::Range(ts, te))
                if fs <= te && ts <= fe => {
                self.errors.push(ParseError::SyntaxError {
                    message: format!(
                        "Transition '{}' has overlapping phase ranges ({}..{} vs {}..{})",
                        name.name,
                        fs,
                        fe,
                        ts,
                        te
                    ),
                    span: transition_span,
                });
            },
            _ => {}
        }
        
        let body = self.parse_block()?;
        
        Ok(Item::Transition(TransitionDecl {
            name,
            from_phase,
            to_phase,
            params,
            return_type,
            body,
        }))
    }

    /// Parse phase identifier (@Phase(n) or @Phase(n..m))
    fn parse_phase_id(&mut self) -> Result<PhaseId, ParseError> {
        let start_span = self.current_token.span.clone();
        self.expect(TokenKind::At)?;
        self.expect(TokenKind::KwPhase)?;
        self.expect(TokenKind::LParen)?;
        
        let start_val = self.parse_integer()? as u32;
        
        let phase_id = if self.check(TokenKind::Dot) {
            self.advance(); // consume first dot
            if self.check(TokenKind::Dot) {
                self.advance(); // consume second dot
                let end_val = self.parse_integer()? as u32;
                PhaseId::Range(start_val, end_val)
            } else {
                return Err(ParseError::SyntaxError {
                    message: format!(
                        "Invalid phase range syntax: expected '..' after {}, found single '.'", 
                        start_val
                    ),
                    span: start_span,
                });
            }
        } else {
            PhaseId::Single(start_val)
        };
        
        // Validate the parsed phase id
        if let Err(msg) = phase_id.validate() {
            return Err(ParseError::SyntaxError {
                message: format!("Invalid phase: {}", msg),
                span: start_span,
            });
        }
        
        self.expect(TokenKind::RParen)?;
        Ok(phase_id)
    }
    
    /// Parse phase identifier after arrow (Phase(n) without @ or @Phase(n) with @)
    fn parse_phase_id_after_arrow(&mut self) -> Result<PhaseId, ParseError> {
        let start_span = self.current_token.span.clone();

        let phase_id = match self.current_token.kind.clone() {
            TokenKind::Identifier(ref name) if name == "Phase" => {
                self.advance(); // consume "Phase"
                self.expect(TokenKind::LParen)?;

                let start_val = self.parse_integer()? as u32;

                let phase_id = if self.check(TokenKind::Dot) {
                    self.advance(); // consume first dot
                    if self.check(TokenKind::Dot) {
                        self.advance(); // consume second dot
                        let end_val = self.parse_integer()? as u32;
                        PhaseId::Range(start_val, end_val)
                    } else {
                        return Err(ParseError::SyntaxError {
                            message: format!(
                                "Invalid phase range syntax: expected '..' after {}, found single '.'",
                                start_val
                            ),
                            span: start_span,
                        });
                    }
                } else {
                    PhaseId::Single(start_val)
                };

                self.expect(TokenKind::RParen)?;
                phase_id
            },
            TokenKind::PhaseAnnotation(n) => {
                self.advance(); // consume PhaseAnnotation
                PhaseId::Single(n)
            },
            TokenKind::At => {
                self.advance(); // consume @
                // Now parse @Phase(n..m) after arrow
                self.parse_phase_id()?
            },
            _ => {
                return Err(ParseError::UnexpectedToken {
                    expected: vec![
                        "Phase".to_string(),
                        "PhaseAnnotation".to_string(),
                        "@".to_string(),
                    ],
                    found: format!("{:?}", self.current_token.kind),
                    span: self.current_token.span.clone(),
                });
            }
        };
        
        // Validate the parsed phase id
        if let Err(msg) = phase_id.validate() {
            return Err(ParseError::SyntaxError {
                message: format!("Invalid phase in transition: {}", msg),
                span: start_span,
            });
        }

        Ok(phase_id)
    }

    /// Parse generic type parameters with constraints
    fn parse_generic_params(&mut self) -> Result<Vec<Node<GenericParam>>, ParseError> {
        self.expect(TokenKind::Lt)?; // consume '<'
        
        let mut params = Vec::new();
        loop {
            let start_span = self.current_token.span.clone();
            let name = self.parse_identifier()?;
            
            let mut constraints = Vec::new();
            // Check for constraints
            if self.check(TokenKind::Colon) {
                self.advance(); // consume ':'
                
                // Parse constraint identifiers
                while let TokenKind::Identifier(_) = self.current_token.kind.clone() {
                    let trait_name = self.parse_identifier()?;
                    let constraint_span = trait_name.span.clone();
                    constraints.push(Node::new(
                        TypeConstraint::new(trait_name, constraint_span.clone()),
                        constraint_span
                    ));
                    
                    // Check for '+' to see if there are more constraints
                    if self.check(TokenKind::Plus) {
                        self.advance(); // consume '+'
                    } else {
                        break;
                    }
                }
            }

            params.push(Node::new(GenericParam {
                name,
                constraints,
            }, start_span));
            
            if !self.check(TokenKind::Comma) {
                break;
            }
            self.advance(); // consume comma
        }
        
        self.expect(TokenKind::Gt)?; // consume '>'
        Ok(params)
    }

    /// Parse function parameters
    fn parse_parameters(&mut self) -> Result<Vec<Node<Param>>, ParseError> {
        let mut params = Vec::new();
        
        if !self.check(TokenKind::RParen) {
            loop {
                let start_span = self.current_token.span.clone();
                
                let mutable = if self.check(TokenKind::KwMut) {
                    self.advance();
                    true
                } else {
                    false
                };
                
                let name = self.parse_identifier()?;
                self.expect(TokenKind::Colon)?;
                let typ = self.parse_type()?;
                
                params.push(Node::new(Param {
                    name,
                    typ,
                    mutable,
                }, start_span));
                
                if !self.check(TokenKind::Comma) {
                    break;
                }
                self.advance(); // consume comma
            }
        }
        
        Ok(params)
    }

    /// Parse a block of statements
    fn parse_block(&mut self) -> Result<Node<Block>, ParseError> {
        let start_span = self.current_token.span.clone();
        self.expect(TokenKind::LBrace)?;
        
        let mut stmts = Vec::new();
        while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
            stmts.push(self.parse_statement()?);
        }
        
        self.expect(TokenKind::RBrace)?;
        
        Ok(Node::new(Block { stmts }, start_span))
    }

    /// Parse a statement
    fn parse_statement(&mut self) -> Result<Node<Stmt>, ParseError> {
        let start_span = self.current_token.span.clone();
        
        let stmt = match self.current_token.kind {
            TokenKind::KwLet => self.parse_let_stmt()?,
            TokenKind::KwReturn => self.parse_return_stmt()?,
            TokenKind::KwBreak => {
                self.advance();
                // Check for @Phase(n): break@Phase(n)
                if self.check(TokenKind::At) || matches!(self.current_token.kind, TokenKind::PhaseAnnotation(_)) {
                    let target = self.parse_phase_id_in_expression()?;
                    self.expect(TokenKind::Semi)?;
                    return Ok(Node::new(Stmt::JumpPhase(JumpPhaseStmt {
                        target_phase: target,
                        condition: None,
                    }), start_span));
                }
                self.expect(TokenKind::Semi)?;
                Stmt::Break
            },
            TokenKind::KwContinue => {
                self.advance();
                // Check for @Phase(n): continue@Phase(n)
                if self.check(TokenKind::At) || matches!(self.current_token.kind, TokenKind::PhaseAnnotation(_)) {
                    let target = self.parse_phase_id_in_expression()?;
                    self.expect(TokenKind::Semi)?;
                    return Ok(Node::new(Stmt::ContinuePhase(ContinuePhaseStmt {
                        target_phase: target,
                    }), start_span));
                }
                self.expect(TokenKind::Semi)?;
                Stmt::Continue
            },
            TokenKind::KwIf => self.parse_if_stmt()?,
            TokenKind::KwLoop => self.parse_loop_stmt()?,
            TokenKind::KwWhile => self.parse_while_stmt()?,
            TokenKind::KwFor => self.parse_for_stmt()?,
            TokenKind::KwJump => {
                // jump@Phase(n)
                self.parse_jump_phase_stmt()?
            },
            TokenKind::FoldKw => {
                // fold(expr, Phase(n))
                self.parse_fold_phase_stmt()?
            },
            TokenKind::UnfoldKw => {
                // unfold(expr)
                self.parse_unfold_phase_stmt()?
            },
            _ => {
                // Expression statement
                let expr = self.parse_expression()?;
                self.expect(TokenKind::Semi)?;
                Stmt::Expr(expr)
            }
        };
        
        Ok(Node::new(stmt, start_span))
    }
    
    /// Parse a jump@Phase(n) statement
    fn parse_jump_phase_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::KwJump)?;
        let target_phase = self.parse_phase_id_in_expression()?;
        let condition = if self.check(TokenKind::KwIf) {
            self.advance();
            self.expect(TokenKind::LParen)?;
            let cond = self.parse_expression()?;
            self.expect(TokenKind::RParen)?;
            Some(cond)
        } else {
            None
        };
        self.expect(TokenKind::Semi)?;
        Ok(Stmt::JumpPhase(JumpPhaseStmt {
            target_phase,
            condition,
        }))
    }
    
    /// Parse a fold_phase statement: `fold_phase(data, Phase(0..2));`
    fn parse_fold_phase_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::FoldKw)?;
        self.expect(TokenKind::LParen)?;
        let source = self.parse_expression()?;
        self.expect(TokenKind::Comma)?;
        let target_phase = self.parse_phase_id_in_expression()?;
        self.expect(TokenKind::RParen)?;
        self.expect(TokenKind::Semi)?;
        Ok(Stmt::FoldPhase(FoldPhaseStmt {
            source,
            target_phase,
        }))
    }
    
    /// Parse an unfold_phase statement: `let x = unfold_phase(folded);`
    fn parse_unfold_phase_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::UnfoldKw)?;
        self.expect(TokenKind::LParen)?;
        let folded_expr = self.parse_expression()?;
        self.expect(TokenKind::RParen)?;
        self.expect(TokenKind::Semi)?;
        Ok(Stmt::UnfoldPhase(UnfoldPhaseStmt {
            folded_expr,
            target_var: None,
        }))
    }

    /// Parse a let statement
    fn parse_let_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::KwLet)?;
        
        let mutable = if self.check(TokenKind::KwMut) {
            self.advance();
            true
        } else {
            false
        };
        
        let name = self.parse_identifier()?;
        
        let typ = if self.check(TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        
        self.expect(TokenKind::Equal)?;
        let value = self.parse_expression()?;
        self.expect(TokenKind::Semi)?;
        
        Ok(Stmt::Let(LetStmt {
            name,
            typ,
            value,
            mutable,
        }))
    }

    /// Parse a return statement
    fn parse_return_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::KwReturn)?;
        
        let expr = if self.check(TokenKind::Semi) {
            None
        } else {
            let expr = self.parse_expression()?;
            Some(expr)
        };
        
        self.expect(TokenKind::Semi)?;
        Ok(Stmt::Return(expr))
    }

    /// Parse an if statement
    fn parse_if_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::KwIf)?;
        self.expect(TokenKind::LParen)?;
        let condition = self.parse_expression()?;
        self.expect(TokenKind::RParen)?;
        let then_block = self.parse_block()?.node;
        
        // Collect `else if` chains, followed by an optional final `else`
        let mut elifs = Vec::new();
        let mut else_block = None;
        while self.check(TokenKind::KwElse) {
            self.advance();
            if self.check(TokenKind::KwIf) {
                // else if branch
                self.advance();
                self.expect(TokenKind::LParen)?;
                let elif_condition = self.parse_expression()?;
                self.expect(TokenKind::RParen)?;
                let elif_block = self.parse_block()?.node;
                elifs.push((elif_condition, elif_block));
            } else {
                // final else branch
                else_block = Some(self.parse_block()?.node);
                break;
            }
        }
        
        Ok(Stmt::If(IfStmt {
            condition,
            then_block,
            else_block,
            elifs,
        }))
    }

    /// Parse a loop statement
    fn parse_loop_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::KwLoop)?;
        let body = self.parse_block()?;
        Ok(Stmt::Loop(body))
    }

    /// Parse a while statement
    fn parse_while_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::KwWhile)?;
        self.expect(TokenKind::LParen)?;
        let condition = self.parse_expression()?;
        self.expect(TokenKind::RParen)?;
        let body = self.parse_block()?;
        Ok(Stmt::While(condition, body))
    }

    /// Parse a for statement
    fn parse_for_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::KwFor)?;
        self.expect(TokenKind::LParen)?;
        let name = self.parse_identifier()?;
        // Accept the conventional `for (item in collection)` form even though
        // `in` is currently lexed as an identifier rather than a keyword.
        if let TokenKind::Identifier(word) = &self.current_token.kind {
            if word == "in" {
                self.advance();
            }
        }
        let iterator = self.parse_expression()?;
        self.expect(TokenKind::RParen)?;
        let body = self.parse_block()?;
        Ok(Stmt::For(name, iterator, body))
    }

    /// Parse an expression
    fn parse_expression(&mut self) -> Result<Node<Expr>, ParseError> {
        self.parse_assignment()
    }

    /// Parse assignment expression (lowest precedence)
    fn parse_assignment(&mut self) -> Result<Node<Expr>, ParseError> {
        let left = self.parse_or()?;
        
        if self.check(TokenKind::Equal) {
            self.advance();
            let right = self.parse_assignment()?;
            // In a real implementation, this would be handled differently
            // For now, we'll treat it as a binary operation
            let span = left.span.clone();
            Ok(Node::new(Expr::Binary(
                BinOp::Assign,
                Box::new(left),
                Box::new(right),
            ), span))
        } else {
            Ok(left)
        }
    }

    /// Parse logical OR expression
    fn parse_or(&mut self) -> Result<Node<Expr>, ParseError> {
        let mut expr = self.parse_and()?;
        
        while self.check(TokenKind::PipePipe) {
            self.advance();
            let right = self.parse_and()?;

            let span = expr.span.clone();
            expr = Node::new(Expr::Binary(
                BinOp::Or,

                Box::new(expr),
                Box::new(right),
            ), span);
        }
        
        Ok(expr)
    }

    /// Parse logical AND expression
    fn parse_and(&mut self) -> Result<Node<Expr>, ParseError> {
        let mut expr = self.parse_equality()?;
        
        while self.check(TokenKind::AmpAmp) {
            self.advance();
                        let right = self.parse_equality()?;

                        let span = expr.span.clone();
                        expr = Node::new(Expr::Binary(
                            BinOp::And,
                Box::new(expr),
                Box::new(right),
            ), span);
        }
        
        Ok(expr)
    }

    /// Parse equality expression
    fn parse_equality(&mut self) -> Result<Node<Expr>, ParseError> {
        let mut expr = self.parse_comparison()?;
        
        loop {
            let op = match self.current_token.kind {
                TokenKind::EqualEqual => BinOp::Eq,
                TokenKind::BangEqual => BinOp::Ne,
                _ => break,
            };
            
            self.advance();
                        let right = self.parse_comparison()?;

                        let span = expr.span.clone();
                        expr = Node::new(Expr::Binary(
                            op,
                Box::new(expr),
                Box::new(right),
            ), span);
        }
        
        Ok(expr)
    }

    /// Parse comparison expression
    fn parse_comparison(&mut self) -> Result<Node<Expr>, ParseError> {
        let mut expr = self.parse_term()?;
        
        loop {
            let op = match self.current_token.kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEqual => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEqual => BinOp::Ge,
                _ => break,
            };
            
            let span = expr.span.clone();
            self.advance();
            let right = self.parse_term()?;
            expr = Node::new(Expr::Binary(op, Box::new(expr), Box::new(right)), span);
        }
        
        Ok(expr)
    }

    /// Parse term expression (+, -)
    fn parse_term(&mut self) -> Result<Node<Expr>, ParseError> {
        let mut expr = self.parse_factor()?;
        
        loop {
            let op = match self.current_token.kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            
            let span = expr.span.clone();
            self.advance();
            let right = self.parse_factor()?;
            expr = Node::new(Expr::Binary(op, Box::new(expr), Box::new(right)), span);
        }
        
        Ok(expr)
    }

    /// Parse factor expression (*, /, %)
    fn parse_factor(&mut self) -> Result<Node<Expr>, ParseError> {
        let mut expr = self.parse_unary()?;
        
        loop {
            let op = match self.current_token.kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Rem,
                _ => break,
            };
            
                        let span = expr.span.clone();
            self.advance();
            let right = self.parse_unary()?;
            expr = Node::new(Expr::Binary(op, Box::new(expr), Box::new(right)), span);
        
        }
        
        Ok(expr)
    }

    /// Parse unary expression (!, -, +)
    fn parse_unary(&mut self) -> Result<Node<Expr>, ParseError> {
        if matches!(self.current_token.kind, 
            TokenKind::Bang | TokenKind::Minus | TokenKind::Plus) {
            
            let op = match self.current_token.kind {
                TokenKind::Bang => UnOp::Not,
                TokenKind::Minus => UnOp::Neg,
                TokenKind::Plus => {
                    // Positive sign is typically ignored
                    self.advance();
                    return self.parse_unary();
                },
                _ => unreachable!(),
            };
            
            self.advance();
            let expr = self.parse_unary()?;
            let span = expr.span.clone();
            Ok(Node::new(Expr::Unary(op, Box::new(expr)), span))
        } else {
            self.parse_call()
        }
    }

    /// Parse `{ field: expr, ... }` for a struct or enum struct-variant literal.
    fn parse_struct_literal_fields(
        &mut self,
    ) -> Result<Vec<(Ident, Node<Expr>)>, ParseError> {
        self.expect(TokenKind::LBrace)?;
        let mut fields = Vec::new();
        while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
            let field_name = self.parse_identifier()?;
            self.expect(TokenKind::Colon)?;
            let value = self.parse_expression()?;
            fields.push((field_name, value));
            if self.check(TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RBrace)?;
        Ok(fields)
    }

    /// Parse `{ field, field: pattern, ... }` for struct-like patterns.
    fn parse_struct_pattern_fields(
        &mut self,
    ) -> Result<Vec<(Ident, Option<Node<Pattern>>)>, ParseError> {
        self.expect(TokenKind::LBrace)?;
        let mut fields = Vec::new();
        while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
            let field_name = self.parse_identifier()?;
            let pattern = if self.check(TokenKind::Colon) {
                self.advance();
                Some(self.parse_pattern()?)
            } else {
                None
            };
            fields.push((field_name, pattern));
            if self.check(TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RBrace)?;
        Ok(fields)
    }

    /// Parse call expression and postfix operations.
    fn parse_call(&mut self) -> Result<Node<Expr>, ParseError> {
        let mut expr = self.parse_primary()?;
        
        // Parse function calls, field access, phase transitions, etc.
        loop {
            if self.check(TokenKind::LParen) {
                // Function call
                expr = self.parse_function_call(expr)?;
            } else if self.check(TokenKind::Dot) {
                // Field access or tuple field access (`expr.0`)
                self.advance();
                let span = expr.span.clone();
                if let TokenKind::Integer(n) = self.current_token.kind.clone() {
                    self.advance();
                    expr = Node::new(Expr::TupleFieldAccess(
                        Box::new(expr),
                        n as usize,
                    ), span);
                } else {
                    let field = self.parse_identifier()?;
                    if self.check(TokenKind::LParen) {
                        self.advance();
                        let mut args = Vec::new();
                        if !self.check(TokenKind::RParen) {
                            loop {
                                args.push(self.parse_expression()?);
                                if !self.check(TokenKind::Comma) {
                                    break;
                                }
                                self.advance();
                            }
                        }
                        self.expect(TokenKind::RParen)?;
                        expr = Node::new(Expr::MethodCall(
                            Box::new(expr),
                            field,
                            args,
                        ), span);
                    } else {
                        expr = Node::new(Expr::FieldAccess(
                            Box::new(expr),
                            field,
                        ), span);
                    }
                }
            } else if self.check(TokenKind::LBracket) {
                // Array indexing
                expr = self.parse_indexing(expr)?;
            } else if self.check(TokenKind::Bang) {
                // Macro invocation: identifier!(args)
                self.advance(); // consume '!'
                expr = self.parse_function_call(expr)?;
            } else if self.check(TokenKind::LBrace) {
                // Struct literal: `Point { x: 1, y: 2 }`
                // Enum struct-variant literal: `Shape::Rect { w: 6, h: 7 }`
                match expr.node.clone() {
                    Expr::Ident(name) => {
                        let span = expr.span.clone();
                        let fields = self.parse_struct_literal_fields()?;
                        expr = Node::new(Expr::StructLiteral(StructLiteralExpr {
                            name,
                            fields,
                        }), span);
                    }
                    Expr::Path(path) if path.len() == 2 => {
                        let span = expr.span.clone();
                        let fields = self.parse_struct_literal_fields()?;
                        expr = Node::new(Expr::EnumStructLiteral(EnumStructLiteralExpr {
                            enum_name: path[0].clone(),
                            variant: path[1].clone(),
                            fields,
                        }), span);
                    }
                    _ => break,
                }
            } else if self.check(TokenKind::Arrow) {
                // Phase transition in expression: expr ->@Phase(n)
                self.advance(); // consume '->'
                
                // Expect '@' or PhaseAnnotation
                let target_phase = self.parse_phase_id_in_expression()?;
                let span = expr.span.clone();
                expr = Node::new(Expr::TransitionExpr(TransitionExpr {
                    expr: Box::new(expr.clone()),
                    target_phase,
                }), span);
            } else {
                break;
            }
        }
        
        Ok(expr)
    }
    
    /// Parse a phase id as used in expressions (after ->@)
    fn parse_phase_id_in_expression(&mut self) -> Result<PhaseId, ParseError> {
        let start_span = self.current_token.span.clone();
        
        match self.current_token.kind.clone() {
            TokenKind::PhaseAnnotation(n) => {
                self.advance();
                Ok(PhaseId::Single(n))
            },
            TokenKind::At => {
                self.advance();
                self.parse_phase_id()
            },
            TokenKind::Identifier(ref name) if name == "Phase" => {
                self.advance();
                self.expect(TokenKind::LParen)?;
                let start_val = self.parse_integer()? as u32;
                let phase_id = if self.check(TokenKind::Dot) {
                    self.advance();
                    if self.check(TokenKind::Dot) {
                        self.advance();
                        let end_val = self.parse_integer()? as u32;
                        PhaseId::Range(start_val, end_val)
                    } else {
                        return Err(ParseError::SyntaxError {
                            message: "Expected '..' in phase range".to_string(),
                            span: start_span,
                        });
                    }
                } else {
                    PhaseId::Single(start_val)
                };
                self.expect(TokenKind::RParen)?;
                Ok(phase_id)
            },
            _ => {
                Err(ParseError::UnexpectedToken {
                    expected: vec!["@Phase".to_string(), "PhaseAnnotation".to_string()],
                    found: format!("{:?}", self.current_token.kind),
                    span: start_span,
                })
            }
        }
    }

    /// Parse function call
    fn parse_function_call(&mut self, function: Node<Expr>) -> Result<Node<Expr>, ParseError> {
        self.expect(TokenKind::LParen)?;
        
        let mut args = Vec::new();
        if !self.check(TokenKind::RParen) {
            loop {
                args.push(self.parse_expression()?);
                
                if !self.check(TokenKind::Comma) {
                    break;
                }
                self.advance();
            }
        }
        
        self.expect(TokenKind::RParen)?;
        
        let span = function.span.clone(); // Store span before move
        Ok(Node::new(Expr::Call(CallExpr {
            function: Box::new(function),
            args,
        }), span))
    }

    /// Parse array indexing
    fn parse_indexing(&mut self, expr: Node<Expr>) -> Result<Node<Expr>, ParseError> {
        self.expect(TokenKind::LBracket)?;
        let index = self.parse_expression()?;
        self.expect(TokenKind::RBracket)?;
        
        let span = expr.span.clone(); // Store span before move
        Ok(Node::new(Expr::Index(
            Box::new(expr),
            Box::new(index),
        ), span))
    }

    /// Parse primary expression
    fn parse_primary(&mut self) -> Result<Node<Expr>, ParseError> {
        let start_span = self.current_token.span.clone();
        
        // Clone the token kind to avoid borrowing issues
        let token_kind = self.current_token.kind.clone();
        
        let expr = match &token_kind {
            TokenKind::Integer(n) => {
                self.advance();
                Expr::Literal(Literal::Integer(*n))
            },
            TokenKind::Float(n) => {
                self.advance();
                Expr::Literal(Literal::Float(*n))
            },
            TokenKind::String(s) => {
                let s_clone = s.clone(); // Clone the string
                self.advance();
                Expr::Literal(Literal::String(s_clone))
            },
            TokenKind::Char(c) => {
                self.advance();
                Expr::Literal(Literal::Char(*c))
            },
            TokenKind::KwTrue => {
                self.advance();
                Expr::Literal(Literal::Boolean(true))
            },
            TokenKind::KwFalse => {
                self.advance();
                Expr::Literal(Literal::Boolean(false))
            },
            TokenKind::Identifier(_) => {
                let first = self.parse_identifier()?;
                let mut path = vec![first];
                while self.check(TokenKind::ColonColon) {
                    self.advance();
                    path.push(self.parse_identifier()?);
                }
                if path.len() == 1
                    && path[0].name == "current_phase"
                    && self.check(TokenKind::LParen)
                {
                    self.advance(); // consume '('
                    self.expect(TokenKind::RParen)?;
                    Expr::CurrentPhase
                } else if path.len() > 1 {
                    Expr::Path(path)
                } else {
                    Expr::Ident(path.remove(0))
                }
            },
            TokenKind::LParen => {
                self.advance();
                if self.check(TokenKind::RParen) {
                    // Empty tuple
                    self.advance();
                    Expr::Tuple(vec![])
                } else {
                    let first = self.parse_expression()?;
                    if self.check(TokenKind::Comma) {
                        let mut elements = vec![first];
                        while self.check(TokenKind::Comma) {
                            self.advance();
                            if self.check(TokenKind::RParen) {
                                break;
                            }
                            elements.push(self.parse_expression()?);
                        }
                        self.expect(TokenKind::RParen)?;
                        Expr::Tuple(elements)
                    } else {
                        // Regular grouping
                        self.expect(TokenKind::RParen)?;
                        return Ok(first);
                    }
                }
            },
            TokenKind::LBracket => {
                self.advance();
                let mut exprs = Vec::new();
                if !self.check(TokenKind::RBracket) {
                    loop {
                        exprs.push(self.parse_expression()?);
                        
                        if !self.check(TokenKind::Comma) {
                            break;
                        }
                        self.advance();
                    }
                }
                self.expect(TokenKind::RBracket)?;
                Expr::Array(exprs)
            },
            TokenKind::Pipe => {
                self.advance(); // consume '|'
                let mut params = Vec::new();
                let mut param_types = Vec::new();
                if !self.check(TokenKind::Pipe) {
                    loop {
                        let pname = self.parse_identifier()?;
                        let pty = if self.check(TokenKind::Colon) {
                            self.advance();
                            Some(self.parse_type()?)
                        } else {
                            None
                        };
                        params.push(pname);
                        param_types.push(pty);
                        if !self.check(TokenKind::Comma) {
                            break;
                        }
                        self.advance();
                    }
                }
                self.expect(TokenKind::Pipe)?;
                let body = self.parse_expression()?;
                return Ok(Node::new(Expr::Closure(ClosureExpr {
                    params,
                    param_types,
                    body: Box::new(body),
                }), start_span));
            }
            TokenKind::KwIf => {
                return self.parse_if_expression();
            },
            TokenKind::KwMatch => {
                return self.parse_match_expression();
            },
            TokenKind::SuperposeKw => {
                return self.parse_superpose_expression();
            },
            TokenKind::FoldKw => {
                return self.parse_fold_expression();
            },
            TokenKind::UnfoldKw => {
                return self.parse_unfold_expression();
            },
            _ => {
                return Err(ParseError::UnexpectedToken {
                    expected: vec![
                        "literal".to_string(),
                        "identifier".to_string(),
                        "(".to_string(),
                        "[".to_string(),
                        "if".to_string(),
                        "match".to_string(),
                        "superpose".to_string(),
                    ],
                    found: format!("{:?}", self.current_token.kind),
                    span: self.current_token.span.clone(),
                });
            }
        };
        
        Ok(Node::new(expr, start_span))
    }

    /// Parse if expression
    fn parse_if_expression(&mut self) -> Result<Node<Expr>, ParseError> {
        let start_span = self.current_token.span.clone();
        self.expect(TokenKind::KwIf)?;
        self.expect(TokenKind::LParen)?;
        let condition = self.parse_expression()?;
        self.expect(TokenKind::RParen)?;
        let then_expr = self.parse_expression()?;
        
        self.expect(TokenKind::KwElse)?;
        let else_expr = self.parse_expression()?;
        
        Ok(Node::new(Expr::IfExpr(IfExpr {
            condition: Box::new(condition),
            then_expr: Box::new(then_expr),
            else_expr: Box::new(else_expr),
        }), start_span))
    }

    /// Parse match expression
    fn parse_match_expression(&mut self) -> Result<Node<Expr>, ParseError> {
        let start_span = self.current_token.span.clone();
        self.expect(TokenKind::KwMatch)?;
        self.expect(TokenKind::LParen)?;
        let expr = self.parse_expression()?;
        self.expect(TokenKind::RParen)?;
        self.expect(TokenKind::LBrace)?;
        
        let mut arms = Vec::new();
        while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
            let pattern = self.parse_pattern()?;
            
            let guard = if self.check(TokenKind::KwIf) {
                self.advance();
                Some(self.parse_expression()?)
            } else {
                None
            };
            
            self.expect(TokenKind::FatArrow)?;
            let body = self.parse_expression()?;
            if self.check(TokenKind::Comma) {
                self.advance();
            } else if !self.check(TokenKind::RBrace) {
                self.expect(TokenKind::Comma)?;
            }
            
            arms.push(MatchArm {
                pattern,
                guard,
                body,
            });
        }
        
        self.expect(TokenKind::RBrace)?;
        
        Ok(Node::new(Expr::Match(MatchExpr {
            expr: Box::new(expr.clone()), // Clone to avoid move
            arms,
        }), start_span))
    }

    /// Parse pattern for match expressions
    fn parse_pattern(&mut self) -> Result<Node<Pattern>, ParseError> {
        let start_span = self.current_token.span.clone();
        
        let pattern = match self.current_token.kind {
            TokenKind::Identifier(_) => {
                let ident = self.parse_identifier()?;
                if ident.name == "_" {
                    Pattern::Wildcard
                } else if self.check(TokenKind::ColonColon) {
                    self.advance();
                    let variant = self.parse_identifier()?;
                    if self.check(TokenKind::LBrace) {
                        let fields = self.parse_struct_pattern_fields()?;
                        Pattern::EnumStructVariant {
                            enum_name: Some(ident),
                            variant,
                            fields,
                        }
                    } else {
                        let fields = if self.check(TokenKind::LParen) {
                            self.advance();
                            let mut pats = Vec::new();
                            if !self.check(TokenKind::RParen) {
                                loop {
                                    pats.push(self.parse_pattern()?);
                                    if !self.check(TokenKind::Comma) {
                                        break;
                                    }
                                    self.advance();
                                    if self.check(TokenKind::RParen) {
                                        break;
                                    }
                                }
                            }
                            self.expect(TokenKind::RParen)?;
                            pats
                        } else {
                            Vec::new()
                        };
                        Pattern::EnumVariant {
                            enum_name: Some(ident),
                            variant,
                            fields,
                        }
                    }
                } else if self.check(TokenKind::LBrace) {
                    let fields = self.parse_struct_pattern_fields()?;
                    Pattern::Struct(ident, fields)
                } else if self.check(TokenKind::LParen) {
                    self.advance();
                    let mut pats = Vec::new();
                    if !self.check(TokenKind::RParen) {
                        loop {
                            pats.push(self.parse_pattern()?);
                            if !self.check(TokenKind::Comma) {
                                break;
                            }
                            self.advance();
                            if self.check(TokenKind::RParen) {
                                break;
                            }
                        }
                    }
                    self.expect(TokenKind::RParen)?;
                    Pattern::EnumVariant {
                        enum_name: None,
                        variant: ident,
                        fields: pats,
                    }
                } else {
                    Pattern::Ident(ident)
                }
            },
            TokenKind::Integer(n) => {
                self.advance();
                Pattern::Literal(Literal::Integer(n))
            },
            TokenKind::Float(n) => {
                self.advance();
                Pattern::Literal(Literal::Float(n))
            },
            TokenKind::String(ref s) => {
                let s_clone = s.clone();
                self.advance();
                Pattern::Literal(Literal::String(s_clone))
            },
            TokenKind::Char(c) => {
                self.advance();
                Pattern::Literal(Literal::Char(c))
            },
            TokenKind::KwTrue => {
                self.advance();
                Pattern::Literal(Literal::Boolean(true))
            },
            TokenKind::KwFalse => {
                self.advance();
                Pattern::Literal(Literal::Boolean(false))
            },
            TokenKind::LParen => {
                self.advance();
                if self.check(TokenKind::RParen) {
                    // Empty tuple pattern
                    self.advance();
                    Pattern::Tuple(vec![])
                } else {
                    // Try to determine if it's a grouped pattern or tuple
                    // For simplicity, we'll assume tuple for now
                    let mut patterns = vec![self.parse_pattern()?];
                    
                    while self.check(TokenKind::Comma) {
                        self.advance();
                        patterns.push(self.parse_pattern()?);
                    }
                    
                    self.expect(TokenKind::RParen)?;
                    Pattern::Tuple(patterns)
                }
            },
            TokenKind::LBracket => {
                self.advance();
                let mut patterns = Vec::new();
                if !self.check(TokenKind::RBracket) {
                    loop {
                        patterns.push(self.parse_pattern()?);
                        
                        if !self.check(TokenKind::Comma) {
                            break;
                        }
                        self.advance();
                    }
                }
                self.expect(TokenKind::RBracket)?;
                Pattern::Array(patterns)
            },
            _ => {
                return Err(ParseError::UnexpectedToken {
                    expected: vec![
                        "identifier".to_string(),
                        "literal".to_string(),
                        "(".to_string(),
                        "[".to_string(),
                    ],
                    found: format!("{:?}", self.current_token.kind),
                    span: self.current_token.span.clone(),
                });
            }
        };
        
        Ok(Node::new(pattern, start_span))
    }

    /// Parse superposition expression (with optional phase labels)
    fn parse_superpose_expression(&mut self) -> Result<Node<Expr>, ParseError> {
        let start_span = self.current_token.span.clone();
        self.expect(TokenKind::SuperposeKw)?;
        self.expect(TokenKind::LBrace)?;
        
        // Check if we have labeled branches: Phase(0): expr, Phase(1): expr
        // If the first thing we see is "Phase", check for labeled syntax
        let first_span = self.current_token.span.clone();
        let is_labeled = match self.current_token.kind.clone() {
            TokenKind::Identifier(ref name) if name == "Phase" => true,
            _ => false,
        };
        
        if is_labeled {
            // Parse labeled superposition
            let mut branches = Vec::new();
            while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
                // Parse Phase(n) or Phase(n..m)
                let phase_id = if self.check(TokenKind::At) {
                    self.advance();
                    self.parse_phase_id()?
                } else {
                    // Phase(n) or Phase(n..m) without @
                    self.expect_identifier("Phase")?;
                    self.expect(TokenKind::LParen)?;
                    let start_val = self.parse_integer()? as u32;
                    let pid = if self.check(TokenKind::Dot) {
                        self.advance();
                        if self.check(TokenKind::Dot) {
                            self.advance();
                            let end_val = self.parse_integer()? as u32;
                            PhaseId::Range(start_val, end_val)
                        } else {
                            return Err(ParseError::SyntaxError {
                                message: "Expected '..' in phase range".to_string(),
                                span: first_span,
                            });
                        }
                    } else {
                        PhaseId::Single(start_val)
                    };
                    self.expect(TokenKind::RParen)?;
                    pid
                };
                
                self.expect(TokenKind::Colon)?;
                let expr = self.parse_expression()?;
                branches.push((phase_id, expr));
                
                if self.check(TokenKind::Comma) {
                    self.advance();
                }
            }
            
            self.expect(TokenKind::RBrace)?;
            
            Ok(Node::new(Expr::SuperposeLabeled(SuperposeLabeledExpr {
                branches,
            }), start_span))
        } else {
            // Parse unlabeled superposition
            let mut expressions = Vec::new();
            while !self.check(TokenKind::RBrace) && !self.check(TokenKind::_EOF) {
                expressions.push(self.parse_expression()?);
                
                if self.check(TokenKind::Comma) {
                    self.advance();
                }
            }
            
            self.expect(TokenKind::RBrace)?;
            
            Ok(Node::new(Expr::Superpose(SuperposeExpr {
                expressions,
            }), start_span))
        }
    }
    
    /// Parse fold expression: `fold(data, Phase(0..2))`
    fn parse_fold_expression(&mut self) -> Result<Node<Expr>, ParseError> {
        let start_span = self.current_token.span.clone();
        self.expect(TokenKind::FoldKw)?;
        self.expect(TokenKind::LParen)?;
        let data = self.parse_expression()?;
        self.expect(TokenKind::Comma)?;
        let target_phase = self.parse_phase_id_in_expression()?;
        self.expect(TokenKind::RParen)?;
        Ok(Node::new(Expr::Fold(FoldExpr {
            data: Box::new(data),
            target_phase,
        }), start_span))
    }
    
    /// Parse unfold expression: `unfold(folded_data)`
    fn parse_unfold_expression(&mut self) -> Result<Node<Expr>, ParseError> {
        let start_span = self.current_token.span.clone();
        self.expect(TokenKind::UnfoldKw)?;
        self.expect(TokenKind::LParen)?;
        let folded_data = self.parse_expression()?;
        self.expect(TokenKind::RParen)?;
        Ok(Node::new(Expr::Unfold(UnfoldExpr {
            folded_data: Box::new(folded_data),
        }), start_span))
    }

    /// Parse a type expression
    fn parse_type(&mut self) -> Result<Node<TypeExpr>, ParseError> {
        let start_span = self.current_token.span.clone();
        
        // Parse the base type first
        let mut base_type = match self.current_token.kind {
            TokenKind::Identifier(_) => {
                // Store the span before consuming the identifier
                let ident_span = self.current_token.span.clone();
                let ident = self.parse_identifier()?;
                
                // Check for 4D-specific type constructors first
                let ident_name = ident.name.clone();
                if ident_name == "Superposition" && self.check(TokenKind::Lt) {
                    // Superposition<T1, T2, T3>
                    self.advance(); // consume <
                    let mut type_args = vec![self.parse_type()?];
                    while self.check(TokenKind::Comma) {
                        self.advance();
                        type_args.push(self.parse_type()?);
                    }
                    // Handle >> (GtGt) for nested generics — replace token in-place to not lose next token
                    if self.check(TokenKind::GtGt) {
                        self.current_token = Token::new(
                            TokenKind::Gt,
                            self.current_token.span.clone(),
                        );
                        // Don't advance — leave the consumed '>' as current Gt,
                        // next lexer token (e.g. LBrace) is not yet read
                    } else {
                        self.expect(TokenKind::Gt)?;
                    }
                    TypeExpr::Superposition(type_args)
                } else if ident_name == "Folded" && self.check(TokenKind::Lt) {
                    // Folded<T>
                    self.advance(); // consume <
                    let inner = self.parse_type()?;
                    // Handle >> (GtGt) for nested generics — replace token in-place to not lose next token
                    if self.check(TokenKind::GtGt) {
                        self.current_token = Token::new(
                            TokenKind::Gt,
                            self.current_token.span.clone(),
                        );
                        // Don't advance — leave the consumed '>' as current Gt,
                        // next lexer token (e.g. LBrace) is not yet read
                    } else {
                        self.expect(TokenKind::Gt)?;
                    }
                    TypeExpr::Folded(Box::new(inner))
                } else if ident_name == "PhaseMap" && self.check(TokenKind::Lt) {
                    // PhaseMap<K, V>
                    self.advance(); // consume <
                    let key_type = self.parse_type()?;
                    self.expect(TokenKind::Comma)?;
                    let val_type = self.parse_type()?;
                    // Handle >> (GtGt) for nested generics — replace token in-place to not lose next token
                    if self.check(TokenKind::GtGt) {
                        self.current_token = Token::new(
                            TokenKind::Gt,
                            self.current_token.span.clone(),
                        );
                        // Don't advance — leave the consumed '>' as current Gt,
                        // next lexer token (e.g. LBrace) is not yet read
                    } else {
                        self.expect(TokenKind::Gt)?;
                    }
                    TypeExpr::PhaseMap(Box::new(key_type), Box::new(val_type))
                } else if self.check(TokenKind::Lt) {
                    // Check if the identifier is a generic type like Vec<u8>
                    self.advance(); // consume <
                    let mut type_args = vec![self.parse_type()?];
                    
                    // Parse additional type arguments if they exist (comma-separated)
                    while self.check(TokenKind::Comma) {
                        self.advance(); // consume comma
                        type_args.push(self.parse_type()?);
                    }
                    
                    // Expect > to close, but handle >> (GtGt) as valid closing token
                    // This handles nested generics like Vec<Vec<u8>>
                    if self.check(TokenKind::GtGt) {
                        self.current_token = Token::new(
                            TokenKind::Gt,
                            self.current_token.span.clone(),
                        );
                        // Don't advance — leave the consumed '>' as current Gt
                    } else {
                        self.expect(TokenKind::Gt)?;
                    }
                    TypeExpr::Generic(Box::new(Node::new(TypeExpr::Named(ident), ident_span.clone())), type_args)
                } else {
                    TypeExpr::Named(ident)
                }
            },
            TokenKind::LBracket => {
                self.advance();
                if self.check(TokenKind::RBracket) {
                    // Slice type like []
                    self.advance();
                    return Err(ParseError::SyntaxError {
                        message: "Slice types not yet implemented".to_string(),
                        span: start_span.clone(),
                    });
                }
                
                // Array type like [T; N]
                let element_type = self.parse_type()?;
                self.expect(TokenKind::Semi)?;
                let size = self.parse_integer()? as usize;
                self.expect(TokenKind::RBracket)?;
                
                TypeExpr::Array(Box::new(element_type), size)
            },
            TokenKind::Ampersand => {
                self.advance();
                let mutable = if self.check(TokenKind::KwMut) {
                    self.advance();
                    true
                } else {
                    false
                };
                
                let inner_type = self.parse_type()?;
                if mutable {
                    TypeExpr::MutReference(Box::new(inner_type))
                } else {
                    TypeExpr::Reference(Box::new(inner_type))
                }
            },
            TokenKind::KwFn => {
                self.advance();
                self.expect(TokenKind::LParen)?;
                
                let mut param_types = Vec::new();
                if !self.check(TokenKind::RParen) {
                    loop {
                        param_types.push(self.parse_type()?);
                        
                        if !self.check(TokenKind::Comma) {
                            break;
                        }
                        self.advance();
                    }
                }
                
                self.expect(TokenKind::RParen)?;
                self.expect(TokenKind::Arrow)?;
                let return_type = self.parse_type()?;
                
                TypeExpr::Function(param_types, Box::new(return_type))
            },
            TokenKind::LParen => {
                self.advance();
                if self.check(TokenKind::RParen) {
                    // Unit type ()
                    self.advance();
                    TypeExpr::Tuple(vec![])
                } else {
                    // Try to determine if it's a grouped type or tuple
                    // For simplicity, we'll assume tuple for now
                    let mut types = vec![self.parse_type()?];
                    
                    while self.check(TokenKind::Comma) {
                        self.advance();
                        types.push(self.parse_type()?);
                    }
                    
                    self.expect(TokenKind::RParen)?;
                    TypeExpr::Tuple(types)
                }
            },
            _ => {
                return Err(ParseError::UnexpectedToken {
                    expected: vec![
                        "identifier".to_string(),
                        "[".to_string(),
                        "&".to_string(),
                        "fn".to_string(),
                        "(".to_string(),
                    ],
                    found: format!("{:?}", self.current_token.kind),
                    span: self.current_token.span.clone(),
                });
            }
        };

        // Check for type constraints (e.g., T: Display + Debug)
        if self.check(TokenKind::Colon) {
            self.advance(); // consume ':'

            let mut constraints = Vec::new();

            // Parse constraint identifiers
            while let TokenKind::Identifier(_) = self.current_token.kind.clone() {
                let trait_name = self.parse_identifier()?;
                let constraint_span = trait_name.span.clone();
                constraints.push(Node::new(
                    TypeConstraint::new(trait_name, constraint_span.clone()),
                    constraint_span
                ));

                // Check for '+' to see if there are more constraints
                if self.check(TokenKind::Plus) {
                    self.advance(); // consume '+'
                } else {
                    break;
                }
            }

            // If we found constraints, wrap the base type in a ConstrainedGeneric
            if !constraints.is_empty() {
                base_type = TypeExpr::ConstrainedGeneric(
                    Box::new(Node::new(base_type, start_span.clone())),
                    constraints
                );
            }
        }
        
        // Check for phase-specific type: T@Phase(0) or &T@Phase(0..2)
        if self.check(TokenKind::At) || matches!(self.current_token.kind, TokenKind::PhaseAnnotation(_)) {
            let phase_id = if matches!(self.current_token.kind, TokenKind::PhaseAnnotation(_)) {
                if let TokenKind::PhaseAnnotation(n) = self.current_token.kind {
                    self.advance();
                    PhaseId::Single(n)
                } else {
                    unreachable!()
                }
            } else {
                // @Phase(n) or @Phase(n..m)
                let at_span = self.current_token.span.clone();
                self.advance(); // consume @
                
                if self.check(TokenKind::KwPhase) {
                    self.advance(); // consume Phase
                    self.expect(TokenKind::LParen)?;
                    let start_val = self.parse_integer()? as u32;
                    
                    let phase_id = if self.check(TokenKind::Dot) {
                        self.advance();
                        if self.check(TokenKind::Dot) {
                            self.advance();
                            let end_val = self.parse_integer()? as u32;
                            PhaseId::Range(start_val, end_val)
                        } else {
                            return Err(ParseError::SyntaxError {
                                message: "Expected '..' in phase range".to_string(),
                                span: at_span,
                            });
                        }
                    } else {
                        PhaseId::Single(start_val)
                    };
                    
                    self.expect(TokenKind::RParen)?;
                    phase_id
                } else {
                    return Err(ParseError::UnexpectedToken {
                        expected: vec!["Phase".to_string()],
                        found: format!("{:?}", self.current_token.kind),
                        span: at_span,
                    });
                }
            };
            
            base_type = TypeExpr::PhaseSpecific(
                Box::new(Node::new(base_type, start_span.clone())),
                phase_id,
            );
        }

        Ok(Node::new(base_type, start_span))
    }

    /// Parse an identifier
    fn parse_identifier(&mut self) -> Result<Ident, ParseError> {
        match &self.current_token.kind {
            TokenKind::Identifier(name) => {
                let ident = Ident::new(name.clone(), self.current_token.span.clone());
                self.advance();
                Ok(ident)
            },
            _ => Err(ParseError::UnexpectedToken {
                expected: vec!["identifier".to_string()],
                found: format!("{:?}", self.current_token.kind),
                span: self.current_token.span.clone(),
            })
        }
    }
    
    /// Expect a specific identifier name
    fn expect_identifier(&mut self, expected: &str) -> Result<Ident, ParseError> {
        let ident = self.parse_identifier()?;
        if ident.name != expected {
            return Err(ParseError::SyntaxError {
                message: format!("Expected identifier '{}', found '{}'", expected, ident.name),
                span: ident.span.clone(),
            });
        }
        Ok(ident)
    }

    /// Parse an integer literal
    fn parse_integer(&mut self) -> Result<u64, ParseError> {
        match self.current_token.kind {
            TokenKind::Integer(n) => {
                self.advance();
                Ok(n)
            },
            _ => Err(ParseError::UnexpectedToken {
                expected: vec!["integer".to_string()],
                found: format!("{:?}", self.current_token.kind),
                span: self.current_token.span.clone(),
            })
        }
    }

    /// Advance to the next token
    fn advance(&mut self) {
        match self.lexer.next_token() {
            Ok(Some(token)) => self.current_token = token,
            Ok(None) => {
                // Create EOF token when lexer returns None
                self.current_token = Token::new(
                    TokenKind::_EOF,
                    Span::new(0, 0, 0),
                );
            },
            Err(_) => {
                // Create EOF token on error
                self.current_token = Token::new(
                    TokenKind::_EOF,
                    Span::new(0, 0, 0),
                );
            }
        }
    }

    /// Check if the current token matches the expected kind
    fn check(&self, kind: TokenKind) -> bool {
        self.current_token.kind == kind
    }

    /// Expect a specific token kind, advancing if matched or error if not
    fn expect(&mut self, kind: TokenKind) -> Result<(), ParseError> {
        if self.current_token.kind == kind {
            self.advance();
            Ok(())
        } else {
            Err(ParseError::UnexpectedToken {
                expected: vec![format!("{:?}", kind)],
                found: format!("{:?}", self.current_token.kind),
                span: self.current_token.span.clone(),
            })
        }
    }

    /// Synchronize parser after error
    fn synchronize(&mut self) {
        self.advance();
        
        // Pre-compute the set of tokens that indicate statement boundaries
        let recovery_tokens = [
            TokenKind::Semi,
            TokenKind::LBrace,
            TokenKind::RBrace,
            TokenKind::KwFn,
            TokenKind::KwStruct,
            TokenKind::KwTransition,
            TokenKind::KwImport,
            TokenKind::KwModule,
        ];
        
        while !self.check(TokenKind::_EOF) {
            // Check if current token is a recovery token first (more efficient)
            if recovery_tokens.contains(&self.current_token.kind) {
                break;
            }
            
            self.advance();
        }
    }
}
