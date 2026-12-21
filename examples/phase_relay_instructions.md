# Phase Relay - Build and Run Instructions

## Prerequisites

Before building and running the Phase Relay application, ensure you have:

1. **Rust Toolchain** installed (latest stable version)
2. **Tetra Compiler** built from source
3. **Tetra Runtime** (partially implemented with stubs for missing features)

## Building the Application

### 1. Setup Environment

```bash
# Clone or navigate to your Tetra repository
cd tetra

# Ensure dependencies are up to date
cargo update
```

### 2. Build the Tetra Compiler

```bash
# Build the compiler in release mode
cargo build --release -p tetra-compiler

# The compiler binary will be located at:
# target/release/tetra-compiler
```

### 3. Compile the Phase Relay Application

```bash
# Navigate to the examples directory
cd examples

# Compile the phase_relay application
../target/release/tetra-compiler phase_relay.tetra

# This will generate Rust code in a temporary directory
# and produce a binary executable
```

## Running the Application

### Direct Execution (with stubbed runtime)

```bash
# Run the compiled application
./phase_relay

# Expected output:
# Phase Relay Example
# ===================
# Starting relay for message ID: 12345
# Folding data for Phase PhaseId::Single(1)
# Transmitting data to Phase PhaseId::Single(1)
# Executing in Phase 1
# Executing in Phase 2
# Message relayed successfully!
#   Message ID: 12345
#   Delivered to Phase: PhaseId::Single(3)
#   Total entropy: 8.50
```

### With Debug Output

```bash
# Run with verbose output to see phase transitions
RUST_LOG=debug ./phase_relay
```

## Understanding the Implementation

### Current Implementation Status

The Phase Relay application is implemented using:

1. **Fully Functional Frontend**: Lexer, parser, type checker, and code generator
2. **Stubbed Runtime Features**: Phase transitions, folding engine, superposition execution
3. **Standard Library Interfaces**: Network, security, and utility functions

### Key Stubs and Mocks

The following runtime features are currently stubbed:

- **Phase Transitions**: `jump_phase`, `assert_phase` - Placeholder implementations that print messages
- **Folding Engine**: `fold`, `unfold` - Simulate folding operations without actual cryptographic implementation
- **Superposition Execution**: `superpose`, `collapse_*` - Simulate parallel execution in different phases
- **Network Layer**: `transmit`, `receive` - Print messages instead of actual network operations
- **Security Functions**: `encrypt`, `decrypt`, `hash` - Simplified implementations for demonstration

### Integration Points

When the full Tetra runtime is implemented, the following components will be replaced:

1. **Phase Memory Manager**: Actual phase-local and shared memory allocation
2. **Folding Engine**: Cryptographically secure folding with adaptive noise profiles
3. **Network Layer**: Real network transmission with steganographic protocols
4. **Superposition Executor**: True parallel execution across computational phases
5. **Entropy Tracker**: Real-time entropy measurement and budget enforcement

## Testing the Application

### Unit Tests

```bash
# Run unit tests for the phase_relay module
cargo test phase_relay

# Run all tests
cargo test
```

### Integration Tests

```bash
# Run integration tests (when available)
cargo test --test phase_relay_integration
```

## Customizing the Configuration

### Modifying Relay Parameters

The relay configuration can be customized in the `main` function:

```tetra
let config = RelayConfig {
    source_phases: vec![Phase(0)],
    destination_phases: vec![Phase(3)],
    max_entropy_budget: 15.0,  // Adjust entropy budget
    network_config: NetworkConfig {
        // Modify network settings
        host: "custom.relay.network".to_string(),
        port: 9090,
        // ...
    },
};
```

### Adding New Processing Paths

Additional superposed paths can be added to the `create_superposed_paths` function:

```tetra
let superposed = superpose {
    Phase(1): || {
        // Existing path A
        // ...
    },
    Phase(2): || {
        // Existing path B
        // ...
    },
    Phase(4): || {
        // New path C - add your custom processing
        // ...
    }
};
```

## Troubleshooting

### Common Issues

1. **Compilation Errors**: Ensure all required Tetra standard library modules are available
2. **Runtime Panics**: Check that all phase assertions match expected phase IDs
3. **Network Failures**: Currently simulated - will connect to real network when implemented

### Debugging Tips

1. **Enable Verbose Logging**: Set `RUST_LOG=trace` for maximum detail
2. **Check Phase Assertions**: Ensure all `assert_phase` calls match actual execution phases
3. **Verify Entropy Budgets**: Monitor entropy consumption to stay within configured limits

## Future Development

As the Tetra runtime matures, the Phase Relay application will:

1. **Replace Stubs**: Integrate with actual phase transition and folding implementations
2. **Enhance Security**: Utilize full cryptographic folding and steganographic capabilities
3. **Improve Performance**: Leverage true parallel execution across phases
4. **Add Monitoring**: Real-time entropy tracking and adaptive routing

## Example Output Explanation

When you run the application, you'll see output similar to:

```
Phase Relay Example
===================
Starting relay for message ID: 12345
Folding data for Phase PhaseId::Single(1)
Transmitting data to Phase PhaseId::Single(1)
Executing in Phase 1
Executing in Phase 2
Delivering message payload of 34 bytes
Message relayed successfully!
  Message ID: 12345
  Delivered to Phase: PhaseId::Single(3)
  Total entropy: 8.50
```

This shows:
- Message origination and initial folding
- Transmission to first hop
- Processing in Phase 1 with superposition creation
- Execution of alternative paths in Phase 2
- Final delivery in Phase 3
- Successful completion with entropy tracking