//! 追跡ファイルにローカルの個人情報が混入していないことを検査する。
//!
//! 対象は `git ls-files` が返すテキストファイル。CI ログに違反内容そのものを
//! 出さないため、ファイル名と行番号だけを報告する。
//!
//! 検出するのは、実際のユーザー名・マシン名が続く絶対パスだけ。
//! `C:\Users\<user>` や `/home/user` のようなプレースホルダは許可する。

use std::process::Command;

const SELF: &str = "tests/privacy.rs";
const MAX_REPORT: usize = 20;

fn tracked_files() -> Option<Vec<String>> {
    let output = Command::new("git").args(["ls-files", "-z"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    Some(
        text.split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// `C:\Users\<実際の名前>` / `C:/Users/<実際の名前>` を検出する。
///
/// 末尾が `<user>`、`%USERNAME%`、`*` などのプレースホルダの場合は許可する。
fn has_windows_user_path(line: &str) -> bool {
    // 通常の引用符付きパスと、Rust / JSON でエスケープされたパスの両方を見る。
    for prefix in [r"C:\Users\", "C:/Users/", r"C:\\Users\\"] {
        let mut rest = line;
        while let Some(pos) = rest.find(prefix) {
            let after = &rest[pos + prefix.len()..];
            if let Some(next) = after.chars().next() {
                if next.is_ascii_alphanumeric() || next == '_' || next == '-' || next == '.' {
                    return true;
                }
            }
            rest = after;
        }
    }
    false
}

/// `/home/<実際の名前>` / `/Users/<実際の名前>` を検出する。
///
/// `/home/user`・`/home/runner`・`/home/build`・`/Users/<user>`・
/// `/Users/Shared` などは許可する。
fn has_unix_home_path(line: &str) -> bool {
    for prefix in ["/home/", "/Users/"] {
        let mut rest = line;
        while let Some(pos) = rest.find(prefix) {
            let after = &rest[pos + prefix.len()..];
            let segment = after
                .split(|c: char| {
                    c == '/'
                        || c == '\\'
                        || c.is_whitespace()
                        || c == '"'
                        || c == '\''
                        || c == '`'
                        || c == '('
                        || c == ')'
                        || c == '['
                        || c == ']'
                        || c == '<'
                        || c == '>'
                })
                .next()
                .unwrap_or("");
            if !segment.is_empty() {
                let placeholder = segment.starts_with('<')
                    || segment.starts_with('$')
                    || segment.starts_with('%')
                    || segment.starts_with('{')
                    || segment.contains('*')
                    || segment.contains('?');
                let allowed = match prefix {
                    "/home/" => matches!(segment, "user" | "runner" | "build"),
                    _ => segment == "Shared",
                };
                if !placeholder && !allowed {
                    return true;
                }
            }
            rest = after;
        }
    }
    false
}

/// `LAPTOP-...` / `DESKTOP-...` のようなマシン名を検出する。
fn has_machine_name(line: &str) -> bool {
    for prefix in ["LAPTOP-", "DESKTOP-"] {
        if let Some(pos) = line.find(prefix) {
            let after = &line[pos + prefix.len()..];
            if after
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
            {
                return true;
            }
        }
    }
    false
}

#[test]
fn tracked_files_have_no_private_paths() {
    let Some(files) = tracked_files() else {
        eprintln!("privacy check skipped: git ls-files is unavailable");
        return;
    };

    let mut violations = Vec::new();
    for file in files {
        if file == SELF {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        for (index, line) in text.lines().enumerate() {
            if has_windows_user_path(line) || has_unix_home_path(line) || has_machine_name(line) {
                violations.push(format!("{file}:{}", index + 1));
                if violations.len() >= MAX_REPORT {
                    break;
                }
            }
        }
        if violations.len() >= MAX_REPORT {
            break;
        }
    }

    assert!(
        violations.is_empty(),
        "追跡ファイルにローカルの絶対パスまたはマシン名の可能性があります (内容は表示しません): {}",
        violations.join(", ")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_actual_user_paths_and_machine_names() {
        assert!(has_windows_user_path(r"C:\Users\alice"));
        assert!(has_windows_user_path("C:/Users/alice"));
        assert!(has_windows_user_path(r"C:\\Users\\alice"));
        assert!(has_unix_home_path("/home/alice"));
        assert!(has_unix_home_path("/Users/alice"));
        assert!(has_machine_name("LAPTOP-TEST"));
    }

    #[test]
    fn allows_placeholders() {
        assert!(!has_windows_user_path(r"C:\Users\<user>"));
        assert!(!has_windows_user_path(r"C:\Users"));
        assert!(!has_unix_home_path("/home/user/project"));
        assert!(!has_unix_home_path("/Users/<user>"));
        assert!(!has_machine_name("LAPTOP-"));
    }
}
