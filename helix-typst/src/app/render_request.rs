//! Request preparation and execution for one fragment render.

use getset::CopyGetters;

use std::sync::Arc;

use crate::{
    core::{CompilationRequirements, FragmentId, FragmentKind, RenderContext, Theme},
    ports::{
        CanvasFit, CompileRequest, RenderedFragment, SvgProcessRequest, SvgProcessor, TypstRenderer,
    },
};

/// An owned request and staleness token for one asynchronous fragment render.
#[derive(Clone, CopyGetters, Debug, PartialEq)]
pub struct RenderRequest {
    #[getset(get_copy = "pub")]
    pub id: FragmentId,
    pub kind: FragmentKind,
    pub source: String,
    pub preamble: String,
    pub context: Arc<RenderContext>,
    pub canvas_fit: CanvasFit,
    pub requirements: CompilationRequirements,
}

#[derive(Debug)]
pub enum RenderError<TypstError, SvgError> {
    Typst(TypstError),
    Svg(SvgError),
}

impl RenderRequest {
    /// Executes this request through the app-owned compile and SVG-processing pipeline.
    pub fn render<Typst, Svg>(
        &self,
        typst: &Typst,
        svg: &Svg,
    ) -> Result<RenderedFragment, RenderError<Typst::Error, Svg::Error>>
    where
        Typst: TypstRenderer,
        Svg: SvgProcessor,
    {
        let raw = typst
            .render(&CompileRequest {
                kind: self.kind,
                source: &self.source,
                preamble: &self.preamble,
                context: &self.context,
                requirements: self.requirements,
            })
            .map_err(RenderError::Typst)?;
        let foreground =
            Theme::ensure_contrast(self.context.foreground_rgba, self.context.background_rgba);
        svg.process(
            raw.as_bytes(),
            &SvgProcessRequest {
                source_root: &self.context.source_root,
                dark: self.context.dark,
                foreground_rgba: foreground,
                canvas_fit: self.canvas_fit,
            },
        )
        .map_err(RenderError::Svg)
    }
}
