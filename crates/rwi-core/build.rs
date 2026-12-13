//! Embed the short git commit SHA into `rwi-core` at compile time without spawning subprocesses.
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn normalize_sha(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !(7..=40).contains(&trimmed.len()) || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(trimmed[..trimmed.len().min(12)].to_ascii_lowercase())
}

fn resolve_git_dir(start: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let dot_git = dir.join(".git");
        if dot_git.is_dir() {
            println!("cargo:rerun-if-changed={}", dot_git.display());
            return Some((dot_git.clone(), dot_git));
        }
        if dot_git.is_file() {
            println!("cargo:rerun-if-changed={}", dot_git.display());
            let text = fs::read_to_string(&dot_git).ok()?;
            let raw = text.trim().strip_prefix("gitdir:")?.trim();
            let git_dir = if Path::new(raw).is_absolute() {
                PathBuf::from(raw)
            } else {
                dir.join(raw)
            };
            let commondir_file = git_dir.join("commondir");
            if commondir_file.exists() {
                println!("cargo:rerun-if-changed={}", commondir_file.display());
            }
            let common_dir = fs::read_to_string(&commondir_file)
                .ok()
                .map(|c| {
                    let c = c.trim();
                    if Path::new(c).is_absolute() {
                        PathBuf::from(c)
                    } else {
                        git_dir.join(c)
                    }
                })
                .unwrap_or_else(|| git_dir.clone());
            return Some((git_dir, common_dir));
        }
        cur = dir.parent();
    }
    None
}

fn read_packed_ref(packed_refs: &Path, ref_name: &str) -> Option<String> {
    let contents = fs::read_to_string(packed_refs).ok()?;
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('^') {
            continue;
        }
        if let Some((sha, name)) = line.split_once(' ')
            && name.trim() == ref_name
        {
            return normalize_sha(sha);
        }
    }
    None
}

fn detect_git_sha() -> String {
    if let Ok(override_sha) = env::var("RWI_BUILD_GIT_SHA")
        && let Some(norm) = normalize_sha(&override_sha)
    {
        return norm;
    }
    let manifest_dir = match env::var("CARGO_MANIFEST_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => return "unknown".into(),
    };
    let Some((git_dir, common_dir)) = resolve_git_dir(&manifest_dir) else {
        return "unknown".into();
    };
    let head_path = git_dir.join("HEAD");
    if head_path.exists() {
        println!("cargo:rerun-if-changed={}", head_path.display());
    }
    let Ok(head) = fs::read_to_string(&head_path) else {
        return "unknown".into();
    };
    let head = head.trim();
    if let Some(ref_name) = head.strip_prefix("ref:").map(str::trim) {
        let loose_git = git_dir.join(ref_name);
        let loose_common = common_dir.join(ref_name);
        let packed = common_dir.join("packed-refs");
        // Emit rerun-if-changed only for paths that exist on disk so Cargo never
        // triggers perpetual rebuilds for absent worktree loose refs or packed-refs.
        if loose_git.exists() {
            println!("cargo:rerun-if-changed={}", loose_git.display());
        }
        if loose_common != loose_git && loose_common.exists() {
            println!("cargo:rerun-if-changed={}", loose_common.display());
        }
        if packed.exists() {
            println!("cargo:rerun-if-changed={}", packed.display());
        }
        if !loose_git.exists()
            && !loose_common.exists()
            && let Some(parent) = loose_common.parent()
            && parent.exists()
        {
            println!("cargo:rerun-if-changed={}", parent.display());
        }
        if loose_git.exists()
            && let Ok(raw) = fs::read_to_string(&loose_git)
            && let Some(norm) = normalize_sha(&raw)
        {
            return norm;
        }
        if loose_common.exists()
            && let Ok(raw) = fs::read_to_string(&loose_common)
            && let Some(norm) = normalize_sha(&raw)
        {
            return norm;
        }
        if packed.exists()
            && let Some(norm) = read_packed_ref(&packed, ref_name)
        {
            return norm;
        }
        return "unknown".into();
    }
    normalize_sha(head).unwrap_or_else(|| "unknown".into())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RWI_BUILD_GIT_SHA");
    let sha = detect_git_sha();
    println!("cargo:rustc-env=RWI_BUILD_GIT_SHA={sha}");
}
