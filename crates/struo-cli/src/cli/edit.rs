use std::path::PathBuf;

use usage::Subcommands;

#[derive(Subcommands)]
pub enum EditCmd {
    /// Explicitly publish a source transaction, or validate it without writing.
    ///
    /// Reads a JSON object with an `updates` array, bounded to 512 KiB.
    /// Each update declares a workspace-relative `destination`, an `expected`
    /// state (`absent` or `sha256` with a hex `digest`), and a `change`:
    /// `delete`, or `output` with an output-relative `path` and raw-file
    /// BLAKE3 `digest`. All paths must stay inside the workspace.
    /// Apply is recoverable, not an atomic multi-file rename. Stop other writers
    /// during apply and recovery. After an interrupted apply, recover before
    /// retrying; a failed apply does not guarantee unchanged sources.
    Sources {
        /// Proposal JSON inside the workspace. Reads stdin when omitted.
        #[usage(long, value_name = "PATH")]
        file: Option<PathBuf>,
        /// Existing output directory inside the workspace, relative to its root.
        #[usage(long, value_name = "DIR")]
        outputs: PathBuf,
        /// Validate preimages and outputs without journal, lock-file, or source writes.
        #[usage(long)]
        check: bool,
    },

    /// Explicitly recover an interrupted source transaction in the workspace.
    ///
    /// Rolls back uncommitted changes or cleans a committed journal. Conflicts
    /// retain the journal and backups for manual resolution, never force edits.
    RecoverSources,

    /// Atomically edit root trigger declarations without changing activation.
    Triggers {
        /// JSON document containing trigger operations. Reads stdin when omitted.
        #[usage(long, value_name = "PATH")]
        file: Option<PathBuf>,
    },

    /// Activate root trigger declarations from an exact committed revision.
    ActivateTriggers {
        /// Full source revision containing the declarations to activate.
        #[usage(long, value_name = "FULL_SHA")]
        revision: String,
    },

    /// Apply a batch of operations to one `struo.toml` atomically.
    ///
    /// Reads `{ "package": "...", "operations": [...] }` from `--file`
    /// or, if omitted, from stdin. On success, the manifest is
    /// rewritten and the resolved path is printed. On failure,
    /// structured diagnostics are emitted and the manifest is left
    /// untouched.
    Apply {
        /// Path to a JSON file. When omitted, the JSON document is read from stdin.
        #[usage(long, value_name = "PATH")]
        file: Option<PathBuf>,
    },

    /// Materialize a target kind starter inside the workspace.
    ///
    /// Copies the complete example bundle without printing file contents.
    /// Existing files with identical contents are kept. Any conflicting
    /// file rejects the complete operation before Struo writes anything.
    MaterializeExample {
        /// Target kind that owns the example.
        kind: String,
        /// Example slug from `struo query schema`.
        slug: String,
        /// Workspace-relative directory that receives the example.
        #[usage(long, default = "", value_name = "DIR")]
        destination: String,
    },
}

impl EditCmd {
    pub fn surface_path(&self) -> Vec<&'static str> {
        match self {
            Self::Sources { .. } => vec!["sources"],
            Self::RecoverSources => vec!["recover-sources"],
            Self::Triggers { .. } => vec!["triggers"],
            Self::ActivateTriggers { .. } => vec!["activate-triggers"],
            Self::Apply { .. } => vec!["apply"],
            Self::MaterializeExample { .. } => vec!["materialize-example"],
        }
    }
}
