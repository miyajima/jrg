use std::{fs, path::Path, process::Command};

fn run(root: &Path, options: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_jrg"))
        .current_dir(root)
        .env("JRG_HISTORY", "off")
        .args(["--smart", "--regex", "--intent", "explain"])
        .args(options)
        .args(["deliver_item", "delivery.rs"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn explain_preserves_complete_guards_and_drops_unneeded_caller_context() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("delivery.rs"),
        r#"fn deliver_item() {
    record_delivery();
}

fn open_channel() {
    if account_enabled
        && route_valid
        && !paused
        && !over_limit
    {
        nearby_one();
        nearby_two();
        nearby_three();
        nearby_four();
        deliver_item();
        nearby_five();
        nearby_six();
        nearby_seven();
    }
}
"#,
    )
    .unwrap();
    let concise = run(tmp.path(), &[]);
    let full = run(tmp.path(), &["--explain-scope", "full"]);
    for evidence in [
        "fn deliver_item()",
        "record_delivery();",
        "fn open_channel()",
        "if account_enabled",
        "&& route_valid",
        "&& !paused",
        "&& !over_limit",
        "deliver_item();",
    ] {
        assert!(concise.contains(evidence), "missing {evidence}: {concise}");
    }
    assert!(!concise.contains("nearby_"), "{concise}");
    assert!(full.contains("nearby_two();"), "{full}");
}

#[test]
fn alternate_and_multiline_calls_keep_existing_context() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("delivery.rs"),
        r#"fn deliver_item() {
    record_delivery();
}

fn alternate_channel() {
    if blocked {
        reject();
    } else {
        required_alternate_setup();
        deliver_item();
        required_alternate_cleanup();
    }
}

fn prepared_channel() {
    if prepared {
        let payload = required_payload();
        deliver_item(payload);
    }
}

fn multiline_channel() {
    if requested {
        requested_setup();
        deliver_item(
            payload(),
        );
    }
}
"#,
    )
    .unwrap();
    let text = run(tmp.path(), &[]);
    for evidence in [
        "else {",
        "required_alternate_setup();",
        "required_alternate_cleanup();",
        "required_payload();",
        "requested_setup();",
        "payload(),",
    ] {
        assert!(text.contains(evidence), "missing {evidence}: {text}");
    }
}

#[test]
fn nested_positive_guards_are_kept_together() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("delivery.rs"),
        r#"fn deliver_item() {
    record_delivery();
}

fn nested_channel() {
    if outer_ready
        && !closing
    {
        if inner_ready
            && !paused
        {
            diagnostic_one();
            diagnostic_two();
            diagnostic_three();
            diagnostic_four();
            deliver_item();
        }
    }
}
"#,
    )
    .unwrap();
    let text = run(tmp.path(), &[]);
    for evidence in [
        "if outer_ready",
        "&& !closing",
        "if inner_ready",
        "&& !paused",
        "deliver_item();",
    ] {
        assert!(text.contains(evidence), "missing {evidence}: {text}");
    }
    assert!(!text.contains("diagnostic_"), "{text}");
}
