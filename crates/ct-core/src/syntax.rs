#[path = "syntax_extra.rs"]
mod extra;

const MAX_HIGHLIGHT_CHARS: usize = 150_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxTokenKind {
    Plain,
    Keyword,
    Type,
    String,
    Number,
    Comment,
    Function,
    Property,
    Tag,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxToken {
    pub kind: SyntaxTokenKind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LangFamily {
    CLike,
    Json,
    Toml,
    Css,
    Markup,
    Hash,
    Markdown,
    Plain,
}

const C_LIKE_KEYWORDS: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "crate",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "extern",
    "false",
    "finally",
    "fn",
    "for",
    "from",
    "function",
    "if",
    "impl",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "loop",
    "match",
    "mod",
    "move",
    "mut",
    "new",
    "null",
    "of",
    "pub",
    "readonly",
    "ref",
    "return",
    "self",
    "Self",
    "static",
    "struct",
    "super",
    "switch",
    "this",
    "throw",
    "trait",
    "true",
    "try",
    "type",
    "typeof",
    "undefined",
    "unsafe",
    "use",
    "var",
    "void",
    "where",
    "while",
    "yield",
];

const PRIMITIVE_TYPES: &[&str] = &[
    "bool", "boolean", "char", "f32", "f64", "i8", "i16", "i32", "i64", "isize", "never", "number",
    "object", "str", "string", "symbol", "u8", "u16", "u32", "u64", "unknown", "usize",
];

fn resolve_family(extension: Option<&str>) -> LangFamily {
    let Some(ext) = extension else {
        return LangFamily::Plain;
    };
    match ext.to_ascii_lowercase().as_str() {
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "rs" | "c" | "h" | "cpp" | "go" | "java" => {
            LangFamily::CLike
        }
        "json" | "jsonc" => LangFamily::Json,
        "toml" => LangFamily::Toml,
        "css" | "scss" => LangFamily::Css,
        "html" | "htm" | "xml" | "svg" => LangFamily::Markup,
        "sh" | "bash" | "zsh" | "py" | "yml" | "yaml" | "conf" | "env" | "dockerfile" => {
            LangFamily::Hash
        }
        "md" | "markdown" => LangFamily::Markdown,
        _ => LangFamily::Plain,
    }
}

pub fn tokenize_code(content: &str, extension: Option<&str>) -> Vec<SyntaxToken> {
    let family = resolve_family(extension);
    if family == LangFamily::Plain || content.len() > MAX_HIGHLIGHT_CHARS {
        return vec![SyntaxToken {
            kind: SyntaxTokenKind::Plain,
            text: content.to_string(),
        }];
    }
    match family {
        LangFamily::CLike => tokenize_c_like(content),
        LangFamily::Json => tokenize_json(content),
        LangFamily::Toml => extra::tokenize_toml(content),
        LangFamily::Hash => extra::tokenize_hash(content),
        LangFamily::Css | LangFamily::Markup | LangFamily::Markdown => {
            extra::tokenize_simple(content, family)
        }
        LangFamily::Plain => vec![SyntaxToken {
            kind: SyntaxTokenKind::Plain,
            text: content.to_string(),
        }],
    }
}

fn push_tok(out: &mut Vec<SyntaxToken>, kind: SyntaxTokenKind, text: &str) {
    if text.is_empty() {
        return;
    }
    if kind == SyntaxTokenKind::Plain
        && let Some(last) = out.last_mut()
        && last.kind == SyntaxTokenKind::Plain
    {
        last.text.push_str(text);
        return;
    }
    out.push(SyntaxToken {
        kind,
        text: text.to_string(),
    });
}

fn scan_quoted(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn scan_number(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    if bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'.' | b'_')) {
        i += 1;
    }
    i
}

fn scan_ident(bytes: &[u8], start: usize, allow_dash: bool) -> usize {
    let mut i = start;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric()
            || bytes[i] == b'_'
            || (allow_dash && bytes[i] == b'-'))
    {
        i += 1;
    }
    i
}

fn next_non_space(bytes: &[u8], mut idx: usize) -> Option<u8> {
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    bytes.get(idx).copied()
}

fn tokenize_c_like(s: &str) -> Vec<SyntaxToken> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"//") {
            let end = s[i..].find('\n').map_or(bytes.len(), |n| i + n);
            push_tok(&mut out, SyntaxTokenKind::Comment, &s[i..end]);
            i = end;
        } else if bytes[i..].starts_with(b"/*") {
            let end = s[i + 2..].find("*/").map_or(bytes.len(), |n| i + 2 + n + 2);
            push_tok(&mut out, SyntaxTokenKind::Comment, &s[i..end]);
            i = end;
        } else if matches!(bytes[i], b'"' | b'\'' | b'`') {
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
            let kind = if C_LIKE_KEYWORDS.contains(&word) {
                SyntaxTokenKind::Keyword
            } else if next_non_space(bytes, end) == Some(b'(') {
                SyntaxTokenKind::Function
            } else if PRIMITIVE_TYPES.contains(&word)
                || word.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            {
                SyntaxTokenKind::Type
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

fn tokenize_json(s: &str) -> Vec<SyntaxToken> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let end = scan_quoted(bytes, i, b'"');
            let kind = if next_non_space(bytes, end) == Some(b':') {
                SyntaxTokenKind::Property
            } else {
                SyntaxTokenKind::String
            };
            push_tok(&mut out, kind, &s[i..end]);
            i = end;
        } else if bytes[i].is_ascii_digit()
            || (bytes[i] == b'-' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let end = scan_number(bytes, i);
            push_tok(&mut out, SyntaxTokenKind::Number, &s[i..end]);
            i = end;
        } else if bytes[i].is_ascii_alphabetic() {
            let end = scan_ident(bytes, i, false);
            let word = &s[i..end];
            let kind = if matches!(word, "true" | "false" | "null") {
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
