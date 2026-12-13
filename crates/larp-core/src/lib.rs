//! Shared plumbing for every larp crate and tool.
//!
//! * [`config`]: where the user's files live (never inside the repository).
//! * [`policy`]: the runtime half of rule #1, refusing to write
//!   game-derived data into the source tree.
//! * [`logging`]: one tracing setup for all binaries.

pub mod config;
pub mod logging;
pub mod policy;

pub use config::Config;
pub use policy::{PolicyError, ensure_outside_repo};

/// Reads an environment variable, falling back from `LARP_<SUFFIX>` to `KAIXABANK_<SUFFIX>`
/// so standard benchmark harnesses (`LARP_*`) and branded configs (`KAIXABANK_*`) both work.
pub fn env_os(var: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(var).or_else(|| {
        var.strip_prefix("LARP_")
            .and_then(|suffix| std::env::var_os(format!("KAIXABANK_{suffix}")))
    })
}

/// UTF-8 variant of [`env_os`].
pub fn env(var: &str) -> Option<String> {
    std::env::var(var).ok().or_else(|| {
        var.strip_prefix("LARP_")
            .and_then(|suffix| std::env::var(format!("KAIXABANK_{suffix}")).ok())
    })
}
