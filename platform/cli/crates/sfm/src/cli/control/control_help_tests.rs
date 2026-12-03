use crate::cli::Cli;

fn help(arguments: &[&str]) -> String {
    let error = figue::from_slice::<Cli>(arguments).unwrap_err();
    assert!(
        error.is_help(),
        "expected help for {arguments:?}: {error:?}"
    );
    error.help_text().expect("help text").to_owned()
}

#[test]
fn terminal_worker_has_a_bounded_json_lines_help_contract() {
    let text = help(&["terminal", "worker", "--help"]);
    for witness in [
        "JSON Lines",
        "1024",
        "4096",
        "finite",
        "No prompts",
        "--output-format",
    ] {
        assert!(text.contains(witness), "missing help contract: {witness}");
    }
}

#[test]
fn explorer_projection_help_names_the_exact_frozen_registry_ids() {
    let view = help(&["explorer", "view", "set", "--help"]);
    assert!(view.contains("`sfm:list` or `sfm:small_icons`"));

    let sort = help(&["explorer", "sort", "set", "--help"]);
    assert!(sort.contains("`sfm:name`"));
    assert!(sort.contains("`sfm:extension`"));
    assert!(sort.contains("`sfm:icon`"));

    let group = help(&["explorer", "group", "set", "--help"]);
    assert!(group.contains("`sfm:hierarchy` or `sfm:none`"));
}
