//! Linear-memory Myers/Patience document diff engine powered by `similar`.

use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffEntry {
    pub kind: DiffKind,
    pub line_a: Option<usize>,
    pub line_b: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentDiffReport {
    pub identical: bool,
    pub added_count: usize,
    pub removed_count: usize,
    pub modified_count: usize,
    pub changes: Vec<DiffEntry>,
    pub unified_markdown: String,
}

pub fn diff_document_texts(text_a: &str, text_b: &str) -> DocumentDiffReport {
    let diff = TextDiff::from_lines(text_a, text_b);
    let mut raw: Vec<DiffEntry> = Vec::new();
    let mut line_a = 1usize;
    let mut line_b = 1usize;

    for change in diff.iter_all_changes() {
        let val = change.value().trim_end_matches(['\r', '\n']).to_string();
        match change.tag() {
            ChangeTag::Equal => {
                line_a += 1;
                line_b += 1;
            }
            ChangeTag::Delete => {
                raw.push(DiffEntry {
                    kind: DiffKind::Removed,
                    line_a: Some(line_a),
                    line_b: None,
                    old_text: Some(val),
                    new_text: None,
                });
                line_a += 1;
            }
            ChangeTag::Insert => {
                raw.push(DiffEntry {
                    kind: DiffKind::Added,
                    line_a: None,
                    line_b: Some(line_b),
                    old_text: None,
                    new_text: Some(val),
                });
                line_b += 1;
            }
        }
    }

    // Coalesce adjacent delete+insert pairs into structured `Modified` hunks
    let mut changes = Vec::with_capacity(raw.len());
    let mut iter = raw.into_iter().peekable();
    while let Some(item) = iter.next() {
        if item.kind == DiffKind::Removed
            && let Some(next) = iter.peek()
            && next.kind == DiffKind::Added
        {
            if let Some(added) = iter.next() {
                changes.push(DiffEntry {
                    kind: DiffKind::Modified,
                    line_a: item.line_a,
                    line_b: added.line_b,
                    old_text: item.old_text,
                    new_text: added.new_text,
                });
                continue;
            }
        }
        changes.push(item);
    }

    let added_count = changes.iter().filter(|c| c.kind == DiffKind::Added).count();
    let removed_count = changes.iter().filter(|c| c.kind == DiffKind::Removed).count();
    let modified_count = changes.iter().filter(|c| c.kind == DiffKind::Modified).count();

    let mut md = String::new();
    for entry in &changes {
        match entry.kind {
            DiffKind::Added => {
                md.push_str("+ ");
                md.push_str(entry.new_text.as_deref().unwrap_or(""));
                md.push('\n');
            }
            DiffKind::Removed => {
                md.push_str("- ");
                md.push_str(entry.old_text.as_deref().unwrap_or(""));
                md.push('\n');
            }
            DiffKind::Modified => {
                let inline = inline_word_diff(
                    entry.old_text.as_deref().unwrap_or(""),
                    entry.new_text.as_deref().unwrap_or(""),
                );
                md.push_str("~ ");
                md.push_str(&inline);
                md.push('\n');
            }
        }
    }

    DocumentDiffReport {
        identical: changes.is_empty(),
        added_count,
        removed_count,
        modified_count,
        changes,
        unified_markdown: md,
    }
}

fn inline_word_diff(old_line: &str, new_line: &str) -> String {
    let diff = TextDiff::from_words(old_line, new_line);
    let mut out = String::new();
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Equal => out.push_str(change.value()),
            ChangeTag::Delete => {
                out.push_str("~~");
                out.push_str(change.value());
                out.push_str("~~");
            }
            ChangeTag::Insert => {
                out.push_str("++");
                out.push_str(change.value());
                out.push_str("++");
            }
        }
    }
    out
}
