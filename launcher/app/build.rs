use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(PathBuf::from);

    let version = "v0.30";

    let commit = repo_root
        .as_ref()
        .and_then(|root| {
            Command::new("git")
                .args(["rev-parse", "--short", "HEAD"])
                .current_dir(root)
                .output()
                .ok()
        })
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".to_owned());

    let changelog_path = repo_root
        .as_ref()
        .map(|root| root.join("CHANGELOG.md"))
        .filter(|p| p.is_file());

    if let Some(path) = &changelog_path {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    println!("cargo:rerun-if-changed=build.rs");

    let changelog = changelog_path
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|text| {
            // Keep up to the Earlier Optimization Blocks section for a crisp modal view.
            text.split("## Earlier Optimization Blocks")
                .next()
                .unwrap_or(&text)
                .trim()
                .to_owned()
        })
        .unwrap_or_else(|| "# Changelog\n\nSee CHANGELOG.md in the repository.".to_owned());

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let meta = format!(
        "pub const VERSION: &str = {version:?};\n\
         pub const COMMIT: &str = {commit:?};\n\
         pub const CHANGELOG_MD: &str = {changelog:?};\n"
    );
    std::fs::write(out_dir.join("meta.rs"), meta).unwrap();
}
