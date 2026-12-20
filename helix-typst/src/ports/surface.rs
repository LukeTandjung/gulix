//! Application-owned preview surface capability. Tern stays a library used by the frontend adapter.

use std::time::Duration;

use tern_sdk::{ui::View, Input};

use crate::core::{Msg, Theme};

/// Terminal facts the preview session needs for layout and theme decisions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceCapabilities {
    pub cols: u32,
    pub cell_width: f64,
    pub cell_height: f64,
    pub dark: bool,
}

/// External Tern surface capability consumed by the preview session use case.
pub trait PreviewSurface {
    fn capabilities(&self) -> SurfaceCapabilities;
    fn next(&mut self, timeout: Option<Duration>) -> anyhow::Result<Option<Input<Msg>>>;
    fn blob(&mut self, data: Vec<u8>, mime: Option<&str>) -> anyhow::Result<String>;
    fn render(&mut self, view: View<Msg>, cursor_node: Option<&str>) -> anyhow::Result<()>;
    fn focus(&mut self, node: Option<&str>) -> anyhow::Result<()>;
    fn reveal(&mut self, node: &str) -> anyhow::Result<()>;
    fn scroll_start(&mut self) -> anyhow::Result<()>;
    fn style(&mut self, theme: &Theme) -> anyhow::Result<()>;
    fn close(self) -> anyhow::Result<()>;
}
