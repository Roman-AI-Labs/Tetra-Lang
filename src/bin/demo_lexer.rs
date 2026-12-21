use tetra::compiler::Lexer;

fn main() {
    let source = r#"
    // Simple Tetra program
    module demo;
    
    import std::network::{transmit, receive};
    import std::phase::{fold_phase, unfold_phase, Phase};
    
    struct@Phase(0) Message {
        id: u32,
        content: [u8; 256],
        timestamp: u64,
    }
    
    transition encrypt@Phase(0)->Phase(1)(msg: Message) -> Vec<u8> {
        let encrypted_content = aes_encrypt(msg.content);
        serialize(EncryptedMessage { ... })
    }
    
    fn send_secure_message(content: &[u8]) -> Result<(), Error> {
        let msg = Message {
            id: generate_id(),
            content: pad_content(content),
            timestamp: get_timestamp(),
        };
        
        let encrypted_bytes = encrypt(msg);
        let folded_data = fold_phase(encrypted_bytes, Phase(2));
        transmit("remote.server.com", folded_data)?;
        
        Ok(())
    }
    
    @Phase(1..3)
    superpose {
        Phase(1): encrypt(data),
        Phase(2): compress(data),
        Phase(3): checksum(data),
    }
    "#;
    
    let mut lexer = Lexer::new(source);
    match lexer.tokenize() {
        Ok(tokens) => {
            println!("Successfully tokenized {} tokens", tokens.len());
            for (i, token) in tokens.iter().enumerate() {
                println!("{:3}: {:?} at line {}, col {}", i, token.kind, token.span.line, token.span.column);
            }
        }
        Err(e) => {
            eprintln!("Lexing error: {}", e);
        }
    }
}