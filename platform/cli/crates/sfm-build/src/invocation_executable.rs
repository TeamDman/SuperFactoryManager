use eyre::Result;
#[cfg(test)]
use sha2::Digest;
#[cfg(test)]
use sha2::Sha256;
use std::fmt;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::fs::File;
#[cfg(test)]
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(test)]
use std::sync::OnceLock;

/// The CLI image selected at startup for receipts and Linux support-image keys.
#[derive(Clone, Default)]
pub struct InvocationExecutable(Option<Arc<ExecutableImage>>);

impl fmt::Debug for InvocationExecutable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("InvocationExecutable")
            .field(&self.0.as_ref().map(|image| &image.path))
            .finish()
    }
}

struct ExecutableImage {
    #[cfg(test)]
    retain_bytes: bool,
    #[cfg(test)]
    bytes: OnceLock<Result<Vec<u8>, String>>,
    path: PathBuf,
    #[cfg(test)]
    sha256: OnceLock<Result<String, String>>,
}

impl InvocationExecutable {
    #[must_use]
    pub fn at(path: PathBuf) -> Self {
        Self(Some(Arc::new(ExecutableImage {
            path,
            #[cfg(test)]
            retain_bytes: false,
            #[cfg(test)]
            bytes: OnceLock::new(),
            #[cfg(test)]
            sha256: OnceLock::new(),
        })))
    }

    /// # Errors
    /// Returns an error if startup did not select a CLI executable.
    pub fn path(&self) -> Result<&Path> {
        self.0
            .as_ref()
            .map(|image| image.path.as_path())
            .ok_or_else(|| eyre::eyre!("Invocation executable was not supplied"))
    }

    #[cfg(test)]
    fn support_image_bytes(&self) -> Result<&[u8]> {
        let image = self.0.as_ref().ok_or_else(|| {
            eyre::eyre!("support-image key requires the invocation's executable path")
        })?;
        image
            .bytes
            .get_or_init(|| {
                fs::read(&image.path).map_err(|error| format!("{}: {error}", image.path.display()))
            })
            .as_ref()
            .map(Vec::as_slice)
            .map_err(|error| eyre::eyre!("{error}"))
    }

    #[cfg(test)]
    fn receipt_sha256(&self) -> Result<&str> {
        let image = self.0.as_ref().ok_or_else(|| {
            eyre::eyre!("JUnit receipts require the invocation's executable path")
        })?;
        image.sha256.get_or_init(|| {
            let span = tracing::info_span!("junit_receipt_executable_digest", path = %image.path.display()).entered();
            let result = (|| -> eyre::Result<String> {
                if image.retain_bytes || image.bytes.get().is_some() {
                    return Ok(format!("{:x}", Sha256::digest(self.support_image_bytes()?)));
                }
                let mut file = File::open(&image.path)?;
                let mut sha = Sha256::new();
                io::copy(&mut file, &mut sha)?;
                Ok(format!("{:x}", sha.finalize()))
            })();
            drop(span);
            result.map_err(|error| format!("{}: {error}", image.path.display()))
        }).as_ref().map(String::as_str).map_err(|error| eyre::eyre!("{error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_image_key_and_junit_receipt_share_the_original_image() -> Result<()> {
        for digest_first in [false, true] {
            let temp = tempfile::tempdir()?;
            let path = temp.path().join("fixture");
            std::fs::write(&path, "abc")?;
            let image = InvocationExecutable(Some(Arc::new(ExecutableImage {
                path: path.clone(),
                retain_bytes: true,
                bytes: OnceLock::new(),
                sha256: OnceLock::new(),
            })));
            if digest_first {
                image.receipt_sha256()?;
            } else {
                image.support_image_bytes()?;
            }
            std::fs::remove_file(path)?;
            assert_eq!(image.support_image_bytes()?, b"abc");
            assert_eq!(
                image.receipt_sha256()?,
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            );
        }
        Ok(())
    }

    #[test]
    fn digest_is_read_once_and_shared_between_targets() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("fixture");
        std::fs::write(&path, "abc")?;
        let image = InvocationExecutable::at(path.clone());
        let sibling = image.clone();
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(image.receipt_sha256()?, expected);
        std::fs::remove_file(path)?;
        assert_eq!(sibling.receipt_sha256()?, expected);
        Ok(())
    }
}
