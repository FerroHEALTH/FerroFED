// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! What a form does with one secret: keeps it, sets it by a value or a file,
//! or clears it.
//!
//! The value goes to the gateway once, which writes it to a file of its own,
//! and is never read back. No specification governs the console: our own
//! design.

use ferrofed_operator_api::resource::SecretChange;
use ferrohealth_secret::secret::WriteOnly;

/// The trimmed text of `field`, empty for none.
#[must_use]
pub fn text(field: Option<&String>) -> &str {
    field.map_or("", |value| value.trim())
}

/// Why a form cannot be saved: it does not say what to save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsaveable;

/// One secret of a form, as its fields name it.
#[derive(Clone, Copy)]
pub struct Secret<'a> {
    /// What happens to it: `keep`, `value`, `file` or `clear`.
    pub mode: &'a str,
    /// Its value, for `value`.
    pub value: &'a str,
    /// The absolute path of the file it is read from, for `file`.
    pub file: &'a str,
}

impl std::fmt::Debug for Secret<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // NOTE: no specification governs this: our own design; a secret is written
        // once and never read back, so what it is shows but no value.
        formatter
            .debug_struct("Secret")
            .field("mode", &self.mode)
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

impl Secret<'_> {
    /// The change to the secret `key`, `None` to keep it as it is; `held`
    /// says whether it is set now and `required` whether it has to be.
    ///
    /// # Errors
    /// Returns [`Unsaveable`] for a mode that is none of the four, an empty
    /// value, a file that is no absolute path, and a required secret that
    /// would be left unset.
    pub fn change(
        self,
        key: &str,
        held: bool,
        required: bool,
    ) -> Result<Option<SecretChange>, Unsaveable> {
        let change = |value, file, clear| SecretChange {
            key: key.to_owned(),
            value,
            file,
            clear,
        };
        match self.mode {
            "keep" if held || !required => Ok(None),
            "value" if !self.value.is_empty() => {
                Ok(Some(change(Some(WriteOnly::new(self.value)), None, false)))
            }
            "file" if std::path::Path::new(self.file).is_absolute() => {
                Ok(Some(change(None, Some(self.file.to_owned()), false)))
            }
            "clear" if !required => Ok(held.then(|| change(None, None, true))),
            _ => Err(Unsaveable),
        }
    }
}
