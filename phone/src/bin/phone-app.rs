//! Offline PhoneSDK app authoring. Only "new" writes files.
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use MangoPhone::ipc::{validate_catalog, validate_package};

const HELP: &str = "\
phone-app new <slug> [root]                     Create root/slug (default root: current directory)
phone-app check <app-dir>                       Validate name.txt, layout.json and actions.json
phone-app submit <app-dir> <author> <version> <summary>
                                                Print one catalog entry as JSON, without uploading
phone-app check-catalog <file>                  Validate a full catalog, including duplicate checks

The app directory name is its ID. Quote summaries and paths containing spaces.";

fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let error = |e| format!("{}: {e}", path.display());
    if !path.metadata().map_err(error)?.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(error)?;
    if bytes.len() as u64 > limit {
        return Err(format!("{} exceeds {limit} bytes", path.display()));
    }
    Ok(bytes)
}

fn checked(item: Value) -> Result<Value, String> {
    if validate_package(&item) {
        return Ok(item);
    }
    Err(
        "PhoneSDK rejected this package. Check the ID, title (up to 14 characters), author, version \
         (1 to 999999), summary (up to 64 bytes), and one action per button with valid page targets."
            .into(),
    )
}

fn package(dir: &Path, author: &str, version: u64, summary: &str) -> Result<Value, String> {
    let dir = std::path::absolute(dir).map_err(|e| e.to_string())?;
    let id = dir
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Missing app directory name")?;
    let name = String::from_utf8(read(&dir.join("name.txt"), 256)?)
        .map_err(|_| "name.txt must be UTF-8")?;
    let name = name.trim().trim_start_matches('\u{feff}').trim();
    let parse = |file: &str| -> Result<Value, String> {
        let bytes = read(&dir.join(file), 65536)?;
        // The runtime accepts a Windows UTF-8 BOM on actions, but not layouts.
        let raw = if file == "actions.json" {
            bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)
        } else {
            &bytes
        };
        serde_json::from_slice(raw).map_err(|e| format!("{file}: {e}"))
    };
    let layout = parse("layout.json")?;
    let actions = parse("actions.json")?;
    checked(json!({
        "id": id, "name": name, "author": author, "version": version,
        "summary": summary, "layout": layout, "actions": actions,
    }))
}

fn scaffold(root: &Path, slug: &str) -> Result<String, String> {
    // Validate the ID before joining anything to the user's path.
    let name: String = slug.chars().take(14).collect();
    let item = checked(json!({
        "id": slug, "name": name, "author": "local", "version": 1, "summary": "Starter app",
        "layout": {
            "version": 2, "theme": {"accent":"blue"},
            "rows": ["heading", "text", "primary"],
            "pages": [
                ["Welcome", "Your first PhoneSDK app.", "Next"],
                ["Page two", "Edit layout.json to change this text.", "Back"]
            ]
        },
        "actions": [{"kind":"page", "to":[1,0]}]
    }))
    .map_err(|_| "Choose a non-reserved ID of 1 to 32 lowercase letters, digits or underscores.")?;
    let dir = root.join(slug);
    fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
    // Refuse existing directories, even if they look empty.
    fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (file, body) in [
        ("name.txt", name),
        ("layout.json", format!("{:#}", item["layout"])),
        ("actions.json", format!("{:#}", item["actions"])),
    ] {
        let path = dir.join(file);
        File::create_new(&path)
            .and_then(|mut f| writeln!(f, "{body}"))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(format!("Created {}", dir.display()))
}

fn run(args: &[String]) -> Result<String, String> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["help" | "--help" | "-h"] => Ok(HELP.into()),
        ["new", slug] => scaffold(Path::new("."), slug),
        ["new", slug, root] => scaffold(Path::new(root), slug),
        ["check", path] => {
            package(Path::new(path), "local", 1, "Local check")?;
            Ok(format!("Valid app: {path}"))
        }
        ["submit", path, author, version, summary] => {
            let version = version.parse().map_err(|_| "Expected an integer version")?;
            let app = package(Path::new(path), author, version, summary)?;
            Ok(format!("{app:#}"))
        }
        ["check-catalog", path] => {
            if !validate_catalog(&read(Path::new(path), 512 * 1024)?) {
                return Err(format!(
                    "{path}: invalid catalog, duplicate ID or duplicate name"
                ));
            }
            Ok(format!("Valid catalog: {path}"))
        }
        _ => Err(HELP.into()),
    }
}

fn main() -> ExitCode {
    let args: Result<Vec<_>, _> = std::env::args_os()
        .skip(1)
        .map(|s| {
            s.into_string()
                .map_err(|_| "Expected Unicode arguments".to_string())
        })
        .collect();
    match args
        .and_then(|args| run(&args))
        .and_then(|out| writeln!(io::stdout().lock(), "{out}").map_err(|e| e.to_string()))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("phone-app: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!(
                "phone-app-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn cli(args: &[&str]) -> Result<String, String> {
        run(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn starter_roundtrips_as_one_catalog_entry() {
        let root = Scratch::new();
        cli(&["new", "my_app", root.0.to_str().unwrap()]).unwrap();
        let dir = root.0.join("my_app");
        let path = dir.to_str().unwrap();
        cli(&["check", path]).unwrap();
        let raw = cli(&["submit", path, "Nova", "3", "The \"new\" app"]).unwrap();
        let app: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(app["id"], "my_app");
        assert_eq!(app["version"], 3);
        assert!(validate_package(&app));
        let file = root.0.join("apps.json");
        fs::write(&file, json!({"schema":1,"apps":[app]}).to_string()).unwrap();
        cli(&["check-catalog", file.to_str().unwrap()]).unwrap();
        fs::write(&file, json!({"schema":1,"apps":[app,app]}).to_string()).unwrap();
        assert!(cli(&["check-catalog", file.to_str().unwrap()]).is_err());
    }

    #[test]
    fn invalid_slug_never_creates_the_root() {
        let root = Scratch::new();
        let missing = root.0.join("missing");
        for id in ["../bad", "bad/name", "app_store", "phonesdk", "A"] {
            assert!(scaffold(&missing, id).is_err());
            assert!(!missing.exists());
        }
    }

    #[test]
    fn existing_work_is_untouched() {
        let root = Scratch::new();
        let dir = root.0.join("demo");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("name.txt"), "Mine").unwrap();
        assert!(scaffold(&root.0, "demo").is_err());
        assert_eq!(fs::read_to_string(dir.join("name.txt")).unwrap(), "Mine");
        assert!(!dir.join("layout.json").exists());
    }

    #[test]
    fn invalid_metadata_and_routes_are_rejected() {
        let root = Scratch::new();
        scaffold(&root.0, "demo").unwrap();
        let dir = root.0.join("demo");
        assert!(package(&dir, "Tester", 0, "Summary").is_err());
        assert!(package(&dir, "Tester", 1, &"x".repeat(65)).is_err());
        fs::write(dir.join("actions.json"), r#"[{"kind":"page","to":[90,0]}]"#).unwrap();
        assert!(package(&dir, "Tester", 1, "Summary").is_err());
    }
}
