/// How an existing runtime derivative establishes freshness.
#[derive(Clone, Copy)]
pub(super) enum RuntimeArtifactFreshness<'a> {
    RecordedInputs(&'a str),
    File,
    DirectoryFiles(&'a [&'a str]),
}
