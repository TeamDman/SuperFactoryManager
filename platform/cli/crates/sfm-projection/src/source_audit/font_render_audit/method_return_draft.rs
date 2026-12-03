use super::java_imports::JavaImports;

#[derive(Clone, Debug)]
pub(super) struct MethodReturnDraft {
    pub(super) owner: String,
    pub(super) member: String,
    pub(super) raw_return_type: String,
    pub(super) package_name: String,
    pub(super) imports: JavaImports,
}
