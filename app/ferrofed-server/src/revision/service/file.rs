// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Recording the configuration file as a revision, with the resources the
//! operator console owns carried over from the running revision. No
//! specification governs this: our own design.

use std::sync::PoisonError;

use ferrofed_operator_api::resource::Resource;
use ferrofed_operator_api::revision::{Author, Current, Origin, Outcome, Revision};
use jiff::Timestamp;

use super::{
    APPLIED, Booted, FILE_ATTEMPTS, REFUSED, Refused, RevisionError, Revisions, SAVED, Stale,
    held_table, pending, shown,
};
use ferrofed_operator_api::revision::RevisionId;

use crate::config::error::Error;
use crate::config::settings::Settings;
use crate::config::tree::{console_keys, split, with_console_of, without_console};
use crate::reload::log::{FileLoaded, FileRevision, LogError, RevisionLog};
use crate::revision::resources::{remove, set, value_at};
use crate::revision::{Draft, Saved, Swapped};

impl Revisions {
    /// Records the configuration the file gave, `tree`, as a revision when
    /// it differs from the newest one the file gave that ran, and returns the
    /// configuration to run: the file's when it changed, and the running
    /// revision's beside the file's core when it did not.
    ///
    /// The revision is not marked running here: a start or a reload marks
    /// it once the gateway runs it ([`Revisions::file_applied`]), so one
    /// they refuse never becomes the revision every replica follows
    /// ([`RevisionLog::file_refused`]).
    ///
    /// A changed file's revision carries the resources the operator console
    /// owns over from the running revision ([`with_console_of`]), so a
    /// console member, credential or binding section survives a reload of
    /// the file. A member the file now provides too is the file's, and the
    /// registry names the console's copy as shadowed; a credential or a
    /// binding section the file now provides is the file's, and the
    /// console's copy is left out of the file's revision, logged by its
    /// table. A running revision that awaits its confirmation when the file
    /// changed is rolled back first. The core is taken from `tree` for every
    /// later revision.
    ///
    /// # Errors
    ///
    /// [`RevisionError::Refused`] when the file's configuration, or the
    /// running revision beside the file's core, is refused, and the store's
    /// errors.
    #[expect(
        clippy::same_name_method,
        reason = "the inherent method is the type's own API, and the trait implementation forwards to it so a caller can hold the type behind the trait"
    )]
    pub fn file_loaded(&self, tree: &toml::Table) -> Result<FileLoaded, RevisionError> {
        let (core, rest) = split(tree);
        *self.core.lock().unwrap_or_else(PoisonError::into_inner) = core;
        let text =
            toml::to_string(&rest).map_err(|source| Refused::from(Error::assemble(source)))?;
        let _serial = self.serial.lock().unwrap_or_else(PoisonError::into_inner);
        for _ in 0..FILE_ATTEMPTS {
            let history = self.store.history()?;
            let current = self.store.current()?;
            let newest_file = history
                .iter()
                .rev()
                .find(|revision| revision.origin == Origin::File);
            // NOTE: no specification governs this: our own design; a file revision numbered past
            // the mark never ran, as a reload refused it, so the same file is recorded again.
            let unchanged = match (newest_file, &current) {
                (Some(revision), Some(mark)) if revision.id <= mark.revision => {
                    file_part(revision)? == rest
                }
                _ => false,
            };
            if unchanged && let Some(current) = &current {
                let running = self
                    .store
                    .revision(current.revision)?
                    .ok_or(RevisionError::Unknown(current.revision))?;
                return Ok(FileLoaded {
                    settings: self.validate(&running.toml)?.1,
                    file: FileRevision {
                        revision: running.id,
                        recorded: false,
                        previous: Some(running.id),
                    },
                });
            }
            if let Some(mark) = &current
                && mark.awaiting.is_some()
            {
                let reason = format!(
                    "the configuration file changed while revision {} awaited its confirmation",
                    mark.revision
                );
                self.unconfirmed_back(mark, reason)?;
                continue;
            }
            let (toml, settings, console) = self.carried(&rest, current.as_ref(), &text)?;
            let head = history.last().map(|revision| revision.id);
            let draft = Draft {
                origin: Origin::File,
                restores: None,
                author: Author::File,
                at: Timestamp::now(),
                reason: String::from("the configuration file was loaded"),
                toml,
                console,
            };
            let revision = match self.store.save(head, draft)? {
                Saved::Stored(revision) => revision,
                Saved::Stale { .. } => continue,
                Saved::Exhausted => return Err(RevisionError::Exhausted),
            };
            let running = current.map(|current| current.revision);
            tracing::info!(
                target: crate::security::TARGET,
                event = SAVED,
                revision = %revision.id,
                origin = "file",
                "the configuration file was recorded as a revision"
            );
            let file = FileRevision {
                revision: revision.id,
                recorded: true,
                previous: running,
            };
            return Ok(FileLoaded { settings, file });
        }
        Err(Stale::Current {
            expected: None,
            current: self.store.current()?.map(|current| current.revision),
        }
        .into())
    }

    /// Records that a start or a reload of the file applied `file`, leaving
    /// `needs_restart` for the next start: a revision the load recorded is
    /// marked running from the mark the load read, pending a restart when
    /// anything waits for one, as an applied revision's is.
    ///
    /// # Errors
    ///
    /// The store's errors.
    #[expect(
        clippy::same_name_method,
        reason = "the inherent method is the type's own API, and the trait implementation forwards to it so a caller can hold the type behind the trait"
    )]
    pub fn file_applied(
        &self,
        file: FileRevision,
        needs_restart: &[&'static str],
    ) -> Result<(), RevisionError> {
        if !file.recorded {
            return Ok(());
        }
        let _serial = self.serial.lock().unwrap_or_else(PoisonError::into_inner);
        match self
            .store
            .swap_current(file.previous, &mark(file, needs_restart))?
        {
            Swapped::Swapped => tracing::info!(
                target: crate::security::TARGET,
                event = APPLIED,
                revision = %file.revision,
                origin = "file",
                "the configuration file's revision was applied by a reload"
            ),
            Swapped::Stale { current } => tracing::warn!(
                revision = %file.revision,
                current = shown(current),
                "the running revision moved before the file's revision was marked running"
            ),
        }
        Ok(())
    }

    /// Checks the file's configuration `rest`, written as `text`, with the
    /// resources the operator console owns carried over from the running
    /// revision `current`, and returns it as [`Revisions::validate`] does,
    /// with the credentials and binding sections carried over.
    ///
    /// When the console's resources are refused beside the file's, as when
    /// the file drops the registry document they join, the file's
    /// configuration is checked alone and the resources left out are logged
    /// by key: the revision before it keeps them.
    fn carried(
        &self,
        rest: &toml::Table,
        current: Option<&Current>,
        text: &str,
    ) -> Result<(String, Settings, Vec<Resource>), RevisionError> {
        let running = match current {
            Some(mark) => self.store.revision(mark.revision)?,
            None => None,
        };
        let Some(running) = running else {
            let (written, settings) = self.validate(text)?;
            return Ok((written, settings, Vec::new()));
        };
        let running_table = held_table(&running)?;
        let mut carried = with_console_of(rest, &running_table);
        let mut console = Vec::new();
        for resource in &running.console {
            if value_at(rest, resource).is_some() {
                tracing::warn!(
                    resource = %resource,
                    revision = %running.id,
                    "the configuration file now provides a resource the console held; the file's runs, and the console's copy is left out of the file's revision"
                );
            } else if let Some(value) = value_at(&running_table, resource) {
                set(&mut carried, resource, value.clone());
                console.push(resource.clone());
            }
        }
        if carried == *rest {
            let (written, settings) = self.validate(text)?;
            return Ok((written, settings, Vec::new()));
        }
        let written =
            toml::to_string(&carried).map_err(|source| Refused::from(Error::assemble(source)))?;
        match self.validate(&written) {
            Ok((written, settings)) => Ok((written, settings, console)),
            Err(refused) => {
                let keys: Vec<String> = console_keys(&carried)
                    .into_iter()
                    .chain(console.iter().map(ToString::to_string))
                    .collect();
                tracing::warn!(
                    keys = keys.join(","),
                    revision = %running.id,
                    error = crate::chain(&refused),
                    "the console's resources are refused beside the file's configuration and left out of its revision; the running revision still holds them"
                );
                let (written, settings) = self.validate(text)?;
                Ok((written, settings, Vec::new()))
            }
        }
    }
}

impl RevisionLog for Revisions {
    fn running(&self) -> Option<RevisionId> {
        self.replica().running
    }

    fn file_loaded(&self, tree: &toml::Table) -> Result<FileLoaded, LogError> {
        Self::file_loaded(self, tree).map_err(LogError::new)
    }

    fn file_applied(
        &self,
        file: FileRevision,
        needs_restart: &[&'static str],
    ) -> Result<(), LogError> {
        Self::file_applied(self, file, needs_restart).map_err(LogError::new)
    }

    fn file_refused(&self, file: FileRevision, class: &str, reason: &str) {
        refused(file, class, reason);
    }

    fn ran(&self, id: RevisionId) {
        Self::ran(self, id);
    }

    fn held(&self, id: RevisionId) -> Result<toml::Table, LogError> {
        self.store
            .revision(id)
            .map_err(RevisionError::from)
            .and_then(|revision| revision.ok_or(RevisionError::Unknown(id)))
            .and_then(|revision| held_table(&revision))
            .map_err(LogError::new)
    }
}

/// The mark of `file` applied by the file, pending a restart for
/// `needs_restart` when any setting waits for one.
fn mark(file: FileRevision, needs_restart: &[&'static str]) -> Current {
    pending(
        Current {
            revision: file.revision,
            previous: file.previous,
            outcome: Outcome::Applied,
            needs_restart: Vec::new(),
            applied_by: Author::File,
            applied_at: Timestamp::now(),
            awaiting: None,
            confirmed: None,
        },
        needs_restart,
    )
}

/// Records that a start or a reload refused `file`, for the failure of class
/// `class` that `reason` states: the running mark stays where the load read
/// it, so no replica follows it. `reason` is a fixed text that carries no
/// value.
fn refused(file: FileRevision, class: &str, reason: &str) {
    if !file.recorded {
        return;
    }
    tracing::warn!(
        target: crate::security::TARGET,
        event = REFUSED,
        revision = %file.revision,
        origin = "file",
        class,
        reason,
        current = shown(file.previous),
        "the configuration file's revision was refused, and the running revision stays"
    );
}

impl Booted {
    /// Records that the gateway started on the file's revision, marking a
    /// revision the load recorded running.
    ///
    /// # Errors
    ///
    /// The store's errors.
    pub fn started(&self) -> Result<(), RevisionError> {
        self.revisions.file_applied(self.file, &[])
    }

    /// Records that the start refused the file's revision, for the failure
    /// of class `class` that `reason` states; the mark stays.
    pub fn refused(&self, class: &str, reason: &str) {
        refused(self.file, class, reason);
    }
}

/// The part of `revision`, one the file gave, that the file wrote: without
/// the members, credentials and binding sections the console owns in it.
fn file_part(revision: &Revision) -> Result<toml::Table, RevisionError> {
    let mut table = without_console(&held_table(revision)?);
    for resource in &revision.console {
        remove(&mut table, resource);
    }
    Ok(table)
}
