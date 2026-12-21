use tetra::compiler::parser::parser::Parser;

fn main() {
    let source = r#"
        fn example<T: Display + Debug>(value: T) -> String {
            format!("{:?}", value)
        }
    "#;
    
    println!("Parsing source:\n{}", source);
    
    let mut parser = Parser::new(source);
    let result = parser.parse_program();
    
    match result {
        Ok(program) => {
            println!("Parsed successfully!");
            println!("Number of items: {}", program.items.len());
        }
        Err(errors) => {
            println!("Parsing failed with {} errors:", errors.len());
            for error in errors {
                println!("  {:?}", error);
            }
        }
    }
}