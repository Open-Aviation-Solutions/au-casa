// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The types of instrument approach procedure CASA declares beyond ICAO's,
//! for logbook-shared-kernel's
//! [`LicensingAuthority::approach_types`](logbook_shared_kernel::LicensingAuthority::approach_types)
//! (au-casa#153, pilot-logbook#325).
//!
//! One only: the DME or GNSS arrival procedure, which Table 61.935, item 20 ("Approach
//! – DME or GNSS arrival procedure") calls "an instrument approach operation
//! using distance measuring equipment or a global navigation satellite
//! system". No ICAO type stands behind it, so it has no 2D or 3D class of
//! the kernel's; reg 61.870(4) counts it as a 2D operation, as it counted
//! the arrivals before.

use logbook_shared_kernel::{Approach, ApproachProcedure, Term};

use super::{casa, term};

/// The DME or GNSS arrival procedure's id, which a host may keep: Part
/// 61's term exactly (the owner, on au-casa#153).
pub(super) const DME_OR_GNSS_ARRIVAL_PROCEDURE: &str = "dme-or-gnss-arrival-procedure";

/// CASA's types, in its order, each with its id and its name in Part 61's
/// words.
pub(super) fn approach_types() -> Vec<Term> {
    vec![term(
        DME_OR_GNSS_ARRIVAL_PROCEDURE,
        "DME or GNSS arrival procedure",
    )]
}

/// Whether `approach` is a DME or GNSS arrival procedure: one of CASA's types by both
/// its authority and its id, as a term id means something only within its
/// own authority.
pub(super) fn is_dme_or_gnss_arrival(approach: &Approach) -> bool {
    matches!(
        approach.procedure(),
        ApproachProcedure::Authority { authority, id }
            if *authority == casa() && id.as_str() == DME_OR_GNSS_ARRIVAL_PROCEDURE
    )
}
