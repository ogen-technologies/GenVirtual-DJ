use super::*;
pub(super) fn walk(
    path: &Path,
    depth: u32,
    cancelled: &dyn Fn() -> bool,
    file: &mut impl FnMut(&Path) -> Result<()>,
) -> Result<()> {
    ensure!(!cancelled(), "Import annulé");
    ensure!(depth <= 32, "Profondeur d’import maximale atteinte");
    if path.is_file() {
        return file(path);
    }
    for entry in fs::read_dir(path)? {
        ensure!(!cancelled(), "Import annulé");
        let entry = entry?;
        let kind = entry.file_type()?;
        let p = entry.path();
        if kind.is_dir() {
            walk(&p, depth + 1, cancelled, file)?;
        } else if kind.is_file()
            && let Some(ext) = p.extension().and_then(|v| v.to_str())
            && matches!(
                ext.to_ascii_lowercase().as_str(),
                "wav" | "wave" | "mp3" | "flac"
            )
        {
            file(&p)?;
        }
    }
    Ok(())
}
