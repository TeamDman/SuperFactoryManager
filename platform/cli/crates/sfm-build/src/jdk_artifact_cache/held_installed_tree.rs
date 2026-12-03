#[cfg(windows)]
use super::held_installed_entry::HeldInstalledEntry;
use super::install_receipt::RECEIPT_NAME;
use std::path::Path;
use std::path::PathBuf;

#[cfg(windows)]
#[derive(Debug)]
pub(super) struct HeldInstalledTree {
    home: PathBuf,
    root: HeldInstalledEntry,
    entries: Vec<HeldInstalledEntry>,
}

#[cfg(windows)]
impl HeldInstalledTree {
    pub(super) fn capture(home: &Path) -> eyre::Result<Self> {
        let root = HeldInstalledEntry::open(home, false)?;
        let mut entries = Vec::with_capacity(6);
        for (relative, is_file) in [
            (RECEIPT_NAME, true),
            ("bin", false),
            ("bin/java.exe", true),
            ("bin/javac.exe", true),
            ("lib", false),
            ("lib/modules", true),
        ] {
            entries.push(HeldInstalledEntry::open(&home.join(relative), is_file)?);
        }
        let tree = Self {
            home: home.to_path_buf(),
            root,
            entries,
        };
        tree.recheck(home)?;
        Ok(tree)
    }

    pub(super) fn recheck(&self, home: &Path) -> eyre::Result<()> {
        eyre::ensure!(home == self.home, "Verified JBRSDK installed home changed");
        self.root.recheck()?;
        for entry in &self.entries {
            entry.recheck()?;
        }
        Ok(())
    }
}
