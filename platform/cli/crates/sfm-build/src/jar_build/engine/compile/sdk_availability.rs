use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;

#[derive(Clone, Copy)]
pub enum SdkAvailability<'a> {
    InstallIfMissing,
    #[cfg_attr(not(windows), allow(dead_code))]
    ExistingOnly(Option<&'a [JdkPinV4]>),
}
