//! Pure compilation requirements extracted from fragment syntax.

use vstd::prelude::*;

verus! {

/// How a fragment's width relates to its surrounding text measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidthRequirement {
    Natural,
    ParentMeasure,
}

/// Compilation facts classified from a fragment before policy is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompilationRequirements {
    pub width: WidthRequirement,
}

impl CompilationRequirements {
    pub fn natural() -> Self {
        Self {
            width: WidthRequirement::Natural,
        }
    }
}

} // verus!
