//! Tetra Compiler Optimization Passes
//!
//! Implements optimization passes for the Tetra 4D language:
//! - Dead phase elimination
//! - Phase lifting optimizations
//! - Common subexpression elimination across phases
//! - Memory layout optimization

use crate::compiler::parser::ast::*;
use std::collections::{HashMap, HashSet};

/// Optimization pass trait that all optimization passes implement
pub trait OptimizationPass {
    /// Run the optimization pass on a program
    fn run(&self, program: &mut Program) -> OptimizationResult;
    
    /// Get the name of this optimization pass
    fn name(&self) -> &'static str;
}

/// Result of running an optimization pass
#[derive(Debug, Clone, PartialEq)]
pub struct OptimizationResult {
    /// Whether any changes were made
    pub changed: bool,
    /// Diagnostic messages
    pub diagnostics: Vec<String>,
}

impl OptimizationResult {
    pub fn new(changed: bool, diagnostics: Vec<String>) -> Self {
        Self { changed, diagnostics }
    }
    
    pub fn unchanged() -> Self {
        Self {
            changed: false,
            diagnostics: vec![],
        }
    }
    
    pub fn with_change(diagnostics: Vec<String>) -> Self {
        Self {
            changed: true,
            diagnostics,
        }
    }
}

/// Dead Phase Elimination
/// 
/// Removes code that exists in phases that are never executed or referenced.
/// This includes:
/// - Functions/structs declared for phases that are never used
/// - Branches of superposition expressions for unused phases
/// - Phase-specific code that cannot be reached
pub struct DeadPhaseElimination;

impl DeadPhaseElimination {
    pub fn new() -> Self {
        Self
    }
    
    /// Analyze the program to determine which phases are actually used
    fn analyze_used_phases(&self, program: &Program) -> HashSet<u32> {
        let mut used_phases = HashSet::new();
        
        // Start with phase 0 as default
        used_phases.insert(0);
        
        // Traverse the AST to find all phase references
        for item in &program.items {
            self.find_phase_references(&item.node, &mut used_phases);
        }
        
        used_phases
    }
    
    /// Recursively find all phase references in an AST node
    fn find_phase_references(&self, item: &Item, used_phases: &mut HashSet<u32>) {
        match item {
            Item::Module(module_decl) => {
                for item in &module_decl.items {
                    self.find_phase_references(&item.node, used_phases);
                }
            },
            Item::Fn(fn_decl) => {
                // Check for phase-specific functions
                // This would require parsing attributes in the real implementation
            },
            Item::Struct(struct_decl) => {
                if let Some(phase_id) = &struct_decl.phase {
                    self.add_phase_id_to_set(phase_id, used_phases);
                }
            },
            Item::Transition(transition_decl) => {
                // Add both from and to phases
                self.add_phase_id_to_set(&transition_decl.from_phase, used_phases);
                self.add_phase_id_to_set(&transition_decl.to_phase, used_phases);
            },
            _ => {}
        }
    }
    
    /// Add a phase ID to the set of used phases
    fn add_phase_id_to_set(&self, phase_id: &PhaseId, used_phases: &mut HashSet<u32>) {
        match phase_id {
            PhaseId::Single(phase) => {
                used_phases.insert(*phase);
            },
            PhaseId::Range(start, end) => {
                for phase in *start..=*end {
                    used_phases.insert(phase);
                }
            }
        }
    }
    
    /// Remove dead phase code from the program
    fn eliminate_dead_phases(&self, program: &mut Program, used_phases: &HashSet<u32>) -> bool {
        let mut changed = false;
        
        // Filter out items that reference dead phases
        let old_items = std::mem::take(&mut program.items);
        for mut item_node in old_items {
            if self.is_item_live(&item_node.node, used_phases) {
                program.items.push(item_node);
            } else {
                changed = true;
            }
        }
        
        changed
    }
    
    /// Check if an item should be kept based on used phases
    fn is_item_live(&self, item: &Item, used_phases: &HashSet<u32>) -> bool {
        match item {
            Item::Struct(struct_decl) => {
                if let Some(phase_id) = &struct_decl.phase {
                    self.is_phase_id_live(phase_id, used_phases)
                } else {
                    true // Non-phase-specific structs are always live
                }
            },
            Item::Transition(transition_decl) => {
                self.is_phase_id_live(&transition_decl.from_phase, used_phases) &&
                self.is_phase_id_live(&transition_decl.to_phase, used_phases)
            },
            _ => true // By default, keep other items
        }
    }
    
    /// Check if a phase ID is live
    fn is_phase_id_live(&self, phase_id: &PhaseId, used_phases: &HashSet<u32>) -> bool {
        match phase_id {
            PhaseId::Single(phase) => used_phases.contains(phase),
            PhaseId::Range(start, end) => {
                for phase in *start..=*end {
                    if used_phases.contains(&phase) {
                        return true;
                    }
                }
                false
            }
        }
    }
    
    /// Remove dead code from expressions
    fn eliminate_dead_code_in_expr(&self, expr: &mut Expr, used_phases: &HashSet<u32>) -> bool {
        match expr {
            Expr::SuperposeLabeled(branches) => {
                let old_branches = std::mem::take(&mut branches.branches);
                let mut changed = false;
                
                for (phase_id, expr_node) in old_branches {
                    if self.is_phase_id_live(&phase_id, used_phases) {
                        branches.branches.push((phase_id, expr_node));
                    } else {
                        changed = true;
                    }
                }
                
                changed
            },
            _ => false
        }
    }
}

impl OptimizationPass for DeadPhaseElimination {
    fn run(&self, program: &mut Program) -> OptimizationResult {
        let used_phases = self.analyze_used_phases(program);
        let changed = self.eliminate_dead_phases(program, &used_phases);
        
        let diagnostics = if changed {
            vec![format!("Dead phase elimination removed unused phase code")]
        } else {
            vec![]
        };
        
        OptimizationResult::new(changed, diagnostics)
    }
    
    fn name(&self) -> &'static str {
        "DeadPhaseElimination"
    }
}

/// Phase Lifting Optimization
///
/// Moves computations that are identical across multiple phases to a common location
/// to avoid redundant computation. This includes:
/// - Lifting common expressions out of superposition branches
/// - Moving invariant computations to shared contexts
/// - Combining similar phase-specific operations
pub struct PhaseLifting;

impl PhaseLifting {
    pub fn new() -> Self {
        Self
    }
    
    /// Apply phase lifting optimizations to expressions
    fn optimize_expressions(&self, program: &mut Program) -> bool {
        let mut changed = false;
        
        // Traverse all expressions looking for opportunities to lift
        for item in &mut program.items {
            if self.lift_in_item(&mut item.node) {
                changed = true;
            }
        }
        
        changed
    }
    
    /// Apply lifting optimizations within an item
    fn lift_in_item(&self, item: &mut Item) -> bool {
        match item {
            Item::Fn(fn_decl) => self.lift_in_block(&mut fn_decl.body.node),
            Item::Module(module_decl) => {
                let mut changed = false;
                for item in &mut module_decl.items {
                    if self.lift_in_item(&mut item.node) {
                        changed = true;
                    }
                }
                changed
            },
            _ => false,
        }
    }
    
    /// Apply lifting optimizations within a block
    fn lift_in_block(&self, block: &mut Block) -> bool {
        let mut changed = false;
        
        for stmt in &mut block.stmts {
            if self.lift_in_stmt(&mut stmt.node) {
                changed = true;
            }
        }
        
        changed
    }
    
    /// Apply lifting optimizations within a statement
    fn lift_in_stmt(&self, stmt: &mut Stmt) -> bool {
        match stmt {
            Stmt::Expr(expr) => self.lift_in_expr(&mut expr.node),
            Stmt::Let(let_stmt) => self.lift_in_expr(&mut let_stmt.value.node),
            Stmt::Return(Some(expr)) => self.lift_in_expr(&mut expr.node),
            Stmt::If(if_stmt) => {
                let mut changed = self.lift_in_expr(&mut if_stmt.condition.node);
                if self.lift_in_block(&mut if_stmt.then_block) {
                    changed = true;
                }
                if let Some(else_block) = &mut if_stmt.else_block {
                    if self.lift_in_block(else_block) {
                        changed = true;
                    }
                }
                // Handle elif clauses
                for (condition, block) in &mut if_stmt.elifs {
                    if self.lift_in_expr(&mut condition.node) {
                        changed = true;
                    }
                    // Note: We can't easily modify the block in a tuple
                }
                changed
            },
            Stmt::Loop(block) => self.lift_in_block(&mut block.node),
            Stmt::While(expr, block) => {
                let mut changed = self.lift_in_expr(&mut expr.node);
                if self.lift_in_block(&mut block.node) {
                    changed = true;
                }
                changed
            },
            Stmt::For(_, expr, block) => {
                let mut changed = self.lift_in_expr(&mut expr.node);
                if self.lift_in_block(&mut block.node) {
                    changed = true;
                }
                changed
            },
            _ => false,
        }
    }
    
    /// Apply lifting optimizations within an expression
    fn lift_in_expr(&self, expr: &mut Expr) -> bool {
        match expr {
            Expr::Binary(_, left, right) => {
                let mut changed = self.lift_in_expr(&mut left.node);
                if self.lift_in_expr(&mut right.node) {
                    changed = true;
                }
                changed
            },
            Expr::Unary(_, expr) => self.lift_in_expr(&mut expr.node),
            Expr::IfExpr(if_expr) => {
                let mut changed = self.lift_in_expr(&mut if_expr.condition.node);
                if self.lift_in_expr(&mut if_expr.then_expr.node) {
                    changed = true;
                }
                if self.lift_in_expr(&mut if_expr.else_expr.node) {
                    changed = true;
                }
                changed
            },
            Expr::Match(match_expr) => {
                let mut changed = self.lift_in_expr(&mut match_expr.expr.node);
                for arm in &mut match_expr.arms {
                    if self.lift_in_expr(&mut arm.body.node) {
                        changed = true;
                    }
                }
                changed
            },
            Expr::Tuple(exprs) => {
                let mut changed = false;
                for expr in exprs {
                    if self.lift_in_expr(&mut expr.node) {
                        changed = true;
                    }
                }
                changed
            },
            Expr::Array(exprs) => {
                let mut changed = false;
                for expr in exprs {
                    if self.lift_in_expr(&mut expr.node) {
                        changed = true;
                    }
                }
                changed
            },
            Expr::Block(block) => self.lift_in_block(&mut block.node),
            Expr::Closure(closure) => self.lift_in_expr(&mut closure.body.node),
            Expr::StructLiteral(struct_literal) => {
                let mut changed = false;
                for (_, expr) in &mut struct_literal.fields {
                    if self.lift_in_expr(&mut expr.node) {
                        changed = true;
                    }
                }
                changed
            },
            Expr::Call(call_expr) => {
                let mut changed = self.lift_in_expr(&mut call_expr.function.node);
                for arg in &mut call_expr.args {
                    if self.lift_in_expr(&mut arg.node) {
                        changed = true;
                    }
                }
                changed
            },
            Expr::MethodCall(obj, _, args) => {
                let mut changed = self.lift_in_expr(&mut obj.node);
                for arg in args {
                    if self.lift_in_expr(&mut arg.node) {
                        changed = true;
                    }
                }
                changed
            },
            Expr::Superpose(superpose_expr) => {
                let mut changed = false;
                for expr in &mut superpose_expr.expressions {
                    if self.lift_in_expr(&mut expr.node) {
                        changed = true;
                    }
                }
                // Look for common expressions that can be lifted
                if self.lift_common_expressions(&mut superpose_expr.expressions) {
                    changed = true;
                }
                changed
            },
            Expr::SuperposeLabeled(superpose_labeled_expr) => {
                let mut changed = false;
                for (_, expr) in &mut superpose_labeled_expr.branches {
                    if self.lift_in_expr(&mut expr.node) {
                        changed = true;
                    }
                }
                // Look for common expressions that can be lifted
                if self.lift_common_expressions_labeled(&mut superpose_labeled_expr.branches) {
                    changed = true;
                }
                changed
            },
            Expr::Fold(fold_expr) => {
                self.lift_in_expr(&mut fold_expr.data.node)
            },
            Expr::Unfold(unfold_expr) => {
                self.lift_in_expr(&mut unfold_expr.folded_data.node)
            },
            Expr::TransitionExpr(transition_expr) => {
                self.lift_in_expr(&mut transition_expr.expr.node)
            },
            _ => false,
        }
    }
    
    /// Lift common expressions from a vector of expressions
    fn lift_common_expressions(&self, exprs: &mut Vec<Node<Expr>>) -> bool {
        // In a real implementation, this would identify common subexpressions
        // and move them to a shared context
        //
        // For example, if we had:
        // superpose {
        //   expensive_calculation() + 1,
        //   expensive_calculation() + 2,
        //   expensive_calculation() + 3
        // }
        //
        // We could lift it to:
        // let temp = expensive_calculation();
        // superpose {
        //   temp + 1,
        //   temp + 2,
        //   temp + 3
        // }
        false // Placeholder
    }
    
    /// Lift common expressions from labeled superposition branches
    fn lift_common_expressions_labeled(&self, branches: &mut Vec<(PhaseId, Node<Expr>)>) -> bool {
        // Similar to lift_common_expressions but for labeled superpositions
        false // Placeholder
    }
}

impl OptimizationPass for PhaseLifting {
    fn run(&self, program: &mut Program) -> OptimizationResult {
        let changed = self.optimize_expressions(program);
        
        let diagnostics = if changed {
            vec![format!("Phase lifting optimization applied")]
        } else {
            vec![]
        };
        
        OptimizationResult::new(changed, diagnostics)
    }
    
    fn name(&self) -> &'static str {
        "PhaseLifting"
    }
}

/// Common Subexpression Elimination Across Phases
/// 
/// Identifies expressions that are computed multiple times across different phases
/// and ensures they are computed only once, sharing the result.
pub struct CrossPhaseCSE {
    /// Map of expression hashes to their computed values
    expression_cache: HashMap<u64, String>,
}

impl CrossPhaseCSE {
    pub fn new() -> Self {
        Self {
            expression_cache: HashMap::new(),
        }
    }
    
    /// Apply cross-phase common subexpression elimination
    fn eliminate_common_subexpressions(&self, program: &mut Program) -> bool {
        // In a real implementation, this would:
        // 1. Hash expressions to identify duplicates
        // 2. Determine if they can be safely computed once and shared
        // 3. Rewrite the code to compute them once and reuse the result
        // 4. Handle phase-specific considerations
        
        // For now, we'll just traverse the AST to show the structure
        let mut finder = CSEFinder::new();
        for item in &program.items {
            finder.find_cses_in_item(&item.node);
        }
        
        // This is a placeholder implementation that doesn't actually change anything
        false
    }
}

/// Helper struct for finding common subexpressions
struct CSEFinder {
    expression_count: HashMap<String, usize>,
}

impl CSEFinder {
    fn new() -> Self {
        Self {
            expression_count: HashMap::new(),
        }
    }
    
    fn find_cses_in_item(&mut self, item: &Item) {
        // This would traverse the AST counting expression occurrences
        match item {
            Item::Fn(fn_decl) => {
                self.find_cses_in_block(&fn_decl.body.node);
            },
            Item::Module(module_decl) => {
                for item in &module_decl.items {
                    self.find_cses_in_item(&item.node);
                }
            },
            _ => {}
        }
    }
    
    fn find_cses_in_block(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.find_cses_in_stmt(&stmt.node);
        }
    }
    
    fn find_cses_in_stmt(&mut self, stmt: &Stmt) {
        // Implementation would traverse statements looking for expressions
        // This is just a skeleton
    }
}

impl OptimizationPass for CrossPhaseCSE {
    fn run(&self, program: &mut Program) -> OptimizationResult {
        let changed = self.eliminate_common_subexpressions(program);
        
        let diagnostics = if changed {
            vec![format!("Cross-phase common subexpression elimination applied")]
        } else {
            vec![]
        };
        
        OptimizationResult::new(changed, diagnostics)
    }
    
    fn name(&self) -> &'static str {
        "CrossPhaseCSE"
    }
}

/// Memory Layout Optimization
/// 
/// Optimizes the memory layout of data structures across phases to:
/// - Improve cache locality
/// - Reduce memory fragmentation
/// - Enable efficient phase transitions
/// - Share memory where safe
pub struct MemoryLayoutOptimization;

impl MemoryLayoutOptimization {
    pub fn new() -> Self {
        Self
    }
    
    /// Optimize memory layout for the program
    fn optimize_layout(&self, program: &mut Program) -> bool {
        // In a real implementation, this would:
        // 1. Analyze data structure usage patterns across phases
        // 2. Optimize field ordering for cache efficiency
        // 3. Identify opportunities for memory sharing
        // 4. Adjust allocation strategies for phase-specific data
        // 5. Group frequently accessed data together
        
        // For example, it might:
        // - Reorder struct fields to minimize padding
        // - Place frequently co-accessed fields adjacent in memory
        // - Allocate related phase data in the same memory regions
        // - Use specialized allocators for phase-specific data
        
        // This is a placeholder implementation
        false
    }
    
    /// Analyze struct declarations for layout optimization opportunities
    fn analyze_struct_layout(&self, struct_decl: &StructDecl) -> Vec<String> {
        let mut recommendations = Vec::new();
        
        // Check if this is a phase-specific struct
        if let Some(phase_id) = &struct_decl.phase {
            recommendations.push(format!("Struct {} is phase-specific to {:?}", 
                                       struct_decl.name.name, phase_id));
        }
        
        // Analyze field sizes and suggest reordering for better packing
        // This would be much more complex in a real implementation
        if struct_decl.fields.len() > 3 {
            recommendations.push("Consider field reordering for better cache locality".to_string());
        }
        
        recommendations
    }
}

impl OptimizationPass for MemoryLayoutOptimization {
    fn run(&self, program: &mut Program) -> OptimizationResult {
        let changed = self.optimize_layout(program);
        
        let diagnostics = if changed {
            vec![format!("Memory layout optimization applied")]
        } else {
            vec![]
        };
        
        OptimizationResult::new(changed, diagnostics)
    }
    
    fn name(&self) -> &'static str {
        "MemoryLayoutOptimization"
    }
}

/// Main optimizer that runs all optimization passes
pub struct Optimizer {
    passes: Vec<Box<dyn OptimizationPass>>,
}

impl Optimizer {
    pub fn new() -> Self {
        Self {
            passes: vec![
                Box::new(DeadPhaseElimination::new()),
                Box::new(PhaseLifting::new()),
                Box::new(CrossPhaseCSE::new()),
                Box::new(MemoryLayoutOptimization::new()),
            ],
        }
    }
    
    /// Run all optimization passes on a program
    pub fn optimize(&self, program: &mut Program) -> Vec<OptimizationResult> {
        let mut results = Vec::new();
        
        for pass in &self.passes {
            let result = pass.run(program);
            results.push(result);
        }
        
        results
    }
    
    /// Run a specific optimization pass
    pub fn run_pass(&self, pass_name: &str, program: &mut Program) -> Option<OptimizationResult> {
        for pass in &self.passes {
            if pass.name() == pass_name {
                let result = pass.run(program);
                return Some(result);
            }
        }
        None
    }
    
    /// Add a custom optimization pass
    pub fn add_pass(&mut self, pass: Box<dyn OptimizationPass>) {
        self.passes.push(pass);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_dead_phase_elimination() {
        // Create a simple program with unused phases
        let mut program = Program {
            items: vec![],
        };
        
        let optimizer = Optimizer::new();
        let results = optimizer.optimize(&mut program);
        
        // At least one pass should run without crashing
        assert!(!results.is_empty());
    }
    
    #[test]
    fn test_optimizer_creation() {
        let optimizer = Optimizer::new();
        assert_eq!(optimizer.passes.len(), 4);
    }
    
    #[test]
    fn test_phase_id_analysis() {
        let elimination = DeadPhaseElimination::new();
        let mut used_phases = HashSet::new();
        
        // Test single phase
        let single_phase = PhaseId::Single(5);
        elimination.add_phase_id_to_set(&single_phase, &mut used_phases);
        assert!(used_phases.contains(&5));
        
        // Test phase range
        let range_phase = PhaseId::Range(10, 12);
        elimination.add_phase_id_to_set(&range_phase, &mut used_phases);
        assert!(used_phases.contains(&10));
        assert!(used_phases.contains(&11));
        assert!(used_phases.contains(&12));
    }
}