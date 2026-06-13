//! End-to-end determinism-B test: centaur over the echo-llm bundle.
//!
//! With echo-llm, every row gets the same canned label (the leaf ignores input
//! and the per-row turn counter resets each subprocess). This proves the
//! subprocess boundary + bit-reproducibility, not content classification —
//! routing correctness is proven in centaur-core's unit tests.

use std::path::{Path, PathBuf};
use std::process::Command;

fn tau_bin() -> Option<PathBuf> {
    let p = std::env::var("TAU_BIN").unwrap_or_else(|_| {
        "/Users/titouanlebocq/code/tau-worktrees/centaur-build/target/release/tau".into()
    });
    let p = PathBuf::from(p);
    p.exists().then_some(p)
}

fn workspace_root() -> PathBuf {
    // crates/centaur/ -> repo root
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn run_centaur(out_dir: &Path, tau: &Path, root: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_centaur"))
        .current_dir(root)
        .arg("--input")
        .arg("testdata/tickets.csv")
        .arg("--bundle")
        .arg("tau-agent/classifier.tau")
        .arg("--project-dir")
        .arg("tau-agent")
        .arg("--out-dir")
        .arg(out_dir)
        .arg("--tau-bin")
        .arg(tau)
        .output()
        .expect("spawn centaur")
}

#[test]
fn end_to_end_is_deterministic() {
    let Some(tau) = tau_bin() else {
        eprintln!("SKIP: tau binary not found (set TAU_BIN); see Task 0 findings");
        return;
    };
    let root = workspace_root();
    if !root.join("tau-agent/classifier.tau").exists() {
        eprintln!("SKIP: classifier.tau not built; run `just build-bundle` first");
        return;
    }

    let out_a = root.join("target/it-out-a");
    let out_b = root.join("target/it-out-b");
    let _ = std::fs::remove_dir_all(&out_a);
    let _ = std::fs::remove_dir_all(&out_b);

    let r1 = run_centaur(&out_a, &tau, &root);
    assert!(
        r1.status.success(),
        "run A failed: {}",
        String::from_utf8_lossy(&r1.stderr)
    );
    let r2 = run_centaur(&out_b, &tau, &root);
    assert!(
        r2.status.success(),
        "run B failed: {}",
        String::from_utf8_lossy(&r2.stderr)
    );

    // Determinism-B: both runs produce byte-identical output files.
    for name in ["urgent.csv", "normal.csv"] {
        let a = std::fs::read(out_a.join(name)).unwrap();
        let b = std::fs::read(out_b.join(name)).unwrap();
        assert_eq!(a, b, "{name} differs between runs — not reproducible");
    }

    // All 5 rows are accounted for across the two files (minus 2 headers).
    let urgent = std::fs::read_to_string(out_a.join("urgent.csv")).unwrap();
    let normal = std::fs::read_to_string(out_a.join("normal.csv")).unwrap();
    let data_lines = urgent.lines().count() + normal.lines().count() - 2;
    assert_eq!(data_lines, 5, "expected 5 classified rows total");
}
