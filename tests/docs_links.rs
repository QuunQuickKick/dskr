//! ドキュメント内のリンク先が存在することを検査する。
//!
//! 対象は dskr が管理する日英の文書と `docs/verification/` 配下の記録。
//! 相対リンクはリポジトリ内のパスとして、
//! GitHub の blob / raw URL は `main` 上のリポジトリ内パスとして確認する。
//! 外部 URL、アンカーのみのリンク、コードブロック内の例は対象外。

use std::fs;
use std::path::{Path, PathBuf};

const DOCS: &[&str] = &[
    "README.md",
    "README.ja.md",
    "USAGE.md",
    "USAGE.ja.md",
    "ACCURACY.md",
    "ACCURACY.ja.md",
    "DEVELOPMENT.md",
    "DEVELOPMENT.ja.md",
    "BENCHMARKS.md",
    "BENCHMARKS.ja.md",
    "docs/recursive-delete.md",
];

const GITHUB_BLOB_PREFIX: &str = "https://github.com/QuunQuickKick/dskr/blob/main/";
const GITHUB_RAW_PREFIX: &str = "https://raw.githubusercontent.com/QuunQuickKick/dskr/main/";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `docs/verification/` 配下の Markdown を列挙する。
///
/// 環境ごとの記録は後から追加されるため、固定リストではなく都度探索する。
fn verification_docs(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root.join("docs/verification")) else {
        return Vec::new();
    };
    let mut docs: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .filter_map(|path| {
            path.strip_prefix(root)
                .ok()
                .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        })
        .collect();
    docs.sort();
    docs
}

/// コードブロック外のインラインコードを取り除く。
///
/// `[text](path)` の例をコードで示している箇所をリンクとして扱わないため。
fn without_inline_code(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut in_code = false;
    for c in line.chars() {
        if c == '`' {
            in_code = !in_code;
            result.push(' ');
        } else if !in_code {
            result.push(c);
        }
    }
    result
}

fn normalize_target(target: &str) -> &str {
    let target = target.trim();
    let target = target
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .unwrap_or(target);
    target.split_whitespace().next().unwrap_or("")
}

fn check_target(root: &Path, doc_dir: &Path, target: &str) -> Option<String> {
    let target = normalize_target(target);
    if target.is_empty()
        || target.starts_with('#')
        || target.starts_with("mailto:")
        || target.starts_with("tel:")
    {
        return None;
    }

    // GitHub の絶対 URL はリポジトリ直下、相対リンクは文書のディレクトリを
    // 基準に解決する。`docs/` 配下の文書から `../README.md` を参照できる。
    let (base, relative) = if let Some(rest) = target.strip_prefix(GITHUB_BLOB_PREFIX) {
        (root, rest)
    } else if let Some(rest) = target.strip_prefix(GITHUB_RAW_PREFIX) {
        (root, rest)
    } else if target.starts_with("http://") || target.starts_with("https://") {
        return None;
    } else {
        (doc_dir, target)
    };

    let path = relative.split(['#', '?']).next().unwrap_or(relative).trim();
    if path.is_empty() {
        return None;
    }
    if base.join(path).exists() {
        None
    } else {
        Some(target.to_owned())
    }
}

/// Markdown のインラインリンク `[text](target)` を列挙する。
fn link_targets(line: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut search_from = 0;
    while let Some(offset) = line[search_from..].find("](") {
        let marker = search_from + offset;
        let after = &line[marker + 2..];
        let Some(end) = after.find(')') else {
            break;
        };
        targets.push(after[..end].to_owned());
        search_from = marker + 2 + end + 1;
    }
    targets
}

#[test]
fn document_links_exist() {
    let root = repo_root();
    let mut problems = Vec::new();

    let docs: Vec<String> = DOCS
        .iter()
        .map(|doc| (*doc).to_owned())
        .chain(verification_docs(&root))
        .collect();

    for doc in docs {
        let path = root.join(&doc);
        let doc_dir = path.parent().unwrap_or(&root);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{doc} を読み込めません: {error}"));

        let mut in_fence = false;
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let line = without_inline_code(line);
            for target in link_targets(&line) {
                if let Some(missing) = check_target(&root, doc_dir, &target) {
                    problems.push(format!("{doc}:{}: {missing}", index + 1));
                }
            }
        }
    }

    assert!(
        problems.is_empty(),
        "存在しないリンク先があります:\n{}",
        problems.join("\n")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_inline_links_and_images_but_skips_code() {
        assert_eq!(
            link_targets("[docs](USAGE.md) and [more](ACCURACY.md)"),
            vec!["USAGE.md".to_owned(), "ACCURACY.md".to_owned()]
        );
        assert_eq!(
            link_targets("![image](image.png) [docs](README.md)"),
            vec!["image.png".to_owned(), "README.md".to_owned()]
        );
        assert_eq!(
            without_inline_code("`[x](missing.md)` [y](README.md)"),
            "   [y](README.md)"
        );
    }

    #[test]
    fn discovers_verification_docs() {
        let docs = verification_docs(&repo_root());
        assert!(!docs.is_empty());
        assert!(docs
            .iter()
            .all(|doc| doc.starts_with("docs/verification/") && doc.ends_with(".md")));
    }

    #[test]
    fn detects_missing_targets_and_allows_external_urls() {
        let root = repo_root();
        assert!(check_target(&root, &root, "README.md").is_none());
        assert!(check_target(&root, &root, "missing-document.md").is_some());
        assert!(check_target(&root, &root, "https://example.com/path").is_none());
        assert!(check_target(
            &root,
            &root,
            "https://github.com/QuunQuickKick/dskr/blob/main/DEVELOPMENT.md"
        )
        .is_none());
        assert!(check_target(
            &root,
            &root,
            "https://github.com/QuunQuickKick/dskr/blob/main/missing.md"
        )
        .is_some());
        assert!(check_target(
            &root,
            &root,
            "https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/tui.png"
        )
        .is_none());
        assert!(check_target(
            &root,
            &root,
            "https://raw.githubusercontent.com/QuunQuickKick/dskr/main/docs/missing.png"
        )
        .is_some());
        assert!(check_target(&root, &root, "#section").is_none());
        assert!(check_target(&root, &root, "USAGE.md#section").is_none());
        assert!(check_target(&root, &root.join("docs"), "../README.md").is_none());
        assert!(check_target(&root, &root.join("docs"), "../missing.md").is_some());
    }
}
