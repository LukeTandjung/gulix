//! Property tests for Typst syntax classification.

use helix_typst::WidthRequirement;
use quickcheck::{quickcheck, TestResult};

use super::support::{context, document};

quickcheck! {
    fn relative_width_arguments_classify_as_parent_measure(
        unit_selector: u8,
        value: u8,
        nested: bool
    ) -> TestResult {
        let unit = match unit_selector % 4 {
            0 => "%",
            1 => "fr",
            2 => "pt",
            _ => "em",
        };
        let relative = matches!(unit_selector % 4, 0 | 1);
        let width = format!("{}{unit}", 1 + u16::from(value));
        let source = if nested {
            format!("#figure(image(\"figure.svg\", width: {width}), caption: [Plot])")
        } else {
            format!("#image(\"figure.svg\", width: {width})")
        };
        let mut document = document(&source);
        let requests = document.requests(context());
        if requests.len() != 1 {
            return TestResult::failed();
        }
        let expected = if relative {
            WidthRequirement::ParentMeasure
        } else {
            WidthRequirement::Natural
        };

        TestResult::from_bool(requests[0].requirements.width == expected)
    }

    fn custom_figure_bodies_require_parent_measure(name_selector: u8) -> TestResult {
        let name = match name_selector % 4 {
            0 => "diagram-frame",
            1 => "process-containment-diagram",
            2 => "jit-pipeline-diagram",
            _ => "custom-figure",
        };
        let source = format!(
            "#figure(kind: image, {name}(), caption: [Plot])"
        );
        let mut document = document(&source);
        let requests = document.requests(context());

        TestResult::from_bool(
            requests.len() == 1
                && requests[0].requirements.width == WidthRequirement::ParentMeasure,
        )
    }

    fn fractional_table_columns_classify_as_parent_measure(
        unit_selector: u8,
        value: u8
    ) -> TestResult {
        let unit = if unit_selector % 2 == 0 { "%" } else { "fr" };
        let source = format!(
            "#table(columns: (auto, {}{unit}), [A], [B])",
            1 + u16::from(value)
        );
        let mut document = document(&source);
        let requests = document.requests(context());
        if requests.len() != 1 {
            return TestResult::failed();
        }

        TestResult::from_bool(requests[0].requirements.width == WidthRequirement::ParentMeasure)
    }

    fn widthless_constructs_require_natural_measure(kind_selector: u8) -> TestResult {
        let source = match kind_selector % 5 {
            0 => "$x$".to_owned(),
            1 => "$ x + y $".to_owned(),
            2 => "#table(columns: 1, [Cell])".to_owned(),
            3 => "#image(\"figure.svg\")".to_owned(),
            _ => "#figure(image(\"figure.svg\"), caption: [Plot])".to_owned(),
        };
        let mut document = document(&source);
        let requests = document.requests(context());

        TestResult::from_bool(
            requests.len() == 1
                && requests[0].requirements.width == WidthRequirement::Natural,
        )
    }
}
