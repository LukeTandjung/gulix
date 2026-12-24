mod context;
mod editor;
mod layout;
mod message;
mod planner;
mod requirements;
mod state;
mod svg;
mod theme;

pub use context::RenderContext;
pub use editor::CaretShape;
pub use layout::{TerminalLayout, HELIX_OVERLAY_CLEARANCE, HELIX_RESERVED_ROWS};
pub use message::Msg;
pub use planner::{CompilationPlan, ConstructRule, PageFill, PageWidth, Planner, PlannerSettings};
pub use requirements::{CompilationRequirements, WidthRequirement};
pub use state::{Fragment, FragmentId, FragmentKind, InvalidFragments, PreviewState};
pub use svg::{
    apply_svg_theme, deduplicate_paths, plan_canvas_fit, recolor_svg_for_dark_theme, InkBounds,
    MAX_SVG_IMAGE_DEPTH,
};
pub use theme::{SyntaxToken, Theme};
