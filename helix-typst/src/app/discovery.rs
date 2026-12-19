//! Stable-identity reconciliation for classified preview fragments.

use std::collections::HashSet;

use crate::core::{Fragment, FragmentId};

use super::classification::DiscoveredFragment;

/// Exact content matches survive moves; nearest same-kind matches survive local edits.
pub fn reconcile_fragments<'a>(
    discovered: Vec<DiscoveredFragment>,
    previous: impl IntoIterator<Item = &'a Fragment>,
    previous_source: &str,
) -> Vec<Fragment> {
    let previous: Vec<(&Fragment, String)> = previous
        .into_iter()
        .map(|fragment| {
            let source = previous_source
                .chars()
                .skip(fragment.range.start)
                .take(fragment.range.end - fragment.range.start)
                .collect();
            (fragment, source)
        })
        .collect();

    let mut used = HashSet::new();
    let mut assignments = vec![None; discovered.len()];

    // Reserve exact matches globally before any nearest-match fallback can steal an ID.
    for exact_only in [true, false] {
        for (index, fragment) in discovered.iter().enumerate() {
            if assignments[index].is_some() {
                continue;
            }

            let previous_index = {
                let mut best: Option<(usize, (usize, usize))> = None;
                for (index, (previous_fragment, old_source)) in previous.iter().enumerate() {
                    if previous_fragment.kind != fragment.kind
                        || used.contains(&previous_fragment.id)
                        || (exact_only && old_source != &fragment.source)
                    {
                        continue;
                    }

                    let score = (
                        previous_fragment.range.start.abs_diff(fragment.range.start),
                        index,
                    );
                    if best
                        .as_ref()
                        .is_none_or(|(_, best_score)| score < *best_score)
                    {
                        best = Some((index, score));
                    }
                }

                best.map(|(index, _)| index)
            };

            if let Some(previous_index) = previous_index {
                let id = previous[previous_index].0.id;
                used.insert(id);
                assignments[index] = Some(id);
            }
        }
    }

    let mut next_id = previous
        .iter()
        .map(|(fragment, _)| fragment.id.0)
        .max()
        .map_or(0, |id| id.wrapping_add(1));
    discovered
        .into_iter()
        .enumerate()
        .map(|(index, discovered)| {
            let id = assignments[index].unwrap_or_else(|| {
                let id = FragmentId(next_id);
                next_id = next_id.wrapping_add(1);
                id
            });
            Fragment {
                id,
                range: discovered.range,
                kind: discovered.kind,
                requirements: discovered.requirements,
            }
        })
        .collect()
}
