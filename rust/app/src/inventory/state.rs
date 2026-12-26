//! Profile-owned inventory preferences and project cache locations.
use sha2::{Digest, Sha256};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use toml_edit::DocumentMut;

const STATE_DIR: &str = "telltales-inventory-auto";
const TRUST_LIMIT: u64 = 1024 * 1024;

struct Profile {
    home: PathBuf,
    directory: PathBuf,
}

impl Profile {
    fn open(home: &Path, project: Option<&Path>, create: bool) -> io::Result<Self> {
        let invalid_home =
            || io::Error::other("CODEX_HOME must be absolute and outside the project");
        if !home.is_absolute() || project.is_some_and(|project| home.starts_with(project)) {
            return Err(invalid_home());
        }
        let home = match home.canonicalize() {
            Err(err) if create && err.kind() == io::ErrorKind::NotFound => {
                // Resolve the nearest existing parent before creating a missing profile.
                if home.components().any(|part| part == Component::ParentDir) {
                    return Err(invalid_home());
                }
                for parent in home.ancestors().skip(1) {
                    if let Ok(canonical) = parent.canonicalize() {
                        if project.is_some_and(|project| canonical.starts_with(project)) {
                            return Err(invalid_home());
                        }
                        break;
                    }
                }
                private_directory().recursive(true).create(home)?;
                home.canonicalize()?
            }
            other => other?,
        };
        if project.is_some_and(|project| home.starts_with(project)) {
            return Err(invalid_home());
        }
        let directory = home.join(STATE_DIR);
        if create {
            match private_directory().create(&directory) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err),
            }
        }
        let metadata = directory.symlink_metadata()?;
        if !metadata.is_dir() || !private(&metadata) {
            return Err(io::Error::other(
                "automatic inventory state directory must be private",
            ));
        }
        Ok(Self { home, directory })
    }

    fn global(&self) -> PathBuf {
        self.directory.join("global.enabled")
    }
}

fn private_directory() -> DirBuilder {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
}

#[cfg(unix)]
fn private(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.uid() == rustix::process::geteuid().as_raw() && metadata.mode() & 0o077 == 0
}

#[cfg(not(unix))]
fn private(_: &fs::Metadata) -> bool {
    true // The state directory inherits the user profile's access controls.
}

#[cfg(unix)]
pub(super) fn owned_file(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.uid() == rustix::process::geteuid().as_raw()
        && metadata.mode() & 0o002 == 0
        && (metadata.mode() & 0o020 == 0 || metadata.gid() == rustix::process::getegid().as_raw())
}

#[cfg(not(unix))]
pub(super) fn owned_file(_: &fs::Metadata) -> bool {
    true
}

fn private_file(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = path.symlink_metadata()?;
    if metadata.is_file() && private(&metadata) {
        return Ok(metadata);
    }
    Err(io::Error::other(
        "automatic inventory state file must be private",
    ))
}

fn set_marker(path: &Path, enabled: bool) -> io::Result<()> {
    let directory = path.parent().expect("inventory state path has a parent");
    if enabled {
        let staged = tempfile::NamedTempFile::new_in(directory)?;
        staged.as_file().sync_all()?;
        staged.persist(path)?;
    } else {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err),
        }
    }
    #[cfg(unix)]
    File::open(directory)?.sync_all()?;
    Ok(())
}

fn marker_exists(path: &Path) -> io::Result<bool> {
    match private_file(path) {
        Ok(file) if file.len() == 0 => Ok(true),
        Ok(_) => Err(io::Error::other("invalid inventory state marker")),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err),
    }
}

pub(super) fn codex_home() -> Result<PathBuf, String> {
    std::env::var_os("CODEX_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".codex")))
        .ok_or_else(|| "Codex home directory unavailable".into())
}

pub(super) fn set_global(enabled: bool) -> Result<(), String> {
    let home = codex_home()?;
    let result = Profile::open(&home, None, enabled)
        .and_then(|profile| set_marker(&profile.global(), enabled));
    state_result(&home, result, !enabled)
}

pub(super) fn set_project(project: &Path, preference: Option<Override>) -> Result<(), String> {
    let home = codex_home()?;
    let result = ProjectState::open_at(project, &home, preference.is_some())
        .and_then(|state| state.set(preference));
    state_result(&home, result, preference.is_none())
}

/// The project's own preference and the global default.
pub(super) fn preferences(project: &Path) -> (Option<bool>, bool) {
    let own = ProjectState::open(project)
        .and_then(|state| state.preference().ok())
        .flatten()
        .map(|preference| preference == Override::Local);
    let global = codex_home()
        .and_then(|home| Profile::open(&home, None, false).map_err(|err| err.to_string()))
        .is_ok_and(|profile| marker_exists(&profile.global()).unwrap_or(false));
    (own, global)
}

fn state_result(home: &Path, result: io::Result<()>, removing: bool) -> Result<(), String> {
    match result {
        Err(err) if removing && err.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other.map_err(|err| format!("{}: {err}", home.display())),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Override {
    Local,
    Disabled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Local,
    Global,
}

pub(super) struct ProjectState {
    profile: Profile,
    key: String,
}

impl ProjectState {
    pub(super) fn open(project: &Path) -> Option<Self> {
        Self::open_at(project, &codex_home().ok()?, false).ok()
    }

    fn open_at(project: &Path, home: &Path, create: bool) -> io::Result<Self> {
        let profile = Profile::open(home, Some(project), create)?;
        let key = format!(
            "{:x}",
            Sha256::digest(project.as_os_str().as_encoded_bytes())
        );
        Ok(Self { profile, key })
    }

    fn path(&self, extension: &str) -> PathBuf {
        self.profile
            .directory
            .join(format!("{}.{extension}", self.key))
    }

    fn preference(&self) -> io::Result<Option<Override>> {
        if marker_exists(&self.path("disabled"))? {
            return Ok(Some(Override::Disabled));
        }
        Ok(marker_exists(&self.path("enabled"))?.then_some(Override::Local))
    }

    fn set(&self, preference: Option<Override>) -> io::Result<()> {
        // Serialize configuration writes independently of slow inventory queries.
        let lock = lock_file(&self.path("preference.lock"))?;
        lock.lock()?;
        let enabled = self.path("enabled");
        let disabled = self.path("disabled");
        if preference == Some(Override::Disabled) {
            set_marker(&disabled, true)?;
            return set_marker(&enabled, false);
        }
        set_marker(&enabled, preference == Some(Override::Local))?;
        set_marker(&disabled, false)
    }

    pub(super) fn explicit_local(&self) -> bool {
        self.preference().ok().flatten() == Some(Override::Local)
    }

    pub(super) fn mode(&self, project: &Path) -> Option<Mode> {
        match self.preference().ok()? {
            Some(Override::Local) => Some(Mode::Local),
            Some(Override::Disabled) => None,
            None if marker_exists(&self.profile.global()).unwrap_or(false)
                && trusted(&self.profile.home, project) =>
            {
                Some(Mode::Global)
            }
            None => None,
        }
    }

    pub(super) fn cache(&self) -> PathBuf {
        self.path("json")
    }

    pub(super) fn read_cache(&self) -> Option<serde_json::Value> {
        let path = self.cache();
        private_file(&path).ok()?;
        super::read_snapshot(&path)
    }

    pub(super) fn lock_file(&self) -> io::Result<File> {
        lock_file(&self.path("lock"))
    }
}

fn lock_file(path: &Path) -> io::Result<File> {
    match private_file(path) {
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

#[derive(Default)]
struct Trust {
    path: PathBuf,
    modified: Option<SystemTime>,
    size: u64,
    projects: Option<DocumentMut>,
}

static TRUST: Mutex<Option<Trust>> = Mutex::new(None);

fn trusted(home: &Path, project: &Path) -> bool {
    let path = home.join("config.toml");
    let Ok(file) = path.symlink_metadata() else {
        return false;
    };
    // Trust comes from the profile's actual file. A checkout or a symlink to
    // one cannot provide this authorization.
    if !file.is_file() || file.len() > TRUST_LIMIT || !owned_file(&file) {
        return false;
    }
    let Ok(mut cached) = TRUST.lock() else {
        return false;
    };
    let modified = file.modified().ok();
    let state = cached.get_or_insert_with(Trust::default);
    if modified.is_none()
        || state.path != path
        || state.modified != modified
        || state.size != file.len()
    {
        let projects = File::open(&path).ok().and_then(|file| {
            let mut toml = String::new();
            file.take(TRUST_LIMIT + 1).read_to_string(&mut toml).ok()?;
            if toml.len() as u64 > TRUST_LIMIT {
                return None;
            }
            toml.parse::<DocumentMut>().ok()
        });
        *state = Trust {
            path,
            modified,
            size: file.len(),
            projects,
        };
    }
    let Some(projects) = state
        .projects
        .as_ref()
        .and_then(|config| config.get("projects"))
        .and_then(|projects| projects.as_table_like())
    else {
        return false;
    };
    project.ancestors().find_map(|ancestor| {
        let path = ancestor.to_str()?;
        let entry = projects.get(path);
        // Windows canonicalization uses verbatim paths while Codex can store
        // ordinary drive or UNC paths as project keys.
        #[cfg(windows)]
        let entry = entry.or_else(|| {
            if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
                projects.get(&format!(r"\\{unc}"))
            } else {
                let ordinary = path.strip_prefix(r"\\?\")?;
                projects
                    .get(ordinary)
                    .filter(|_| Path::new(ordinary).is_absolute())
            }
        });
        let entry = entry?.as_table_like()?;
        entry.get("trust_level")?.as_str()
    }) == Some("trusted")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn canonical_windows_paths_match_codex_trust_keys() {
        let sandbox = tempfile::tempdir().unwrap();
        fs::write(
            sandbox.path().join("config.toml"),
            r"
[projects.'C:\work']
trust_level = 'trusted'
[projects.'C:\work\blocked']
trust_level = 'untrusted'
[projects.'\\server\share\work']
trust_level = 'trusted'
",
        )
        .unwrap();
        for project in [r"\\?\C:\work\allowed", r"\\?\UNC\server\share\work"] {
            assert!(trusted(sandbox.path(), Path::new(project)));
        }
        assert!(!trusted(
            sandbox.path(),
            Path::new(r"\\?\C:\work\blocked\child")
        ));
    }

    #[test]
    fn explicit_opt_in_is_private_and_specific_to_one_project() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().canonicalize().unwrap();
        let home = root.join("home");
        let project = root.join("project");
        let other = root.join("other");
        for directory in [&home, &project, &other] {
            fs::create_dir(directory).unwrap();
        }
        assert!(ProjectState::open_at(&project, &project, true).is_err());
        assert!(ProjectState::open_at(&project, Path::new(".codex"), true).is_err());
        let state = ProjectState::open_at(&project, &home, true).unwrap();
        let other = ProjectState::open_at(&other, &home, false).unwrap();
        state.set(Some(Override::Local)).unwrap();
        assert!(state.explicit_local());
        assert!(!other.explicit_local());
        state.set(Some(Override::Disabled)).unwrap();
        assert!(!state.explicit_local());
        assert!(!state.path("enabled").exists());
        state.set(None).unwrap();
        assert!(state.preference().unwrap().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn profile_state_rejects_symlink_markers_and_public_directories() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let sandbox = tempfile::tempdir().unwrap();
        let home = sandbox.path().canonicalize().unwrap();
        let project = home.join("project");
        fs::create_dir(&project).unwrap();
        let state = ProjectState::open_at(&project, &home, true).unwrap();
        let outside = tempfile::NamedTempFile::new_in(&home).unwrap();
        symlink(outside.path(), state.path("enabled")).unwrap();
        assert!(!state.explicit_local());
        state.set(Some(Override::Local)).unwrap();
        assert!(state.explicit_local());
        fs::set_permissions(&state.profile.directory, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(ProjectState::open_at(&project, &home, false).is_err());
    }
}
