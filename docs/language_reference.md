# Tetra Language Reference

## Table of Contents
1. [Introduction](#introduction)
2. [Lexical Structure](#lexical-structure)
3. [Types](#types)
4. [Expressions](#expressions)
5. [Statements](#statements)
6. [Functions](#functions)
7. [Structures and Enums](#structures-and-enums)
8. [Phase System](#phase-system)
9. [Superposition](#superposition)
10. [Folding and Unfolding](#folding-and-unfolding)
11. [Transitions](#transitions)
12. [Modules and Imports](#modules-and-imports)
13. [Standard Library](#standard-library)

## Introduction

Tetra is a 4-dimensional programming language designed for cyber-resilient systems programming. It extends traditional programming concepts with phase annotations, allowing code to operate across multiple execution dimensions simultaneously.

The language enables:
- Parallel execution across phase dimensions
- Secure data transmission through folding
- Network-transparent communication
- Advanced memory management

## Lexical Structure

### Keywords
```
as break const continue else enum extern false fn for if impl import
in let loop match mod move mut pub ref return self static struct
super trait true type unsafe use where while

// 4D-specific keywords
superpose fold unfold transition jump continue_phase assert_phase
current_phase
```

### Identifiers
Identifiers follow standard Rust naming conventions:
- Must begin with a letter or underscore
- May contain letters, digits, and underscores
- Cannot be keywords

### Comments
```tetra
// Line comment
/* Block comment */
```

### Literals
```tetra
// Integers
42
0xFF  // Hexadecimal
0o77  // Octal
0b1010  // Binary

// Floats
3.14
1.0e10

// Strings
"Hello, world!"
r#"Raw string"#  // Raw string

// Characters
'a'
'\n'  // Escape sequences
```

## Types

### Primitive Types
- `u8`, `u16`, `u32`, `u64`, `usize` - Unsigned integers
- `i8`, `i16`, `i32`, `i64`, `isize` - Signed integers
- `f32`, `f64` - Floating-point numbers
- `bool` - Boolean values
- `char` - Unicode scalar values
- `()` - Unit type

### Compound Types

#### Arrays
```tetra
let arr: [u32; 5] = [1, 2, 3, 4, 5];
```

#### Tuples
```tetra
let tuple: (u32, String, bool) = (42, "hello".to_string(), true);
```

#### Slices
```tetra
let slice: &[u32] = &arr[1..4];
```

### 4D-Specific Types

#### Phase-Specific Types
```tetra
let value: u32@Phase(0) = 42;  // Value exists only in Phase 0
```

#### Superposition Types
```tetra
let superposed: Superposition<u32> = superpose { 1, 2, 3 };  // Exists across multiple phases
```

#### Folded Types
```tetra
let folded: Folded<u32> = fold(data, Phase(0..2));  // Data folded across phases
```

#### Phase Map Types
```tetra
let phase_map: PhaseMap<String, u32> = PhaseMap::new();  // Maps varying by phase
```

## Expressions

### Literals
```tetra
42              // Integer
3.14            // Float
"hello"         // String
true            // Boolean
'a'             // Character
()              // Unit
```

### Operators

#### Arithmetic Operators
- `+` - Addition
- `-` - Subtraction
- `*` - Multiplication
- `/` - Division
- `%` - Remainder

#### Comparison Operators
- `==` - Equality
- `!=` - Inequality
- `<` - Less than
- `<=` - Less than or equal
- `>` - Greater than
- `>=` - Greater than or equal

#### Logical Operators
- `!` - Logical NOT
- `&&` - Logical AND
- `||` - Logical OR

#### Bitwise Operators
- `&` - Bitwise AND
- `|` - Bitwise OR
- `^` - Bitwise XOR
- `<<` - Left shift
- `>>` - Right shift

### Function Calls
```tetra
let result = add(1, 2);
```

### Method Calls
```tetra
let len = vec.len();
```

### Field Access
```tetra
let x = point.x;
```

### Indexing
```tetra
let element = array[0];
```

### 4D-Specific Expressions

#### Superposition Expression
```tetra
let values = superpose {
    1,
    2,
    3
};
```

#### Labeled Superposition Expression
```tetra
let values = superpose {
    Phase(0): encrypt(data),
    Phase(1): compress(data),
    Phase(2): checksum(data)
};
```

#### Fold Expression
```tetra
let folded_data = fold(data, Phase(0..2));
```

#### Unfold Expression
```tetra
let unfolded_data = unfold(folded_data);
```

#### Phase Transition Expression
```tetra
let phase1_data = data->@Phase(1);
```

#### Current Phase Query
```tetra
let current = current_phase();
```

## Statements

### Let Statement
```tetra
let x = 5;
let mut y = 10;
let z: u32 = 15;
```

### Expression Statement
```tetra
println!("Hello, world!");
```

### Return Statement
```tetra
return 42;
```

### If Statement
```tetra
if x > 0 {
    println!("Positive");
} else if x < 0 {
    println!("Negative");
} else {
    println!("Zero");
}
```

### Loop Statement
```tet
loop {
    if condition {
        break;
    }
}
```

### While Statement
```tetra
while x > 0 {
    x -= 1;
}
```

### For Statement
```tetra
for item in collection {
    println!("{}", item);
}
```

### 4D-Specific Statements

#### Fold Phase Statement
```tetra
fold_phase(data, Phase(0..2));
```

#### Unfold Phase Statement
```tetra
let x = unfold_phase(folded_data);
```

#### Jump Phase Statement
```tetra
jump@Phase(2);
jump@Phase(0) if condition;
```

#### Continue Phase Statement
```tetra
continue@Phase(0);
```

#### Assert Phase Statement
```tetra
assert_phase(condition, Phase(0));
```

## Functions

### Function Declaration
```tetra
fn add(a: u32, b: u32) -> u32 {
    a + b
}
```

### Generic Functions
```tetra
fn identity<T>(x: T) -> T {
    x
}
```

### Constrained Generics
```tetra
fn display<T: Display>(value: T) {
    println!("{}", value);
}
```

### Phase-Annotated Functions
```tetra
fn@Phase(0) process_data(data: Vec<u8>) -> Vec<u8> {
    // Process data in Phase 0
    data
}
```

### Functions with Requirements
```tetra
fn secure_op(data: Vec<u8>) -> Vec<u8> requires Phase4D {
    // Function requires Phase4D capability
    data
}
```

## Structures and Enums

### Struct Declaration
```tetra
struct Point {
    x: u32,
    y: u32,
}
```

### Phase-Annotated Structs
```tetra
struct@Phase(0) Message {
    id: u32,
    content: [u8; 256],
}
```

### Generic Structs
```tetra
struct Pair<T> {
    first: T,
    second: T,
}
```

### Enum Declaration
```tetra
enum Color {
    Red,
    Green,
    Blue,
}

enum Shape {
    Circle(f32),
    Rectangle(f32, f32),
    Triangle { base: f32, height: f32 },
}
```

## Phase System

### Phase Identifiers
Phases are identified by numbers from 0 to 1023:
- `Phase(0)` - Single phase
- `Phase(0..3)` - Phase range (0, 1, 2)

### Phase Annotations
Phase annotations can be applied to:
- Functions: `fn@Phase(0) func()`
- Structs: `struct@Phase(0) Struct`
- Variables: `let x: u32@Phase(0)`

### Phase Operations
```tetra
// Get current phase
let current = current_phase();

// Assert current phase
assert_phase(Phase(0));

// Jump to phase
jump@Phase(2);

// Continue in phase
continue@Phase(0);
```

## Superposition

Superposition allows code to exist in multiple phases simultaneously:

```tetra
let values = superpose {
    Phase(0): encrypt(data),
    Phase(1): compress(data),
    Phase(2): checksum(data)
};
```

### Executing Superposition
```tetra
// Execute in parallel across phases
let results = execute_parallel(
    Phase(0..3),
    |phase| {
        // Process in each phase
        process_in_phase(phase)
    }
)?;

// Collapse to fastest result
let fastest = collapse_fastest(results);
```

## Folding and Unfolding

### Folding Data
```tetra
// Fold data across phases
let folded = fold(data, Phase(0..2));
```

### Unfolding Data
```tetra
// Unfold data
let unfolded = unfold(folded_data);
```

### Phase Folding/Unfolding Statements
```tetra
// Fold phase statement
fold_phase(data, Phase(0..2));

// Unfold phase statement
let x = unfold_phase(folded_data);
```

## Transitions

Phase transitions define how data moves between phases:

```tetra
transition encrypt@Phase(0)->@Phase(1)(msg: Message) -> Vec<u8> {
    let encrypted_content = aes_encrypt(msg.content);
    serialize(encrypted_content);
}
```

## Modules and Imports

### Module Declaration
```tetra
module my_module;
```

### Import Statements
```tetra
import std::network;
import std::phase::{PhaseId, current_phase};
```

### Use Statements
```tetra
use std::collections::HashMap;
```

## Standard Library

### Phase Operations
```tetra
import std::phase::{current_phase, jump_phase, assert_phase};
```

### Superposition Utilities
```tetra
import std::superposition::{execute_parallel, collapse_fastest};
```

### Networking Primitives
```tetra
import std::network::{transmit, receive, NetworkConfig};
```

### Folding Engine
```tetra
import std::folding::FoldingEngine;
```

### Memory Management
```tetra
import std::memory::PhaseMemoryManager;
```