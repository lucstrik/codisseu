//! User-authored SQL files. Their folders belong to the active Database scope.
use crate::remote::ConsoleRename;
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

const FILE_LIMIT: usize = 256;
const DIRECTORY_ENTRY_LIMIT: usize = 1024;
const TEMPLATE_BYTES: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseFileKind {
    Scratch,
    Template,
}

impl DatabaseFileKind {
    fn directory(self, profile: &Path) -> PathBuf {
        root(profile).join(match self {
            Self::Scratch => "scratches",
            Self::Template => "sql-templates",
        })
    }

    fn filename_prefix(self) -> &'static str {
        match self {
            Self::Scratch => "scratch",
            Self::Template => "template",
        }
    }
}

pub(super) fn root(profile: &Path) -> PathBuf {
    profile.with_extension("files")
}

pub(super) fn lock(profile: &Path) -> Result<crate::remote_scope::MetadataLock, String> {
    let parent = profile.parent().ok_or("Cadastro sem diretório")?;
    regular_directory(parent, true)?;
    crate::remote_scope::MetadataLock::acquire(&profile.with_extension("database-files.guard"))
}

fn regular_directory(path: &Path, create: bool) -> Result<bool, String> {
    let ancestors: Vec<_> = path.ancestors().collect();
    for ancestor in ancestors.into_iter().rev() {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => (),
            Err(error) if error.kind() == ErrorKind::NotFound && !create => return Ok(false),
            Err(error) if error.kind() == ErrorKind::NotFound => match fs::create_dir(ancestor) {
                Ok(()) => (),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    let metadata = fs::symlink_metadata(ancestor).map_err(|e| e.to_string())?;
                    if !metadata.is_dir() || metadata.file_type().is_symlink() {
                        return Err("Arquivos SQL exigem pastas sem links simbólicos".into());
                    }
                }
                Err(error) => return Err(error.to_string()),
            },
            Ok(_) => return Err("Arquivos SQL exigem pastas sem links simbólicos".into()),
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(true)
}

fn valid_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("sql"))
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| !name.starts_with('.') && !name.chars().any(char::is_control))
}

pub(super) fn list(profile: &Path) -> Result<BTreeMap<PathBuf, DatabaseFileKind>, String> {
    let mut files = BTreeMap::new();
    for kind in [DatabaseFileKind::Scratch, DatabaseFileKind::Template] {
        let directory = kind.directory(profile);
        if !regular_directory(&directory, false)? {
            continue;
        }
        for (count, entry) in fs::read_dir(&directory)
            .map_err(|e| e.to_string())?
            .enumerate()
        {
            if count >= DIRECTORY_ENTRY_LIMIT {
                return Err("Pasta de arquivos SQL excede o limite de entradas".into());
            }
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if valid_file(&path) && entry.file_type().map_err(|e| e.to_string())?.is_file() {
                files.insert(path, kind);
                if files.len() > FILE_LIMIT {
                    return Err("Limite de 256 arquivos SQL de trabalho e modelos".into());
                }
            }
        }
    }
    Ok(files)
}

fn kind_of(profile: &Path, path: &Path) -> Option<DatabaseFileKind> {
    if !valid_file(path) {
        return None;
    }
    [DatabaseFileKind::Scratch, DatabaseFileKind::Template]
        .into_iter()
        .find(|kind| {
            let directory = kind.directory(profile);
            path.parent() == Some(directory.as_path())
                && regular_directory(&directory, false).is_ok_and(|exists| exists)
                && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
        })
}

pub(super) fn restorable(profile: &Path, path: &Path) -> bool {
    kind_of(profile, path).is_some()
}

pub(super) fn create(
    profile: &Path,
    kind: DatabaseFileKind,
    source_template: Option<&Path>,
    files: &mut BTreeMap<PathBuf, DatabaseFileKind>,
) -> Result<PathBuf, String> {
    if files.len() >= FILE_LIMIT {
        return Err("Limite de 256 arquivos SQL de trabalho e modelos".into());
    }
    let contents = source_template
        .map(|source| template_text(profile, source))
        .transpose()?;
    let directory = kind.directory(profile);
    regular_directory(&directory, true)?;
    for number in 1..=10000 {
        let path = directory.join(format!("{}-{number}.sql", kind.filename_prefix()));
        match fs::File::create_new(&path) {
            Ok(mut output) => {
                if let Err(error) = contents
                    .as_deref()
                    .map_or(Ok(()), |text| output.write_all(text.as_bytes()))
                    .and_then(|()| output.sync_all())
                {
                    drop(output);
                    let _ = fs::remove_file(&path);
                    return Err(error.to_string());
                }
                files.insert(path.clone(), kind);
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("Não foi possível reservar um nome para o arquivo SQL".into())
}

fn template_text(profile: &Path, path: &Path) -> Result<String, String> {
    if kind_of(profile, path) != Some(DatabaseFileKind::Template) {
        return Err("Template SQL fora da biblioteca atual".into());
    }
    let mut text = String::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(TEMPLATE_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > TEMPLATE_BYTES {
        return Err("Template SQL excede o limite de 256 KiB".into());
    }
    Ok(text)
}

pub(super) fn rename(
    profile: &Path,
    source: &Path,
    name: &str,
    files: &mut BTreeMap<PathBuf, DatabaseFileKind>,
) -> Result<ConsoleRename, String> {
    let kind = kind_of(profile, source).ok_or("Arquivo SQL fora da biblioteca atual")?;
    let path = crate::console_files::target(source, name)?;
    let mut warning = None;
    if path != source {
        // Reserve the target without clobbering another window or external edit.
        fs::hard_link(source, &path)
            .map_err(|e| format!("Falha ao renomear o arquivo SQL: {e}"))?;
        files.insert(path.clone(), kind);
        if fs::remove_file(source).is_err() {
            warning = Some("Arquivo SQL renomeado. O nome anterior também foi preservado.".into());
        } else {
            files.remove(source);
        }
    }
    Ok(ConsoleRename {
        source: source.into(),
        path,
        warning,
    })
}

pub(super) fn delete(
    profile: &Path,
    path: &Path,
    files: &mut BTreeMap<PathBuf, DatabaseFileKind>,
) -> Result<(), String> {
    kind_of(profile, path).ok_or("Arquivo SQL fora da biblioteca atual")?;
    fs::remove_file(path).map_err(|e| e.to_string())?;
    files.remove(path);
    Ok(())
}
