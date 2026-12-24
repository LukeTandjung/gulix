//! Typst syntax classification for preview fragments.
//!
//! This is the only module that parses or pattern-matches Typst syntax. It
//! emits both display fragments and the compilation requirements those
//! fragments impose on the planner.

use std::ops::Range;

use typst_syntax::{ast, SyntaxKind, SyntaxNode};

use crate::core::{CompilationRequirements, FragmentKind, WidthRequirement};

/// Parser output has no identity yet; reconciliation supplies stable IDs separately.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredFragment {
    pub range: Range<usize>,
    pub kind: FragmentKind,
    pub source: String,
    pub requirements: CompilationRequirements,
}

/// Discovers flat display segments and skips incomplete syntax without producing diagnostics.
pub fn discover_fragments(source: &str) -> Vec<DiscoveredFragment> {
    let root = typst_syntax::parse(source);
    let mut fragments = Vec::new();

    visit(&root, source, 0, 0, &mut fragments);
    fragments
}

/// Collects top-level imports and bindings that give fragments document scope.
/// Document transformations and metadata stay out of fragment compilation.
pub fn collect_preamble(source: &str) -> String {
    let root = typst_syntax::parse(source);
    let mut preamble = String::new();
    let mut offset = 0;
    for child in root.children() {
        let start = offset;
        offset += child.len();
        if child.diagnosis().errors
            || !matches!(
                child.kind(),
                SyntaxKind::ModuleImport | SyntaxKind::LetBinding
            )
        {
            continue;
        }
        let Some(statement) = source.get(start..offset) else {
            continue;
        };
        preamble.push('#');
        preamble.push_str(statement);
        preamble.push('\n');
    }
    preamble
}

fn visit(
    node: &SyntaxNode,
    source: &str,
    node_start: usize,
    range_start: usize,
    fragments: &mut Vec<DiscoveredFragment>,
) {
    if node.kind() == SyntaxKind::Markup {
        visit_markup(node, source, node_start, fragments);
        return;
    }

    // An error in one construct must not hide unrelated constructs elsewhere
    // in the document. Skip the erroneous preview itself, but keep walking
    // error-bearing ancestors so their other children retain stable IDs.
    if node.diagnosis().errors
        && matches!(
            node.kind(),
            SyntaxKind::Equation | SyntaxKind::Raw | SyntaxKind::FuncCall
        )
    {
        return;
    }

    if let Some(fragment) = classify(node, source, node_start, range_start) {
        fragments.push(fragment);
        return;
    }

    // Typst syntax lengths are byte offsets; `classify` converts them to character ranges.
    for (start, child) in node.children().scan(node_start, |offset, child| {
        let start = *offset;
        *offset += child.len();
        Some((start, child))
    }) {
        visit(child, source, start, start, fragments);
    }
}

fn visit_markup(
    node: &SyntaxNode,
    source: &str,
    node_start: usize,
    fragments: &mut Vec<DiscoveredFragment>,
) {
    let mut children = node.children().scan(node_start, |offset, child| {
        let start = *offset;
        *offset += child.len();
        Some((start, child))
    });

    while let Some((start, child)) = children.next() {
        match child.kind() {
            SyntaxKind::Hash => {
                let fragment = children
                    .by_ref()
                    .find(|(_, child)| child.kind() != SyntaxKind::Space)
                    .and_then(|(child_start, child)| classify(child, source, child_start, start));
                if let Some(fragment) = fragment {
                    fragments.push(fragment);
                }
            }
            SyntaxKind::LineComment | SyntaxKind::BlockComment => {}
            _ => match classify(child, source, start, start) {
                Some(fragment) => fragments.push(fragment),
                None => visit(child, source, start, start, fragments),
            },
        }
    }
}

fn classify(
    node: &SyntaxNode,
    source: &str,
    node_start: usize,
    range_start: usize,
) -> Option<DiscoveredFragment> {
    use ast::AstNode;

    if node.diagnosis().errors {
        return None;
    }

    let kind = match node.kind() {
        SyntaxKind::Equation => {
            if ast::Equation::from_untyped(node)?.block() {
                FragmentKind::DisplayMath
            } else {
                FragmentKind::InlineMath
            }
        }
        SyntaxKind::Raw => {
            if ast::Raw::from_untyped(node)?.block() {
                FragmentKind::CodeBlock
            } else {
                return None;
            }
        }
        SyntaxKind::FuncCall => {
            // Markup calls include their leading # in the revealed source range.
            if range_start == node_start {
                return None;
            }

            let call = ast::FuncCall::from_untyped(node)?;
            let ast::Expr::Ident(identifier) = call.callee() else {
                return None;
            };

            match identifier.as_str() {
                "table" => FragmentKind::Table,
                "image" => FragmentKind::Image,
                "figure" => FragmentKind::Figure,
                _ => return None,
            }
        }
        _ => return None,
    };

    let end = node_start + node.len();
    let fragment_source = source.get(range_start..end)?;
    let start_char = source[..range_start].chars().count();
    let end_char = start_char + fragment_source.chars().count();
    if start_char == end_char {
        return None;
    }

    let mut requirements = CompilationRequirements::natural();
    if kind == FragmentKind::Figure && figure_body_requires_parent_measure(node) {
        requirements.width = WidthRequirement::ParentMeasure;
    }
    let mut requirement_nodes = vec![node];

    while let Some(current) = requirement_nodes.pop() {
        if current.kind() == SyntaxKind::Named {
            if let Some(named) = ast::Named::from_untyped(current) {
                if named.name().as_str() == "width"
                    && expression_requires_parent_measure(named.expr().to_untyped())
                {
                    requirements.width = WidthRequirement::ParentMeasure;
                    break;
                }
            }
        }

        requirement_nodes.extend(current.children());
    }

    Some(DiscoveredFragment {
        range: start_char..end_char,
        kind,
        source: fragment_source.to_owned(),
        requirements,
    })
}

fn figure_body_requires_parent_measure(node: &SyntaxNode) -> bool {
    use ast::AstNode;

    let Some(call) = ast::FuncCall::from_untyped(node) else {
        return false;
    };
    let body = call.args().items().find_map(|arg| match arg {
        ast::Arg::Pos(expr) => Some(expr),
        _ => None,
    });
    let Some(ast::Expr::FuncCall(inner)) = body else {
        return false;
    };
    let ast::Expr::Ident(identifier) = inner.callee() else {
        return true;
    };
    !matches!(identifier.as_str(), "image" | "table")
}

fn expression_requires_parent_measure(node: &SyntaxNode) -> bool {
    use ast::AstNode;

    let mut stack = vec![node];

    while let Some(current) = stack.pop() {
        if current.kind() == SyntaxKind::Numeric {
            if let Some(numeric) = ast::Numeric::from_untyped(current) {
                if matches!(numeric.get().1, ast::Unit::Percent | ast::Unit::Fr) {
                    return true;
                }
            }
        }

        stack.extend(current.children());
    }

    false
}
