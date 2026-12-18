// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The FHIR package set a received document is validated against in full.
//!
//! It is the committed HL7 Europe Patient Summary package with the packages
//! of its dependency closure (#808), which a received patient summary is
//! held to. The same set holds the closure of the HL7 Europe Laboratory
//! Report 2.0.0 package a received laboratory report is held to (#1555):
//! the committed `hl7.fhir.eu.extensions.r4` 1.3.0 and the cached
//! `hl7.fhir.r4.core` 4.0.1, `hl7.terminology.r4` 7.1.0,
//! `hl7.fhir.uv.extensions.r4` 5.2.0, `hl7.fhir.uv.xver-r5.r4` 0.1.0 and
//! `hl7.fhir.eu.base` 2.0.0, the versions its manifest names, with theirs.
//! [`discharge_dependencies`] adds what the HL7 Europe Hospital Discharge
//! Report 1.0.0 package names beyond it (#1714): the committed
//! `hl7.fhir.uv.ips` 2.0.1 and `xtehr.eu.ehds.models` 1.0.0, and
//! `hl7.terminology.r4` 7.2.0 and 7.4.0 of the MyHealth@EU closure's cache.
//! [`imaging_dependencies`] adds what the HL7 Europe Imaging Report
//! 1.0.0-ballot package names beyond that (#1785): the committed
//! `hl7.fhir.eu.health-data-api` 1.0.0-ballot and `ihe.iti.mhd` 4.2.3, and
//! the packages `docs/specs/fhir-packages-imaging/PROVENANCE.md` pins.
//! [`ncp_api_dependencies`] adds what the MyHealth@EU `NCPeH` API 10.0.0-ci
//! package names beyond that (#1949, #2405, #2427): the committed
//! `ihe.rad.mado` 1.0.0 and `ihe.iti.mhd` 4.2.5 and the packages
//! `docs/specs/fhir-packages-ncp-api/PROVENANCE.md` pins.
//!
//! FerroBRIDGE's validator refuses a package set that lacks a package a
//! manifest names. The closure's committed packages sit under `docs/specs/`;
//! the rest are pinned by URL and sha256 in `scripts/vendor/fhir-packages.sh`
//! and kept in the ignored `.vendor-cache/fhir-packages/`. [`dependencies`]
//! reads those pins from `docs/specs/fhir-packages/PROVENANCE.md`, which the
//! script writes, and holds each cached package to its sha256, so a test
//! never reads a package other than the pinned one. A test fetches nothing:
//! a package the cache lacks fails it, naming the command that fills the
//! cache (#2240). No specification governs the harness: our own design.

use std::fmt;
use std::path::{Path, PathBuf};

use aws_lc_rs::digest::{SHA256, digest};

/// The repository root, relative to this crate's manifest.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The provenance that pins the cached packages.
const PROVENANCE: &str = "docs/specs/fhir-packages/PROVENANCE.md";

/// The cache directory the vendor script fetches the packages into.
const CACHE: &str = ".vendor-cache/fhir-packages";

/// The provenance that pins the cached packages of the MyHealth@EU closure,
/// which holds the terminology versions the discharge report closure names.
const MYHEALTH_PROVENANCE: &str = "docs/specs/fhir-packages-myhealth-eu/PROVENANCE.md";

/// The cache directory of the MyHealth@EU closure.
const MYHEALTH_CACHE: &str = ".vendor-cache/fhir-packages-myhealth-eu";

/// The provenance that pins the cached packages the imaging report closure
/// names beyond the discharge report's.
const IMAGING_PROVENANCE: &str = "docs/specs/fhir-packages-imaging/PROVENANCE.md";

/// The cache directory of the imaging report closure.
const IMAGING_CACHE: &str = ".vendor-cache/fhir-packages-imaging";

/// The committed packages the imaging report closure names beyond the
/// discharge report's.
const IMAGING_COMMITTED: [&str; 2] = [
    "docs/specs/eu-hl7-health-data-api/hl7.fhir.eu.health-data-api-1.0.0-ballot.tgz",
    "docs/specs/ihe-mhd/ihe.iti.mhd-4.2.3.tgz",
];

/// The provenance that pins the cached packages the `NCPeH` API closure names
/// beyond the imaging report's.
const NCP_API_PROVENANCE: &str = "docs/specs/fhir-packages-ncp-api/PROVENANCE.md";

/// The cache directory of the `NCPeH` API closure.
const NCP_API_CACHE: &str = ".vendor-cache/fhir-packages-ncp-api";

/// The committed packages the `NCPeH` API closure names beyond the imaging
/// report's.
const NCP_API_COMMITTED: [&str; 2] = [
    "docs/specs/ihe-mado/ihe.rad.mado-1.0.0.tgz",
    "docs/specs/ihe-mhd/ihe.iti.mhd-4.2.5.tgz",
];

/// The committed packages the discharge report closure names beyond the
/// Patient Summary's. The Xt-EHR models declare FHIR 5.0.0, so the
/// validator holds them unread and requires none of their dependencies.
const DISCHARGE_COMMITTED: [&str; 2] = [
    "docs/specs/hl7-ips/hl7.fhir.uv.ips-2.0.1.tgz",
    "docs/specs/eu-xtehr-models/xtehr.eu.ehds.models-1.0.0.tgz",
];

/// The committed packages of the closure besides the Patient Summary
/// itself: the versions its manifest and its dependencies' manifests name,
/// and the MyHealth@EU value sets its profiles bind.
const COMMITTED: [&str; 6] = [
    "docs/specs/eu-hl7-base/hl7.fhir.eu.base-2.0.1.tgz",
    "docs/specs/eu-hl7-extensions/hl7.fhir.eu.extensions.r4-1.3.0.tgz",
    "docs/specs/eu-hl7-extensions/hl7.fhir.eu.extensions.r4-1.3.1.tgz",
    "docs/specs/hl7-ips/hl7.fhir.uv.ips-2.0.0.tgz",
    "docs/specs/ihe-pharm-mpd/ihe.pharm.mpd.r4-1.0.0-comment-2.tgz",
    "docs/specs/ehdsi-mvc/myhealth.eu.fhir.mvc-package-9.1.0.tgz",
];

/// Why the package set could not be provided.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FhirPackagesError {
    /// A file could not be read or written.
    #[error("{} could not be read or written", path.display())]
    Io {
        /// The path.
        path: PathBuf,
        /// The I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The provenance names an artefact without its source or sha256.
    #[error("{} names {file} without its source or sha256", provenance.display())]
    Provenance {
        /// The provenance.
        provenance: PathBuf,
        /// The artefact.
        file: String,
    },
    /// A pinned package is not in the cache.
    #[error("{} is not in the cache; run `{FILL}` to fetch it", path.display())]
    Missing {
        /// The package's place in the cache.
        path: PathBuf,
    },
    /// A cached package does not carry its pinned sha256.
    #[error("{} has sha256 {got}, pinned {want}; run `{FILL}` again", path.display())]
    Digest {
        /// The package's place in the cache.
        path: PathBuf,
        /// The sha256 of the bytes cached.
        got: String,
        /// The pinned sha256.
        want: String,
    },
}

/// The command that fills the cache with every pinned package it lacks.
const FILL: &str = "PINNED_CACHE_ONLY=1 scripts/vendor/fhir-packages.sh";

/// One pinned package of the cache.
struct Pinned {
    file: String,
    sha256: String,
}

impl fmt::Debug for Pinned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pinned")
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

/// Returns the path of the committed HL7 Europe Patient Summary package, the
/// package whose profiles a patient summary is held to.
#[must_use]
pub fn patient_summary() -> PathBuf {
    Path::new(ROOT).join("docs/specs/eu-hl7-eps/hl7.fhir.eu.eps-1.0.0-ballot.tgz")
}

/// Returns every package of the Patient Summary's dependency closure, which
/// holds the Laboratory Report's too.
///
/// The closure holds the MyHealth@EU value sets its profiles bind, the
/// committed packages, and the cached ones, each held to its sha256.
///
/// # Errors
///
/// A [`FhirPackagesError`] for a provenance that does not read, a package
/// the cache lacks, and one whose bytes are not the pinned ones.
pub fn dependencies() -> Result<Vec<PathBuf>, FhirPackagesError> {
    let root = Path::new(ROOT);
    let mut paths: Vec<PathBuf> = COMMITTED.iter().map(|path| root.join(path)).collect();
    paths.extend(cached(PROVENANCE, CACHE)?);
    Ok(paths)
}

/// Returns every package of the HL7 Europe Hospital Discharge Report 1.0.0
/// package's dependency closure: the Patient Summary's, with the packages
/// the discharge report names beyond it.
///
/// # Errors
///
/// The errors of [`dependencies`].
pub fn discharge_dependencies() -> Result<Vec<PathBuf>, FhirPackagesError> {
    let root = Path::new(ROOT);
    let mut paths = dependencies()?;
    paths.extend(DISCHARGE_COMMITTED.iter().map(|path| root.join(path)));
    paths.extend(cached(MYHEALTH_PROVENANCE, MYHEALTH_CACHE)?);
    Ok(paths)
}

/// Returns the path of the committed HL7 Europe Imaging Report 1.0.0-ballot
/// package, the package whose profiles an imaging report is held to.
#[must_use]
pub fn imaging() -> PathBuf {
    Path::new(ROOT).join("docs/specs/eu-hl7-imaging/hl7.fhir.eu.imaging-1.0.0-ballot.tgz")
}

/// Returns every package of the HL7 Europe Imaging Report 1.0.0-ballot
/// package's dependency closure: the discharge report's, with the packages
/// the imaging report names beyond it.
///
/// # Errors
///
/// The errors of [`dependencies`].
pub fn imaging_dependencies() -> Result<Vec<PathBuf>, FhirPackagesError> {
    let root = Path::new(ROOT);
    let mut paths = discharge_dependencies()?;
    paths.extend(IMAGING_COMMITTED.iter().map(|path| root.join(path)));
    paths.extend(cached(IMAGING_PROVENANCE, IMAGING_CACHE)?);
    Ok(paths)
}

/// Returns the path of the committed MyHealth@EU `NCPeH` API 10.0.0-ci
/// package, whose `DocumentReference-minimal` a list entry is held to.
#[must_use]
pub fn ncp_api() -> PathBuf {
    Path::new(ROOT).join("docs/specs/ehdsi/myhealth.eu.fhir.ncp-api-10.0.0-ci.tgz")
}

/// Returns every package of the `NCPeH` API package's dependency closure: the
/// imaging report's, with `ihe.rad.mado` 1.0.0, `ihe.iti.mhd` 4.2.5 and the
/// packages they name beyond it.
///
/// # Errors
///
/// The errors of [`dependencies`].
pub fn ncp_api_dependencies() -> Result<Vec<PathBuf>, FhirPackagesError> {
    let mut paths = imaging_dependencies()?;
    let root = Path::new(ROOT);
    paths.extend(NCP_API_COMMITTED.iter().map(|path| root.join(path)));
    paths.extend(cached(NCP_API_PROVENANCE, NCP_API_CACHE)?);
    Ok(paths)
}

/// Returns the path of every package `provenance` pins in `cache`, under
/// the repository root, each held to its sha256.
fn cached(provenance: &str, cache: &str) -> Result<Vec<PathBuf>, FhirPackagesError> {
    let root = Path::new(ROOT);
    held(&root.join(provenance), &root.join(cache))
}

/// Returns the path of every package `provenance` pins in `cache`, each held
/// to its sha256.
fn held(provenance: &Path, cache: &Path) -> Result<Vec<PathBuf>, FhirPackagesError> {
    pins(provenance)?
        .iter()
        .map(|pinned| {
            let path = cache.join(&pinned.file);
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(FhirPackagesError::Missing { path });
                }
                Err(source) => return Err(FhirPackagesError::Io { path, source }),
            };
            let got = sha256_hex(&bytes);
            if got == pinned.sha256 {
                Ok(path)
            } else {
                Err(FhirPackagesError::Digest {
                    path,
                    got,
                    want: pinned.sha256.clone(),
                })
            }
        })
        .collect()
}

/// The lower-case hexadecimal sha256 of `bytes`.
fn sha256_hex(bytes: &[u8]) -> String {
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

/// The cached packages `provenance` pins, in its order.
fn pins(provenance: &Path) -> Result<Vec<Pinned>, FhirPackagesError> {
    let text = std::fs::read_to_string(provenance).map_err(|source| FhirPackagesError::Io {
        path: provenance.to_owned(),
        source,
    })?;
    let mut pins = Vec::new();
    let mut current: Option<(String, Option<String>, Option<String>)> = None;
    let mut finish = |entry: Option<(String, Option<String>, Option<String>)>| match entry {
        None => Ok(()),
        Some((file, Some(_url), Some(sha256))) => {
            pins.push(Pinned { file, sha256 });
            Ok(())
        }
        Some((file, _, _)) => Err(FhirPackagesError::Provenance {
            provenance: provenance.to_owned(),
            file,
        }),
    };
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("### `") {
            finish(current.take())?;
            let file = heading
                .split_once('`')
                .map_or(heading, |(file, _)| file)
                .to_owned();
            current = Some((file, None, None));
        } else if let Some((_, url, sha256)) = current.as_mut() {
            if let Some(source) = line.strip_prefix("- Source: <") {
                *url = Some(source.trim_end_matches('>').to_owned());
            } else if let Some(hash) = line.strip_prefix("- sha256: `") {
                *sha256 = Some(hash.trim_end_matches('`').to_owned());
            }
        }
    }
    finish(current)?;
    Ok(pins)
}

#[cfg(test)]
mod tests {
    use super::{FhirPackagesError, held, sha256_hex};

    /// A provenance pinning `file` at `sha256`, in the form the vendor
    /// script writes.
    fn provenance(file: &str, sha256: &str) -> String {
        format!(
            "### `{file}`\n\n- Source: <https://packages.example.org/{file}>\n- sha256: `{sha256}`\n"
        )
    }

    #[test]
    fn a_package_the_cache_lacks_fails_naming_the_command_that_fetches_it() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let pins = dir.path().join("PROVENANCE.md");
        std::fs::write(&pins, provenance("a-1.0.0.tgz", &sha256_hex(b"a"))).expect("written");
        let error = held(&pins, &dir.path().join("cache")).expect_err("the package is missing");
        assert!(
            matches!(error, FhirPackagesError::Missing { .. }),
            "{error:?}"
        );
        assert!(
            error
                .to_string()
                .contains("PINNED_CACHE_ONLY=1 scripts/vendor/fhir-packages.sh"),
            "{error}"
        );
    }

    #[test]
    fn a_cached_package_is_held_to_its_pinned_sha256() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let pins = dir.path().join("PROVENANCE.md");
        let cache = dir.path().join("cache");
        std::fs::create_dir_all(&cache).expect("created");
        std::fs::write(&pins, provenance("a-1.0.0.tgz", &sha256_hex(b"a"))).expect("written");
        std::fs::write(cache.join("a-1.0.0.tgz"), b"a").expect("written");
        assert_eq!(
            vec![cache.join("a-1.0.0.tgz")],
            held(&pins, &cache).expect("the pinned bytes")
        );
        std::fs::write(cache.join("a-1.0.0.tgz"), b"b").expect("written");
        let error = held(&pins, &cache).expect_err("other bytes");
        assert!(
            matches!(error, FhirPackagesError::Digest { .. }),
            "{error:?}"
        );
    }
}
