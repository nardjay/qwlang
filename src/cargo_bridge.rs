use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{ErrorCategory, QwError};

/// Checks that `name` is a single, safe folder and package name: letters, digits,
/// `-` and `_`, starting with a letter, at most 64 characters.
pub fn validate_project_name(name: &str) -> Result<(), QwError> {
    let ok_start = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
    let ok_rest = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ok_start || !ok_rest || name.len() > 64 {
        return Err(QwError::new(
            ErrorCategory::Io,
            format!(
                "Invalid project name '{}'. Use one folder name: letters, digits, '-' or '_', starting with a letter.",
                name
            ),
            name,
            0,
            0,
        ));
    }
    Ok(())
}

pub fn create_new_project(name: &str) -> Result<(), QwError> {
    create_project_in(Path::new("."), name)
}

/// Creates `base/name`. Refuses to overwrite an existing project.
pub fn create_project_in(base: &Path, name: &str) -> Result<(), QwError> {
    validate_project_name(name)?;
    let dir = base.join(name);
    if dir.join("qw.toml").exists() || dir.join("main.qw").exists() {
        return Err(QwError::new(
            ErrorCategory::Io,
            format!(
                "'{}' already has a QW project (qw.toml or main.qw). Choose another name or delete it first.",
                name
            ),
            name,
            0,
            0,
        ));
    }
    fs::create_dir_all(dir.join("modules")).map_err(|e| {
        QwError::new(
            ErrorCategory::Io,
            format!("Failed to create project directory: {}", e),
            name,
            0,
            0,
        )
    })?;

    let qw_toml = format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n# Add Rust crates here (e.g. macroquad = \"0.4\" for 2D/3D graphics)\n",
        name
    );
    fs::write(dir.join("qw.toml"), qw_toml).map_err(|e| {
        QwError::new(ErrorCategory::Io, format!("Failed to write qw.toml: {}", e), name, 0, 0)
    })?;

    let main_qw = format!("say \"Welcome to {}!\"\n", name);
    fs::write(dir.join("main.qw"), main_qw).map_err(|e| {
        QwError::new(ErrorCategory::Io, format!("Failed to write main.qw: {}", e), name, 0, 0)
    })?;

    Ok(())
}

pub fn install_package(repo_url: &str) -> Result<(), QwError> {
    let trimmed = repo_url.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return Err(QwError::new(
            ErrorCategory::Io,
            "Invalid repository URL (cannot be empty or start with '-')",
            repo_url,
            0,
            0,
        ));
    }
    let modules_dir = Path::new("modules");
    fs::create_dir_all(modules_dir).map_err(|e| {
        QwError::new(ErrorCategory::Io, format!("Failed to create modules/: {}", e), "modules", 0, 0)
    })?;

    let raw_name = repo_url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("pkg")
        .trim_end_matches(".git");
    let target = modules_dir.join(raw_name);

    let status = Command::new("git")
        .args(["clone", "--depth", "1", repo_url])
        .arg(&target)
        .status()
        .map_err(|e| {
            QwError::new(ErrorCategory::Io, format!("Failed to invoke git: {}", e), repo_url, 0, 0)
        })?;

    if !status.success() {
        return Err(QwError::new(
            ErrorCategory::Io,
            format!("git clone failed for '{}'", repo_url),
            repo_url,
            0,
            0,
        ));
    }
    println!("Installed package '{}' into {}", raw_name, target.display());
    Ok(())
}

/// Builds the project and returns the path of the produced executable.
pub fn build_with_cargo(project_dir: &Path, rust_code: &str, release: bool) -> Result<PathBuf, QwError> {
    let toml_path = project_dir.join("qw.toml");
    let qw_toml = fs::read_to_string(&toml_path).map_err(|e| {
        QwError::new(
            ErrorCategory::Io,
            format!("Failed to read qw.toml: {}", e),
            toml_path.display().to_string(),
            0,
            0,
        )
    })?;

    let build_dir = project_dir.join(".qw_build/cargo_app");
    fs::create_dir_all(build_dir.join("src")).map_err(|e| {
        QwError::new(ErrorCategory::Io, format!("Failed to create cargo_app: {}", e), "qw.toml", 0, 0)
    })?;

    let cargo_toml = format!("{}\n[[bin]]\nname = \"app\"\npath = \"src/main.rs\"\n", qw_toml);
    write_if_changed(&build_dir.join("Cargo.toml"), &cargo_toml).map_err(|e| {
        QwError::new(ErrorCategory::Io, format!("Failed to write Cargo.toml: {}", e), "Cargo.toml", 0, 0)
    })?;
    write_if_changed(&build_dir.join("src/main.rs"), rust_code).map_err(|e| {
        QwError::new(ErrorCategory::Io, format!("Failed to write main.rs: {}", e), "main.rs", 0, 0)
    })?;

    let cache_marker = build_dir.join(".qw_cargo_cache");
    let use_offline_cache =
        cargo_cache_matches(&build_dir, &cache_marker, &cargo_toml).map_err(|e| {
            QwError::new(
                ErrorCategory::Codegen,
                format!("Failed to read Cargo cache marker: {}", e),
                cache_marker.display().to_string(),
                0,
                0,
            )
        })?;

    let target_dir = cargo_target_dir(project_dir);
    fs::create_dir_all(&target_dir).map_err(|e| {
        QwError::new(
            ErrorCategory::Io,
            format!("Failed to create the shared Cargo target directory: {}", e),
            target_dir.display().to_string(),
            0,
            0,
        )
    })?;

    let mut cmd = Command::new("cargo");
    cmd.env("CARGO_TARGET_DIR", &target_dir);
    cmd.arg(if release { "build" } else { "run" });
    if release {
        cmd.arg("--release");
    } else {
        cmd.env("CARGO_PROFILE_DEV_DEBUG", "0");
    }
    if use_offline_cache {
        cmd.arg("--offline");
    }
    cmd.current_dir(&build_dir);

    let status = cmd.status().map_err(|e| {
        QwError::new(
            ErrorCategory::Codegen,
            format!("Failed to invoke cargo: {}", e),
            "qw.toml",
            0,
            0,
        )
    })?;

    if !status.success() {
        return Err(QwError::new(
            ErrorCategory::Codegen,
            "Cargo build/run failed",
            "qw.toml",
            0,
            0,
        ));
    }
    write_if_changed(&cache_marker, &cargo_toml).map_err(|e| {
        QwError::new(
            ErrorCategory::Codegen,
            format!("Cargo succeeded but failed to save its dependency cache marker: {}", e),
            cache_marker.display().to_string(),
            0,
            0,
        )
    })?;
    Ok(binary_path(&target_dir, release))
}

/// Directory where Cargo keeps compiled dependencies.
///
/// Every QW GUI project needs the same Macroquad/Miniquad build, and a
/// project-local `target/` recompiles them from scratch each time a new project
/// appears (about 80 s on this machine). One shared directory means the first
/// project pays for it and every later project starts in seconds. Set
/// `QW_CARGO_TARGET_DIR` to another path to move it, or to `local` to go back to
/// a per-project `.qw_build/cargo_app/target`.
pub fn cargo_target_dir(project_dir: &Path) -> PathBuf {
    if let Some(custom) = std::env::var_os("QW_CARGO_TARGET_DIR") {
        if custom == "local" || custom == "project" {
            return project_dir.join(".qw_build/cargo_app/target");
        }
        return PathBuf::from(custom);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".cache"))
        });
    match base {
        Some(base) if !base.as_os_str().is_empty() => base.join("qw").join("cargo-target"),
        _ => std::env::temp_dir().join("qw-cargo-target"),
    }
}

fn binary_path(target_dir: &Path, release: bool) -> PathBuf {
    target_dir
        .join(if release { "release" } else { "debug" })
        .join(if cfg!(windows) { "app.exe" } else { "app" })
}

fn cargo_cache_matches(build_dir: &Path, marker: &Path, cargo_toml: &str) -> std::io::Result<bool> {
    if !build_dir.join("Cargo.lock").is_file() {
        return Ok(false);
    }
    match fs::read_to_string(marker) {
        Ok(cached_manifest) => Ok(cached_manifest == cargo_toml),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn write_if_changed(path: &Path, contents: &str) -> std::io::Result<bool> {
    match fs::read_to_string(path) {
        Ok(existing) if existing == contents => return Ok(false),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    fs::write(path, contents)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::{cargo_cache_matches, write_if_changed};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn generated_file_is_only_written_when_content_changes() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "qw_write_if_changed_{}_{}.rs",
            std::process::id(),
            nonce
        ));

        assert!(write_if_changed(&path, "first").unwrap());
        assert!(!write_if_changed(&path, "first").unwrap());
        assert!(write_if_changed(&path, "second").unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn cargo_cache_requires_successful_lock_and_matching_manifest() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "qw_cargo_cache_{}_{}",
            std::process::id(),
            nonce
        ));
        fs::create_dir_all(&dir).unwrap();
        let lockfile = dir.join("Cargo.lock");
        let marker = dir.join(".qw_cargo_cache");

        assert!(!cargo_cache_matches(&dir, &marker, "manifest").unwrap());
        fs::write(&lockfile, "lock").unwrap();
        assert!(!cargo_cache_matches(&dir, &marker, "manifest").unwrap());
        fs::write(&marker, "manifest").unwrap();
        assert!(cargo_cache_matches(&dir, &marker, "manifest").unwrap());
        assert!(!cargo_cache_matches(&dir, &marker, "changed manifest").unwrap());

        fs::remove_dir_all(dir).unwrap();
    }
}
