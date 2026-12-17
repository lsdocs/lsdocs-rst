//! Applying fixes to source text.

use crate::Finding;

/// Applies the first safe fix of each finding, in order, skipping a fix
/// whose edits overlap one already taken (run again on the result to
/// apply those). Returns the new text and how many fixes were applied.
pub fn apply_fixes(source: &str, findings: &[Finding]) -> (String, usize) {
    let mut taken: Vec<&crate::Edit> = Vec::new();
    let mut applied = 0;
    for finding in findings {
        let Some(fix) = finding.fixes.iter().find(|f| f.safe) else {
            continue;
        };
        let valid = fix
            .edits
            .iter()
            .all(|e| e.span.start <= e.span.end && source.get(e.span.start..e.span.end).is_some());
        let clashes = fix.edits.iter().any(|e| {
            taken.iter().any(|t| {
                (e.span.start < t.span.end && t.span.start < e.span.end)
                    || e.span.start == t.span.start
            })
        });
        if valid && !clashes {
            taken.extend(&fix.edits);
            applied += 1;
        }
    }
    taken.sort_by_key(|e| std::cmp::Reverse(e.span.start));
    let mut text = source.to_owned();
    for edit in taken {
        text.replace_range(edit.span.start..edit.span.end, &edit.text);
    }
    (text, applied)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{Edit, Fix, Severity};
    use lsdocs_rst::nodes::Span;

    fn finding(start: usize, end: usize, text: &str, safe: bool) -> Finding {
        Finding {
            rule: "test",
            severity: Severity::Warning,
            span: Span { start, end },
            message: String::new(),
            fixes: vec![Fix {
                message: String::new(),
                edits: vec![Edit {
                    span: Span { start, end },
                    text: text.to_owned(),
                }],
                safe,
            }],
        }
    }

    #[test]
    fn overlapping_fixes_converge() {
        let findings = [finding(1, 3, "", true), finding(2, 4, "b", true)];
        let (once, applied) = apply_fixes("a  \n", &findings);
        assert_eq!((once.as_str(), applied), ("a\n", 1));
        // The second finding, recomputed on the new text, edits it again.
        let (twice, applied) = apply_fixes(&once, &[finding(1, 1, "b", true)]);
        assert_eq!((twice.as_str(), applied), ("ab\n", 1));
    }

    #[test]
    fn unsafe_fixes_are_not_applied() {
        let (text, applied) = apply_fixes("a  \n", &[finding(1, 3, "", false)]);
        assert_eq!((text.as_str(), applied), ("a  \n", 0));
    }

    #[test]
    fn edits_apply_from_the_end() {
        let findings = [finding(0, 1, "x", true), finding(2, 3, "y", true)];
        let (text, applied) = apply_fixes("abc", &findings);
        assert_eq!((text.as_str(), applied), ("xby", 2));
    }
}
