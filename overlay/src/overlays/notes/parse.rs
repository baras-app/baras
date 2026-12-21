//! Markdown subset parser for the notes overlay

/// A text span with styling
#[derive(Debug, Clone)]
pub(super) struct TextSpan {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}

impl TextSpan {
    fn plain(text: String) -> Self {
        Self {
            text,
            bold: false,
            italic: false,
        }
    }
}

/// A processed line of notes text with styling
#[derive(Debug, Clone, Default)]
pub(super) struct NotesLine {
    /// The styled text spans to display
    pub spans: Vec<TextSpan>,
    /// Table cells (`| a | b |` rows); columns align across consecutive rows
    pub cells: Vec<Vec<TextSpan>>,
    pub is_header: bool,
    pub is_divider: bool,
}

impl NotesLine {
    fn text(spans: Vec<TextSpan>) -> Self {
        Self {
            spans,
            ..Default::default()
        }
    }

    pub(crate) fn is_table_row(&self) -> bool {
        !self.cells.is_empty()
    }

    pub(crate) fn is_blank(&self) -> bool {
        self.cells.is_empty() && self.spans.iter().all(|s| s.text.is_empty())
    }
}

/// Parse the markdown text into renderable lines
pub(super) fn parse_lines(text: &str) -> Vec<NotesLine> {
    let mut lines: Vec<NotesLine> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            lines.push(NotesLine::default());
            continue;
        }

        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            lines.push(NotesLine {
                is_divider: true,
                ..Default::default()
            });
            continue;
        }

        // Table rows: | a | b |
        if let Some(inner) = trimmed.strip_prefix('|').and_then(|t| t.strip_suffix('|')) {
            let raw: Vec<&str> = inner.split('|').map(str::trim).collect();
            // |---|:--:| separator right under a table's first row makes that row the header
            let above_is_row = |back: usize| lines.len().checked_sub(back).is_some_and(|i| lines[i].is_table_row());
            if raw.iter().all(|c| is_separator_cell(c))
                && above_is_row(1)
                && !above_is_row(2)
                && let Some(prev) = lines.last_mut()
            {
                prev.cells.iter_mut().flatten().for_each(|s| s.bold = true);
                continue;
            }
            let cells = raw.into_iter().map(parse_inline_spans).collect();
            lines.push(NotesLine {
                cells,
                ..Default::default()
            });
            continue;
        }

        if trimmed.starts_with("##") {
            let text = trimmed.trim_start_matches('#').trim().to_string();
            let span = TextSpan {
                text,
                bold: true,
                italic: false,
            };
            lines.push(NotesLine {
                spans: vec![span],
                is_header: true,
                ..Default::default()
            });
            continue;
        }

        if let Some((num, content)) = parse_numbered_list(trimmed) {
            lines.push(prefixed(format!("  {}. ", num), content));
            continue;
        }

        // Bullet points (- item or * item, but not ** which is bold)
        if trimmed.starts_with("- ") || (trimmed.starts_with("* ") && !trimmed.starts_with("**")) {
            lines.push(prefixed("  \u{2022} ".to_string(), trimmed[2..].trim()));
            continue;
        }

        lines.push(NotesLine::text(parse_inline_spans(trimmed)));
    }

    lines
}

/// `---`, `:--`, `:-:`: three or more of `-`/`:`, so a lone `-` stays a data cell
fn is_separator_cell(cell: &str) -> bool {
    cell.len() >= 3 && cell.contains('-') && cell.bytes().all(|b| matches!(b, b'-' | b':'))
}

fn prefixed(prefix: String, content: &str) -> NotesLine {
    let mut spans = vec![TextSpan::plain(prefix)];
    spans.extend(parse_inline_spans(content));
    NotesLine::text(spans)
}

/// Parse inline `**bold**` / `*italic*` formatting into styled spans
fn parse_inline_spans(text: &str) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let mut current = String::new();
    let mut in_bold = false;
    let mut in_italic = false;
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '*' {
            current.push(c);
            continue;
        }
        if !current.is_empty() {
            spans.push(TextSpan {
                text: std::mem::take(&mut current),
                bold: in_bold,
                italic: in_italic,
            });
        }
        if chars.peek() == Some(&'*') {
            chars.next();
            in_bold = !in_bold;
        } else {
            in_italic = !in_italic;
        }
    }

    if !current.is_empty() || spans.is_empty() {
        spans.push(TextSpan {
            text: current,
            bold: in_bold,
            italic: in_italic,
        });
    }
    spans
}

/// Try to parse a numbered list item (e.g., "1. text")
fn parse_numbered_list(text: &str) -> Option<(&str, &str)> {
    let (num, rest) = text.split_once('.')?;
    if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((num, rest.strip_prefix(' ')?.trim()))
}
