//! The rules, one module each group.

use crate::{Context, Finding, Severity};

/// A lint rule.
pub(crate) trait Rule: Sync {
    /// The rule's code, e.g. `trailing-whitespace`.
    fn name(&self) -> &'static str;
    /// Its severity unless the config sets one.
    fn default_severity(&self) -> Severity;
    /// The rule's findings in a document.
    fn check(&self, cx: &Context<'_>) -> Vec<Finding>;
}

/// Every rule code, implemented or not yet.
pub(crate) const KNOWN: &[&str] = &[
    "trailing-whitespace",
    "tab-indent",
    "crlf",
    "final-newline",
    "line-length",
    "blank-line-around-block",
    "blank-line-after-directive-header",
    "list-in-paragraph",
    "role-glued-to-text",
    "default-role",
    "heading-underline-length",
];

/// Every rule, in the order findings of equal position are reported.
pub(crate) static RULES: &[&dyn Rule] = &[];
