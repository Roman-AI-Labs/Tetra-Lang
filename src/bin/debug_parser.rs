//! Debug parser for testing
use std::fs;
use tetra::compiler::lexer::lexer::Lexer;
use tetra::compiler::lexer::token::TokenKind;
use tetra::compiler::parser::parser::Parser;

fn main() {
    // Read from command line argument or use default
    let args: Vec<String> = std::env::args().collect();
    let source = if args.len() > 1 {
        // Read from file
        fs::read_to_string(&args[1]).expect("Could not read file")
    } else {
        // Default test case
        r#"transition encrypt@Phase(0)->@Phase(1)(msg: Message) -> Vec<u8> {"#.to_string()
    };
    
    println!("Lexing source:\n{}", source);
    
    // Test lexing
    let mut lexer = Lexer::new(&source);
    loop {
        match lexer.next_token() {
            Ok(Some(token)) => {
                println!("Token: {:?} at {:?}", token.kind, token.span);
                if matches!(token.kind, TokenKind::_EOF) {
                    break;
                }
            },
            Ok(None) => {
                println!("End of tokens");
                break;
            },
            Err(error) => {
                println!("Lex error: {:?}", error);
                break;
            }
        }
    }
    
    // Test parsing
    println!("\nParsing source:");
    let mut parser = Parser::new(&source);
    match parser.parse_program() {
        Ok(program) => {
            println!("Parse successful!");
            println!("Parsed {} items", program.items.len());
        },
        Err(errors) => {
            println!("Parse errors:");
            for error in errors {
                println!("  {}", error);
            }
        }
    }
}
