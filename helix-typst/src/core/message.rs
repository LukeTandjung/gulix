use tern_sdk::wire::Edit;

use crate::FragmentId;

/// Input messages emitted by the Tern preview surface.
#[derive(Clone, Debug)]
pub enum Msg {
    Reveal(FragmentId),
    Deactivate,
    Focus { segment: usize },
    Edit { segment: usize, edit: Edit },
}
