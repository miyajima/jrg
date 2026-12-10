//! The protocol fixture verifies integration and boundaries, not embedding quality.
#[cfg(unix)]
mod unix {
    use std::{
        fs,
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixListener,
        process::Command,
        thread,
    };
    use tempfile::TempDir;
    #[test]
    fn semantic_candidate_can_recover_a_lexical_miss_and_cannot_escape_requested_paths() {
        let d = TempDir::new().unwrap();
        fs::write(
            d.path().join("vehicle.rs"),
            "fn car() {\n    verify_engine();\n}\nfn verify_engine() {\n    println!(\"AUXILIARY_BODY\");\n}\n",
        )
        .unwrap();
        fs::write(
            d.path().join("guide.md"),
            "# Maintenance policy\n\n## Inspection\nInspect the motor before departure.\n\n### Exceptions\nA locked motor must remain stopped.\n",
        )
        .unwrap();
        fs::write(
            d.path().join("nested.md"),
            "# Handbook\n\n## Inspection\nInspect the brake.\n### Exceptions\nKeep the brake locked during service.\n## Telemetry\nUNRELATED_SECTION\n",
        )
        .unwrap();
        fs::write(
            d.path().join("guide.astro"),
            "<article>別の売掛債権なら並行利用を検討できます。</article>\n",
        )
        .unwrap();
        let sock = d.path().join("s");
        let listener = UnixListener::bind(&sock).unwrap();
        listener.set_nonblocking(true).unwrap();
        let root = fs::canonicalize(d.path()).unwrap();
        let server = thread::spawn(move || {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
            let (mut s, _) = loop {
                if let Ok(pair) = listener.accept() {
                    break pair;
                }
                assert!(
                    std::time::Instant::now() < until,
                    "embedding client did not connect"
                );
                thread::sleep(std::time::Duration::from_millis(10));
            };
            let mut req = String::new();
            BufReader::new(s.try_clone().unwrap())
                .read_line(&mut req)
                .unwrap();
            let req: serde_json::Value = serde_json::from_str(&req).unwrap();
            assert_eq!(req["query"], "vehicle safety before departure");
            assert!(
                req["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v.as_str().unwrap().ends_with("vehicle.rs"))
            );
            assert!(
                req["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v.as_str().unwrap().ends_with("guide.astro"))
            );
            let answer = serde_json::json!({"version":1,"model":"google/embeddinggemma-2","revision":"914f7f89142e33e77833254d9c9b90c3cef7303b","hits":[{"path":root.join("vehicle.rs"),"line":1,"text":"fn car() {","score":0.8},{"path":root.join("guide.md"),"line":1,"text":"# Maintenance policy","score":0.9},{"path":root.join("nested.md"),"line":3,"text":"## Inspection","score":0.8},{"path":root.join("guide.astro"),"line":1,"text":"<article>別の売掛債権なら並行利用を検討できます。</article>","score":0.95},{"path":"/private/tmp/outside.rs","line":1,"text":"fn stolen() {}","score":0.99}]});
            writeln!(s, "{answer}").unwrap();
        });
        let out = Command::new(env!("CARGO_BIN_EXE_jrg"))
            .current_dir(d.path())
            .env("JRG_EMBEDDING_SOCKET", sock)
            .args([
                "--smart",
                "--intent",
                "review",
                "--rank-query",
                "vehicle engine",
                "--semantic-query",
                "vehicle safety before departure",
                "vehicle",
                ".",
            ])
            .output()
            .unwrap();
        server.join().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("fn car()"), "{text}");
        assert!(text.contains("verify_engine()"), "{text}");
        assert!(
            text.contains("Inspect the motor before departure."),
            "{text}"
        );
        assert!(
            text.contains("A locked motor must remain stopped."),
            "{text}"
        );
        assert!(!text.contains("AUXILIARY_BODY"), "{text}");
        assert!(
            text.contains("Keep the brake locked during service."),
            "{text}"
        );
        assert!(!text.contains("UNRELATED_SECTION"), "{text}");
        assert!(
            text.contains("別の売掛債権なら並行利用を検討できます"),
            "{text}"
        );
        assert!(!text.contains("stolen"));
        assert!(out.status.success(), "{text}");
    }
    #[test]
    fn exact_definitions_only_skip_embedding_when_every_symbol_is_resolved() {
        let d = TempDir::new().unwrap();
        fs::write(
            d.path().join("a.rs"),
            "fn exact() { nearby(); }\nfn nearby() {}\n",
        )
        .unwrap();
        let run = |patterns: &[&str]| {
            let out = Command::new(env!("CARGO_BIN_EXE_jrg"))
                .current_dir(d.path())
                .env("JRG_EMBEDDING_SOCKET", d.path().join("not-started"))
                .args([
                    "--smart",
                    "--intent",
                    "review",
                    "--semantic-query",
                    "resolve nearby behavior",
                ])
                .args(patterns)
                .arg("a.rs")
                .output()
                .unwrap();
            assert!(out.status.success(), "{:?}", out.status);
            String::from_utf8(out.stdout).unwrap()
        };
        let exact = run(&["-e", "exact", "-e", "nearby"]);
        assert!(
            exact.contains("embedding skipped") && !exact.contains("embedding fallback"),
            "{exact}"
        );
        assert!(
            exact.contains("fn exact()") && exact.contains("fn nearby()"),
            "{exact}"
        );
        let missing = run(&["-e", "exact", "-e", "unresolved"]);
        assert!(
            missing.contains("embedding fallback") && !missing.contains("embedding skipped"),
            "{missing}"
        );
        assert!(missing.contains("fn exact()"), "{missing}");
    }
    #[test]
    fn review_only_contacts_embedding_for_an_explicit_semantic_query() {
        let d = TempDir::new().unwrap();
        fs::write(d.path().join("a.rs"), "fn car() { target(); }\n").unwrap();
        let run = |args: &[&str]| {
            let out = Command::new(env!("CARGO_BIN_EXE_jrg"))
                .current_dir(d.path())
                .env("JRG_EMBEDDING_SOCKET", d.path().join("missing"))
                .args([
                    "--smart",
                    "--intent",
                    "review",
                    "--rank-query",
                    "target behavior",
                ])
                .args(args)
                .args(["target", "a.rs"])
                .output()
                .unwrap();
            let text = String::from_utf8(out.stdout).unwrap();
            assert!(out.status.success() && text.contains("target()"), "{text}");
            text
        };
        assert!(!run(&[]).contains("embedding"));
        let explicit = run(&["--semantic-query", "describe the chosen target"]);
        assert!(explicit.contains("embedding fallback"), "{explicit}");
    }
}
#[test]
fn unsupported_explain_parser_reports_fallback_and_preserves_evidence() {
    let d = tempfile::TempDir::new().unwrap();
    std::fs::write(d.path().join("x.go"), "func f() {\n target();\n}\n").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_jrg"))
        .current_dir(d.path())
        .args(["--smart", "--intent", "explain", "target", "x.go"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success());
    assert!(text.contains("target();"));
    assert!(text.contains("scope_parser=lexical fallback"), "{text}");
}
