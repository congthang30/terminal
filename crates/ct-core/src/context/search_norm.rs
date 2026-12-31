use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub fn normalize_nfc(input: &str) -> String {
    input.nfc().collect()
}

pub fn fold_vietnamese_search(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.nfd() {
        if is_combining_mark(ch) {
            continue;
        }
        match ch {
            'Đ' | 'đ' => out.push('d'),
            other => {
                for lower in other.to_lowercase() {
                    out.push(lower);
                }
            }
        }
    }
    out
}

pub fn build_fts5_query(raw_query: &str) -> Option<String> {
    let folded = fold_vietnamese_search(raw_query);
    let mut terms: Vec<String> = Vec::new();
    for raw_tok in folded.split_whitespace() {
        let cleaned: String = raw_tok
            .chars()
            .filter(|c| !matches!(c, '"' | '*' | '^' | ':' | '(' | ')'))
            .collect();
        let trimmed = cleaned.trim_matches(|c: char| !c.is_alphanumeric());
        if trimmed.is_empty() {
            continue;
        }
        let has_separator = trimmed.chars().any(|c| matches!(c, '_' | '/' | '.' | '-'));
        if has_separator {
            terms.push(format!("\"{trimmed}\""));
        } else if trimmed.chars().count() >= 2 {
            terms.push(format!("\"{trimmed}\"*"));
        } else {
            terms.push(format!("\"{trimmed}\""));
        }
        if terms.len() >= 12 {
            break;
        }
    }
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_nfc_nfd_and_stroked_d_fold_identically() {
        let nfc = "Đăng nhập hệ thống Đặng đỗ";
        let nfd: String = nfc.nfd().collect();
        let folded_nfc = fold_vietnamese_search(nfc);
        let folded_nfd = fold_vietnamese_search(&nfd);
        assert_eq!(folded_nfc, "dang nhap he thong dang do");
        assert_eq!(folded_nfc, folded_nfd);
    }

    #[test]
    fn fts5_query_handles_identifiers_and_strips_operators() {
        let q = build_fts5_query("Đăng nhập \"hand_tracking_v2\" OR *");
        assert_eq!(
            q.as_deref(),
            Some("\"dang\"* AND \"nhap\"* AND \"hand_tracking_v2\" AND \"or\"*")
        );
    }
}
