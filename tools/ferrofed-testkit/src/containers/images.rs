// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The images the harness starts, each pinned by tag and digest.
//!
//! Every image is a [`PinnedImage`] constant here, which `docs/VERSIONS.md`
//! repeats and `scripts/checks/versions.sh` compares, and which
//! `scripts/checks/pin-freshness.sh` reads against its registry.

use testcontainers::GenericImage;

use super::HarnessError;

/// One container image, pinned by tag and by digest.
///
/// The digest is what Docker resolves; the tag travels beside it so a reader
/// sees which release the digest is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedImage {
    /// The repository, registry included for anything but Docker Hub.
    pub repository: &'static str,
    /// The tag the digest was published under.
    pub tag: &'static str,
    /// The `sha256:` digest of the image index.
    pub digest: &'static str,
}

impl PinnedImage {
    /// Returns the reference Docker resolves this image by.
    ///
    /// # Examples
    ///
    /// ```
    /// let reference = ferrofed_testkit::containers::images::FERROEHR.reference();
    /// assert!(reference.starts_with("ghcr.io/ferrohealth/ferroehr:"));
    /// assert!(reference.contains("@sha256:"));
    /// ```
    #[must_use]
    pub fn reference(&self) -> String {
        format!("{}:{}@{}", self.repository, self.tag, self.digest)
    }

    /// Returns the image with the digest in the tag position, which is how
    /// `testcontainers` spells a reference (`name:tag`).
    pub(crate) fn image(&self) -> GenericImage {
        GenericImage::new(
            self.repository.to_owned(),
            format!("{}@{}", self.tag, self.digest),
        )
    }
}

/// FerroEHR, an openEHR CDR speaking ITS-REST 1.1.0, which both nodes run.
pub const FERROEHR: PinnedImage = PinnedImage {
    repository: "ghcr.io/ferrohealth/ferroehr",
    tag: "5.7.0",
    digest: "sha256:44c9268cb8a154df118a10ffe84329633f22923ea2cc54261ff0cea57a2ee7e7",
};

/// The database image FerroEHR documents, which carries the role, the
/// database and the extensions its migrations expect.
pub const FERROEHR_POSTGRES: PinnedImage = PinnedImage {
    repository: "ghcr.io/ferrohealth/ferroehr-postgres",
    tag: "5.7.0",
    digest: "sha256:3b7dbfce603b4ff3c8a29366655f195baf2bfeaf903a1bf1be851ba69293743a",
};

/// EHRbase, an openEHR CDR of another vendor speaking ITS-REST, which the
/// node profile runs against beside FerroEHR.
pub const EHRBASE: PinnedImage = PinnedImage {
    repository: "ehrbase/ehrbase",
    tag: "2.39.0",
    digest: "sha256:ffc2c879b9c770f0b49357881a07778a37ae3fb2c6c4e1c9c58a2212f7427976",
};

/// The database image EHRbase documents beside that release, which creates
/// its database, its two login roles and its schemas.
pub const EHRBASE_POSTGRES: PinnedImage = PinnedImage {
    repository: "ehrbase/ehrbase-v2-postgres",
    tag: "16.2",
    digest: "sha256:abe14e8f9ba33cabc9946c6c17c5aa95b64b35387f266cd20a894149203196d7",
};

/// FerroPIX, the FerroHEALTH master patient index.
///
/// Its PIXm Manager answers ITI-83 and takes the ITI-104 feed, and its XCPD
/// Responding Gateway answers ITI-55: the identity service the end-to-end
/// lane resolves and localizes patients through.
pub const FERROPIX: PinnedImage = PinnedImage {
    repository: "ghcr.io/ferrohealth/ferropix",
    tag: "0.0.62",
    digest: "sha256:32fdd4329693a462f28c1c8ab6c77de5507af5b5c9b5708c54a0870dfc1b6716",
};

/// The PostgreSQL FerroPIX keeps its cross-reference in: PostgreSQL 19, the
/// release FerroPIX pins for its own tests and quickstart and, since 0.0.39,
/// the oldest it runs on.
pub const FERROPIX_POSTGRES: PinnedImage = PinnedImage {
    repository: "postgres",
    tag: "19.0",
    digest: "sha256:4ea94de574c17f0372722806c949757050fbb1cd7648410fe45d6bba275cc00e",
};

/// The PostgreSQL FerroFED's own store and its `postgres` stored-query
/// backend are tested against by default: PostgreSQL 19, the family's
/// release.
pub const POSTGRES: PinnedImage = PinnedImage {
    repository: "postgres",
    tag: "19.0",
    digest: "sha256:4ea94de574c17f0372722806c949757050fbb1cd7648410fe45d6bba275cc00e",
};

/// PostgreSQL 18, the oldest release FerroFED's stores run on, which
/// [`POSTGRES_RELEASE`] set to `18` starts in place of [`POSTGRES`].
pub const POSTGRES_18: PinnedImage = PinnedImage {
    repository: "postgres",
    tag: "18.7",
    digest: "sha256:64c8b0d31e4ab6ea665e8426ea406a94bf52de3c05b3a4a8bf713704eefa9328",
};

/// The environment variable that chooses the stores' PostgreSQL release:
/// unset or `19` starts [`POSTGRES`], `18` starts [`POSTGRES_18`].
pub const POSTGRES_RELEASE: &str = "FERROFED_E2E_POSTGRES";

/// Returns the stores' PostgreSQL image that [`POSTGRES_RELEASE`] chooses.
///
/// # Errors
///
/// Returns [`HarnessError::PostgresRelease`] when the variable holds
/// anything but `18` or `19`.
#[expect(
    clippy::disallowed_methods,
    reason = "a test-run switch is an environment variable of the test runner, which is no configuration"
)]
pub fn store_postgres() -> Result<PinnedImage, HarnessError> {
    match std::env::var(POSTGRES_RELEASE) {
        Err(std::env::VarError::NotPresent) => Ok(POSTGRES),
        Ok(value) => postgres_release(&value),
        Err(std::env::VarError::NotUnicode(_)) => Err(HarnessError::PostgresRelease {
            value: String::from("a value that is not UTF-8"),
        }),
    }
}

/// Returns the image of the PostgreSQL release `value` names.
fn postgres_release(value: &str) -> Result<PinnedImage, HarnessError> {
    match value {
        "19" => Ok(POSTGRES),
        "18" => Ok(POSTGRES_18),
        other => Err(HarnessError::PostgresRelease {
            value: other.to_owned(),
        }),
    }
}

/// SanteMPI, SanteSuite's open-source master patient index, which answers
/// PIXm ITI-83 and takes the PMIR ITI-93 feed: the deployable PIX Manager
/// the identity binding is verified against.
pub const SANTEMPI: PinnedImage = PinnedImage {
    repository: "santesuite/santedb-mpi",
    tag: "2.5.12",
    digest: "sha256:608484de046a932ec2f92e9991a32507fc8ec89d53d7639cbab886a63dbf6207",
};

/// The PostgreSQL SanteMPI runs on: SanteSuite's compose file names the
/// official image, and this is the release line current when [`SANTEMPI`]
/// was published.
pub const SANTEMPI_POSTGRES: PinnedImage = PinnedImage {
    repository: "postgres",
    tag: "15.20",
    digest: "sha256:91b9edc40277faf94bc1e3d7ae621b185fa70f3099b94309c4731a8296114870",
};

/// The Maven image the Federation Tier reference implementation is built
/// in, on the Java release its build declares (`java.version` 21).
pub const MAVEN: PinnedImage = PinnedImage {
    repository: "maven",
    tag: "3.10.2-eclipse-temurin-21",
    digest: "sha256:451c216d03f7cb0a0a26f61bb037fe24dcebaf6aa4e3168789911619ff9aaea0",
};

/// The Java runtime image the reference implementation runs on, and the
/// Keycloak recipe's admin CLI.
pub const TEMURIN_JRE: PinnedImage = PinnedImage {
    repository: "eclipse-temurin",
    tag: "21.0.13.1_2-jre-noble",
    digest: "sha256:e6477549486b533e1953672f56f5599f9ba9a6274bab5c834cbb2f4a9d241807",
};

/// Keycloak, the identity provider the production guide's issuer recipe is
/// written for and [`keycloak`](mod@super::keycloak) applies.
pub const KEYCLOAK: PinnedImage = PinnedImage {
    repository: "quay.io/keycloak/keycloak",
    tag: "26.8.2",
    digest: "sha256:723b1d6e254c0fc96d5cffec860c7e0744d6a3277822b865bb538cf891575e41",
};

#[cfg(test)]
mod tests {
    use super::{POSTGRES, POSTGRES_18, postgres_release};
    use crate::containers::HarnessError;

    #[test]
    fn the_store_release_is_18_or_19_and_nothing_else() {
        assert_eq!(POSTGRES, postgres_release("19").unwrap());
        assert_eq!(POSTGRES_18, postgres_release("18").unwrap());
        for refused in ["", "17", "19.0", " 18"] {
            assert!(
                matches!(
                    postgres_release(refused),
                    Err(HarnessError::PostgresRelease { .. })
                ),
                "{refused:?} is refused"
            );
        }
    }

    #[test]
    fn the_store_images_are_postgresql_19_and_18() {
        assert!(POSTGRES.tag.starts_with("19."), "{}", POSTGRES.tag);
        assert!(POSTGRES_18.tag.starts_with("18."), "{}", POSTGRES_18.tag);
    }
}
