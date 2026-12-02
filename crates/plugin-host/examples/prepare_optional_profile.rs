//! Test-only profile setup for measuring dormant optional plugins on the frozen host.
use plugin_host::{package_from_assets, Registry};
use std::{collections::BTreeMap, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let requested = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("pass an empty profile directory under this checkout's .runtime")?,
    );
    if !requested.is_absolute() {
        return Err("profile must be absolute".into());
    }
    let runtime = workspace.join(".runtime").canonicalize()?;
    let parent = requested
        .parent()
        .ok_or("profile parent missing")?
        .canonicalize()?;
    if !parent.starts_with(&runtime)
        || requested
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("profile must stay under this checkout's .runtime".into());
    }
    fs::create_dir(&requested)?;
    let profile = requested.canonicalize()?;
    if !profile.starts_with(&runtime)
        || profile == runtime
        || fs::read_dir(&profile)?.next().is_some()
    {
        return Err(
            "use a new empty test directory under .runtime; existing profiles are never modified"
                .into(),
        );
    }
    // Startup replaces builtin records with the host's embedded recovery package.
    // This inert record is never run and only bootstraps the test registry.
    let builtin = package_from_assets(
        BTreeMap::from([
            (
                "manifest.json".into(),
                fs::read(workspace.join("plugins/default-shell/manifest.json"))?,
            ),
            (
                "index.html".into(),
                b"<!doctype html><title>Test fixture only</title>".to_vec(),
            ),
        ]),
        true,
    )?;
    let root = profile.join("plugins");
    let mut registry = Registry::open(&root, &builtin)?;
    for (folder, id) in [
        ("todo", "lw.todo"),
        ("tab-sessions", "lw.tab-sessions"),
        ("text-tools", "lw.text-tools"),
    ] {
        let record = Registry::install(&workspace.join("plugins").join(folder), &root)?;
        if record.manifest.id != id {
            return Err("unexpected plugin identity".into());
        }
        let required = record.manifest.permissions.required.clone();
        registry.add(record)?;
        for permission in required {
            registry.grant(id, &permission)?;
        }
        registry.enable(id)?;
    }
    fs::write(
        profile.join("browser-settings.json"),
        br#"{"startupMode":"homepage","startupUrl":"https://browserbench.org/Speedometer3.0/"}"#,
    )?;
    println!(
        "Prepared isolated fixture: {} (three enabled, unopened plugins)",
        profile.display()
    );
    Ok(())
}
