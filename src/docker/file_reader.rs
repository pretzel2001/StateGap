use std::io::{Cursor, Read};

use bollard::container::DownloadFromContainerOptions;
use bollard::errors::Error as BollardError;
use bollard::Docker;
use futures_util::StreamExt;
use tar::{Archive, EntryType};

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

/// Reads a single file from a running container using Docker's `/containers/{id}/archive` API.
/// Never invokes `docker exec` or any shell inside the container.
pub async fn read_container_file(
    docker: &Docker,
    container_id: &str,
    target_path: &str,
) -> RuntimeReadOutcome {
    let options = DownloadFromContainerOptions { path: target_path };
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

    extract_file_from_tar(&tar_bytes)
}

/// Extracts the first regular file's bytes from a Docker archive tar stream.
pub fn extract_file_from_tar(tar_bytes: &[u8]) -> RuntimeReadOutcome {
    let mut archive = Archive::new(Cursor::new(tar_bytes));
    let mut entries = match archive.entries() {
        Ok(entries) => entries,
        Err(err) => {
            return RuntimeReadOutcome::Unavailable {
                reason: format!("failed to parse tar archive from container: {err}"),
            };
        }
    };

    let Some(entry_result) = entries.next() else {
        return RuntimeReadOutcome::Missing;
    };

    let mut entry = match entry_result {
        Ok(entry) => entry,
        Err(err) => {
            return RuntimeReadOutcome::Unavailable {
                reason: format!("failed to read tar entry from container: {err}"),
            };
        }
    };

    let entry_type = entry.header().entry_type();
    if entry_type == EntryType::Symlink || entry_type == EntryType::Link {
        return RuntimeReadOutcome::Unavailable {
            reason: "target path is a symlink inside container; cannot verify bytes directly"
                .to_string(),
        };
    }
    if entry_type == EntryType::Directory {
        return RuntimeReadOutcome::Unavailable {
            reason: "target path is a directory inside container, expected a file".to_string(),
        };
    }
    if entry_type != EntryType::Regular && entry_type != EntryType::Continuous {
        return RuntimeReadOutcome::Unavailable {
            reason: format!("unexpected tar entry type: {entry_type:?}"),
        };
    }

    let mut content = Vec::new();
    if let Err(err) = entry.read_to_end(&mut content) {
        return RuntimeReadOutcome::Unavailable {
            reason: format!("failed to read target file bytes from tar stream: {err}"),
        };
    }

    RuntimeReadOutcome::Found(content)
}
