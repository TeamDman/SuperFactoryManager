use std::fmt::Display;
use std::io;
use std::io::Write as _;

/// Write one raw command-result line from a legacy CLI adapter to stdout.
///
/// # Errors
///
/// Returns an error when stdout cannot be written.
pub fn stdout_line(value: impl Display) -> eyre::Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{value}")?;
    Ok(())
}

/// Write an interactive prompt to stdout without adding a newline.
///
/// # Errors
///
/// Returns an error when stdout cannot be written or flushed.
pub fn stdout_prompt(value: impl Display) -> eyre::Result<()> {
    let mut stdout = io::stdout().lock();
    write!(stdout, "{value}")?;
    stdout.flush()?;
    Ok(())
}

/// Write raw streaming text to stderr without adding a newline.
///
/// # Errors
///
/// Returns an error when stderr cannot be written or flushed.
pub fn stderr_text(value: impl Display) -> io::Result<()> {
    let mut stderr = io::stderr().lock();
    write!(stderr, "{value}")?;
    stderr.flush()
}

/// Write one raw fallback line to stderr when tracing is unavailable.
///
/// # Errors
///
/// Returns an error when stderr cannot be written.
pub fn stderr_line(value: impl Display) -> eyre::Result<()> {
    let mut stderr = io::stderr().lock();
    writeln!(stderr, "{value}")?;
    Ok(())
}
