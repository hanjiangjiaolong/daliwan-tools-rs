//! 文本比对：左右分屏行对齐 + 行内高亮。

use similar::{ChangeTag, DiffOp, TextDiff};

#[derive(Clone, Debug)]
pub struct Segment {
    pub text: String,
    pub highlight: bool,
}

#[derive(Clone, Debug)]
pub struct SideLine {
    pub no: usize,
    pub text: String,
    pub segments: Vec<Segment>,
    pub changed: bool,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub left: Option<SideLine>,
    pub right: Option<SideLine>,
}

#[derive(Clone, Debug)]
pub struct DiffResult {
    pub rows: Vec<Row>,
    pub added: usize,
    pub removed: usize,
    pub identical: bool,
}

fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return vec![];
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines.into_iter().map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
}

fn inline_segments(old: &str, new: &str) -> (Vec<Segment>, Vec<Segment>) {
    let diff = TextDiff::from_chars(old, new);
    let mut left = Vec::new();
    let mut right = Vec::new();
    for change in diff.iter_all_changes() {
        let val = change.value().to_string();
        match change.tag() {
            ChangeTag::Equal => {
                left.push(Segment { text: val.clone(), highlight: false });
                right.push(Segment { text: val, highlight: false });
            }
            ChangeTag::Delete => left.push(Segment { text: val, highlight: true }),
            ChangeTag::Insert => right.push(Segment { text: val, highlight: true }),
        }
    }
    (left, right)
}

fn plain_segments(text: &str) -> Vec<Segment> {
    vec![Segment { text: text.to_string(), highlight: false }]
}

pub fn diff(a: &str, b: &str, ignore_case: bool, ignore_space: bool, inline: bool) -> DiffResult {
    let left_lines = split_lines(a);
    let right_lines = split_lines(b);
    let norm = |l: &str| -> String {
        let mut s = if ignore_case { l.to_lowercase() } else { l.to_string() };
        if ignore_space {
            s = s.chars().filter(|c| !c.is_whitespace()).collect();
        }
        s
    };
    let left_norm: Vec<String> = left_lines.iter().map(|l| norm(l)).collect();
    let right_norm: Vec<String> = right_lines.iter().map(|l| norm(l)).collect();

    let left_refs: Vec<&str> = left_norm.iter().map(|s| s.as_str()).collect();
    let right_refs: Vec<&str> = right_norm.iter().map(|s| s.as_str()).collect();
    let diff = TextDiff::configure().algorithm(similar::Algorithm::Myers).diff_slices(&left_refs, &right_refs);

    let mut rows: Vec<Row> = Vec::new();
    let mut added = 0usize;
    let mut removed = 0usize;

    for op in diff.ops() {
        match op {
            DiffOp::Equal { old_index, new_index, len } => {
                for k in 0..*len {
                    rows.push(Row {
                        left: Some(SideLine {
                            no: old_index + k + 1,
                            text: left_lines[old_index + k].to_string(),
                            segments: plain_segments(left_lines[old_index + k]),
                            changed: false,
                        }),
                        right: Some(SideLine {
                            no: new_index + k + 1,
                            text: right_lines[new_index + k].to_string(),
                            segments: plain_segments(right_lines[new_index + k]),
                            changed: false,
                        }),
                    });
                }
            }
            DiffOp::Delete { old_index, old_len, .. } => {
                for k in 0..*old_len {
                    removed += 1;
                    rows.push(Row {
                        left: Some(SideLine {
                            no: old_index + k + 1,
                            text: left_lines[old_index + k].to_string(),
                            segments: plain_segments(left_lines[old_index + k]),
                            changed: true,
                        }),
                        right: None,
                    });
                }
            }
            DiffOp::Insert { new_index, new_len, .. } => {
                for k in 0..*new_len {
                    added += 1;
                    rows.push(Row {
                        left: None,
                        right: Some(SideLine {
                            no: new_index + k + 1,
                            text: right_lines[new_index + k].to_string(),
                            segments: plain_segments(right_lines[new_index + k]),
                            changed: true,
                        }),
                    });
                }
            }
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                let paired = (*old_len).min(*new_len);
                for k in 0..paired {
                    let l = left_lines[old_index + k];
                    let r = right_lines[new_index + k];
                    let (ls, rs) = if inline { inline_segments(l, r) } else { (plain_segments(l), plain_segments(r)) };
                    removed += 1;
                    added += 1;
                    rows.push(Row {
                        left: Some(SideLine { no: old_index + k + 1, text: l.to_string(), segments: ls, changed: true }),
                        right: Some(SideLine { no: new_index + k + 1, text: r.to_string(), segments: rs, changed: true }),
                    });
                }
                for k in paired..*old_len {
                    removed += 1;
                    rows.push(Row {
                        left: Some(SideLine {
                            no: old_index + k + 1,
                            text: left_lines[old_index + k].to_string(),
                            segments: plain_segments(left_lines[old_index + k]),
                            changed: true,
                        }),
                        right: None,
                    });
                }
                for k in paired..*new_len {
                    added += 1;
                    rows.push(Row {
                        left: None,
                        right: Some(SideLine {
                            no: new_index + k + 1,
                            text: right_lines[new_index + k].to_string(),
                            segments: plain_segments(right_lines[new_index + k]),
                            changed: true,
                        }),
                    });
                }
            }
        }
    }

    DiffResult { rows, added, removed, identical: added == 0 && removed == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basic_diff() {
        let r = diff("a\nb\nc", "a\nB\nc\nd", false, false, true);
        assert_eq!(r.added, 2);
        assert_eq!(r.removed, 1);
        assert_eq!(r.rows.len(), 4);
        assert!(r.rows[1].left.as_ref().unwrap().changed);
        assert!(r.rows[1].right.as_ref().unwrap().segments.iter().any(|s| s.highlight));
        assert!(r.rows[3].left.is_none());
    }
}