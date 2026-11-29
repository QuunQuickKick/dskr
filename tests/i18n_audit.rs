//! 英語文書の翻訳監査 (B-17 / A-16)。
//!
//! 対象は dskr が生成・管理する英語文書 (README.md / USAGE.md /
//! ACCURACY.md / DEVELOPMENT.md / BENCHMARKS.md)。ユーザーのパスや OS 由来の
//! 文字列は対象外。意味レビューはチェックリストで別途行い、ここでは機械的に
//! 検出できる条件だけを固定する。

const README: &str = include_str!("../README.md");
const USAGE: &str = include_str!("../USAGE.md");
const ACCURACY: &str = include_str!("../ACCURACY.md");
const DEVELOPMENT: &str = include_str!("../DEVELOPMENT.md");
const BENCHMARKS: &str = include_str!("../BENCHMARKS.md");

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
    )
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

/// 英語文書に日本語・中国語・韓国語の文字が混ざらないこと。
#[test]
fn english_docs_have_no_cjk() {
    for (name, doc) in [
        ("README.md", README),
        ("USAGE.md", USAGE),
        ("ACCURACY.md", ACCURACY),
        ("DEVELOPMENT.md", DEVELOPMENT),
        ("BENCHMARKS.md", BENCHMARKS),
    ] {
        if let Some((offset, c)) = doc.char_indices().find(|(_, c)| is_cjk(*c)) {
            let context: String = doc[offset.saturating_sub(40)..].chars().take(80).collect();
            panic!("{name} に CJK 文字 {c:?} が混ざっています: {context}");
        }
    }
}

/// 11.3 の必須安全情報が英語文書に含まれること。
#[test]
fn english_docs_include_required_safety_phrases() {
    for needle in [
        "does not guarantee",
        "TUI-only",
        "fail-closed",
        "Windows 11 / local NTFS",
        "unknown final state",
        "not shown as success",
        "reached through a link",
    ] {
        assert!(
            contains_ci(README, needle),
            "README.md に必須の安全情報 {needle:?} がありません"
        );
        assert!(
            contains_ci(USAGE, needle),
            "USAGE.md に必須の安全情報 {needle:?} がありません"
        );
    }
    for needle in [
        "does not perform recursive deletion",
        "Windows 11 / local NTFS",
        "TOCTOU",
    ] {
        assert!(
            contains_ci(ACCURACY, needle),
            "ACCURACY.md に必須の安全情報 {needle:?} がありません"
        );
    }
}

/// 安全条件を弱める表現が英語文書に混入しないこと。
#[test]
fn english_docs_avoid_weakening_phrases() {
    for (name, doc) in [
        ("README.md", README),
        ("USAGE.md", USAGE),
        ("ACCURACY.md", ACCURACY),
        ("DEVELOPMENT.md", DEVELOPMENT),
        ("BENCHMARKS.md", BENCHMARKS),
    ] {
        for banned in [
            "guaranteed deletion",
            "safely delete",
            "always succeeds",
            "can delete any directory",
            "recursive deletion is supported",
        ] {
            assert!(
                !contains_ci(doc, banned),
                "{name} に安全条件を弱める表現 {banned:?} があります"
            );
        }
    }
}

/// 確定版の用語集の主要語が英語文書で使われていること。
#[test]
fn english_docs_use_glossary_terms() {
    let all = format!("{README}\n{USAGE}\n{ACCURACY}");
    for term in [
        "apparent size",
        "disk usage",
        "reason code",
        "fail-closed",
        "identity verification",
        "protected path",
    ] {
        assert!(
            contains_ci(&all, term),
            "英語文書に用語集の主要語 {term:?} がありません"
        );
    }
}
