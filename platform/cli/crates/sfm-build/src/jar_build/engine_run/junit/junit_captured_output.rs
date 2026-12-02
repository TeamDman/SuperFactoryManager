#[derive(Clone, Debug)]
pub(super) struct JunitCapturedOutput {
    pub(super) stream: String,
    pub(super) line: String,
}
