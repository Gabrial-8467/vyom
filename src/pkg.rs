use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    pub source: String,
}

fn home_dir() -> PathBuf {
    env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn store_dir() -> PathBuf {
    home_dir().join(".vyom").join("store")
}

fn sanitize_store_key(source: &str) -> String {
    source
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub fn infer_pkg_name(source: &str) -> String {
    let trimmed = source.trim().trim_end_matches('/').trim_end_matches(".git");
    let without_ref = trimmed.split('@').next().unwrap_or(trimmed);
    let last = without_ref.rsplit(['/', '\\']).next().unwrap_or(without_ref);
    if last.is_empty() || last == "." || last == ".." {
        "pkg".to_string()
    } else {
        last.to_string()
    }
}

fn is_local_path(source: &str) -> bool {
    source.starts_with("./")
        || source.starts_with("../")
        || source.starts_with('/')
        || (source.len() >= 2 && source.as_bytes()[1] == b':')
        || Path::new(source).exists()
}

fn normalize_git_url(source: &str) -> (String, Option<String>) {
    // Supports `user/repo`, `user/repo@v1.0.0`, `https://github.com/user/repo.git`
    if let Some((repo, tag)) = source.split_once('@') {
        if !source.starts_with("git@") && !repo.contains("://") {
            return (format!("https://github.com/{}.git", repo), Some(tag.to_string()));
        }
    }
    if !source.contains("://") && !source.starts_with("git@") && source.matches('/').count() == 1 {
        return (format!("https://github.com/{}.git", source), None);
    }
    (source.to_string(), None)
}

pub fn parse_dependencies(toml: &str) -> BTreeMap<String, String> {
    let mut deps = BTreeMap::new();
    let mut in_deps = false;
    for raw in toml.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_deps = line == "[dependencies]";
            continue;
        }
        if in_deps {
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().trim_matches('"').to_string();
                let val = v.trim().trim_matches('"').to_string();
                if !key.is_empty() && !val.is_empty() {
                    deps.insert(key, val);
                }
            }
        }
    }
    deps
}

pub fn write_dependencies(toml_path: &Path, deps: &BTreeMap<String, String>) -> Result<(), String> {
    let content = fs::read_to_string(toml_path)
        .map_err(|e| format!("Failed to read {}: {}", toml_path.display(), e))?;

    let mut out = Vec::new();
    let mut in_deps = false;
    let mut saw_deps = false;

    for raw in content.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            if in_deps {
                in_deps = false;
            }
            if line == "[dependencies]" {
                in_deps = true;
                saw_deps = true;
                out.push("[dependencies]".to_string());
                for (k, v) in deps {
                    out.push(format!("{} = \"{}\"", k, v));
                }
                continue;
            }
        }
        if !in_deps {
            out.push(raw.to_string());
        }
    }

    if !saw_deps {
        if !out.is_empty() && !out.last().unwrap().is_empty() {
            out.push(String::new());
        }
        out.push("[dependencies]".to_string());
        for (k, v) in deps {
            out.push(format!("{} = \"{}\"", k, v));
        }
    }

    let mut final_text = out.join("\n");
    if !final_text.ends_with('\n') {
        final_text.push('\n');
    }
    fs::write(toml_path, final_text)
        .map_err(|e| format!("Failed to write {}: {}", toml_path.display(), e))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Failed to create {}: {}", dst.display(), e))?;
    let entries = fs::read_dir(src).map_err(|e| format!("Failed to read {}: {}", src.display(), e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name == ".git" || name == "target" || name == "vyom_modules" {
            continue;
        }
        let target = dst.join(name);
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target)
                .map_err(|e| format!("Failed to copy {} to {}: {}", path.display(), target.display(), e))?;
        }
    }
    Ok(())
}

fn validate_pkg_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
    {
        return Err(format!("Invalid package name '{}'", name));
    }
    Ok(())
}

fn install_one(project_dir: &Path, name: &str, source: &str) -> Result<String, String> {
    validate_pkg_name(name)?;
    let modules_dir = project_dir.join("vyom_modules");
    fs::create_dir_all(&modules_dir)
        .map_err(|e| format!("Failed to create vyom_modules: {}", e))?;
    let target_dir = modules_dir.join(name);
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)
            .map_err(|e| format!("Failed to remove existing module '{}': {}", name, e))?;
    }

    if is_local_path(source) {
        let src_path = if Path::new(source).is_absolute() {
            PathBuf::from(source)
        } else {
            project_dir.join(source)
        };
        if !src_path.exists() {
            return Err(format!("Local dependency '{}' not found at {}", name, src_path.display()));
        }
        copy_dir_recursive(&src_path, &target_dir)?;
        return Ok(format!("path:{}", src_path.display()));
    }

    let (url, tag) = normalize_git_url(source);
    let store = store_dir();
    fs::create_dir_all(&store).map_err(|e| format!("Failed to create store dir: {}", e))?;
    let cached = store.join(sanitize_store_key(source));

    if !cached.exists() {
        let mut cmd = Command::new("git");
        cmd.arg("clone").arg("--depth").arg("1");
        if let Some(ref t) = tag {
            cmd.arg("--branch").arg(t);
        }
        cmd.arg(&url).arg(&cached);
        let status = cmd.status().map_err(|e| format!("Failed to run git clone: {}", e))?;
        if !status.success() {
            return Err(format!("git clone failed for {}", url));
        }
    }

    copy_dir_recursive(&cached, &target_dir)?;
    Ok(format!("git:{}", url))
}

fn write_lockfile(project_dir: &Path, resolved: &BTreeMap<String, String>) -> Result<(), String> {
    let lock_path = project_dir.join("vyom.lock");
    let mut lines = vec!["# Auto-generated by vyom package manager".to_string()];
    for (name, spec) in resolved {
        lines.push(format!("{} = \"{}\"", name, spec));
    }
    let mut text = lines.join("\n");
    text.push('\n');
    fs::write(&lock_path, text).map_err(|e| format!("Failed to write vyom.lock: {}", e))
}

pub fn cmd_add(source: &str, alias: Option<&str>) -> Result<(), String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let toml_path = cwd.join("vyom.toml");
    if !toml_path.exists() {
        return Err("vyom.toml not found. Run `vyom init` first.".to_string());
    }
    let name = alias.map(|s| s.to_string()).unwrap_or_else(|| infer_pkg_name(source));
    let content = fs::read_to_string(&toml_path).map_err(|e| e.to_string())?;
    let mut deps = parse_dependencies(&content);
    deps.insert(name.clone(), source.to_string());
    write_dependencies(&toml_path, &deps)?;

    let spec = install_one(&cwd, &name, source)?;
    let mut resolved = BTreeMap::new();
    for (k, v) in &deps {
        if k == &name {
            resolved.insert(k.clone(), spec.clone());
        } else {
            resolved.insert(k.clone(), v.clone());
        }
    }
    write_lockfile(&cwd, &resolved)?;
    println!("Added {} ({}) -> vyom_modules/{}", name, source, name);
    Ok(())
}

pub fn cmd_install() -> Result<(), String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let toml_path = cwd.join("vyom.toml");
    if !toml_path.exists() {
        return Err("vyom.toml not found. Run `vyom init` first.".to_string());
    }
    let content = fs::read_to_string(&toml_path).map_err(|e| e.to_string())?;
    let deps = parse_dependencies(&content);
    if deps.is_empty() {
        println!("No dependencies in vyom.toml.");
        return Ok(());
    }
    let mut resolved = BTreeMap::new();
    for (name, source) in &deps {
        let spec = install_one(&cwd, name, source)?;
        resolved.insert(name.clone(), spec);
        println!("Installed {} ({})", name, source);
    }
    write_lockfile(&cwd, &resolved)?;
    println!("Done. {} package(s) installed in vyom_modules/.", deps.len());
    Ok(())
}

pub fn cmd_remove(name: &str) -> Result<(), String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let toml_path = cwd.join("vyom.toml");
    if !toml_path.exists() {
        return Err("vyom.toml not found. Run `vyom init` first.".to_string());
    }
    let content = fs::read_to_string(&toml_path).map_err(|e| e.to_string())?;
    let mut deps = parse_dependencies(&content);
    if deps.remove(name).is_none() {
        return Err(format!("Dependency '{}' not found in vyom.toml.", name));
    }
    write_dependencies(&toml_path, &deps)?;
    validate_pkg_name(name)?;
    let mod_dir = cwd.join("vyom_modules").join(name);
    if mod_dir.exists() {
        fs::remove_dir_all(&mod_dir)
            .map_err(|e| format!("Failed to remove module '{}': {}", name, e))?;
    }
    write_lockfile(&cwd, &deps)?;
    println!("Removed {}", name);
    Ok(())
}

pub fn cmd_list() -> Result<(), String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let toml_path = cwd.join("vyom.toml");
    if !toml_path.exists() {
        return Err("vyom.toml not found. Run `vyom init` first.".to_string());
    }
    let content = fs::read_to_string(&toml_path).map_err(|e| e.to_string())?;
    let deps = parse_dependencies(&content);
    if deps.is_empty() {
        println!("No dependencies.");
        return Ok(());
    }
    for (name, source) in deps {
        let installed = cwd.join("vyom_modules").join(&name).exists();
        let status = if installed { "installed" } else { "missing" };
        println!("{} = {} [{}]", name, source, status);
    }
    Ok(())
}
