use super::junit_test_info::JunitTestInfo;

#[derive(Clone, Debug)]
pub(super) struct JunitFinishedTest {
    pub(super) info: JunitTestInfo,
    pub(super) status: String,
    pub(super) throwable_type: String,
    pub(super) throwable_message: String,
    pub(super) stack_trace: String,
}
