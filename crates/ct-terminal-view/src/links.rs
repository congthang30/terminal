use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags as CellFlags;

use crate::session_sink::TermEventProxy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoveredLink {
    pub line: Line,
    pub start_col: usize,
    pub end_col: usize,
    pub uri: String,
}

impl HoveredLink {
    pub fn contains(&self, line: Line, col: usize) -> bool {
        self.line == line && col >= self.start_col && col < self.end_col
    }
}

pub(crate) fn find_link_at(
    term: &Term<TermEventProxy>,
    cols: u16,
    point: Point,
) -> Option<HoveredLink> {
    let num_cols = usize::from(cols);
    if num_cols == 0 || point.column.0 >= num_cols {
        return None;
    }
    if let Some(osc8) = find_osc8_link(term, num_cols, point) {
        return Some(osc8);
    }
    let (line_text, col_to_byte) = extract_line_columns(term, num_cols, point.line);
    let (start_col, end_col, uri) =
        find_url_span_at_column(&line_text, &col_to_byte, point.column.0)?;
    Some(HoveredLink {
        line: point.line,
        start_col,
        end_col,
        uri,
    })
}

fn find_osc8_link(
    term: &Term<TermEventProxy>,
    num_cols: usize,
    point: Point,
) -> Option<HoveredLink> {
    let link = term.grid()[point].hyperlink()?;
    let uri = link.uri().to_string();
    let mut start_col = point.column.0;
    while start_col > 0 {
        let prev = &term.grid()[Point::new(point.line, Column(start_col - 1))];
        if prev.hyperlink().as_ref().is_some_and(|h| h.uri() == uri) {
            start_col -= 1;
        } else {
            break;
        }
    }
    let mut end_col = point.column.0 + 1;
    while end_col < num_cols {
        let next = &term.grid()[Point::new(point.line, Column(end_col))];
        if next.hyperlink().as_ref().is_some_and(|h| h.uri() == uri) {
            end_col += 1;
        } else {
            break;
        }
    }
    Some(HoveredLink {
        line: point.line,
        start_col,
        end_col,
        uri,
    })
}

fn extract_line_columns(
    term: &Term<TermEventProxy>,
    num_cols: usize,
    line: Line,
) -> (String, Vec<usize>) {
    let mut text = String::with_capacity(num_cols);
    let mut col_to_byte = Vec::with_capacity(num_cols + 1);
    for col in 0..num_cols {
        let cell = &term.grid()[Point::new(line, Column(col))];
        if cell.flags.contains(CellFlags::WIDE_CHAR_SPACER) {
            col_to_byte.push(text.len());
            continue;
        }
        col_to_byte.push(text.len());
        text.push(if cell.c == '\0' { ' ' } else { cell.c });
    }
    col_to_byte.push(text.len());
    (text, col_to_byte)
}

pub fn find_url_span_at_column(
    line_text: &str,
    col_to_byte: &[usize],
    target_col: usize,
) -> Option<(usize, usize, String)> {
    let target_byte = *col_to_byte.get(target_col)?;
    for scheme in ["https://", "http://"] {
        let mut search_from = 0usize;
        while let Some(rel) = line_text[search_from..].find(scheme) {
            let start = search_from + rel;
            let raw_end = scan_url_end(&line_text[start..]) + start;
            let trimmed = trim_url_trailing(&line_text[start..raw_end]);
            let end = start + trimmed.len();
            if target_byte >= start && target_byte < end && trimmed.len() > scheme.len() {
                let start_col = byte_to_col(col_to_byte, start);
                let end_col = byte_to_col(col_to_byte, end);
                return Some((start_col, end_col, trimmed.to_string()));
            }
            search_from = raw_end.max(start + scheme.len());
        }
    }
    None
}

fn scan_url_end(rest: &str) -> usize {
    let mut open_parens = 0usize;
    for (idx, ch) in rest.char_indices() {
        if ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '`' | ']' | '}') {
            return idx;
        }
        if ch == '(' {
            open_parens += 1;
        } else if ch == ')' {
            if open_parens == 0 {
                return idx;
            }
            open_parens -= 1;
        }
    }
    rest.len()
}

fn trim_url_trailing(raw: &str) -> &str {
    raw.trim_end_matches(['.', ',', ';', ':', '!', '?'])
}

fn byte_to_col(col_to_byte: &[usize], byte_idx: usize) -> usize {
    col_to_byte
        .iter()
        .position(|&b| b >= byte_idx)
        .unwrap_or(col_to_byte.len().saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii_col_map(text: &str) -> Vec<usize> {
        let mut map: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        map.push(text.len());
        map
    }

    #[test]
    fn finds_plain_http_and_https_url_spans() {
        let line = "visit https://gpui.rs/docs, or http://localhost:3000/api.";
        let map = ascii_col_map(line);
        assert_eq!(
            find_url_span_at_column(line, &map, 10),
            Some((6, 26, "https://gpui.rs/docs".to_string()))
        );
        assert_eq!(
            find_url_span_at_column(line, &map, 35),
            Some((31, 56, "http://localhost:3000/api".to_string()))
        );
        assert_eq!(find_url_span_at_column(line, &map, 2), None);
        assert_eq!(find_url_span_at_column(line, &map, 26), None);
    }

    #[test]
    fn preserves_balanced_parentheses_and_stops_at_outer_paren() {
        let line = "(see https://en.wikipedia.org/wiki/Rust_(lang))";
        let map = ascii_col_map(line);
        assert_eq!(
            find_url_span_at_column(line, &map, 12),
            Some((
                5,
                46,
                "https://en.wikipedia.org/wiki/Rust_(lang)".to_string()
            ))
        );
    }

    #[test]
    fn maps_wide_character_columns_accurately() {
        // Two-column wide char '中' at cols 0..2, space at col 2, URL at cols 3..18
        let line = "中 https://a.co/x";
        let mut map = Vec::new();
        map.push(0); // col 0: '中'
        map.push(3); // col 1: wide spacer -> byte after '中'
        for (byte_idx, _) in line[3..].char_indices() {
            map.push(3 + byte_idx);
        }
        map.push(line.len());

        assert_eq!(
            find_url_span_at_column(line, &map, 5),
            Some((3, 17, "https://a.co/x".to_string()))
        );
        assert_eq!(find_url_span_at_column(line, &map, 0), None);
    }
}
