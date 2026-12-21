use tetra::compiler::Lexer;

fn main() {
    let source = "struct@Phase(1) MyStruct {}";
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().unwrap();
    
    println!("Tokens count: {}", tokens.len());
    for (i, token) in tokens.iter().enumerate() {
        println!("Token {}: {:?}", i, token.kind);
    }
}