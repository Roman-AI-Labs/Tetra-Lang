> **Implementation note:** This document describes the original design vision.
> For the architecture and feature status actually implemented today, see
> `docs/compiler_implementation.md` and `docs/cli.md`.

# Tetra Architecture

## Compiler Pipeline

### Lexer
Converts source text into tokens, recognizing phase annotations and 4D syntax elements.

### Parser
Generates AST with explicit phase information:
- Phase-annotated declarations
- Superposition expressions
- Phase transition statements

### HIR (High-Level IR)
Extended with phase typing information:
- Phase-polymorphic types
- Phase-bound lifetimes
- Superposition representations

### MIR (Mid-Level IR)
Optimizations preserving phase semantics:
- Phase-aware dead code elimination
- Superposition simplification
- Phase-lifting optimizations

### Backend
Code generation targeting:
- Native CPU instructions
- SIMD for parallel phase operations
- Specialized network instructions

## Runtime Design

### Phase Execution Engine
Manages execution across phase dimensions:
- Scheduler for phase transitions
- Memory management across phases
- Inter-phase communication channels

### Memory Management
Extends Rust's ownership model:
- Phase-local heaps
- Shared memory regions between phases
- Garbage collection for superposition states

### Concurrency Model
Built on async/await with phase awareness:
- Tasks can execute in specific phases
- Phase-locked queues for inter-phase communication
- Atomic operations across phases

## 4D Representation

### In Memory
Phase information stored as metadata:
- Phase IDs associated with data structures
- Transition tables for phase movements
- Folding/unfolding descriptors

### Over the Wire
Network packets contain:
- Standard headers (appearing as legitimate traffic)
- Embedded phase information (appears as noise/ciphertext)
- Folding keys negotiated during connection setup

## Implementation Details

### Rust Integration
Compiler and runtime implemented in Rust:
- Leveraging Rust's ownership for memory safety
- Using async ecosystem for concurrency
- Extending with custom derive macros for 4D types

### Performance Considerations
- Minimize phase transition overhead
- Optimize common case (single phase) execution
- Efficient representation of superposition states