use crate::FragmentId;

/// Input messages emitted by the Tern preview surface.
#[derive(Clone, Debug)]
pub enum Msg {
    Reveal(FragmentId),
    Deactivate,
    Click { row: usize, col: usize },
}
