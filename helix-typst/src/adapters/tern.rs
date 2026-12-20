//! Tern Surface Protocol adapter implementing the preview surface port.

use std::time::Duration;

use tern_sdk::{ui::View, Input, Options, Session, Surface, SurfaceOptions};

use crate::{
    core::{Msg, Theme},
    ports::{PreviewSurface, SurfaceCapabilities},
};

use super::tern_style::Style;

pub struct TernSurface {
    session: Session<Msg>,
    surface: Surface,
}

impl TernSurface {
    pub fn connect() -> anyhow::Result<Option<Self>> {
        let Some(mut session) = Session::<Msg>::connect(
            Options::new()
                .app("gulix")
                .feature(tern_sdk::wire::feature::EDIT),
        )?
        else {
            return Ok(None);
        };
        let surface = session.open(
            SurfaceOptions::screen()
                .title("Gulix Typst")
                .role("gulix.typst"),
        )?;

        Ok(Some(Self { session, surface }))
    }
}

impl PreviewSurface for TernSurface {
    fn capabilities(&self) -> SurfaceCapabilities {
        let caps = self.session.caps();
        let (cell_width, cell_height) = caps
            .cell
            .as_ref()
            .map_or((0.0, 0.0), |cell| (cell.w, cell.h));

        SurfaceCapabilities {
            cols: caps.cols,
            cell_width,
            cell_height,
            dark: caps.dark,
        }
    }

    fn next(&mut self, timeout: Option<Duration>) -> anyhow::Result<Option<Input<Msg>>> {
        Ok(self.session.next(timeout)?)
    }

    fn blob(&mut self, data: Vec<u8>, mime: Option<&str>) -> anyhow::Result<String> {
        Ok(self.session.blob(data, mime)?)
    }

    fn render(&mut self, view: View<Msg>, cursor_node: Option<&str>) -> anyhow::Result<()> {
        self.session.render(self.surface, view)?;
        if let Some(node) = cursor_node {
            self.session.focus(self.surface, Some(node))?;
        }
        Ok(())
    }

    fn focus(&mut self, node: Option<&str>) -> anyhow::Result<()> {
        self.session.focus(self.surface, node)?;
        Ok(())
    }

    fn reveal(&mut self, node: &str) -> anyhow::Result<()> {
        self.session
            .reveal(self.surface, node, tern_sdk::wire::RevealAt::Nearest)?;
        Ok(())
    }

    fn scroll_start(&mut self) -> anyhow::Result<()> {
        self.session
            .scroll(self.surface, "main", tern_sdk::wire::ScrollBy::Start)?;
        Ok(())
    }

    fn style(&mut self, theme: &Theme) -> anyhow::Result<()> {
        let stylesheet = Style::surface_css(theme);
        self.session
            .stylesheet(self.surface, "gulix", Some(&stylesheet))?;
        Ok(())
    }

    fn close(self) -> anyhow::Result<()> {
        self.session.close()?;
        Ok(())
    }
}
