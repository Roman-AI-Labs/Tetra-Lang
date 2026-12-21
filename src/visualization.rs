//! Visualization Tools for 4D Execution
//!
//! Provides visualization capabilities for understanding 4D execution flows,
//! phase transitions, and superposition states in Tetra programs.

use std::collections::HashMap;
use std::fmt;

/// Represents a point in 4D space (3D + phase)
#[derive(Debug, Clone)]
pub struct Point4D {
    /// X coordinate
    pub x: f64,
    /// Y coordinate
    pub y: f64,
    /// Z coordinate
    pub z: f64,
    /// Phase coordinate
    pub phase: f64,
}

impl Point4D {
    /// Create a new 4D point
    pub fn new(x: f64, y: f64, z: f64, phase: f64) -> Self {
        Self { x, y, z, phase }
    }
}

/// Represents a phase transition in the visualization
#[derive(Debug, Clone)]
pub struct PhaseTransitionVisualization {
    /// Source phase ID
    pub from_phase: u32,
    /// Destination phase ID
    pub to_phase: u32,
    /// Transition time
    pub timestamp: std::time::SystemTime,
    /// Data being transferred
    pub data: String,
}

/// Visualization configuration
#[derive(Debug, Clone)]
pub struct VisualizationConfig {
    /// Width of the visualization canvas
    pub width: u32,
    /// Height of the visualization canvas
    pub height: u32,
    /// Whether to show phase labels
    pub show_phase_labels: bool,
    /// Whether to show data flow
    pub show_data_flow: bool,
    /// Color scheme for different phases
    pub color_scheme: HashMap<u32, (u8, u8, u8)>,
}

impl Default for VisualizationConfig {
    fn default() -> Self {
        let mut color_scheme = HashMap::new();
        color_scheme.insert(0, (255, 0, 0));   // Red for phase 0
        color_scheme.insert(1, (0, 255, 0)); // Green for phase 1
        color_scheme.insert(2, (0, 0, 255)); // Blue for phase 2
        color_scheme.insert(3, (255, 255, 0)); // Yellow for phase 3
        
        Self {
            width: 800,
            height: 600,
            show_phase_labels: true,
            show_data_flow: true,
            color_scheme,
        }
    }
}

/// 4D Execution Visualizer
pub struct ExecutionVisualizer {
    /// Configuration for the visualization
    config: VisualizationConfig,
    /// Points representing execution states
    points: Vec<Point4D>,
    /// Phase transitions
    transitions: Vec<PhaseTransitionVisualization>,
    /// Superposition states
    superpositions: Vec<SuperpositionVisualization>,
}

/// Represents a superposition state in the visualization
#[derive(Debug, Clone)]
pub struct SuperpositionVisualization {
    /// Phases involved in the superposition
    pub phases: Vec<u32>,
    /// Probability amplitudes for each phase
    pub amplitudes: Vec<f64>,
    /// Timestamp when superposition was created
    pub timestamp: std::time::SystemTime,
}

impl fmt::Display for Point4D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({:.2}, {:.2}, {:.2}, {:.2})", self.x, self.y, self.z, self.phase)
    }
}

impl ExecutionVisualizer {
    /// Create a new visualizer with default configuration
    pub fn new() -> Self {
        Self {
            config: VisualizationConfig::default(),
            points: Vec::new(),
            transitions: Vec::new(),
            superpositions: Vec::new(),
        }
    }

    /// Create a new visualizer with custom configuration
    pub fn with_config(config: VisualizationConfig) -> Self {
        Self {
            config,
            points: Vec::new(),
            transitions: Vec::new(),
            superpositions: Vec::new(),
        }
    }

    /// Add a point to the visualization
    pub fn add_point(&mut self, point: Point4D) {
        self.points.push(point);
    }

    /// Add a phase transition to the visualization
    pub fn add_transition(&mut self, from_phase: u32, to_phase: u32, data: &str) {
        self.transitions.push(PhaseTransitionVisualization {
            from_phase,
            to_phase,
            timestamp: std::time::SystemTime::now(),
            data: data.to_string(),
        });
    }

    /// Add a superposition state to the visualization
    pub fn add_superposition(&mut self, phases: Vec<u32>, amplitudes: Vec<f64>) {
        self.superpositions.push(SuperpositionVisualization {
            phases,
            amplitudes,
            timestamp: std::time::SystemTime::now(),
        });
    }

    /// Generate ASCII art representation of the visualization
    pub fn generate_ascii_visualization(&self) -> String {
        let mut output = String::new();
        output.push_str("4D Execution Visualization\n");
        output.push_str("==========================\n\n");
        
        // Show points
        if !self.points.is_empty() {
            output.push_str("Execution Points:\n");
            for (i, point) in self.points.iter().enumerate() {
                output.push_str(&format!("  {}: {}\n", i, point));
            }
            output.push_str("\n");
        }
        
        // Show transitions
        if !self.transitions.is_empty() {
            output.push_str("Phase Transitions:\n");
            for transition in &self.transitions {
                output.push_str(&format!("  Phase {} → Phase {} ({})\n", 
                                         transition.from_phase, 
                                         transition.to_phase,
                                         transition.data));
            }
            output.push_str("\n");
        }
        
        // Show superpositions
        if !self.superpositions.is_empty() {
            output.push_str("Superposition States:\n");
            for (i, sup) in self.superpositions.iter().enumerate() {
                output.push_str(&format!("  Superposition {}:\n", i));
                for (j, phase) in sup.phases.iter().enumerate() {
                    let amplitude = if j < sup.amplitudes.len() { sup.amplitudes[j] } else { 0.0 };
                    output.push_str(&format!("    Phase {}: {:.2}\n", phase, amplitude));
                }
            }
            output.push_str("\n");
        }
        
        output
    }

    /// Generate SVG representation of the visualization
    pub fn generate_svg_visualization(&self) -> String {
        let mut svg = String::new();
        svg.push_str(&format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<svg width="{}" height="{}" xmlns="http://www.w3.org/2000/svg">
"#, self.config.width, self.config.height));
        
        svg.push_str("  <!-- Background -->\n");
        svg.push_str(&format!(r#"  <rect width="{}" height="{}" fill="white"/>"#, 
                             self.config.width, self.config.height));
        
        // Draw grid lines for 3D projection
        svg.push_str("\n  <!-- Grid lines -->\n");
        for i in 0..10 {
            let x = (i as f64 / 9.0) * self.config.width as f64;
            svg.push_str(&format!("  <line x1=\"{}\" y1=\"0\" x2=\"{}\" y2=\"{}\" stroke=\"#eee\" stroke-width=\"1\"/>\n", 
                                 x, x, self.config.height));
            let y = (i as f64 / 9.0) * self.config.height as f64;
            svg.push_str(&format!("  <line x1=\"0\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#eee\" stroke-width=\"1\"/>\n", 
                                 y, self.config.width, y));
        }
        
        // Draw points
        svg.push_str("\n  <!-- Execution points -->\n");
        for point in &self.points {
            // Project 4D to 2D (simplified)
            let x = (point.x.abs() % 1.0) * self.config.width as f64;
            let y = (point.y.abs() % 1.0) * self.config.height as f64;
            
            // Get color based on phase
            let phase_color = self.get_phase_color(point.phase as u32);
            svg.push_str(&format!("  <circle cx=\"{}\" cy=\"{}\" r=\"5\" fill=\"rgb({},{},{})\"/>\n", 
                                 x, y, phase_color.0, phase_color.1, phase_color.2));
        }
        
        // Draw transitions
        if self.config.show_data_flow && !self.transitions.is_empty() {
            svg.push_str("\n  <!-- Transitions -->\n");
            for transition in &self.transitions {
                // Simplified positioning
                let from_x = 100.0 + (transition.from_phase as f64 * 50.0) % (self.config.width as f64 - 200.0);
                let from_y = 100.0 + (transition.from_phase as f64 * 30.0) % (self.config.height as f64 - 200.0);
                let to_x = 100.0 + (transition.to_phase as f64 * 50.0) % (self.config.width as f64 - 200.0);
                let to_y = 100.0 + (transition.to_phase as f64 * 30.0) % (self.config.height as f64 - 200.0);
                
                svg.push_str(&format!("  <line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\" stroke-width=\"2\" marker-end=\"url(#arrow)\"/>\n", 
                                     from_x, from_y, to_x, to_y));
            }
        }
        
        // Add arrow marker definition
        svg.push_str(r#"
  <defs>
    <marker id="arrow" markerWidth="10" markerHeight="10" refX="5" refY="5"
            orient="auto-start-reverse" markerUnits="strokeWidth">
      <path d="M 0 0 L 10 5 L 0 10 z" fill="black"/>
    </marker>
  </defs>
"#);
        
        svg.push_str("</svg>\n");
        svg
    }

    /// Get color for a phase based on the color scheme
    fn get_phase_color(&self, phase: u32) -> (u8, u8, u8) {
        *self.config.color_scheme.get(&phase).unwrap_or(&(128, 128, 128))
    }

    /// Export visualization data as JSON
    pub fn export_json(&self) -> String {
        use serde_json::{json, Value};
        
        let points_json: Vec<Value> = self.points.iter().map(|p| {
            json!({
                "x": p.x,
                "y": p.y,
                "z": p.z,
                "phase": p.phase
            })
        }).collect();
        
        let transitions_json: Vec<Value> = self.transitions.iter().map(|t| {
            json!({
                "from_phase": t.from_phase,
                "to_phase": t.to_phase,
                "data": t.data,
                "timestamp": format!("{:?}", t.timestamp)
            })
        }).collect();
        
        let superpositions_json: Vec<Value> = self.superpositions.iter().map(|s| {
            json!({
                "phases": s.phases,
                "amplitudes": s.amplitudes,
                "timestamp": format!("{:?}", s.timestamp)
            })
        }).collect();
        
        let json_data = json!({
            "config": {
                "width": self.config.width,
                "height": self.config.height,
                "show_phase_labels": self.config.show_phase_labels,
                "show_data_flow": self.config.show_data_flow
            },
            "points": points_json,
            "transitions": transitions_json,
            "superpositions": superpositions_json
        });
        
        serde_json::to_string_pretty(&json_data).unwrap_or_else(|_| "{}".to_string())
    }

    /// Clear all visualization data
    pub fn clear(&mut self) {
        self.points.clear();
        self.transitions.clear();
        self.superpositions.clear();
    }
}

/// Timeline visualization for phase execution
pub struct TimelineVisualizer {
    /// Events in chronological order
    events: Vec<ExecutionEvent>,
}

/// Represents an execution event in the timeline
#[derive(Debug, Clone)]
pub struct ExecutionEvent {
    /// Timestamp of the event
    pub timestamp: std::time::SystemTime,
    /// Type of event
    pub event_type: EventType,
    /// Description of the event
    pub description: String,
    /// Phase associated with the event
    pub phase: Option<u32>,
}

/// Type of execution event
#[derive(Debug, Clone)]
pub enum EventType {
    /// Phase transition
    PhaseTransition,
    /// Function call
    FunctionCall,
    /// Superposition creation
    SuperpositionCreation,
    /// Superposition collapse
    SuperpositionCollapse,
    /// Data folding
    DataFolding,
    /// Data unfolding
    DataUnfolding,
    /// Memory allocation
    MemoryAllocation,
    /// Memory deallocation
    MemoryDeallocation,
}

impl fmt::Display for EventType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EventType::PhaseTransition => write!(f, "Phase Transition"),
            EventType::FunctionCall => write!(f, "Function Call"),
            EventType::SuperpositionCreation => write!(f, "Superposition Creation"),
            EventType::SuperpositionCollapse => write!(f, "Superposition Collapse"),
            EventType::DataFolding => write!(f, "Data Folding"),
            EventType::DataUnfolding => write!(f, "Data Unfolding"),
            EventType::MemoryAllocation => write!(f, "Memory Allocation"),
            EventType::MemoryDeallocation => write!(f, "Memory Deallocation"),
        }
    }
}

impl TimelineVisualizer {
    /// Create a new timeline visualizer
    pub fn new() -> Self {
        Self {
            events: Vec::new(),
        }
    }

    /// Add an event to the timeline
    pub fn add_event(&mut self, event_type: EventType, description: &str, phase: Option<u32>) {
        self.events.push(ExecutionEvent {
            timestamp: std::time::SystemTime::now(),
            event_type,
            description: description.to_string(),
            phase,
        });
    }

    /// Generate ASCII timeline visualization
    pub fn generate_timeline(&self) -> String {
        let mut output = String::new();
        output.push_str("Execution Timeline\n");
        output.push_str("==================\n\n");
        
        // Sort events by timestamp
        let mut sorted_events = self.events.clone();
        sorted_events.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
        
        for event in sorted_events {
            let time_str = format!("{:?}", event.timestamp);
            let phase_str = if let Some(phase) = event.phase {
                format!("Phase {}", phase)
            } else {
                "Global".to_string()
            };
            
            output.push_str(&format!("[{}] {} - {} ({})\n", 
                                   time_str, 
                                   event.event_type, 
                                   event.description, 
                                   phase_str));
        }
        
        output
    }

    /// Clear all events
    pub fn clear(&mut self) {
        self.events.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_point_creation() {
        let point = Point4D::new(1.0, 2.0, 3.0, 4.0);
        assert_eq!(point.x, 1.0);
        assert_eq!(point.y, 2.0);
        assert_eq!(point.z, 3.0);
        assert_eq!(point.phase, 4.0);
    }

    #[test]
    fn test_visualizer_creation() {
        let visualizer = ExecutionVisualizer::new();
        assert_eq!(visualizer.points.len(), 0);
        assert_eq!(visualizer.transitions.len(), 0);
        assert_eq!(visualizer.superpositions.len(), 0);
    }

    #[test]
    fn test_add_point() {
        let mut visualizer = ExecutionVisualizer::new();
        let point = Point4D::new(1.0, 2.0, 3.0, 4.0);
        visualizer.add_point(point);
        assert_eq!(visualizer.points.len(), 1);
    }

    #[test]
    fn test_ascii_visualization() {
        let mut visualizer = ExecutionVisualizer::new();
        let point = Point4D::new(1.0, 2.0, 3.0, 4.0);
        visualizer.add_point(point);
        visualizer.add_transition(0, 1, "test_data");
        
        let ascii_output = visualizer.generate_ascii_visualization();
        assert!(!ascii_output.is_empty());
        assert!(ascii_output.contains("Execution Points"));
        assert!(ascii_output.contains("Phase Transitions"));
    }

    #[test]
    fn test_timeline_visualizer() {
        let mut timeline = TimelineVisualizer::new();
        timeline.add_event(EventType::PhaseTransition, "Transition from 0 to 1", Some(0));
        timeline.add_event(EventType::FunctionCall, "Called main()", None);
        
        let timeline_output = timeline.generate_timeline();
        assert!(!timeline_output.is_empty());
        assert!(timeline_output.contains("Phase Transition"));
        assert!(timeline_output.contains("Function Call"));
    }
}