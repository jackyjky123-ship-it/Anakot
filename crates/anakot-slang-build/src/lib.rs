//! Build-script helper for compiling `.slang` shaders into WGSL using `slangc`.
//!
//! Locates `slangc` from `SLANGC`, `PATH`, or `~/.local/bin/slangc`, emits
//! `cargo:rerun-if-changed` / `cargo:rerun-if-env-changed` directives, and
//! compiles each `.slang` module into `<out_dir>/<stem>.wgsl` with actionable
//! error diagnostics.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

/// Environment variable overriding the `slangc` compiler executable path.
pub const SLANGC_ENV_VAR: &str = "SLANGC";

/// Errors produced when locating `slangc` or compiling a `.slang` shader.
#[derive(Debug, Error)]
pub enum SlangBuildError {
    #[error(
        "slangc compiler not found. Install Khronos shader-slang to ~/.local/bin/slangc, \
         add `slangc` to PATH, or set the SLANGC environment variable (checked: {checked})"
    )]
    CompilerNotFound { checked: String },

    #[error("invalid shader path `{0}`: expected an existing .slang file with a valid file stem")]
    InvalidShaderPath(String),

    #[error("failed to execute slangc for `{shader}`: {source}")]
    SpawnFailed {
        shader: String,
        #[source]
        source: std::io::Error,
    },

    #[error("slangc failed for `{shader}` (exit {exit_code:?}):\n{diagnostics}")]
    CompileFailed {
        shader: String,
        exit_code: Option<i32>,
        diagnostics: String,
    },

    #[error("slangc produced an empty or missing WGSL output at `{0}`")]
    EmptyOutput(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Locate the `slangc` binary via `SLANGC`, `PATH`, `~/.local/bin/slangc`, or
/// standard Unix install paths.
pub fn find_slangc() -> Result<PathBuf, SlangBuildError> {
    let mut checked = Vec::new();

    if let Ok(explicit) = env::var(SLANGC_ENV_VAR) {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            let candidate = PathBuf::from(trimmed);
            if is_executable_file(&candidate) {
                return Ok(candidate);
            }
            if let Some(found) = find_in_path(trimmed) {
                return Ok(found);
            }
            checked.push(format!("SLANGC={trimmed}"));
        }
    }

    let bin_name = if cfg!(windows) {
        "slangc.exe"
    } else {
        "slangc"
    };

    if let Some(found) = find_in_path(bin_name) {
        return Ok(found);
    }
    checked.push(format!("PATH/{bin_name}"));

    if let Ok(home) = env::var("HOME") {
        let local_bin = PathBuf::from(home).join(".local").join("bin").join(bin_name);
        if is_executable_file(&local_bin) {
            return Ok(local_bin);
        }
        checked.push(local_bin.display().to_string());
    }

    #[cfg(unix)]
    for fallback in ["/usr/local/bin/slangc", "/usr/bin/slangc"] {
        let candidate = PathBuf::from(fallback);
        if is_executable_file(&candidate) {
            return Ok(candidate);
        }
        checked.push(fallback.to_string());
    }

    Err(SlangBuildError::CompilerNotFound {
        checked: checked.join(", "),
    })
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Compile a single `.slang` shader file to `<out_dir>/<stem>.wgsl` using
/// `slangc` and emit Cargo rerun directives.
pub fn compile_slang_to_wgsl(
    shader_path: &Path,
    out_dir: &Path,
) -> Result<PathBuf, SlangBuildError> {
    println!("cargo:rerun-if-env-changed={SLANGC_ENV_VAR}");
    println!("cargo:rerun-if-changed={}", shader_path.display());

    compile_slang_to_wgsl_with_compiler(&find_slangc()?, shader_path, out_dir)
}

/// Compile a `.slang` file to WGSL with an explicit `slangc` executable path.
pub fn compile_slang_to_wgsl_with_compiler(
    slangc: &Path,
    shader_path: &Path,
    out_dir: &Path,
) -> Result<PathBuf, SlangBuildError> {
    if !shader_path.is_file() {
        return Err(SlangBuildError::InvalidShaderPath(
            shader_path.display().to_string(),
        ));
    }

    let stem = shader_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| SlangBuildError::InvalidShaderPath(shader_path.display().to_string()))?;

    fs::create_dir_all(out_dir)?;
    let out_path = out_dir.join(format!("{stem}.wgsl"));

    let mut command = Command::new(slangc);
    command.arg(shader_path);
    if let Some(parent) = shader_path.parent() {
        command.arg("-I").arg(parent);
    }
    command
        .arg("-target")
        .arg("wgsl")
        .arg("-o")
        .arg(&out_path);

    let output = command.output().map_err(|source| SlangBuildError::SpawnFailed {
        shader: shader_path.display().to_string(),
        source,
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let diagnostics = match (stderr.is_empty(), stdout.is_empty()) {
            (false, true) => stderr,
            (true, false) => stdout,
            (false, false) => format!("{stderr}\n{stdout}"),
            (true, true) => "slangc exited non-zero without diagnostic output".to_string(),
        };
        return Err(SlangBuildError::CompileFailed {
            shader: shader_path.display().to_string(),
            exit_code: output.status.code(),
            diagnostics,
        });
    }

    let metadata = fs::metadata(&out_path)
        .map_err(|_| SlangBuildError::EmptyOutput(out_path.display().to_string()))?;
    if metadata.len() == 0 {
        return Err(SlangBuildError::EmptyOutput(out_path.display().to_string()));
    }

    Ok(out_path)
}

/// Compile every `.slang` file directly inside `shaders_dir` (sorted by name)
/// into `out_dir`, returning the generated `.wgsl` paths.
pub fn compile_slang_dir(
    shaders_dir: &Path,
    out_dir: &Path,
) -> Result<Vec<PathBuf>, SlangBuildError> {
    println!("cargo:rerun-if-env-changed={SLANGC_ENV_VAR}");
    println!("cargo:rerun-if-changed={}", shaders_dir.display());

    let slangc = find_slangc()?;
    let mut shader_paths = Vec::new();
    for entry in fs::read_dir(shaders_dir)? {
        let path = entry?.path();
        let is_slang = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("slang"));
        if path.is_file() && is_slang {
            shader_paths.push(path);
        }
    }
    shader_paths.sort();

    let mut outputs = Vec::with_capacity(shader_paths.len());
    for shader in shader_paths {
        println!("cargo:rerun-if-changed={}", shader.display());
        let wgsl = compile_slang_to_wgsl_with_compiler(&slangc, &shader, out_dir)?;
        outputs.push(wgsl);
    }
    Ok(outputs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_installed_slangc_binary() {
        let path = find_slangc().expect("slangc must be installed in PATH or ~/.local/bin/slangc");
        assert!(path.is_file());
    }

    #[test]
    fn compiles_valid_slang_shader_to_wgsl() {
        let dir = tempfile::tempdir().unwrap();
        let shader_path = dir.path().join("tri.slang");
        fs::write(
            &shader_path,
            r#"
struct VSOut {
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
};

[shader("vertex")]
VSOut vs_main(uint vid : SV_VertexID) {
    VSOut o;
    float2 p = float2(float(vid & 1u), float((vid >> 1u) & 1u));
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = p;
    return o;
}

[shader("fragment")]
float4 fs_main(VSOut input) : SV_Target {
    return float4(input.uv, 0.25, 1.0);
}
"#,
        )
        .unwrap();

        let out_dir = dir.path().join("out");
        let wgsl_path = compile_slang_to_wgsl(&shader_path, &out_dir).unwrap();
        assert_eq!(wgsl_path, out_dir.join("tri.wgsl"));

        let wgsl = fs::read_to_string(&wgsl_path).unwrap();
        assert!(wgsl.contains("@vertex"));
        assert!(wgsl.contains("fn vs_main"));
        assert!(wgsl.contains("@fragment"));
        assert!(wgsl.contains("fn fs_main"));
    }

    #[test]
    fn reports_actionable_diagnostics_for_broken_slang() {
        let dir = tempfile::tempdir().unwrap();
        let shader_path = dir.path().join("broken.slang");
        fs::write(
            &shader_path,
            r#"
[shader("fragment")]
float4 fs_main() : SV_Target {
    return undefined_identifier_xyz;
}
"#,
        )
        .unwrap();

        let err = compile_slang_to_wgsl(&shader_path, &dir.path().join("out")).unwrap_err();
        match err {
            SlangBuildError::CompileFailed {
                shader,
                diagnostics,
                ..
            } => {
                assert!(shader.contains("broken.slang"));
                assert!(
                    diagnostics.contains("undefined_identifier_xyz")
                        || diagnostics.contains("error"),
                    "expected actionable diagnostics, got: {diagnostics}"
                );
            }
            other => panic!("expected CompileFailed, got {other:?}"),
        }
    }

    #[test]
    fn rejects_missing_shader_file() {
        let dir = tempfile::tempdir().unwrap();
        let err = compile_slang_to_wgsl(&dir.path().join("nope.slang"), dir.path()).unwrap_err();
        assert!(matches!(err, SlangBuildError::InvalidShaderPath(_)));
    }
}
