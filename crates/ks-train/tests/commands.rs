//! The tools as a person runs them, over the files of this repository: what they check, and how they stop.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn tree() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("the repository")
}

fn train(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ks-train"))
        .args(arguments)
        .env("KEYSWITCH_HUNSPELL_PATH", tree().join("model/intent_v1/sources/hunspell"))
        .output()
        .expect("it runs")
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn on_tree(command: &[&str], rest: &[&str]) -> Output {
    let root = tree();
    let mut arguments: Vec<&str> = command.to_vec();
    arguments.extend(["--tree", root.to_str().expect("a path")]);
    arguments.extend(rest);
    train(&arguments)
}

/// The installed pair held to every file its receipt pins, byte for byte as the tree has it (`gates`). This alone of the
/// trainer's tests `promote` leaves out (`promote::INSTALLED_SOURCES_TEST`), since a cycle changes the pinned sources
/// for the pair it installs: nothing else is checked here.
#[test]
fn the_installed_pair_is_made_of_the_sources_of_the_tree() {
    let output = on_tree(&["gates"], &[]);
    assert!(output.status.success(), "{}", said(&output));
}

/// What `promote` holds the installed pair to before it replaces it: every gate, its evidence without the bytes of the
/// sources.
#[test]
fn the_installed_pair_holds_its_evidence_before_it_is_replaced() {
    if let Err(error) = ks_train::gates::run(&tree(), ks_train::gates::Sources::Replaced) {
        panic!("{error}");
    }
}

/// The test of the trainer `promote` leaves out is the one above, and those of the replay (`promote::RECORDED_TESTS`) are the
/// two that hold every word to the recorded ones; no other test of the program or the trainer has their names: a name is
/// matched whole (`--exact`), and a name of a test it does not find leaves out nothing.
#[test]
fn the_tests_promote_leaves_out_are_the_byte_check_and_the_recorded_words_alone() {
    fn sources(folder: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension() == Some(std::ffi::OsStr::new("rs")) {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    sources(&tree().join("crates"), &mut files);
    let mut left_out = vec![(ks_train::promote::INSTALLED_SOURCES_TEST, "crates/ks-train/tests/commands.rs")];
    left_out.extend(ks_train::promote::RECORDED_TESTS.map(|name| (name, "crates/ks-replay/tests/battery.rs")));
    for (name, place) in left_out {
        let defined = format!("fn {name}(");
        let holding: Vec<&PathBuf> = files.iter().filter(|file| std::fs::read_to_string(file).is_ok_and(|text| text.contains(&defined))).collect();
        assert_eq!(holding, [&tree().join(place)], "{name}");
    }
}

#[test]
fn what_is_kept_in_the_repository_checks_out() {
    for command in [
        &["licenses"][..],
        &["archive"],
        &["doctor"],
        &["retired", "boundary-v1"],
        &["retired", "prefix-v1"],
        &["retired", "ortho-v2"],
        &["retired", "context-v2"],
        &["retired", "context-corpus"],
        &["supplement"],
    ] {
        let rest: &[&str] = if command == ["licenses"] || command == ["supplement"] { &["--verify"] } else { &[] };
        let output = on_tree(command, rest);
        assert!(output.status.success(), "{command:?}: {}", said(&output));
    }
}

#[test]
fn the_models_kept_reproduce() {
    for command in [&["boundary"][..], &["ortho"]] {
        let output = on_tree(command, &["--verify"]);
        assert!(output.status.success(), "{command:?}: {}", said(&output));
    }
}

#[test]
fn a_detector_is_measured_on_a_sample() {
    let output = on_tree(&["detector"], &["--sample", "20", "--dictionary-sample", "20"]);
    assert!(output.status.success(), "{}", said(&output));
}
