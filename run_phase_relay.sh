#!/bin/bash

# Phase Relay Demo Runner
# This script compiles and runs the phase_relay demo

echo "Compiling Phase Relay Demo..."
if rustc phase_relay_demo.rs -o phase_relay_demo; then
    echo "Compilation successful!"
    echo "Running Phase Relay Demo..."
    echo "========================================"
    ./phase_relay_demo
    echo "========================================"
    echo "Demo completed."
else
    echo "Compilation failed. Please check the Rust code for errors."
fi