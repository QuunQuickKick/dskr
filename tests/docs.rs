use clap::CommandFactory;

fn assert_usage_documents_all_options(path: &str, doc: &str) {
    let cmd = dskr::cli::Cli::command();

    for arg in cmd.get_arguments() {
        if let Some(long) = arg.get_long() {
            let needle = format!("--{long}");
            assert!(
                doc.contains(&needle),
                "{path} に {needle} の記載がありません"
            );
        }
    }
    assert!(doc.contains("PATH"), "{path} に PATH の記載がありません");
}

#[test]
fn usage_documents_all_options() {
    assert_usage_documents_all_options("USAGE.md", include_str!("../USAGE.md"));
    assert_usage_documents_all_options("USAGE.en.md", include_str!("../USAGE.en.md"));
}
