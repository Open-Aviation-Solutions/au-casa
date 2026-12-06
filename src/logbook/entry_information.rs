// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's authority-specific information on a logbook entry, as it is
//! stored.

use logbook_shared_kernel::{AuthoritySpecificInformation, Questions};
use serde_json::{Map, Value};
use thiserror::Error;

use super::stored::{self, Unreadable};

/// CASA's information on an entry: the answers the logbook's common entry
/// cannot hold, each under its key. Every answer is optional here; which
/// are asked, and which are required, is for CASA's questions.
///
/// A stored format. Every key and spelling is mapped by hand, not derived,
/// so that renaming a field is not a change to stored records; a change to
/// the format is breaking, and ships with a migration of the stored
/// information. The host stores the version beside the answers, under the
/// kernel's reserved key [`AuthoritySpecificInformation::VERSION_KEY`]
/// (`_version`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryInformation {
    /// `approved_fstd`: whether a session was in an "approved flight
    /// simulation training device" for the purpose (reg 61.010).
    pub approved_fstd: Option<bool>,
    /// `route`: which of subregulations 61.095(2) and (3) applies to a
    /// flight logged as pilot in command under supervision (reg
    /// 61.095(1)(c)).
    pub route: Option<SupervisionRoute>,
    /// `receiving_flight_training`: whether the person was "receiving flight
    /// training" on the instructor's route (reg 61.095(3)(b)).
    pub receiving_flight_training: Option<bool>,
    /// `azimuth_guidance_operation`: whether one of the entry's approaches
    /// was an "azimuth guidance operation" (reg 61.010; reg 61.870(6)).
    pub azimuth_guidance_operation: Option<bool>,
    /// `course_deviation_indicator_operation`: whether one of the entry's
    /// approaches was a "course deviation indicator operation" (reg 61.010;
    /// reg 61.870(7)).
    pub course_deviation_indicator_operation: Option<bool>,
    /// `cross_country_flight`: whether a flight was a "cross-country
    /// flight" (reg 61.010), for the whole flight. Added in version 2.
    pub cross_country_flight: Option<bool>,
}

/// Which subregulation makes a flight time as pilot in command under
/// supervision (reg 61.095(1)(c)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SupervisionRoute {
    /// `operator`: "the flight is conducted by an operator that has training
    /// and checking responsibilities", and its pilot in command is
    /// authorised "to conduct the supervision of the person" (reg
    /// 61.095(2)).
    Operator,
    /// `instructor`: "the person is supervised by a flight instructor or
    /// flight examiner" (reg 61.095(3)).
    Instructor,
}

impl SupervisionRoute {
    /// Its stored spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Operator => "operator",
            Self::Instructor => "instructor",
        }
    }

    /// The route a stored spelling names; `None` for any other.
    pub fn parse(spelling: &str) -> Option<Self> {
        match spelling {
            "operator" => Some(Self::Operator),
            "instructor" => Some(Self::Instructor),
            _ => None,
        }
    }
}

/// Why stored information cannot be read as [`EntryInformation`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InformationError {
    #[error("CASA's information on an entry is not a JSON object")]
    NotAnObject,
    #[error(
        "CASA's information on an entry is not of version {}",
        EntryInformation::VERSION
    )]
    UnsupportedVersion,
    #[error("CASA's information on an entry has no key {0:?}")]
    UnknownKey(String),
    #[error("CASA's information on an entry holds no answer of its kind under {0:?}")]
    InvalidAnswer(&'static str),
}

impl InformationError {
    fn from_unreadable(unreadable: Unreadable) -> Self {
        match unreadable {
            Unreadable::NotAnObject => Self::NotAnObject,
            Unreadable::UnsupportedVersion => Self::UnsupportedVersion,
            Unreadable::UnknownKey(key) => Self::UnknownKey(key),
            Unreadable::InvalidAnswer(key) => Self::InvalidAnswer(key),
        }
    }
}

pub(super) const APPROVED_FSTD: &str = "approved_fstd";
pub(super) const ROUTE: &str = "route";
pub(super) const RECEIVING_FLIGHT_TRAINING: &str = "receiving_flight_training";
pub(super) const AZIMUTH_GUIDANCE_OPERATION: &str = "azimuth_guidance_operation";
pub(super) const COURSE_DEVIATION_INDICATOR_OPERATION: &str =
    "course_deviation_indicator_operation";
pub(super) const CROSS_COUNTRY_FLIGHT: &str = "cross_country_flight";

/// Every key of the format, in the order [`EntryInformation::to_information`]
/// writes them: the one list both reading and writing go by.
const KEYS: [&str; 6] = [
    APPROVED_FSTD,
    ROUTE,
    RECEIVING_FLIGHT_TRAINING,
    AZIMUTH_GUIDANCE_OPERATION,
    COURSE_DEVIATION_INDICATOR_OPERATION,
    CROSS_COUNTRY_FLIGHT,
];

/// `dme_or_gnss_arrivals`, in versions 1 and 2: how many instrument approach
/// operations were conducted "using distance measuring equipment or a global
/// navigation satellite system" (Table 61.935, item 20), not also recorded in
/// the entry's approaches. Version 3 records each as an approach of CASA's
/// type "DME or GNSS arrival procedure" instead (au-casa#153).
const DME_OR_GNSS_ARRIVALS: &str = "dme_or_gnss_arrivals";

/// Version 2's keys: every key of version 3 and `dme_or_gnss_arrivals`, each
/// meaning the same.
const VERSION_2_KEYS: [&str; 7] = [
    APPROVED_FSTD,
    ROUTE,
    RECEIVING_FLIGHT_TRAINING,
    AZIMUTH_GUIDANCE_OPERATION,
    COURSE_DEVIATION_INDICATOR_OPERATION,
    DME_OR_GNSS_ARRIVALS,
    CROSS_COUNTRY_FLIGHT,
];

/// Version 1's keys: every key of version 2 but `cross_country_flight`,
/// each meaning the same.
const VERSION_1_KEYS: [&str; 6] = [
    APPROVED_FSTD,
    ROUTE,
    RECEIVING_FLIGHT_TRAINING,
    AZIMUTH_GUIDANCE_OPERATION,
    COURSE_DEVIATION_INDICATOR_OPERATION,
    DME_OR_GNSS_ARRIVALS,
];

/// Why stored information cannot be migrated to the current version of
/// CASA's information on an entry.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub(crate) enum EntryMigrationError {
    #[error("CASA's information on an entry is not a JSON object")]
    NotAnObject,
    #[error("CASA's information on an entry is not of version 1, 2 or 3")]
    UnsupportedVersion,
    #[error("CASA's information on an entry has no key {0:?} in its version")]
    UnknownKey(String),
    #[error("CASA's information on an entry holds no answer of its kind under {0:?}")]
    InvalidAnswer(&'static str),
    #[error(
        "CASA's information on an entry counts {0} DME or GNSS arrivals under \
         \"dme_or_gnss_arrivals\", which version 3 records as approaches of the type \
         \"DME or GNSS arrival procedure\" instead: record each as an approach, remove the count, \
         and bring the record up to date again"
    )]
    ArrivalsCounted(u64),
}

impl From<Unreadable> for EntryMigrationError {
    fn from(unreadable: Unreadable) -> Self {
        match unreadable {
            Unreadable::NotAnObject => Self::NotAnObject,
            Unreadable::UnsupportedVersion => Self::UnsupportedVersion,
            Unreadable::UnknownKey(key) => Self::UnknownKey(key),
            Unreadable::InvalidAnswer(key) => Self::InvalidAnswer(key),
        }
    }
}

// The migration reads version 3 with this version's reader: a new version
// writes a migration of its own.
const _: () = assert!(EntryInformation::VERSION == 3);

/// Rewrite one entry's stored information of version 1 or 2 as version 3,
/// for
/// [`LicensingAuthority::migrate_information`](logbook_shared_kernel::LicensingAuthority::migrate_information):
/// restamped as version 3, with every answer kept but `dme_or_gnss_arrivals`,
/// which is removed when it is absent, `null` or 0. Version 2 only added
/// `cross_country_flight` to version 1, and version 3 only removed the count,
/// so each other answer is read as version 3 reads it, as it means the same.
///
/// A positive count is refused (`ArrivalsCounted`, which `Casa` gives as
/// needing an answer), not dropped: version 3 records each arrival as an
/// approach of CASA's type, which only the pilot, or a host that writes the
/// approaches, can add (the owner, on au-casa#153).
/// Information of version 3 already is given back as it is, once it reads.
pub(super) fn migrate_to_version_3(
    information: &AuthoritySpecificInformation,
) -> Result<AuthoritySpecificInformation, EntryMigrationError> {
    let (version, keys) = match information.version() {
        Some(1) => (1, &VERSION_1_KEYS[..]),
        Some(2) => (2, &VERSION_2_KEYS[..]),
        Some(3) => (3, &KEYS[..]),
        _ if !information.value().is_object() => return Err(EntryMigrationError::NotAnObject),
        _ => return Err(EntryMigrationError::UnsupportedVersion),
    };
    let mut answers = stored::answers(information, version, keys, true)?.clone();
    if let Some(count) = stored::answer(&answers, DME_OR_GNSS_ARRIVALS, Value::as_u64)? {
        if count > 0 {
            return Err(EntryMigrationError::ArrivalsCounted(count));
        }
    }
    answers.remove(DME_OR_GNSS_ARRIVALS);
    EntryInformation::from_answers(&answers)?;
    let mut migrated = AuthoritySpecificInformation::new(Value::Object(answers));
    Questions::new(3, Vec::new())
        .expect("no questions, so none holds a Condition::Holds")
        .stamp(&mut migrated);
    Ok(migrated)
}

impl EntryInformation {
    /// The version of this format.
    pub const VERSION: u32 = 3;

    /// Read stored information, which carries its version: it must be
    /// [`Self::VERSION`]. A key that is not this format's, or an answer not
    /// of its key's kind, is refused; a `null` is no answer, as an absent
    /// key is.
    pub fn read(information: &AuthoritySpecificInformation) -> Result<Self, InformationError> {
        Self::read_with(information, true)
    }

    /// Read information about to be saved, as [`Self::read`] does, except
    /// that its version may be absent, as it is on information not saved
    /// yet (the host stamps it after checking it).
    pub fn read_to_save(
        information: &AuthoritySpecificInformation,
    ) -> Result<Self, InformationError> {
        Self::read_with(information, false)
    }

    fn read_with(
        information: &AuthoritySpecificInformation,
        stored: bool,
    ) -> Result<Self, InformationError> {
        Self::read_answers(information, stored).map_err(InformationError::from_unreadable)
    }

    fn read_answers(
        information: &AuthoritySpecificInformation,
        stored: bool,
    ) -> Result<Self, Unreadable> {
        Self::from_answers(stored::answers(information, Self::VERSION, &KEYS, stored)?)
    }

    fn from_answers(answers: &Map<String, Value>) -> Result<Self, Unreadable> {
        let yes_no = |key| stored::answer(answers, key, Value::as_bool);
        Ok(Self {
            approved_fstd: yes_no(APPROVED_FSTD)?,
            route: stored::answer(answers, ROUTE, |value| {
                value.as_str().and_then(SupervisionRoute::parse)
            })?,
            receiving_flight_training: yes_no(RECEIVING_FLIGHT_TRAINING)?,
            azimuth_guidance_operation: yes_no(AZIMUTH_GUIDANCE_OPERATION)?,
            course_deviation_indicator_operation: yes_no(COURSE_DEVIATION_INDICATOR_OPERATION)?,
            cross_country_flight: yes_no(CROSS_COUNTRY_FLIGHT)?,
        })
    }

    /// The answers as they are stored, without a version: the host writes
    /// that ([`Questions::stamp`](logbook_shared_kernel::Questions::stamp)).
    /// An answer not given has no key.
    #[cfg(test)]
    pub fn to_information(&self) -> AuthoritySpecificInformation {
        // In the order of `KEYS`.
        let values: [Option<Value>; KEYS.len()] = [
            self.approved_fstd.map(Value::from),
            self.route.map(|route| route.as_str().into()),
            self.receiving_flight_training.map(Value::from),
            self.azimuth_guidance_operation.map(Value::from),
            self.course_deviation_indicator_operation.map(Value::from),
            self.cross_country_flight.map(Value::from),
        ];
        stored::information(KEYS.into_iter().zip(values))
    }
}
