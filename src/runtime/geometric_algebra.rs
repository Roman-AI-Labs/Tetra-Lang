//! Geometric Algebra Utilities for Tetra
//!
//! This module provides geometric algebra operations for 4D spatial computations
//! in Tetra's execution model. Implements multivectors, blades, and geometric products.


use std::ops::{Add, Sub, Mul, Neg, Div};
use std::fmt;

/// Scalar type for geometric algebra computations
pub type Scalar = f64;

/// A multivector in 4D geometric algebra (Cl(4,0))
/// Represented as a linear combination of basis blades
#[derive(Debug, Clone, PartialEq)]
pub struct Multivector4D {
    /// Grade-0 part (scalar)
    pub scalar: Scalar,
    /// Grade-1 parts (vectors e1, e2, e3, e4)
    pub e1: Scalar,
    pub e2: Scalar,
    pub e3: Scalar,
    pub e4: Scalar,
    /// Grade-2 parts (bivectors e12, e13, e14, e23, e24, e34)
    pub e12: Scalar,
    pub e13: Scalar,
    pub e14: Scalar,
    pub e23: Scalar,
    pub e24: Scalar,
    pub e34: Scalar,
    /// Grade-3 parts (trivectors e123, e124, e134, e234)
    pub e123: Scalar,
    pub e124: Scalar,
    pub e134: Scalar,
    pub e234: Scalar,
    /// Grade-4 part (pseudoscalar e1234)
    pub e1234: Scalar,
}

impl Multivector4D {
    /// Create a new multivector with all components zero
    pub fn new() -> Self {
        Self {
            scalar: 0.0,
            e1: 0.0, e2: 0.0, e3: 0.0, e4: 0.0,
            e12: 0.0, e13: 0.0, e14: 0.0, e23: 0.0, e24: 0.0, e34: 0.0,
            e123: 0.0, e124: 0.0, e134: 0.0, e234: 0.0,
            e1234: 0.0,
        }
    }
    
    /// Create a scalar multivector
    pub fn from_scalar(s: Scalar) -> Self {
        Self {
            scalar: s,
            ..Self::new()
        }
    }
    
    /// Create a vector multivector
    pub fn from_vector(e1: Scalar, e2: Scalar, e3: Scalar, e4: Scalar) -> Self {
        Self {
            e1, e2, e3, e4,
            ..Self::new()
        }
    }
    
    /// Get the grade of this multivector (0-4)
    pub fn grade(&self) -> usize {
        if self.is_scalar() { 0 }
        else if self.is_vector() { 1 }
        else if self.is_bivector() { 2 }
        else if self.is_trivector() { 3 }
        else if self.is_pseudoscalar() { 4 }
        else { 5 } // Mixed grade
    }
    
    /// Check if this is a pure scalar
    pub fn is_scalar(&self) -> bool {
        self.e1 == 0.0 && self.e2 == 0.0 && self.e3 == 0.0 && self.e4 == 0.0 &&
        self.e12 == 0.0 && self.e13 == 0.0 && self.e14 == 0.0 && 
        self.e23 == 0.0 && self.e24 == 0.0 && self.e34 == 0.0 &&
        self.e123 == 0.0 && self.e124 == 0.0 && self.e134 == 0.0 && self.e234 == 0.0 &&
        self.e1234 == 0.0
    }
    
    /// Check if this is a pure vector
    pub fn is_vector(&self) -> bool {
        self.scalar == 0.0 &&
        self.e12 == 0.0 && self.e13 == 0.0 && self.e14 == 0.0 && 
        self.e23 == 0.0 && self.e24 == 0.0 && self.e34 == 0.0 &&
        self.e123 == 0.0 && self.e124 == 0.0 && self.e134 == 0.0 && self.e234 == 0.0 &&
        self.e1234 == 0.0
    }
    
    /// Check if this is a pure bivector
    pub fn is_bivector(&self) -> bool {
        self.scalar == 0.0 && self.e1 == 0.0 && self.e2 == 0.0 && self.e3 == 0.0 && self.e4 == 0.0 &&
        self.e123 == 0.0 && self.e124 == 0.0 && self.e134 == 0.0 && self.e234 == 0.0 &&
        self.e1234 == 0.0
    }
    
    /// Check if this is a pure trivector
    pub fn is_trivector(&self) -> bool {
        self.scalar == 0.0 && self.e1 == 0.0 && self.e2 == 0.0 && self.e3 == 0.0 && self.e4 == 0.0 &&
        self.e12 == 0.0 && self.e13 == 0.0 && self.e14 == 0.0 && 
        self.e23 == 0.0 && self.e24 == 0.0 && self.e34 == 0.0 &&
        self.e1234 == 0.0
    }
    
    /// Check if this is a pure pseudoscalar
    pub fn is_pseudoscalar(&self) -> bool {
        self.scalar == 0.0 && self.e1 == 0.0 && self.e2 == 0.0 && self.e3 == 0.0 && self.e4 == 0.0 &&
        self.e12 == 0.0 && self.e13 == 0.0 && self.e14 == 0.0 && 
        self.e23 == 0.0 && self.e24 == 0.0 && self.e34 == 0.0 &&
        self.e123 == 0.0 && self.e124 == 0.0 && self.e134 == 0.0 && self.e234 == 0.0
    }
    
    /// Calculate the magnitude (norm) of this multivector
    pub fn magnitude(&self) -> Scalar {
        let sum_squares = 
            self.scalar * self.scalar +
            self.e1 * self.e1 + self.e2 * self.e2 + self.e3 * self.e3 + self.e4 * self.e4 +
            self.e12 * self.e12 + self.e13 * self.e13 + self.e14 * self.e14 + 
            self.e23 * self.e23 + self.e24 * self.e24 + self.e34 * self.e34 +
            self.e123 * self.e123 + self.e124 * self.e124 + self.e134 * self.e134 + self.e234 * self.e234 +
            self.e1234 * self.e1234;
        
        sum_squares.sqrt()
    }
    
    /// Normalize this multivector
    pub fn normalize(&self) -> Multivector4D {
        let mag = self.magnitude();
        if mag != 0.0 {
            self.clone() / mag
        } else {
            self.clone()
        }
    }
    
    /// Reverse of the multivector (reverses the order of basis elements)
    pub fn reverse(&self) -> Multivector4D {
        Multivector4D {
            scalar: self.scalar,
            e1: self.e1, e2: self.e2, e3: self.e3, e4: self.e4,
            e12: -self.e12, e13: -self.e13, e14: -self.e14, 
            e23: -self.e23, e24: -self.e24, e34: -self.e34,
            e123: -self.e123, e124: -self.e124, e134: -self.e134, e234: -self.e234,
            e1234: self.e1234,
        }
    }
    
    /// Conjugate of the multivector
    pub fn conjugate(&self) -> Multivector4D {
        Multivector4D {
            scalar: self.scalar,
            e1: -self.e1, e2: -self.e2, e3: -self.e3, e4: -self.e4,
            e12: -self.e12, e13: -self.e13, e14: -self.e14, 
            e23: -self.e23, e24: -self.e24, e34: -self.e34,
            e123: self.e123, e124: self.e124, e134: self.e134, e234: self.e234,
            e1234: -self.e1234,
        }
    }
    
    /// Dual of the multivector (Hodge star operator)
    pub fn dual(&self) -> Multivector4D {
        Multivector4D {
            scalar: self.e1234,
            e1: self.e234, e2: -self.e134, e3: self.e124, e4: -self.e123,
            e12: self.e34, e13: -self.e24, e14: self.e23,
            e23: self.e14, e24: -self.e13, e34: self.e12,
            e123: self.e4, e124: -self.e3, e134: self.e2, e234: -self.e1,
            e1234: self.scalar,
        }
    }
}

impl Default for Multivector4D {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for Multivector4D {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut first = true;
        
        if self.scalar != 0.0 {
            write!(f, "{:.3}", self.scalar)?;
            first = false;
        }
        
        if self.e1 != 0.0 {
            if !first { write!(f, " + ")?; }
            write!(f, "{:.3}e1", self.e1)?;
            first = false;
        }
        
        if self.e2 != 0.0 {
            if !first { write!(f, " + ")?; }
            write!(f, "{:.3}e2", self.e2)?;
            first = false;
        }
        
        if self.e3 != 0.0 {
            if !first { write!(f, " + ")?; }
            write!(f, "{:.3}e3", self.e3)?;
            first = false;
        }
        
        if self.e4 != 0.0 {
            if !first { write!(f, " + ")?; }
            write!(f, "{:.3}e4", self.e4)?;
            first = false;
        }
        
        // Continue for other components...
        if self.e12 != 0.0 {
            if !first { write!(f, " + ")?; }
            write!(f, "{:.3}e12", self.e12)?;
            first = false;
        }
        
        if self.e1234 != 0.0 {
            if !first { write!(f, " + ")?; }
            write!(f, "{:.3}e1234", self.e1234)?;
        }
        
        if first {
            write!(f, "0")?;
        }
        
        Ok(())
    }
}

// Arithmetic operations

impl Add for Multivector4D {
    type Output = Multivector4D;
    
    fn add(self, rhs: Self) -> Self::Output {
        Multivector4D {
            scalar: self.scalar + rhs.scalar,
            e1: self.e1 + rhs.e1, e2: self.e2 + rhs.e2, e3: self.e3 + rhs.e3, e4: self.e4 + rhs.e4,
            e12: self.e12 + rhs.e12, e13: self.e13 + rhs.e13, e14: self.e14 + rhs.e14,
            e23: self.e23 + rhs.e23, e24: self.e24 + rhs.e24, e34: self.e34 + rhs.e34,
            e123: self.e123 + rhs.e123, e124: self.e124 + rhs.e124, e134: self.e134 + rhs.e134, e234: self.e234 + rhs.e234,
            e1234: self.e1234 + rhs.e1234,
        }
    }
}

impl Sub for Multivector4D {
    type Output = Multivector4D;
    
    fn sub(self, rhs: Self) -> Self::Output {
        Multivector4D {
            scalar: self.scalar - rhs.scalar,
            e1: self.e1 - rhs.e1, e2: self.e2 - rhs.e2, e3: self.e3 - rhs.e3, e4: self.e4 - rhs.e4,
            e12: self.e12 - rhs.e12, e13: self.e13 - rhs.e13, e14: self.e14 - rhs.e14,
            e23: self.e23 - rhs.e23, e24: self.e24 - rhs.e24, e34: self.e34 - rhs.e34,
            e123: self.e123 - rhs.e123, e124: self.e124 - rhs.e124, e134: self.e134 - rhs.e134, e234: self.e234 - rhs.e234,
            e1234: self.e1234 - rhs.e1234,
        }
    }
}

impl Neg for Multivector4D {
    type Output = Multivector4D;
    
    fn neg(self) -> Self::Output {
        Multivector4D {
            scalar: -self.scalar,
            e1: -self.e1, e2: -self.e2, e3: -self.e3, e4: -self.e4,
            e12: -self.e12, e13: -self.e13, e14: -self.e14,
            e23: -self.e23, e24: -self.e24, e34: -self.e34,
            e123: -self.e123, e124: -self.e124, e134: -self.e134, e234: -self.e234,
            e1234: -self.e1234,
        }
    }
}

impl Mul<Scalar> for Multivector4D {
    type Output = Multivector4D;
    
    fn mul(self, rhs: Scalar) -> Self::Output {
        Multivector4D {
            scalar: self.scalar * rhs,
            e1: self.e1 * rhs, e2: self.e2 * rhs, e3: self.e3 * rhs, e4: self.e4 * rhs,
            e12: self.e12 * rhs, e13: self.e13 * rhs, e14: self.e14 * rhs,
            e23: self.e23 * rhs, e24: self.e24 * rhs, e34: self.e34 * rhs,
            e123: self.e123 * rhs, e124: self.e124 * rhs, e134: self.e134 * rhs, e234: self.e234 * rhs,
            e1234: self.e1234 * rhs,
        }
    }
}

impl Mul<Multivector4D> for Multivector4D {
    type Output = Multivector4D;
    
    fn mul(self, rhs: Multivector4D) -> Self::Output {
        // Geometric product implementation
        // This is a simplified version - full implementation would be much more complex
        Multivector4D {
            scalar: self.scalar * rhs.scalar,
            e1: self.scalar * rhs.e1 + self.e1 * rhs.scalar,
            e2: self.scalar * rhs.e2 + self.e2 * rhs.scalar,
            e3: self.scalar * rhs.e3 + self.e3 * rhs.scalar,
            e4: self.scalar * rhs.e4 + self.e4 * rhs.scalar,
            e12: self.scalar * rhs.e12 + self.e12 * rhs.scalar,
            e13: self.scalar * rhs.e13 + self.e13 * rhs.scalar,
            e14: self.scalar * rhs.e14 + self.e14 * rhs.scalar,
            e23: self.scalar * rhs.e23 + self.e23 * rhs.scalar,
            e24: self.scalar * rhs.e24 + self.e24 * rhs.scalar,
            e34: self.scalar * rhs.e34 + self.e34 * rhs.scalar,
            e123: self.scalar * rhs.e123 + self.e123 * rhs.scalar,
            e124: self.scalar * rhs.e124 + self.e124 * rhs.scalar,
            e134: self.scalar * rhs.e134 + self.e134 * rhs.scalar,
            e234: self.scalar * rhs.e234 + self.e234 * rhs.scalar,
            e1234: self.scalar * rhs.e1234 + self.e1234 * rhs.scalar,
        }
    }
}

impl Div<Scalar> for Multivector4D {
    type Output = Multivector4D;
    
    fn div(self, rhs: Scalar) -> Self::Output {
        if rhs == 0.0 {
            panic!("Division by zero");
        }
        
        Multivector4D {
            scalar: self.scalar / rhs,
            e1: self.e1 / rhs, e2: self.e2 / rhs, e3: self.e3 / rhs, e4: self.e4 / rhs,
            e12: self.e12 / rhs, e13: self.e13 / rhs, e14: self.e14 / rhs,
            e23: self.e23 / rhs, e24: self.e24 / rhs, e34: self.e34 / rhs,
            e123: self.e123 / rhs, e124: self.e124 / rhs, e134: self.e134 / rhs, e234: self.e234 / rhs,
            e1234: self.e1234 / rhs,
        }
    }
}

/// Geometric algebra operations
pub struct GAOperations;

impl GAOperations {
    /// Wedge product (outer product) of two multivectors
    pub fn wedge(a: &Multivector4D, b: &Multivector4D) -> Multivector4D {
        // Simplified implementation - full wedge product is complex
        // This represents the highest grade part of the geometric product
        Multivector4D {
            e1234: a.e1 * b.e234 - a.e2 * b.e134 + a.e3 * b.e124 - a.e4 * b.e123 +
                   a.e12 * b.e34 - a.e13 * b.e24 + a.e14 * b.e23 +
                   a.e23 * b.e14 - a.e24 * b.e13 + a.e34 * b.e12,
            ..Multivector4D::new()
        }
    }
    
    /// Inner product of two multivectors
    pub fn inner(a: &Multivector4D, b: &Multivector4D) -> Multivector4D {
        // Simplified implementation
        Multivector4D {
            scalar: a.scalar * b.scalar +
                    a.e1 * b.e1 + a.e2 * b.e2 + a.e3 * b.e3 + a.e4 * b.e4,
            ..Multivector4D::new()
        }
    }
    
    /// Commutator product [A, B] = (AB - BA) / 2
    pub fn commutator(a: &Multivector4D, b: &Multivector4D) -> Multivector4D {
        let ab = a.clone() * b.clone();
        let ba = b.clone() * a.clone();
        (ab - ba) / 2.0
    }
    
    /// Cross product in 4D (requires a trivector and a vector)
    pub fn cross_product(vector: &Multivector4D, trivector: &Multivector4D) -> Multivector4D {
        // In 4D, cross product maps a vector and trivector to a bivector
        Multivector4D {
            e12: vector.e3 * trivector.e124 - vector.e4 * trivector.e123,
            e13: vector.e4 * trivector.e123 - vector.e2 * trivector.e134,
            e14: vector.e2 * trivector.e124 - vector.e3 * trivector.e134,
            e23: vector.e1 * trivector.e234 - vector.e4 * trivector.e123,
            e24: vector.e3 * trivector.e124 - vector.e1 * trivector.e234,
            e34: vector.e1 * trivector.e134 - vector.e2 * trivector.e234,
            ..Multivector4D::new()
        }
    }
}

/// 4D Vector operations
#[derive(Debug, Clone, PartialEq)]
pub struct Vector4D {
    pub x: Scalar,
    pub y: Scalar,
    pub z: Scalar,
    pub w: Scalar,
}

impl Vector4D {
    pub fn new(x: Scalar, y: Scalar, z: Scalar, w: Scalar) -> Self {
        Self { x, y, z, w }
    }
    
    pub fn magnitude(&self) -> Scalar {
        (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt()
    }
    
    pub fn normalize(&self) -> Vector4D {
        let mag = self.magnitude();
        if mag != 0.0 {
            Vector4D {
                x: self.x / mag,
                y: self.y / mag,
                z: self.z / mag,
                w: self.w / mag,
            }
        } else {
            Vector4D { x: self.x, y: self.y, z: self.z, w: self.w }
        }
    }
    
    pub fn dot(&self, other: &Vector4D) -> Scalar {
        self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w
    }
    
    pub fn to_multivector(&self) -> Multivector4D {
        Multivector4D::from_vector(self.x, self.y, self.z, self.w)
    }
}

/// Phase-aware geometric operations
pub struct PhaseGeometricOps;

impl PhaseGeometricOps {
    /// Rotate a vector in 4D space using a rotor
    pub fn rotate_vector(
        vector: &Vector4D,
        _rotor: &Multivector4D,
        phase: super::tetra_rt::PhaseId,
    ) -> Vector4D {
        // In a real implementation, this would apply the rotation
        // For now, we'll just simulate phase-dependent behavior
        let factor = (phase.0 as Scalar) / 10.0;
        Vector4D {
            x: vector.x * factor.cos() - vector.y * factor.sin(),
            y: vector.x * factor.sin() + vector.y * factor.cos(),
            z: vector.z,
            w: vector.w,
        }
    }
    
    /// Transform a multivector using a versor (normalized multivector)
    pub fn transform(
        mv: &Multivector4D,
        versor: &Multivector4D,
        phase: super::tetra_rt::PhaseId,
    ) -> Multivector4D {
        // V * M * ~V where ~V is the reverse of V
        let reversed_versor = versor.reverse();
        let intermediate = mv.clone() * versor.clone();
        intermediate * reversed_versor
    }
    
    /// Interpolate between two multivectors
    pub fn interpolate(
        a: &Multivector4D,
        b: &Multivector4D,
        t: Scalar,
        phase: super::tetra_rt::PhaseId,
    ) -> Multivector4D {
        // Linear interpolation with phase-dependent weighting
        let phase_factor = (phase.0 as Scalar) / 100.0;
        let adjusted_t = (t + phase_factor).min(1.0).max(0.0);
        
        Multivector4D {
            scalar: a.scalar * (1.0 - adjusted_t) + b.scalar * adjusted_t,
            e1: a.e1 * (1.0 - adjusted_t) + b.e1 * adjusted_t,
            e2: a.e2 * (1.0 - adjusted_t) + b.e2 * adjusted_t,
            e3: a.e3 * (1.0 - adjusted_t) + b.e3 * adjusted_t,
            e4: a.e4 * (1.0 - adjusted_t) + b.e4 * adjusted_t,
            e12: a.e12 * (1.0 - adjusted_t) + b.e12 * adjusted_t,
            e13: a.e13 * (1.0 - adjusted_t) + b.e13 * adjusted_t,
            e14: a.e14 * (1.0 - adjusted_t) + b.e14 * adjusted_t,
            e23: a.e23 * (1.0 - adjusted_t) + b.e23 * adjusted_t,
            e24: a.e24 * (1.0 - adjusted_t) + b.e24 * adjusted_t,
            e34: a.e34 * (1.0 - adjusted_t) + b.e34 * adjusted_t,
            e123: a.e123 * (1.0 - adjusted_t) + b.e123 * adjusted_t,
            e124: a.e124 * (1.0 - adjusted_t) + b.e124 * adjusted_t,
            e134: a.e134 * (1.0 - adjusted_t) + b.e134 * adjusted_t,
            e234: a.e234 * (1.0 - adjusted_t) + b.e234 * adjusted_t,
            e1234: a.e1234 * (1.0 - adjusted_t) + b.e1234 * adjusted_t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_multivector_creation() {
        let scalar_mv = Multivector4D::from_scalar(5.0);
        assert_eq!(scalar_mv.scalar, 5.0);
        assert!(scalar_mv.is_scalar());
        
        let vector_mv = Multivector4D::from_vector(1.0, 2.0, 3.0, 4.0);
        assert_eq!(vector_mv.e1, 1.0);
        assert_eq!(vector_mv.e2, 2.0);
        assert_eq!(vector_mv.e3, 3.0);
        assert_eq!(vector_mv.e4, 4.0);
        assert!(vector_mv.is_vector());
    }
    
    #[test]
    fn test_multivector_arithmetic() {
        let a = Multivector4D::from_scalar(3.0);
        let b = Multivector4D::from_scalar(4.0);
        
        let sum = a.clone() + b.clone();
        assert_eq!(sum.scalar, 7.0);
        
        let diff = a.clone() - b.clone();
        assert_eq!(diff.scalar, -1.0);
        
        let product = a * b;
        assert_eq!(product.scalar, 12.0);
    }
    
    #[test]
    fn test_multivector_operations() {
        let mv = Multivector4D::from_vector(1.0, 2.0, 3.0, 4.0);
        let reversed = mv.reverse();
        assert_eq!(mv.e1, reversed.e1); // Vectors are their own reverse
        
        let normalized = mv.normalize();
        assert!((normalized.magnitude() - 1.0).abs() < 1e-10);
    }
    
    #[test]
    fn test_vector_operations() {
        let v1 = Vector4D::new(1.0, 0.0, 0.0, 0.0);
        let v2 = Vector4D::new(0.0, 1.0, 0.0, 0.0);
        
        assert_eq!(v1.dot(&v2), 0.0); // Orthogonal vectors
        
        let normalized = v1.normalize();
        assert_eq!(normalized.magnitude(), 1.0);
    }
    
    #[test]
    fn test_ga_operations() {
        let a = Multivector4D::from_vector(1.0, 0.0, 0.0, 0.0);
        let b = Multivector4D::from_vector(0.0, 1.0, 0.0, 0.0);
        
        let inner = GAOperations::inner(&a, &b);
        assert_eq!(inner.scalar, 0.0); // Orthogonal vectors
        
        let wedge = GAOperations::wedge(&a, &b);
        // The wedge product would create a bivector component
    }
}