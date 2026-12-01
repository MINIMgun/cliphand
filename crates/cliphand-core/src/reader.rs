pub use diff::{ReaderEvent, ReaderStatus, diff};
pub use reconcile::{Reconciliation, Suggestion, reconcile};
use std::{error, fmt, sync::Arc};
mod diff;
mod reconcile;

/// A reader the user has added to the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    pub id: ReaderId,
    pub signature: Signature,
    /// The location confirmed by the user.
    pub location: Location,
}

/// Key of a configured reader in the configuration file.
///
/// Never changes after the reader is added, so renaming a reader keeps its bindings.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReaderId(Arc<str>);

impl ReaderId {
    /// Creates a reader ID from an already valid slug.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidReaderId`] if `s` is empty, contains characters other than
    /// `a-z`, `0-9` and `-`, or has leading, trailing or consecutive hyphens.
    pub fn new(s: &str) -> Result<Self, InvalidReaderId> {
        if s.is_empty() {
            return Err(InvalidReaderId::Empty);
        }
        if let Some(c) = s
            .chars()
            .find(|c| !matches!(c, 'a'..='z' | '0'..='9' | '-'))
        {
            return Err(InvalidReaderId::InvalidCharacter(c));
        }
        if s.starts_with('-') || s.ends_with('-') {
            return Err(InvalidReaderId::LeadingOrTrailingHyphen);
        }
        if s.contains("--") {
            return Err(InvalidReaderId::ConsecutiveHyphens);
        }

        Ok(Self(Arc::from(s)))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The reason a string is not a valid [`ReaderId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidReaderId {
    Empty,
    InvalidCharacter(char),
    LeadingOrTrailingHyphen,
    ConsecutiveHyphens,
}

impl fmt::Display for InvalidReaderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("must not be empty"),
            Self::InvalidCharacter(c) => write!(
                f,
                "must not contain {c:?}, only lowercase letters a-z, digits 0-9 and hyphens are allowed"
            ),
            Self::LeadingOrTrailingHyphen => f.write_str("must not start or end with a hyphen"),
            Self::ConsecutiveHyphens => f.write_str("must not contain consecutive hyphens"),
        }
    }
}

impl error::Error for InvalidReaderId {}

/// A reader currently connected to the host, as reported by an adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedReader {
    pub connection: ConnectionId,
    pub signature: Signature,
    pub location: Location,
}

/// Identifies a detected reader for as long as it stays connected.
///
/// Assigned by the adapter and unique among connected readers. A reconnected reader gets a new ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ConnectionId(u64);

impl ConnectionId {
    #[must_use]
    pub fn new(value: u64) -> Self {
        Self(value)
    }
}

/// Hardware properties that recognize a reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub model: ModelId,
    pub firmware: u16,
    /// Not unique: identical readers can report the same serial, some report a constant value.
    pub serial: Option<Serial>,
    pub slot_count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelId {
    pub vendor: u16,
    pub product: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serial(String);

impl Serial {
    /// Trims surrounding whitespace and returns `None` if nothing is left.
    ///
    /// Readers without a serial number report a blank one.
    #[must_use]
    pub fn new(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        Some(Self(trimmed.to_string()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a reader is connected, e.g. a USB port path.
///
/// Opaque to the domain and only compared for equality.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location(Arc<str>);

impl Location {
    #[must_use]
    pub fn new(s: &str) -> Self {
        Self(Arc::from(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod serial {
        use super::*;

        #[test]
        fn keeps_a_regular_serial() {
            let serial = Serial::new("058F63666485").expect("serial should be accepted");
            assert_eq!(serial.as_str(), "058F63666485");
        }

        #[test]
        fn keeps_leading_zeros() {
            let serial = Serial::new("000000002960").expect("serial should be accepted");
            assert_eq!(serial.as_str(), "000000002960");
        }

        #[test]
        fn keeps_letter_case() {
            let serial = Serial::new("a1b2C3d4").expect("serial should be accepted");
            assert_eq!(serial.as_str(), "a1b2C3d4");
        }

        #[test]
        fn rejects_an_empty_serial() {
            assert_eq!(Serial::new(""), None);
        }

        #[test]
        fn rejects_a_serial_of_only_whitespace() {
            assert_eq!(Serial::new("   "), None);
            assert_eq!(Serial::new("\t\n"), None);
        }

        #[test]
        fn trims_surrounding_whitespace() {
            let serial = Serial::new("  058F63666485 \n").expect("serial should be accepted");
            assert_eq!(serial.as_str(), "058F63666485");
        }

        #[test]
        fn keeps_inner_whitespace() {
            let serial = Serial::new("AB 12").expect("serial should be accepted");
            assert_eq!(serial.as_str(), "AB 12");
        }

        #[test]
        fn serials_differing_only_in_padding_are_equal() {
            assert_eq!(Serial::new(" 2960 "), Serial::new("2960"));
        }

        #[test]
        fn serials_differing_in_case_are_not_equal() {
            assert_ne!(Serial::new("abc123"), Serial::new("ABC123"));
        }
    }

    mod reader_id {
        use super::*;

        fn accepted(s: &str) -> ReaderId {
            ReaderId::new(s).unwrap_or_else(|e| panic!("{s:?} should be accepted, got {e:?}"))
        }

        #[test]
        fn accepts_lowercase_letters() {
            assert_eq!(accepted("desk").as_str(), "desk");
        }

        #[test]
        fn accepts_digits_and_inner_hyphens() {
            assert_eq!(accepted("desk-left-2").as_str(), "desk-left-2");
        }

        #[test]
        fn accepts_digits_only() {
            assert_eq!(accepted("2").as_str(), "2");
        }

        #[test]
        fn rejects_an_empty_id() {
            assert_eq!(ReaderId::new(""), Err(InvalidReaderId::Empty));
        }

        #[test]
        fn rejects_uppercase_letters() {
            assert_eq!(
                ReaderId::new("Desk"),
                Err(InvalidReaderId::InvalidCharacter('D'))
            );
        }

        #[test]
        fn rejects_inner_whitespace() {
            assert_eq!(
                ReaderId::new("desk left"),
                Err(InvalidReaderId::InvalidCharacter(' '))
            );
        }

        #[test]
        fn does_not_trim_surrounding_whitespace() {
            assert_eq!(
                ReaderId::new(" desk"),
                Err(InvalidReaderId::InvalidCharacter(' '))
            );
        }

        #[test]
        fn rejects_underscores() {
            assert_eq!(
                ReaderId::new("desk_left"),
                Err(InvalidReaderId::InvalidCharacter('_'))
            );
        }

        #[test]
        fn rejects_non_ascii_letters() {
            assert_eq!(
                ReaderId::new("büro"),
                Err(InvalidReaderId::InvalidCharacter('ü'))
            );
        }

        #[test]
        fn reports_the_first_invalid_character() {
            assert_eq!(
                ReaderId::new("a_B"),
                Err(InvalidReaderId::InvalidCharacter('_'))
            );
        }

        #[test]
        fn rejects_a_leading_hyphen() {
            assert_eq!(
                ReaderId::new("-desk"),
                Err(InvalidReaderId::LeadingOrTrailingHyphen)
            );
        }

        #[test]
        fn rejects_a_trailing_hyphen() {
            assert_eq!(
                ReaderId::new("desk-"),
                Err(InvalidReaderId::LeadingOrTrailingHyphen)
            );
        }

        #[test]
        fn rejects_a_single_hyphen() {
            assert_eq!(
                ReaderId::new("-"),
                Err(InvalidReaderId::LeadingOrTrailingHyphen)
            );
        }

        #[test]
        fn rejects_consecutive_hyphens() {
            assert_eq!(
                ReaderId::new("desk--left"),
                Err(InvalidReaderId::ConsecutiveHyphens)
            );
        }

        #[test]
        fn checks_characters_before_hyphens() {
            assert_eq!(
                ReaderId::new("-Desk"),
                Err(InvalidReaderId::InvalidCharacter('D'))
            );
        }

        #[test]
        fn error_message_names_the_invalid_character() {
            let message = InvalidReaderId::InvalidCharacter('_').to_string();
            assert!(message.contains('_'), "message was: {message}");
        }

        #[test]
        fn error_is_a_std_error() {
            fn assert_error<E: std::error::Error>() {}
            assert_error::<InvalidReaderId>();
        }
    }
}
