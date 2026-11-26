use super::StatusAllArgs;
use super::StatusDirtyArgs;
use super::StatusSummaryArgs;
use crate::paths::AppHome;
use crate::terminal_output::stdout_blank_line;
use crate::terminal_output::stdout_line;
use crate::worktree::Worktree;
use crate::worktree::get_sorted_worktrees;
use color_eyre::owo_colors::OwoColorize;
use eyre::Context;
use eyre::bail;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

/// Get the git status for a worktree
fn get_worktree_status(worktree: &Worktree, short: bool) -> eyre::Result<WorktreeStatus> {
    let repo = gix::discover(&worktree.path)
        .wrap_err_with(|| format!("reading repository at {}", worktree.path.display()))?;
    let is_merging = crate::git_read::is_merging(&repo)?;
    let changes =
        crate::git_read::working_tree_status(&repo, gix::status::UntrackedFiles::Collapsed, &[])?;
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();
    let mut conflicts = Vec::new();

    for change in changes {
        let index_status = change.index_status;
        let worktree_status = change.worktree_status;
        let file = match change.previous_path {
            Some(previous) => format!("{} -> {}", previous.display, change.path.display),
            None => change.path.display,
        };
        // Check for conflicts (both modified, or various unmerged states)
        if matches!(
            (index_status, worktree_status),
            ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D')
        ) {
            conflicts.push(file.to_string());
        } else if index_status == '?' {
            untracked.push(file.to_string());
        } else {
            // Check index (staged) changes
            if index_status != ' ' && index_status != '?' {
                staged.push(format!("{index_status} {file}"));
            }
            // Check worktree (unstaged) changes
            if worktree_status != ' ' && worktree_status != '?' {
                unstaged.push(format!("{worktree_status} {file}"));
            }
        }
    }

    let (ahead, behind) = branch_divergence(&repo)?;

    Ok(WorktreeStatus {
        branch: worktree.branch.clone(),
        path: worktree.path.clone(),
        is_merging,
        staged,
        unstaged,
        untracked,
        conflicts,
        ahead,
        behind,
        short,
    })
}

fn branch_divergence(repo: &gix::Repository) -> eyre::Result<(usize, usize)> {
    let head = repo.head()?;
    let Some(branch) = head.referent_name() else {
        return Ok((0, 0));
    };
    let Some(upstream) = repo
        .branch_remote_tracking_ref_name(branch, gix::remote::Direction::Fetch)
        .transpose()?
    else {
        return Ok((0, 0));
    };
    let Some(mut upstream) = repo.try_find_reference(upstream.as_ref())? else {
        return Ok((0, 0));
    };
    let Some(head) = head.id() else {
        return Ok((0, 0));
    };
    let head = head.detach();
    let upstream = upstream.peel_to_id()?.detach();
    if head == upstream {
        return Ok((0, 0));
    }
    let count = |start, excluded| -> eyre::Result<usize> {
        Ok(repo
            .rev_walk([start])
            .with_hidden([excluded])
            .all()?
            .try_fold(0, |n, item| item.map(|_| n + 1))?)
    };
    Ok((count(head, upstream)?, count(upstream, head)?))
}

pub(crate) fn assert_worktrees_clean(worktrees: &[Worktree]) -> eyre::Result<()> {
    for worktree in worktrees {
        let status = get_worktree_status(worktree, false)?;
        if !status.is_clean() {
            status.display()?;
            bail!(
                "worktree has uncommitted changes or an ongoing merge: {}",
                worktree.path.display()
            );
        }
    }
    Ok(())
}

/// Status information for a single worktree
struct WorktreeStatus {
    branch: String,
    path: PathBuf,
    is_merging: bool,
    staged: Vec<String>,
    unstaged: Vec<String>,
    untracked: Vec<String>,
    conflicts: Vec<String>,
    ahead: usize,
    behind: usize,
    short: bool,
}

impl WorktreeStatus {
    fn is_clean(&self) -> bool {
        !self.is_merging
            && self.staged.is_empty()
            && self.unstaged.is_empty()
            && self.untracked.is_empty()
            && self.conflicts.is_empty()
    }

    fn display(&self) -> eyre::Result<()> {
        // Header with branch name
        let sync_info = match (self.ahead, self.behind) {
            (0, 0) => String::new(),
            (a, 0) => format!(" {}", format!("↑{a}").green()),
            (0, b) => format!(" {}", format!("↓{b}").red()),
            (a, b) => format!(" {}{}", format!("↑{a}").green(), format!("↓{b}").red()),
        };

        let status_indicator = if self.is_merging {
            format!(" {}", "[MERGING]".yellow().bold())
        } else if !self.conflicts.is_empty() {
            format!(" {}", "[CONFLICTS]".red().bold())
        } else if self.is_clean() {
            format!(" {}", "✓".green().bold())
        } else {
            String::new()
        };

        stdout_blank_line()?;
        stdout_line(format!(
            "{} {} {}{}{}",
            "━━━".dimmed(),
            self.branch.cyan().bold(),
            self.path.display().to_string().dimmed(),
            sync_info,
            status_indicator
        ))?;

        if self.is_clean() && !self.is_merging {
            if !self.short {
                stdout_line(format!(
                    "  {}",
                    "Nothing to commit, working tree clean".dimmed()
                ))?;
            }
            return Ok(());
        }

        if self.is_merging {
            stdout_line(format!(
                "  {} {}",
                "⚠".yellow(),
                "Merge in progress".yellow()
            ))?;
        }

        if !self.conflicts.is_empty() {
            stdout_line(format!(
                "  {} ({}):",
                "Unmerged paths".red().bold(),
                self.conflicts.len()
            ))?;
            for file in &self.conflicts {
                stdout_line(format!("    {} {}", "!!".red().bold(), file.red()))?;
            }
        }

        if !self.staged.is_empty() {
            stdout_line(format!(
                "  {} ({}):",
                "Staged".green().bold(),
                self.staged.len()
            ))?;
            for change in &self.staged {
                stdout_line(format!("    {} {}", "+".green(), change.green()))?;
            }
        }

        if !self.unstaged.is_empty() {
            stdout_line(format!(
                "  {} ({}):",
                "Unstaged".yellow().bold(),
                self.unstaged.len()
            ))?;
            for change in &self.unstaged {
                stdout_line(format!("    {} {}", "~".yellow(), change.yellow()))?;
            }
        }

        if !self.untracked.is_empty() {
            if self.short {
                stdout_line(format!(
                    "  {}: {} file(s)",
                    "Untracked".dimmed(),
                    self.untracked.len()
                ))?;
            } else {
                stdout_line(format!(
                    "  {} ({}):",
                    "Untracked".dimmed(),
                    self.untracked.len()
                ))?;
                for file in &self.untracked {
                    stdout_line(format!("    {} {}", "?".dimmed(), file.dimmed()))?;
                }
            }
        }

        Ok(())
    }
}

/// Status command - show git status for all worktrees
#[derive(Facet, Debug)]
pub struct GitStatusArgs {
    /// Status subcommand.
    #[facet(default, args::subcommand)]
    pub command: Option<StatusCommand>,
}

impl GitStatusArgs {
    /// # Errors
    ///
    /// Returns an error if getting worktree status fails.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        self.command.unwrap_or_default().invoke(app_home)
    }
}

/// Status command - show git status for all worktrees
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum StatusCommand {
    /// Show status for all worktrees (default)
    All(StatusAllArgs),
    /// Show only dirty (uncommitted changes) worktrees
    Dirty(StatusDirtyArgs),
    /// Show summary counts only
    Summary(StatusSummaryArgs),
}

impl Default for StatusCommand {
    fn default() -> Self {
        StatusCommand::All(StatusAllArgs::default())
    }
}

impl StatusCommand {
    /// # Errors
    ///
    /// Returns an error if getting worktree status fails.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        match self {
            StatusCommand::All(args) => args.invoke(app_home),
            StatusCommand::Dirty(args) => args.invoke(app_home),
            StatusCommand::Summary(args) => args.invoke(app_home),
        }
    }
}

pub(super) fn run_all(short: bool, app_home: &AppHome) -> eyre::Result<()> {
    let Some(worktrees) = nonempty_worktrees(app_home)? else {
        return Ok(());
    };

    stdout_line(format!(
        "Status for {} worktree(s):",
        worktrees.len().to_string().cyan().bold()
    ))?;
    for wt in &worktrees {
        let status = get_worktree_status(wt, short)?;
        status.display()?;
    }
    Ok(())
}

pub(super) fn run_dirty(short: bool, app_home: &AppHome) -> eyre::Result<()> {
    let Some(worktrees) = nonempty_worktrees(app_home)? else {
        return Ok(());
    };

    let mut dirty_count = 0;
    let mut statuses = Vec::new();

    for wt in &worktrees {
        let status = get_worktree_status(wt, short)?;
        if !status.is_clean() || status.is_merging {
            dirty_count += 1;
            statuses.push(status);
        }
    }

    if statuses.is_empty() {
        stdout_line(format!(
            "All {} worktree(s) are clean! {}",
            worktrees.len().to_string().cyan().bold(),
            "✓".green().bold()
        ))?;
    } else {
        stdout_line(format!(
            "{} of {} worktree(s) have uncommitted changes:",
            dirty_count.to_string().yellow().bold(),
            worktrees.len().to_string().cyan().bold()
        ))?;
        for status in statuses {
            status.display()?;
        }
    }

    Ok(())
}

pub(super) fn run_summary(app_home: &AppHome) -> eyre::Result<()> {
    let Some(worktrees) = nonempty_worktrees(app_home)? else {
        return Ok(());
    };

    let mut clean = 0;
    let mut dirty = 0;
    let mut merging = 0;
    let mut conflicts = 0;

    // Print one-line status for each worktree
    for wt in &worktrees {
        let status = get_worktree_status(wt, true)?;

        // Determine the status icon
        let icon = if status.is_merging {
            "⚠".yellow().to_string()
        } else if !status.conflicts.is_empty() {
            "!!".red().bold().to_string()
        } else if status.is_clean() {
            "✓".green().to_string()
        } else {
            "~".yellow().to_string()
        };

        // Build compact info
        let mut info_parts = Vec::new();
        if status.is_merging {
            info_parts.push("merging".yellow().to_string());
        }
        if !status.conflicts.is_empty() {
            let n = status.conflicts.len();
            let word = if n == 1 { "conflict" } else { "conflicts" };
            info_parts.push(format!("{n} {word}").red().to_string());
        }
        if !status.staged.is_empty() {
            let n = status.staged.len();
            info_parts.push(format!("{n} staged").green().to_string());
        }
        if !status.unstaged.is_empty() {
            let n = status.unstaged.len();
            info_parts.push(format!("{n} unstaged").yellow().to_string());
        }
        if !status.untracked.is_empty() {
            let n = status.untracked.len();
            info_parts.push(format!("{n} untracked").dimmed().to_string());
        }

        let info = if info_parts.is_empty() {
            "clean".dimmed().to_string()
        } else {
            info_parts.join(" ")
        };

        stdout_line(format!(
            "  {} {} {}",
            icon,
            status.branch.cyan().bold(),
            info
        ))?;

        // Count for totals
        if status.is_merging {
            merging += 1;
        }
        if !status.conflicts.is_empty() {
            conflicts += 1;
        }
        if status.is_clean() && !status.is_merging {
            clean += 1;
        } else {
            dirty += 1;
        }
    }

    // Print totals
    stdout_blank_line()?;
    stdout_line(format!(
        "Totals ({} worktrees):",
        worktrees.len().to_string().cyan().bold()
    ))?;
    stdout_line(format!(
        "  {} Clean:      {}",
        "✓".green(),
        clean.to_string().green()
    ))?;
    stdout_line(format!(
        "  {} Dirty:      {}",
        "~".yellow(),
        dirty.to_string().yellow()
    ))?;
    if merging > 0 {
        stdout_line(format!(
            "  {} Merging:    {}",
            "⚠".yellow(),
            merging.to_string().yellow().bold()
        ))?;
    }
    if conflicts > 0 {
        stdout_line(format!(
            "  {} Conflicts:  {}",
            "!!".red(),
            conflicts.to_string().red().bold()
        ))?;
    }

    Ok(())
}

fn nonempty_worktrees(app_home: &AppHome) -> eyre::Result<Option<Vec<Worktree>>> {
    let worktrees = get_sorted_worktrees(app_home)?;

    if worktrees.is_empty() {
        stdout_line("No worktrees found.")?;
        return Ok(None);
    }

    Ok(Some(worktrees))
}

/// Run status with default options (show all)
///
/// # Errors
///
/// Returns an error if getting worktree status fails.
pub fn run(app_home: &AppHome) -> eyre::Result<()> {
    StatusCommand::default().invoke(app_home)
}
