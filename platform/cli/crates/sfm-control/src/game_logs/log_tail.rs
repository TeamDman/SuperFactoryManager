/// A log record count from 1 through 200.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LogTail(u16);

impl LogTail {
    /// Return the validated record count.
    #[must_use]
    pub const fn count(self) -> u16 {
        self.0
    }
}

impl Default for LogTail {
    fn default() -> Self {
        Self(100)
    }
}

impl TryFrom<u16> for LogTail {
    type Error = eyre::Report;

    fn try_from(count: u16) -> eyre::Result<Self> {
        eyre::ensure!(
            (1..=200).contains(&count),
            "--tail must be between 1 and 200"
        );
        Ok(Self(count))
    }
}
