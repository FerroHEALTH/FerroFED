// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The IHE binding of Annex A.
//!
//! It holds the PIXm resolver (`[pixm]`, Annex A.1), the PDQm demographics
//! step (`[pdqm]`, §A.2), the XCPD localizer (`[xcpd]`, Annex A.3), the PMIR
//! identity feed (`[pmir]`, Annex A.4), the mCSD care services directory
//! (`[registry.mcsd]`, Annex A.5), and the XCPD localizer's ITI-55 syslog
//! audit trail (`[xcpd.audit_repository]`). The others record through the
//! `[audit]` trail every build carries ([`crate::audit`]).
//!
//! The profiles are one binding: the PMIR feed is scoped by the domains `[pixm]` maps, and the PDQm step is
//! refused for a namespace `[pixm.namespaces]` maps. No specification governs
//! the grouping: our own design.

pub mod audit;
pub mod mcsd;
pub mod pdqm;
pub mod pixm;
pub mod pmir;
pub mod process;
pub mod xcpd;

use std::sync::Arc;

use ferrofed_identity::ihe::mcsd::source::DirectoryReadError;
use ferrofed_identity::role::localizer::Localizer;
use ferrofed_identity::role::resolver::Resolver;
use ferrofed_registry::snapshot::RegistrySnapshot;

use crate::binding::error::BindingError;
use crate::binding::ihe::mcsd::registry::DirectoryFailure;
use crate::binding::seam::DemographicsStep;
use crate::binding::seam::LocalizationError;
use crate::binding::seam::{LocalizerSeam, ResolverSeam};
use crate::binding::{Binding, Offer, Reload, Role, Section};
use crate::config::settings::Settings;

/// The `localization.mode` of the XCPD localizer (Annex A.3).
pub const XCPD: &str = "xcpd";

/// The `localization.mode` of the PIXm localizer (§14.2, Annex A.1).
pub const PIXM: &str = "pixm";

/// The IHE binding.
#[derive(Debug, Clone, Copy)]
pub struct Ihe;

/// The sections the IHE binding reads.
const SECTIONS: &[Section] = &[
    Section {
        key: "pixm",
        reload: Reload::Applies,
    },
    Section {
        key: "pdqm",
        reload: Reload::Applies,
    },
    Section {
        key: "xcpd",
        reload: Reload::Applies,
    },
    Section {
        key: "registry.mcsd",
        reload: Reload::Restart,
    },
    Section {
        key: "xcpd.audit",
        reload: Reload::Restart,
    },
    Section {
        key: "pmir",
        reload: Reload::Restart,
    },
];

impl Binding for Ihe {
    fn name(&self) -> &'static str {
        "ihe"
    }

    fn sections(&self) -> &'static [Section] {
        SECTIONS
    }

    fn offers(&self, settings: &Settings) -> Vec<Offer> {
        let offered = [
            (settings.pixm.is_some(), Role::Resolver, "[pixm]"),
            (settings.pdqm.is_some(), Role::Demographics, "[pdqm]"),
            (settings.xcpd.is_some(), Role::Localizer, "[xcpd]"),
            (
                settings.registry_directory.is_some(),
                Role::RegistrySource,
                "[registry.mcsd]",
            ),
            (settings.pmir.is_some(), Role::IdentityFeed, "[pmir]"),
        ];
        offered
            .into_iter()
            .filter_map(|(set, role, section)| set.then_some(Offer { role, section }))
            .collect()
    }

    fn localizers(&self) -> (&'static [&'static str], &'static [&'static str]) {
        (&["[xcpd]"], &["[pixm]"])
    }

    fn resolvers(&self) -> &'static [&'static str] {
        &["[pixm]"]
    }

    fn unregistered(&self, settings: &Settings) -> Result<(), BindingError> {
        if settings.pixm.is_some() {
            return Err(BindingError::PixmWithoutRegistry);
        }
        if settings.pdqm.is_some() {
            return Err(BindingError::PdqmWithoutResolver);
        }
        Ok(())
    }

    fn resolver(
        &self,
        settings: &Settings,
        snapshot: &RegistrySnapshot,
    ) -> Result<Option<ResolverSeam>, BindingError> {
        let Some(section) = &settings.pixm else {
            return Ok(None);
        };
        let resolver = pixm::resolver(section, &settings.audit, snapshot)?;
        let localizer: Arc<dyn Localizer> =
            Arc::<ferrofed_identity::ihe::pixm::PixmResolver>::clone(&resolver);
        let resolver: Arc<dyn Resolver> = resolver;
        Ok(Some(ResolverSeam {
            resolver,
            localizer: Some((localizer, PIXM)),
        }))
    }

    fn identifier_systems(&self, settings: &Settings) -> Vec<String> {
        let pixm = settings.pixm.iter().flat_map(|pixm| pixm.namespaces.keys());
        let pdqm = settings
            .pdqm
            .iter()
            .flat_map(|pdqm| pdqm.namespaces.keys().chain(std::iter::once(&pdqm.master)));
        let xcpd = settings.xcpd.iter().flat_map(|xcpd| xcpd.namespaces.keys());
        pixm.chain(pdqm).chain(xcpd).cloned().collect()
    }

    fn demographics(
        &self,
        settings: &Settings,
        resolving: bool,
    ) -> Result<Option<DemographicsStep>, BindingError> {
        let Some(pdqm) = &settings.pdqm else {
            return Ok(None);
        };
        let step = pdqm::step(pdqm, &settings.audit)?;
        if !resolving {
            return Err(BindingError::PdqmWithoutResolver);
        }
        Ok(Some(step))
    }

    fn localizer(
        &self,
        settings: &Settings,
        snapshot: &RegistrySnapshot,
    ) -> Result<Option<LocalizerSeam>, LocalizationError> {
        settings
            .xcpd
            .as_ref()
            .map(|section| xcpd::localizer(section, settings.profile, snapshot))
            .transpose()
    }

    fn read_registry(&self, settings: &Settings) -> Option<Result<RegistrySnapshot, BindingError>> {
        settings
            .registry_directory
            .as_ref()
            .map(mcsd::registry::read)
    }

    fn effective(&self, boot: &Settings, fresh: &mut Settings) {
        // NOTE: no specification governs this: our own design; one forwarder
        // drains each audit spool, so where the audit messages go takes a restart.
        if let (Some(xcpd), Some(started)) = (fresh.xcpd.as_mut(), &boot.xcpd) {
            xcpd.audit = started.audit;
            xcpd.audit_repository.clone_from(&started.audit_repository);
        }
        // NOTE: no specification governs this: our own design; the identity feed
        // outlives every federation a reload builds, so a change to it takes a restart.
        fresh.pmir = None;
    }

    fn needs_restart(&self, boot: &Settings, fresh: &Settings) -> Vec<&'static str> {
        let directory = match (&boot.registry_directory, &fresh.registry_directory) {
            (Some(was), Some(now)) => !was.same_as(now),
            (None, None) => false,
            (Some(_), None) | (None, Some(_)) => true,
        };
        let xcpd_audit = match (&boot.xcpd, &fresh.xcpd) {
            (Some(was), Some(now)) => {
                was.audit != now.audit || was.audit_repository != now.audit_repository
            }
            _ => false,
        };
        let pmir = match (&boot.pmir, &fresh.pmir) {
            (Some(was), Some(now)) => !was.same_as(now),
            (None, None) => false,
            (Some(_), None) | (None, Some(_)) => true,
        };
        [
            ("registry.mcsd", directory),
            ("xcpd.audit", xcpd_audit),
            ("pmir", pmir),
        ]
        .into_iter()
        .filter_map(|(key, changed)| changed.then_some(key))
        .collect()
    }

    fn class(&self, error: &BindingError) -> Option<&'static str> {
        match error {
            BindingError::PixmWithoutRegistry
            | BindingError::PixmMember { .. }
            | BindingError::PixmNamespace(_)
            | BindingError::Pixm(_) => Some("pixm"),
            BindingError::PdqmWithoutResolver
            | BindingError::PdqmNamespace(_)
            | BindingError::Pdqm(_) => Some("pdqm"),
            BindingError::Directory(failure) => Some(match &**failure {
                DirectoryFailure::Read(DirectoryReadError::Exchange(error)) if error.exceeded() => {
                    "registry-budget"
                }
                DirectoryFailure::Read(DirectoryReadError::Exchange(_)) => "registry-unreadable",
                DirectoryFailure::Read(_) => "registry-invalid",
                _ => "registry-directory",
            }),
            _ => None,
        }
    }

    fn spools_in_memory(&self, settings: &Settings) -> bool {
        settings.xcpd.as_ref().is_some_and(|xcpd| {
            xcpd.audit_repository
                .as_ref()
                .is_some_and(|repository| repository.spool_dir.is_none())
        })
    }
}
