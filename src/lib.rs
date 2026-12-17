// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA (Australia) national aviation regulatory package.
//!
//! Resolves national (CASA Part 61) facts that the ICAO-universal kernel
//! deliberately does not carry. Stateless: pure functions and value objects,
//! with no persistence and no identity-keyed storage.
//!
//! - [`aircraft`] — CASA category and class rating, from the description of
//!   an aircraft's type and its airframe's characteristics (task `0001`);
//!   what an aircraft requires (its class rating and design feature
//!   endorsements) is [`Casa`]'s `classify`.
//! - [`fstd`] — recognition of a flight simulation training device under reg
//!   61.010, and whether time on it counts for Part 61 (task `0002`).
//! - [`licence`] — the Part 61 term (licence and category rating) for each of
//!   the kernel's Annex 1 titles of licence, or that CASA does not issue it;
//!   and the national titles, the pairs Part 61 grants that Annex 1 has no
//!   title for.
//! - [`logbook`] — CASA's rules for a pilot's logbook ([`Casa`], through
//!   logbook-shared-kernel's `LicensingAuthority`). CASA's information on an
//!   entry and on an assessment is read only inside the crate: a host reads
//!   it through that trait.
//!
//! The `logbook` feature, on by default, builds [`logbook`] and
//! [`classify`], which name logbook-shared-kernel's types, and so the
//! dependency on that kernel. Without it (`default-features = false`) the
//! crate has the rest: the aircraft categories and class ratings, [`fstd`]
//! and [`licence`].
//!
//! The `training` feature, off by default, builds `training`: CASA's rules
//! for competency-based training (`training::Casa`, through
//! training-shared-kernel's `TrainingAuthority`), over the units of
//! competency and sample syllabuses of au-casa-competency-standards, and so
//! the dependencies on both. It is independent of `logbook`: the training app
//! takes `default-features = false, features = ["training"]`.

pub mod aircraft;
pub mod fstd;
pub mod licence;
#[cfg(feature = "logbook")]
pub mod logbook;
#[cfg(feature = "training")]
pub mod training;

#[cfg(feature = "logbook")]
pub use aircraft::classify;
pub use aircraft::{AircraftCategory, AircraftClassRating};
pub use fstd::{counts_for_part61, FstdRecognition, RecognisedForeignState};
pub use licence::{part61_term, FlightCrewLicence, IssuedNationalTitle, NationalTitle, Part61Term};
#[cfg(feature = "logbook")]
pub use logbook::Casa;

/// `AU-CASA`, CASA's identity as an authority, to the logbook and to the
/// training app alike.
#[cfg(any(feature = "logbook", feature = "training"))]
pub(crate) fn casa() -> icao_shared_kernel::AuthorityId {
    icao_shared_kernel::AuthorityId::new("AU", "CASA").expect("AU is a State and CASA is not empty")
}

// Compiles and runs the README's examples with the doc tests. They use `Casa`.
#[cfg(all(doctest, feature = "logbook"))]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
