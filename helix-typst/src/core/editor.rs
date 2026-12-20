/// Visual shape of the caret drawn for an editor selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaretShape {
    Block,
    Bar,
    Underline,
    Hidden,
}
