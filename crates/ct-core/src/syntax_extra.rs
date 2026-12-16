use super::{
    LangFamily, SyntaxToken, SyntaxTokenKind, next_non_space, push_tok, scan_ident, scan_number,
    scan_quoted,
};

const HASH_KEYWORDS: &[&str] = &[
    "and", "as", "async", "await", "break", "case", "class", "continue", "def", "do", "done",
    "elif", "else", "esac", "export", "false", "fi", "for", "from", "function", "if", "import",
    "in", "is", "lambda", "local", "None", "not", "or", "pass", "return", "then", "true", "True",
    "False", "try", "while", "with", "yield",
];

pub(super) fn tokenize_toml(s: &str) -> Vec<SyntaxToken> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let end = s[i..].find('\n').map_or(bytes.len(), |n| i + n);
            push_tok(&mut out, SyntaxTokenKind::Comment, &s[i..end]);
            i = end;
        } else if bytes[i] == b'[' {
            let end = s[i..].find(']').map_or(bytes.len(), |n| i + n + 1);
            push_tok(&mut out, SyntaxTokenKind::Tag, &s[i..end]);
            i = end;
        } else if matches!(bytes[i], b'"' | b'\'') {
            let end = scan_quoted(bytes, i, bytes[i]);
            push_tok(&mut out, SyntaxTokenKind::String, &s[i..end]);
            i = end;
        } else if bytes[i].is_ascii_digit() {
            let end = scan_number(bytes, i);
            push_tok(&mut out, SyntaxTokenKind::Number, &s[i..end]);
            i = end;
        } else if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let end = scan_ident(bytes, i, true);
            let word = &s[i..end];
            let kind = if next_non_space(bytes, end) == Some(b'=') {
                SyntaxTokenKind::Property
            } else if matches!(word, "true" | "false") {
                SyntaxTokenKind::Keyword
            } else {
                SyntaxTokenKind::Plain
            };
            push_tok(&mut out, kind, word);
            i = end;
        } else {
            let ch_len = s[i..].chars().next().map_or(1, char::len_utf8);
            push_tok(&mut out, SyntaxTokenKind::Plain, &s[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

pub(super) fn tokenize_hash(s: &str) -> Vec<SyntaxToken> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let end = s[i..].find('\n').map_or(bytes.len(), |n| i + n);
            push_tok(&mut out, SyntaxTokenKind::Comment, &s[i..end]);
            i = end;
        } else if matches!(bytes[i], b'"' | b'\'') {
            let end = scan_quoted(bytes, i, bytes[i]);
            push_tok(&mut out, SyntaxTokenKind::String, &s[i..end]);
            i = end;
        } else if bytes[i].is_ascii_digit() {
            let end = scan_number(bytes, i);
            push_tok(&mut out, SyntaxTokenKind::Number, &s[i..end]);
            i = end;
        } else if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let end = scan_ident(bytes, i, false);
            let word = &s[i..end];
            let kind = if HASH_KEYWORDS.contains(&word) {
                SyntaxTokenKind::Keyword
            } else {
                SyntaxTokenKind::Plain
            };
            push_tok(&mut out, kind, word);
            i = end;
        } else {
            let ch_len = s[i..].chars().next().map_or(1, char::len_utf8);
            push_tok(&mut out, SyntaxTokenKind::Plain, &s[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

pub(super) fn tokenize_simple(s: &str, family: LangFamily) -> Vec<SyntaxToken> {
    let mut out = Vec::new();
    for line in s.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let kind = match family {
            LangFamily::Markdown if trimmed.starts_with('#') => SyntaxTokenKind::Tag,
            LangFamily::Markup if trimmed.starts_with('<') => SyntaxTokenKind::Tag,
            LangFamily::Css if trimmed.starts_with("/*") => SyntaxTokenKind::Comment,
            LangFamily::Css if trimmed.contains(':') => SyntaxTokenKind::Property,
            _ => SyntaxTokenKind::Plain,
        };
        push_tok(&mut out, kind, line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{SyntaxToken, SyntaxTokenKind, tokenize_code};

    #[test]
    fn highlights_ts_and_rust_keywords_types_functions_strings_and_comments() {
        let sample = "export async function loadData(id: number): Promise<string> { // ok\n  return \"hi\";\n}";
        let tokens = tokenize_code(sample, Some("ts"));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Keyword,
            text: "export".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Function,
            text: "loadData".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Type,
            text: "Promise".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Comment,
            text: "// ok".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::String,
            text: "\"hi\"".into()
        }));
    }

    #[test]
    fn highlights_json_keys_strings_numbers_and_booleans() {
        let tokens = tokenize_code(r#"{"port": 1420, "ok": true}"#, Some("json"));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Property,
            text: "\"port\"".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Number,
            text: "1420".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Keyword,
            text: "true".into()
        }));
    }

    #[test]
    fn highlights_toml_sections_keys_and_comments() {
        let tokens = tokenize_code(
            "# cfg\n[shortcuts]\nnew_pane = \"Ctrl+Shift+T\"\n",
            Some("toml"),
        );
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Comment,
            text: "# cfg".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Tag,
            text: "[shortcuts]".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::Property,
            text: "new_pane".into()
        }));
        assert!(tokens.contains(&SyntaxToken {
            kind: SyntaxTokenKind::String,
            text: "\"Ctrl+Shift+T\"".into()
        }));
    }
}
