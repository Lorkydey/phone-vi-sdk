//! All runtime data is local to this host, beside the installed DLL.
use std::path::Path;

pub(crate) fn prepare(dir: &Path) -> std::io::Result<()> {
    for name in ["logs", "apps"] {
        std::fs::create_dir_all(dir.join(name))?;
    }
    Ok(())
}
