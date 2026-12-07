use std::fs;
use std::path::Path;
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

pub fn build_with_cargo(project_dir: &Path, rust_code: &str, release: bool) -> Result<(), QwError> {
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
    fs::write(build_dir.join("Cargo.toml"), cargo_toml).map_err(|e| {
        QwError::new(ErrorCategory::Io, format!("Failed to write Cargo.toml: {}", e), "Cargo.toml", 0, 0)
    })?;
    fs::write(build_dir.join("src/main.rs"), rust_code).map_err(|e| {
        QwError::new(ErrorCategory::Io, format!("Failed to write main.rs: {}", e), "main.rs", 0, 0)
    })?;

    let mut cmd = Command::new("cargo");
    cmd.arg(if release { "build" } else { "run" });
    if release {
        cmd.arg("--release");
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
    Ok(())
}
