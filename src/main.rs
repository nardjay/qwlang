use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use qw::cargo_bridge::{build_with_cargo, create_new_project, install_package};
use qw::error::{ErrorCategory, QwError};
use qw::fmt::format_qw;
use qw::lsp::run_lsp;
use qw::repl::run_repl;
use qw::{check_source, compile_to_rust, compile_to_rust_os};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const OS_TARGET: &str = "x86_64-unknown-none";
const OS_LINKER_SCRIPT: &str = include_str!("../templates/kernel/linker.ld");

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        run_repl();
        return;
    }

    let strict = args.iter().any(|a| a == "--strict");
    let os = args.iter().any(|a| a == "--os");
    let positional: Vec<&str> = args
        .iter()
        .skip(1)
        .filter(|a| *a != "--strict" && *a != "--os")
        .map(|s| s.as_str())
        .collect();

    if positional.is_empty() {
        run_repl();
        return;
    }

    let result = match positional[0] {
        "repl" => {
            run_repl();
            Ok(())
        }
        "lsp" => {
            run_lsp();
            Ok(())
        }
        "run" => {
            if positional.len() < 2 {
                eprintln!("Usage: qw run <file.qw> [--strict]");
                process::exit(1);
            }
            cmd_run(positional[1], strict)
        }
        "build" => {
            if positional.len() < 2 {
                eprintln!("Usage: qw build <file.qw> [--strict] [--os]");
                process::exit(1);
            }
            cmd_build(positional[1], strict, os)
        }
        "check" => {
            if positional.len() < 2 {
                eprintln!("Usage: qw check <file.qw> [--strict]");
                process::exit(1);
            }
            cmd_check(positional[1], strict)
        }
        "emit" => {
            if positional.len() < 2 {
                eprintln!("Usage: qw emit <file.qw> [--strict] [--os]");
                process::exit(1);
            }
            cmd_emit(positional[1], strict, os)
        }
        "fmt" => {
            if positional.len() < 2 {
                eprintln!("Usage: qw fmt <file.qw>");
                process::exit(1);
            }
            cmd_fmt(positional[1])
        }
        "new" => {
            if positional.len() < 2 {
                eprintln!("Usage: qw new <project_name>");
                process::exit(1);
            }
            create_new_project(positional[1]).map(|_| {
                println!("Created new QW project: {}/", positional[1]);
            })
        }
        "install" => {
            if positional.len() < 2 {
                eprintln!("Usage: qw install <git_url>");
                process::exit(1);
            }
            install_package(positional[1])
        }
        "update" => cmd_update(),
        "version" | "--version" | "-v" => {
            println!("QW Programming Language v{}", VERSION);
            Ok(())
        }
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => {
            eprintln!("Unknown command '{}'\n", other);
            print_help();
            process::exit(1);
        }
    };

    if let Err(err) = result {
        eprintln!("{}", err);
        process::exit(1);
    }
}

/// Pulls the compiler's source repo (recorded at build time) and reinstalls `qw`.
fn cmd_update() -> Result<(), QwError> {
    let src = env!("CARGO_MANIFEST_DIR");
    let fail = |msg: String| QwError::new(ErrorCategory::Io, msg, "update", 0, 0);
    if !Path::new(src).join("Cargo.toml").exists() {
        return Err(fail(format!("Source repo not found at {}. Re-run scripts/install.ps1.", src)));
    }
    println!("Pulling latest source in {}", src);
    let pulled = Command::new("git").args(["-C", src, "pull", "--ff-only"]).status();
    if !matches!(pulled, Ok(s) if s.success()) {
        return Err(fail("git pull failed (local changes or no network?)".into()));
    }
    println!("Building qw");
    let built = Command::new("cargo").args(["build", "--release", "--manifest-path"]).arg(Path::new(src).join("Cargo.toml")).status();
    if !matches!(built, Ok(s) if s.success()) {
        return Err(fail("cargo build failed".into()));
    }
    // Windows locks a running .exe but allows renaming it, so move the old copy aside and drop the new one in place.
    let new_bin = Path::new(src).join("target").join("release").join("qw.exe");
    let current = env::current_exe().map_err(|e| fail(format!("cannot locate qw.exe: {}", e)))?;
    if fs::canonicalize(&current).ok() == fs::canonicalize(&new_bin).ok() {
        println!("Already running the freshly built qw; copy it to your PATH location to update that one.");
        return Ok(());
    }
    let old = current.with_extension("old");
    let _ = fs::remove_file(&old);
    fs::rename(&current, &old).map_err(|e| fail(format!("cannot move old qw.exe aside: {}", e)))?;
    if let Err(e) = fs::copy(&new_bin, &current) {
        let _ = fs::rename(&old, &current);
        return Err(fail(format!("copy failed, old version restored: {}", e)));
    }
    println!("Updated {}. Run `qw version` to confirm.", current.display());
    Ok(())
}

fn print_help() {
    println!(
        "QW Programming Language v{}

USAGE:
    qw [COMMAND] [ARG] [--strict]

COMMANDS:
    repl                   Start interactive QW REPL (default when no args)
    run <file.qw>          Compile and execute a QW program
    build <file.qw>        Compile an optimized (-C opt-level=3) native executable
    check <file.qw>        Check syntax, types, and semantics without compiling
    emit <file.qw>         Print the generated Rust source code
    fmt <file.qw>          Format a QW source file in place
    new <name>             Create a new QW project with qw.toml
    install <git_url>      Install a QW module repository into modules/
    update                 Pull the QW source repo and reinstall the compiler
    lsp                    Start stdio Language Server Protocol (LSP)
    version                Display compiler version
    help                   Display this help message

FLAGS:
    --strict               Enforce 100% static typing (disallow dynamic QwValue fallback)
    --os                   Generate freestanding (no_std) kernel code for build/emit
",
        VERSION
    );
}

fn read_qw_file(path: &str) -> Result<String, QwError> {
    fs::read_to_string(path).map_err(|e| {
        QwError::new(
            ErrorCategory::Io,
            format!("Could not read file: {}", e),
            path,
            0,
            0,
        )
    })
}

fn cmd_check(path: &str, strict: bool) -> Result<(), QwError> {
    let source = read_qw_file(path)?;
    check_source(&source, path, strict)?;
    println!("OK: No errors found in {}", path);
    Ok(())
}

fn cmd_emit(path: &str, strict: bool, os: bool) -> Result<(), QwError> {
    let source = read_qw_file(path)?;
    let rust_code = if os {
        compile_to_rust_os(&source, path, strict)?
    } else {
        compile_to_rust(&source, path, strict)?
    };
    println!("{}", rust_code);
    Ok(())
}

fn cmd_fmt(path: &str) -> Result<(), QwError> {
    let source = read_qw_file(path)?;
    let formatted = format_qw(&source);
    fs::write(path, formatted).map_err(|e| {
        QwError::new(
            ErrorCategory::Io,
            format!("Failed to write formatted file: {}", e),
            path,
            0,
            0,
        )
    })?;
    println!("Formatted {}", path);
    Ok(())
}

fn build_artifacts(path: &str, opt_level: &str, strict: bool, os: bool) -> Result<PathBuf, QwError> {
    let source = read_qw_file(path)?;
    let rust_code = if os {
        compile_to_rust_os(&source, path, strict)?
    } else {
        compile_to_rust(&source, path, strict)?
    };

    let input_path = Path::new(path);
    let parent = input_path.parent().unwrap_or_else(|| Path::new("."));

    if !os && parent.join("qw.toml").exists() {
        let release = opt_level == "3";
        return build_with_cargo(parent, &rust_code, release);
    }

    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("qw_out");

    let build_dir = parent.join(".qw_build");
    fs::create_dir_all(&build_dir).map_err(|e| {
        QwError::new(
            ErrorCategory::Io,
            format!("Failed to create build directory: {}", e),
            path,
            0,
            0,
        )
    })?;

    let rs_path = build_dir.join(format!("{}.rs", stem));
    let bin_name = if os {
        format!("{}.elf", stem)
    } else if cfg!(windows) {
        format!("{}.exe", stem)
    } else {
        stem.to_string()
    };
    let bin_path = build_dir.join(bin_name);

    // Skip rustc when the generated code and settings are unchanged since the last build.
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (rust_code.as_str(), opt_level, os, OS_LINKER_SCRIPT).hash(&mut hasher);
    let stamp = format!("{:016x}", hasher.finish());
    let stamp_path = build_dir.join(format!("{}.stamp", stem));
    if bin_path.exists() && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str()) {
        return Ok(bin_path);
    }

    fs::write(&rs_path, &rust_code).map_err(|e| {
        QwError::new(
            ErrorCategory::Io,
            format!("Failed to write generated Rust file: {}", e),
            path,
            0,
            0,
        )
    })?;

    let linker_path = build_dir.join("kernel.ld");
    if os {
        fs::write(&linker_path, OS_LINKER_SCRIPT).map_err(|e| {
            QwError::new(
                ErrorCategory::Io,
                format!("Failed to write kernel linker script: {}", e),
                path,
                0,
                0,
            )
        })?;
    }

    let mut cmd = Command::new("rustc");
    cmd.arg(&rs_path).arg("--edition").arg("2021");
    if os {
        // Link a bootloader-loadable ELF kernel instead of an archive.
        cmd.arg("--crate-type")
            .arg("bin")
            .arg("--target")
            .arg(OS_TARGET)
            .arg("-C")
            .arg("panic=abort")
            .arg("-C")
            .arg("relocation-model=static")
            .arg("-C")
            .arg(format!("link-arg=-T{}", linker_path.display()));
    }
    let status = cmd
        .arg("-C")
        .arg(format!("opt-level={}", opt_level))
        .arg("-o")
        .arg(&bin_path)
        .status()
        .map_err(|e| {
            QwError::new(
                ErrorCategory::Codegen,
                format!("Failed to invoke 'rustc' (is Rust installed?): {}", e),
                path,
                0,
                0,
            )
        })?;

    if !status.success() {
        return Err(QwError::new(
            ErrorCategory::Codegen,
            "Rust compilation failed for generated code",
            path,
            0,
            0,
        ));
    }
    let _ = fs::write(&stamp_path, &stamp);

    Ok(bin_path)
}

fn cmd_build(path: &str, strict: bool, os: bool) -> Result<(), QwError> {
    let bin_path = build_artifacts(path, "3", strict, os)?;
    if os {
        println!("Built freestanding kernel ELF: {}", bin_path.display());
    } else {
        println!("Built optimized executable: {}", bin_path.display());
    }
    Ok(())
}

fn cmd_run(path: &str, strict: bool) -> Result<(), QwError> {
    let input_path = Path::new(path);
    let parent = input_path.parent().unwrap_or_else(|| Path::new("."));
    if parent.join("qw.toml").exists() {
        let source = read_qw_file(path)?;
        let rust_code = compile_to_rust(&source, path, strict)?;
        build_with_cargo(parent, &rust_code, false)?;
        return Ok(());
    }

    let bin_path = build_artifacts(path, "2", strict, false)?;
    let status = Command::new(&bin_path).status().map_err(|e| {
        QwError::new(
            ErrorCategory::Io,
            format!("Failed to run compiled program: {}", e),
            path,
            0,
            0,
        )
    })?;

    if !status.success() {
        process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}
