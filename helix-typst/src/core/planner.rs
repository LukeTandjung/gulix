//! Pure compilation policy decisions for supported fragment kinds.
//!
//! Syntax requirements enter as typed facts. Terminal measurements and loaded
//! settings are explicit inputs; this module performs no I/O and knows no Typst
//! parser or process types.

use crate::core::{
    ensure_contrast, CompilationRequirements, FragmentKind, RenderContext, WidthRequirement,
};

/// Settings consumed by compilation planning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannerSettings<'a> {
    pub math_font: &'a str,
    pub body_font: &'a str,
    pub math_font_scale: f32,
    pub construct_rules: bool,
    pub inline_margin_pt: f32,
    pub block_margin_pt: f32,
}

/// Width decision for the temporary Typst page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageWidth {
    Auto,
    Points(f32),
}

/// Background fill for the temporary Typst page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageFill {
    Transparent,
}

/// Construct-specific Typst rule selected during planning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConstructRule<'a> {
    None,
    MathFont(&'a str),
    RawFont(&'a str),
    TableStroke([f32; 4]),
}

/// Complete plan handed to the Typst source emitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompilationPlan<'a> {
    pub page_width: PageWidth,
    pub page_fill: PageFill,
    pub margin_pt: f32,
    pub body_font: &'a str,
    pub font_size_pt: f32,
    pub foreground_rgba: [f32; 4],
    pub construct: ConstructRule<'a>,
}

/// Maps classified fragment facts and runtime context into a compilation plan.
pub struct Planner<'a> {
    context: &'a RenderContext,
    settings: PlannerSettings<'a>,
}

impl<'a> Planner<'a> {
    pub fn new(context: &'a RenderContext, settings: PlannerSettings<'a>) -> Self {
        Self { context, settings }
    }

    /// Selects the per-kind planning method for this fragment.
    pub fn plan(
        &self,
        kind: FragmentKind,
        requirements: &CompilationRequirements,
    ) -> CompilationPlan<'a> {
        match kind {
            FragmentKind::InlineMath => self.plan_inline_math(requirements),
            FragmentKind::DisplayMath => self.plan_display_math(requirements),
            FragmentKind::CodeBlock => self.plan_code_block(requirements),
            FragmentKind::Table => self.plan_table(requirements),
            FragmentKind::Image => self.plan_image(requirements),
            FragmentKind::Figure => self.plan_figure(requirements),
        }
    }

    fn plan_inline_math(&self, requirements: &CompilationRequirements) -> CompilationPlan<'a> {
        self.base_plan(
            requirements,
            self.settings.math_font_scale,
            self.settings.inline_margin_pt,
            self.math_rule(),
        )
    }

    fn plan_display_math(&self, requirements: &CompilationRequirements) -> CompilationPlan<'a> {
        self.base_plan(
            requirements,
            self.settings.math_font_scale,
            self.settings.block_margin_pt,
            self.math_rule(),
        )
    }

    fn plan_code_block(&self, requirements: &CompilationRequirements) -> CompilationPlan<'a> {
        self.base_plan(
            requirements,
            1.0,
            self.settings.block_margin_pt,
            self.raw_rule(),
        )
    }

    fn plan_table(&self, requirements: &CompilationRequirements) -> CompilationPlan<'a> {
        self.base_plan(
            requirements,
            1.0,
            self.settings.block_margin_pt,
            ConstructRule::TableStroke(self.text_rgba()),
        )
    }

    fn plan_image(&self, requirements: &CompilationRequirements) -> CompilationPlan<'a> {
        self.base_plan(
            requirements,
            1.0,
            self.settings.block_margin_pt,
            ConstructRule::None,
        )
    }

    fn plan_figure(&self, requirements: &CompilationRequirements) -> CompilationPlan<'a> {
        self.base_plan(
            requirements,
            1.0,
            self.settings.block_margin_pt,
            ConstructRule::None,
        )
    }

    fn base_plan(
        &self,
        requirements: &CompilationRequirements,
        font_scale: f32,
        margin_pt: f32,
        construct: ConstructRule<'a>,
    ) -> CompilationPlan<'a> {
        let font_size_pt =
            (self.context.body_font_size_px * 0.75 * font_scale * 10.0).round() / 10.0;

        CompilationPlan {
            page_width: self.page_width(requirements),
            page_fill: PageFill::Transparent,
            margin_pt,
            body_font: self.settings.body_font,
            font_size_pt,
            foreground_rgba: self.text_rgba(),
            construct,
        }
    }

    fn text_rgba(&self) -> [f32; 4] {
        ensure_contrast(self.context.foreground_rgba, self.context.background_rgba)
    }

    fn page_width(&self, requirements: &CompilationRequirements) -> PageWidth {
        match requirements.width {
            WidthRequirement::Natural => PageWidth::Auto,
            WidthRequirement::ParentMeasure => {
                PageWidth::Points((self.context.available_width_px * 0.75).max(1.0))
            }
        }
    }

    fn math_rule(&self) -> ConstructRule<'a> {
        if self.settings.construct_rules {
            ConstructRule::MathFont(self.settings.math_font)
        } else {
            ConstructRule::None
        }
    }

    fn raw_rule(&self) -> ConstructRule<'a> {
        if self.settings.construct_rules {
            ConstructRule::RawFont(self.settings.body_font)
        } else {
            ConstructRule::None
        }
    }
}
