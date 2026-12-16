//! In-place reload of the Linux MCP provider at a stdio request boundary.

use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::{Mode, OFlags, fcntl_setfl, open, openat};
use rustix::io::{Errno, fcntl_dupfd_cloexec};
use rustix::process::geteuid;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, Metadata};
use std::io::{self, BufReader, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

const PROBE_ARG: &str = "--telltales-mcp-reload-probe";
const PROBE_REPLY: &[u8; 23] = b"telltales-mcp-reload-v1";
const SELF_EXE: &str = "/proc/self/exe";

pub(crate) fn probe(args: &[OsString]) -> Option<u8> {
    if args.len() != 1 || args[0] != PROBE_ARG {
        return None;
    }
    let mut stdout = io::stdout().lock();
    Some(u8::from(
        stdout
            .write_all(PROBE_REPLY)
            .and_then(|()| stdout.flush())
            .is_err(),
    ))
}

#[derive(PartialEq)]
struct Image {
    device: u64,
    inode: u64,
}

impl Image {
    fn of(metadata: &Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        }
    }
}

#[derive(PartialEq)]
struct Revision {
    image: Image,
    changed: (i64, i64),
}

impl Revision {
    fn of(metadata: &Metadata) -> Self {
        Self {
            image: Image::of(metadata),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }
}

pub(super) struct Reload {
    path: PathBuf,
    directory: File,
    running: Image,
    rejected: Option<Revision>,
}

impl Reload {
    pub(super) fn start() -> Option<(Self, BufReader<File>)> {
        let running = Image::of(&fs::metadata(SELF_EXE).ok()?);
        let mut path = fs::read_link(SELF_EXE).ok()?;
        // Linux appends this suffix when an image is replaced before startup finishes.
        if let Some(original) = path.as_os_str().as_bytes().strip_suffix(b" (deleted)")
            && fs::symlink_metadata(&path)
                .ok()
                .is_none_or(|metadata| Image::of(&metadata) != running)
        {
            path = OsStr::from_bytes(original).into();
        }
        if !path.is_absolute() {
            return None;
        }
        let directory = File::from(
            open(
                path.parent()?,
                OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .ok()?,
        );
        let owner = geteuid().as_raw();
        let metadata = directory.metadata().ok()?;
        if (metadata.uid() != owner && metadata.uid() != 0) || metadata.mode() & 0o022 != 0 {
            return None;
        }
        let input = File::from(fcntl_dupfd_cloexec(io::stdin(), 3).ok()?);
        Some((
            Self {
                path,
                directory,
                running,
                rejected: None,
            },
            BufReader::new(input),
        ))
    }

    pub(super) fn before_request(&mut self, input: &BufReader<File>) {
        // Let the current image drain its read-ahead. The kernel retains unread
        // bytes and the original stdio descriptors across exec.
        if !input.buffer().is_empty() {
            return;
        }
        let mut events = [PollFd::new(input.get_ref(), PollFlags::IN)];
        loop {
            match poll(&mut events, None) {
                Ok(_) => break,
                Err(Errno::INTR) => continue,
                Err(_) => return,
            }
        }
        if events[0].revents().contains(PollFlags::IN) {
            self.try_reload();
        }
    }

    fn candidate(&self) -> Option<(OwnedFd, Revision)> {
        let fd = openat(
            &self.directory,
            self.path.file_name()?,
            OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .ok()?;
        let file = File::from(fd);
        let metadata = file.metadata().ok()?;
        if !metadata.is_file()
            || metadata.uid() != geteuid().as_raw()
            || metadata.mode() & 0o7022 != 0
            || metadata.mode() & 0o100 == 0
        {
            return None;
        }
        Some((file.into(), Revision::of(&metadata)))
    }

    fn try_reload(&mut self) {
        let Some((candidate, revision)) = self.candidate() else {
            return;
        };
        if revision.image == self.running
            || self.rejected.as_ref() == Some(&revision)
            || crate::inventory::workers_running()
        {
            return;
        }

        // Validate and execute the same open file even if its directory entry changes.
        let image = format!("/proc/self/fd/{}", candidate.as_raw_fd());
        if supports_reload(&image)
            && self
                .candidate()
                .is_some_and(|(_, current)| current == revision)
        {
            let _ = Command::new(image).arg0(&self.path).arg("codex-mcp").exec();
        }
        self.rejected = Some(revision);
    }
}

fn supports_reload(image: &str) -> bool {
    let Ok(mut child) = Command::new(image)
        .arg(PROBE_ARG)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    match child.wait_timeout(Duration::from_millis(250)) {
        Ok(Some(status)) if status.success() => {}
        Ok(Some(_)) => return false,
        Ok(None) | Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
    }
    let Some(output) = child.stdout.take() else {
        return false;
    };
    let limit = PROBE_REPLY.len() + 1;
    let mut reply = Vec::with_capacity(limit);
    // A descendant of a failed probe may still hold the pipe open.
    fcntl_setfl(&output, OFlags::NONBLOCK).is_ok()
        && output.take(limit as u64).read_to_end(&mut reply).is_ok()
        && reply == PROBE_REPLY
}
