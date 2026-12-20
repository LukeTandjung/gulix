//! Pure compilation planner property tests.

use std::path::PathBuf;

use helix_typst::{
    CompilationRequirements, ConstructRule, FragmentKind, PageFill, PageWidth, Planner,
    PlannerSettings, RenderContext, WidthRequirement,
};
use quickcheck::{quickcheck, TestResult};

fn kind(selector: u8) -> FragmentKind {
    match selector % 6 {
        0 => FragmentKind::InlineMath,
        1 => FragmentKind::DisplayMath,
        2 => FragmentKind::CodeBlock,
        3 => FragmentKind::Table,
        4 => FragmentKind::Image,
        _ => FragmentKind::Figure,
    }
}

fn settings(
    math_scale: u8,
    construct_rules: bool,
    inline_margin: u8,
    block_margin: u8,
) -> PlannerSettings<'static> {
    PlannerSettings {
        math_font: "Test Math",
        body_font: "Test Mono",
        math_font_scale: 0.5 + f32::from(math_scale) / 255.0,
        construct_rules,
        inline_margin_pt: f32::from(inline_margin) * 0.25,
        block_margin_pt: f32::from(block_margin) * 0.25,
    }
}

quickcheck! {
    fn width_requirement_selects_page_measure(
        kind_selector: u8,
        available_width: u16,
        body_font_size: u8
    ) -> TestResult {
        let context = RenderContext {
            body_font_size_px: 4.0 + f32::from(body_font_size % 40),
            foreground_rgba: [0.2, 0.4, 0.6, 1.0],
            background_rgba: [0.0, 0.0, 0.0, 1.0],
            dark: true,
            available_width_px: 1.0 + f32::from(available_width % 2000),
            source_root: PathBuf::from("."),
        };
        let planner = Planner::new(&context, settings(128, true, 0, 4));

        let natural = planner.plan(
            kind(kind_selector),
            &CompilationRequirements::natural(),
        );
        if natural.page_width != PageWidth::Auto {
            return TestResult::failed();
        }

        let parent = planner.plan(
            kind(kind_selector),
            &CompilationRequirements {
                width: WidthRequirement::ParentMeasure,
            },
        );
        let PageWidth::Points(points) = parent.page_width else {
            return TestResult::failed();
        };
        let expected = (context.available_width_px * 0.75).max(1.0);
        let tolerance = f32::EPSILON * expected.abs().max(1.0);
        TestResult::from_bool((points - expected).abs() <= tolerance)
    }

    fn fragment_kind_policy_matches_settings(
        kind_selector: u8,
        construct_rules: bool,
        math_scale: u8
    ) -> TestResult {
        let context = RenderContext {
            body_font_size_px: 16.0,
            foreground_rgba: [1.0, 1.0, 1.0, 1.0],
            background_rgba: [0.0, 0.0, 0.0, 1.0],
            dark: true,
            available_width_px: 640.0,
            source_root: PathBuf::from("."),
        };
        let settings = settings(math_scale, construct_rules, 0, 4);
        let fragment_kind = kind(kind_selector);
        let plan = Planner::new(&context, settings).plan(
            fragment_kind,
            &CompilationRequirements::natural(),
        );

        let (font_scale, margin, construct) = match fragment_kind {
            FragmentKind::InlineMath => (
                settings.math_font_scale,
                settings.inline_margin_pt,
                if construct_rules {
                    ConstructRule::MathFont(settings.math_font)
                } else {
                    ConstructRule::None
                },
            ),
            FragmentKind::DisplayMath => (
                settings.math_font_scale,
                settings.block_margin_pt,
                if construct_rules {
                    ConstructRule::MathFont(settings.math_font)
                } else {
                    ConstructRule::None
                },
            ),
            FragmentKind::CodeBlock => (
                1.0,
                settings.block_margin_pt,
                if construct_rules {
                    ConstructRule::RawFont(settings.body_font)
                } else {
                    ConstructRule::None
                },
            ),
            FragmentKind::Table => (
                1.0,
                settings.block_margin_pt,
                ConstructRule::TableStroke(context.foreground_rgba),
            ),
            FragmentKind::Image | FragmentKind::Figure => {
                (1.0, settings.block_margin_pt, ConstructRule::None)
            }
        };
        let expected_font_size =
            (context.body_font_size_px * 0.75 * font_scale * 10.0).round() / 10.0;

        TestResult::from_bool(
            plan.page_fill == PageFill::Transparent
                && plan.margin_pt == margin
                && plan.body_font == settings.body_font
                && plan.font_size_pt == expected_font_size
                && plan.foreground_rgba == context.foreground_rgba
                && plan.construct == construct,
        )
    }

    fn low_contrast_theme_foreground_falls_back_for_dark_and_light_themes(
        dark: bool
    ) -> TestResult {
        let (background, foreground, expected) = if dark {
            (
                [0.05, 0.05, 0.05, 1.0],
                [0.1, 0.1, 0.1, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            )
        } else {
            (
                [0.95, 0.95, 0.95, 1.0],
                [0.9, 0.9, 0.9, 1.0],
                [0.0, 0.0, 0.0, 1.0],
            )
        };
        let context = RenderContext {
            body_font_size_px: 16.0,
            foreground_rgba: foreground,
            background_rgba: background,
            dark: background[0] < 0.5,
            available_width_px: 640.0,
            source_root: PathBuf::from("."),
        };
        let plan = Planner::new(&context, settings(128, true, 0, 4)).plan(
            FragmentKind::Table,
            &CompilationRequirements::natural(),
        );

        TestResult::from_bool(
            plan.page_fill == PageFill::Transparent
                && plan.foreground_rgba == expected
                && plan.construct == ConstructRule::TableStroke(expected),
        )
    }
}
