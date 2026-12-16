use std::io::{Cursor, Read};

use bollard::container::DownloadFromContainerOptions;
use bollard::errors::Error as BollardError;
use bollard::Docker;
use futures_util::StreamExt;
use tar::{Archive, EntryType};

const MAX_SYMLINK_HOPS: usize = 4;

/// Outcome of attempting to read a target path from a running container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeReadOutcome {
    /// Target regular file was read successfully.
    Found(Vec<u8>),
    /// Target path does not exist inside the container.
    Missing,
    /// Target could not be inspected reliably (permission error, symlink, directory, or API error).
    Unavailable { reason: String },
}

enum TarExtraction {
    Outcome(RuntimeReadOutcome),
    Symlink(String),
}

/// Reads a single file from a running container using Docker's `/containers/{id}/archive` API.
/// Follows up to `MAX_SYMLINK_HOPS` symlinks inside the container without invoking `docker exec`.
pub async fn read_container_file(
    docker: &Docker,
    container_id: &str,
    target_path: &str,
) -> RuntimeReadOutcome {
    let mut current_path = target_path.to_string();

    for _ in 0..=MAX_SYMLINK_HOPS {
        let options = DownloadFromContainerOptions {
            path: current_path.as_str(),
        };
        let mut stream = docker.download_from_container(container_id, Some(options));
        let mut tar_bytes = Vec::new();

        while let Some(chunk_result) = stream.next().await {
            match chunk_result {
                Ok(chunk) => tar_bytes.extend_from_slice(&chunk),
                Err(BollardError::DockerResponseServerError {
                    status_code: 404, ..
                }) => return RuntimeReadOutcome::Missing,
                Err(err) => {
                    return RuntimeReadOutcome::Unavailable {
                        reason: format!("docker archive read failed: {err}"),
                    };
                }
            }
        }

        drop(stream); // releases the borrow of current_path

        match extract_tar_or_symlink(&tar_bytes) {
            TarExtraction::Outcome(outcome) => return outcome,
            TarExtraction::Symlink(link_target) => {
                current_path = resolve_container_symlink(&current_path, &link_target);
            }
        }
    }

    RuntimeReadOutcome::Unavailable {
        reason: format!("exceeded {MAX_SYMLINK_HOPS} symlink hops while resolving '{target_path}'"),
    }
}

/// Resolves a POSIX symlink target relative to `current_path`'s parent directory.
pub fn resolve_container_symlink(current_path: &str, link_target: &str) -> String {
    let raw = if link_target.starts_with('/') {
        link_target.to_string()
    } else {
        let parent = current_path
            .rsplit_once('/')
            .map(|(p, _)| if p.is_empty() { "/" } else { p })
            .unwrap_or("/");
        if parent == "/" {
            format!("/{link_target}")
        } else {
            format!("{parent}/{link_target}")
        }
    };

    let mut stack: Vec<&str> = Vec::new();
    for segment in raw.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    format!("/{}", stack.join("/"))
}

/// Extracts the first regular file's bytes from a Docker archive tar stream.
pub fn extract_file_from_tar(tar_bytes: &[u8]) -> RuntimeReadOutcome {
    match extract_tar_or_symlink(tar_bytes) {
        TarExtraction::Outcome(outcome) => outcome,
        TarExtraction::Symlink(_) => RuntimeReadOutcome::Unavailable {
            reason: "target path is a symlink inside container; cannot verify bytes directly"
                .to_string(),
        },
    }
}

fn extract_tar_or_symlink(tar_bytes: &[u8]) -> TarExtraction {
    let mut archive = Archive::new(Cursor::new(tar_bytes));
    let mut entries = match archive.entries() {
        Ok(entries) => entries,
        Err(err) => {
            return TarExtraction::Outcome(RuntimeReadOutcome::Unavailable {
                reason: format!("failed to parse tar archive from container: {err}"),
            });
        }
    };

    let Some(entry_result) = entries.next() else {
        return TarExtraction::Outcome(RuntimeReadOutcome::Missing);
    };

    let mut entry = match entry_result {
        Ok(entry) => entry,
        Err(err) => {
            return TarExtraction::Outcome(RuntimeReadOutcome::Unavailable {
                reason: format!("failed to read tar entry from container: {err}"),
            });
        }
    };

    let entry_type = entry.header().entry_type();
    if entry_type == EntryType::Symlink {
        if let Ok(Some(link_name)) = entry.link_name() {
            return TarExtraction::Symlink(link_name.to_string_lossy().into_owned());
        }
        return TarExtraction::Outcome(RuntimeReadOutcome::Unavailable {
            reason: "target path is a symlink with an unreadable target".to_string(),
        });
    }
    if entry_type == EntryType::Link {
        return TarExtraction::Outcome(RuntimeReadOutcome::Unavailable {
            reason: "target path is a hard link inside container; cannot verify bytes directly"
                .to_string(),
        });
    }
    if entry_type == EntryType::Directory {
        return TarExtraction::Outcome(RuntimeReadOutcome::Unavailable {
            reason: "target path is a directory inside container, expected a file".to_string(),
        });
    }
    if entry_type != EntryType::Regular && entry_type != EntryType::Continuous {
        return TarExtraction::Outcome(RuntimeReadOutcome::Unavailable {
            reason: format!("unexpected tar entry type: {entry_type:?}"),
        });
    }

    let mut content = Vec::new();
    if let Err(err) = entry.read_to_end(&mut content) {
        return TarExtraction::Outcome(RuntimeReadOutcome::Unavailable {
            reason: format!("failed to read target file bytes from tar stream: {err}"),
        });
    }

    TarExtraction::Outcome(RuntimeReadOutcome::Found(content))
}
