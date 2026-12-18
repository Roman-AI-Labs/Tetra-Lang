//! Tetra Parser Module
//!
//! This module handles parsing Tetra tokens into an Abstract Syntax Tree (AST),
//! including recognition of phase annotations and 4D-specific syntax elements.

pub mod ast;
pub mod parser;
pub mod error;

pub use parser::Parser;
pub use error::ParseError;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::parser::ast::*;

    #[test]
    fn test_simple_struct_parsing() {
        let source = r#"
            struct Point {
                x: u32,
                y: u32,
            };
        "#;
        
        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        
        assert!(result.is_ok());
        
        let program = result.unwrap();
        assert_eq!(program.items.len(), 1);
        
        match &program.items[0].node {
            Item::Struct(struct_decl) => {
                assert_eq!(struct_decl.name.name, "Point");
                assert_eq!(struct_decl.fields.len(), 2);
            }
            _ => panic!("Expected struct declaration"),
        }
    }

    #[test]
    fn test_phase_annotated_struct_parsing() {
        let source = r#"
            struct@Phase(0) Message {
                id: u32,
                content: [u8; 256],
            };
        "#;
        
        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        
        assert!(result.is_ok());
        
        let program = result.unwrap();
        assert_eq!(program.items.len(), 1);
        
        match &program.items[0].node {
            Item::Struct(struct_decl) => {
                assert_eq!(struct_decl.name.name, "Message");
                assert!(struct_decl.phase.is_some());
                
                if let Some(PhaseId::Single(phase_num)) = &struct_decl.phase {
                    assert_eq!(*phase_num, 0);
                } else {
                    panic!("Expected single phase annotation");
                }
                
                assert_eq!(struct_decl.fields.len(), 2);
            }
            _ => panic!("Expected struct declaration"),
        }
    }

    #[test]
    fn test_function_parsing() {
        let source = r#"
            fn add(a: u32, b: u32) -> u32 {
                a + b;
            }
        "#;
        
        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        
        assert!(result.is_ok());
        
        let program = result.unwrap();
        assert_eq!(program.items.len(), 1);
        
        match &program.items[0].node {
            Item::Fn(fn_decl) => {
                assert_eq!(fn_decl.name.name, "add");
                assert_eq!(fn_decl.params.len(), 2);
                assert!(fn_decl.return_type.is_some());
            }
            _ => panic!("Expected function declaration"),
        }
    }

    #[test]
    fn test_transition_parsing() {
        let source = r#"
            transition encrypt@Phase(0)->@Phase(1)(msg: Message) -> Vec<u8> {
                let encrypted_content = aes_encrypt(msg.content);
                serialize(encrypted_content);
            }
        "#;
        
        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        
        assert!(result.is_ok());
        
        let program = result.unwrap();
        assert_eq!(program.items.len(), 1);
        
        match &program.items[0].node {
            Item::Transition(transition_decl) => {
                assert_eq!(transition_decl.name.name, "encrypt");
                
                // Check from phase
                match &transition_decl.from_phase {
                    PhaseId::Single(phase) => assert_eq!(*phase, 0),
                    _ => panic!("Expected single phase"),
                }
                
                // Check to phase
                match &transition_decl.to_phase {
                    PhaseId::Single(phase) => assert_eq!(*phase, 1),
                    _ => panic!("Expected single phase"),
                }
                
                assert_eq!(transition_decl.params.len(), 1);
                assert!(transition_decl.return_type.is_some());
            }
            _ => panic!("Expected transition declaration"),
        }
    }

    #[test]
    fn test_superpose_expression_parsing() {
        let source = r#"
            fn quantum_operation() -> i32 {
                superpose {
                    1,
                    2,
                    3
            };
            }
        "#;
        
        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        
        assert!(result.is_ok());
        
        let program = result.unwrap();
        assert_eq!(program.items.len(), 1);
        
        match &program.items[0].node {
            Item::Fn(fn_decl) => {
                assert_eq!(fn_decl.name.name, "quantum_operation");
                // Further inspection could check the body contains superpose
            }
            _ => panic!("Expected function declaration"),
        }
    }

    #[test]
    fn test_constrained_generic_parsing() {
        let source = r#"
        fn example<T: Display + Debug>(value: T) -> String {
            return value;
        }
        "#;
        
        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    // ─── 4D-Specific Feature Tests ───

    #[test]
    fn test_requires_clause_parsing() {
        let source = r#"
        fn secure_op(data: Vec<u8>) -> Vec<u8> requires Phase4D {
            return data;
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());

        let program = result.unwrap();
        match &program.items[0].node {
            Item::Fn(fn_decl) => {
                assert!(fn_decl.requires.is_some());
                let req = fn_decl.requires.as_ref().unwrap();
                assert_eq!(req.requirements.len(), 1);
                assert_eq!(req.requirements[0].name, "Phase4D");
            }
            _ => panic!("Expected function"),
        }
    }

    #[test]
    fn test_requires_multiple_clause_parsing() {
        let source = r#"
        fn advanced(data: u32) -> u32 requires (Phase4D, Send) {
            return data;
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());

        let program = result.unwrap();
        match &program.items[0].node {
            Item::Fn(fn_decl) => {
                let req = fn_decl.requires.as_ref().unwrap();
                assert_eq!(req.requirements.len(), 2);
                assert_eq!(req.requirements[0].name, "Phase4D");
                assert_eq!(req.requirements[1].name, "Send");
            }
            _ => panic!("Expected function"),
        }
    }

    #[test]
    fn test_4d_type_expressions() {
        // Test Superposition<T> type
        let source = r#"
        fn quantum() -> Superposition<i32> {
            return 5;
        }
        "#;
        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());

        // Test Folded<T> type
        let source2 = r#"
        fn wrap() -> Folded<u8> {
            return 1;
        }
        "#;
        let mut parser2 = Parser::new(source2);
        assert!(parser2.parse_program().is_ok(), "Parse error: {:?}", parser2.parse_program().err());
        
        // Test PhaseMap<K, V> type
        let source3 = r#"
        fn phase_data() -> PhaseMap<u32, String> {
            return map;
        }
        "#;
        let mut parser3 = Parser::new(source3);
        assert!(parser3.parse_program().is_ok());
    }

    #[test]
    fn test_phase_specific_type() {
        let source = r#"
        fn get_msg() -> Message@Phase(0) {
            return msg;
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    #[test]
    fn test_phase_labeled_superpose() {
        let source = r#"
        fn transform(x: u32) -> u32 {
            superpose {
                Phase(0): x + 1,
                Phase(1): x * 2
            };
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    #[test]
    fn test_fold_expression() {
        let source = r#"
        fn secure(data: Vec<u8>) -> Folded<Vec<u8>> {
            return fold(data, Phase(0));
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    #[test]
    fn test_unfold_expression() {
        let source = r#"
        fn recover(folded: Folded<Vec<u8>>) -> Vec<u8> {
            return unfold(folded);
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    #[test]
    fn test_fold_unfold_statements() {
        let source = r#"
        fn process(data: Vec<u8>) {
            fold(data, Phase(0));
            let result = unfold(folded_data);
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    #[test]
    fn test_jump_phase_statement() {
        let source = r#"
        fn dispatcher() {
            jump@Phase(2);
            jump@Phase(0) if (condition);
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    #[test]
    fn test_continue_break_phase() {
        let source = r#"
        fn looper() {
            loop {
                continue@Phase(0);
                break@Phase(1);
            }
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    #[test]
    fn test_current_phase_expression() {
        let source = r#"
        fn get_phase() -> u32 {
            return current_phase();
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }

    #[test]
    fn test_phase_transition_expression() {
        let source = r#"
        fn shift(data: Vec<u8>) -> Vec<u8>@Phase(1) {
            return data->@Phase(1);
        }
        "#;

        let mut parser = Parser::new(source);
        let result = parser.parse_program();
        assert!(result.is_ok(), "Parse error: {:?}", result.err());
    }
}

