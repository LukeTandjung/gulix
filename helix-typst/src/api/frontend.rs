//! Tern Surface Protocol composition root for inline Typst previews.

use std::path::Path;

use crate::{
    adapters::{HelixSession, TernSurface, TypstCliRenderer, UsvgProcessor},
    app::run_session,
    RenderRuntime, TypstRenderer, DEFAULT_SETTINGS,
};

/// Runs Helix inside Tern and coordinates preview rendering.
pub fn run(path: Option<&Path>) -> anyhow::Result<bool> {
    let Some(surface) = TernSurface::connect()? else {
        return Ok(false);
    };

    let mut editor = HelixSession::new(path)?;
    let mut renderer = TypstCliRenderer::new(Path::new("typst").to_path_buf());
    renderer
        .load_settings(DEFAULT_SETTINGS)
        .map_err(|error| anyhow::anyhow!("failed to load Typst fonts: {error:?}"))?;
    let mut runtime = RenderRuntime::new(renderer, UsvgProcessor::new());
    run_session(surface, &mut editor, &mut runtime)?;

    Ok(true)
}
