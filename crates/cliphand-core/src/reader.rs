pub use configured::{ConfiguredReaders, ReaderConflict};
pub use diff::{ReaderEvent, ReaderStatus, diff};
pub use reconcile::{Reconciliation, Suggestion, reconcile};
use std::{error, fmt, sync::Arc};
use unicode_normalization::UnicodeNormalization;
mod configured;
mod diff;
mod reconcile;

/// A reader the user has added to the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    pub id: ReaderId,
    pub name: ReaderName,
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

    /// Yields IDs derived from `name` in order of preference. The sequence never ends.
    ///
    /// # Examples
    ///
    /// ```
    /// use cliphand_core::reader::{ReaderId, ReaderName};
    ///
    /// fn first(name: &str, n: usize) -> Vec<String> {
    ///     let name = ReaderName::new(name).unwrap();
    ///     ReaderId::candidates(&name)
    ///         .take(n)
    ///         .map(|id| id.as_str().to_owned())
    ///         .collect()
    /// }
    ///
    /// assert_eq!(first("Desk (left)", 3), ["desk-left", "desk-left-2", "desk-left-3"]);
    /// // Accents are stripped, other characters without an ASCII form are dropped.
    /// assert_eq!(first("Büro Straße", 1), ["buro-strae"]);
    /// // Nothing left falls back to `reader`.
    /// assert_eq!(first("東京", 2), ["reader", "reader-2"]);
    /// ```
    pub fn candidates(name: &ReaderName) -> impl Iterator<Item = ReaderId> + use<> {
        let base = slug(name.as_str()).unwrap_or_else(|| "reader".to_owned());
        std::iter::once(base.clone())
            .chain((2_u32..).map(move |n| format!("{base}-{n}")))
            .map(|slug| {
                debug_assert_eq!(
                    Self::new(&slug).err(),
                    None,
                    "derived an invalid reader ID {slug:?}"
                );
                Self(Arc::from(slug))
            })
    }
}

fn slug(name: &str) -> Option<String> {
    let cleaned: String = name
        .nfkd()
        .filter(char::is_ascii)
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let slug = cleaned.split_whitespace().collect::<Vec<_>>().join("-");
    (!slug.is_empty()).then_some(slug)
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

/// The name of a configured reader as shown to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderName(Arc<str>);

impl ReaderName {
    /// The longest name accepted, counted in characters.
    pub const MAX_CHARS: usize = 64;

    /// Trims surrounding whitespace and validates the rest.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidReaderName`] if the trimmed name is empty, contains a control
    /// character or is longer than 64 characters.
    pub fn new(s: &str) -> Result<Self, InvalidReaderName> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err(InvalidReaderName::Empty);
        }
        if let Some(c) = trimmed.chars().find(|c| c.is_control()) {
            return Err(InvalidReaderName::ControlCharacter(c));
        }
        if trimmed.chars().count() > Self::MAX_CHARS {
            return Err(InvalidReaderName::TooLong);
        }
        Ok(Self(Arc::from(trimmed)))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The reason a string is not a valid [`ReaderName`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidReaderName {
    Empty,
    ControlCharacter(char),
    TooLong,
}

impl fmt::Display for InvalidReaderName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("must not be empty"),
            Self::ControlCharacter(c) => write!(f, "must not contain the control character {c:?}"),
            Self::TooLong => write!(
                f,
                "must not be longer than {} characters",
                ReaderName::MAX_CHARS
            ),
        }
    }
}

impl error::Error for InvalidReaderName {}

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

    mod reader_name {
        use super::*;

        fn accepted(s: &str) -> ReaderName {
            ReaderName::new(s).unwrap_or_else(|e| panic!("{s:?} should be accepted, got {e:?}"))
        }

        #[test]
        fn keeps_a_regular_name() {
            assert_eq!(accepted("Desk left").as_str(), "Desk left");
        }

        #[test]
        fn keeps_punctuation_and_non_ascii_letters() {
            assert_eq!(accepted("Büro (links) #2").as_str(), "Büro (links) #2");
        }

        #[test]
        fn trims_surrounding_whitespace() {
            assert_eq!(accepted("  Desk \n").as_str(), "Desk");
        }

        #[test]
        fn rejects_an_empty_name() {
            assert_eq!(ReaderName::new(""), Err(InvalidReaderName::Empty));
        }

        #[test]
        fn rejects_a_name_of_only_whitespace() {
            assert_eq!(ReaderName::new(" \t\n"), Err(InvalidReaderName::Empty));
        }

        #[test]
        fn rejects_an_inner_newline() {
            assert_eq!(
                ReaderName::new("Desk\nleft"),
                Err(InvalidReaderName::ControlCharacter('\n'))
            );
        }

        #[test]
        fn rejects_an_inner_tab() {
            assert_eq!(
                ReaderName::new("Desk\tleft"),
                Err(InvalidReaderName::ControlCharacter('\t'))
            );
        }

        #[test]
        fn rejects_a_control_character_outside_ascii() {
            assert_eq!(
                ReaderName::new("Desk\u{9b}left"),
                Err(InvalidReaderName::ControlCharacter('\u{9b}'))
            );
        }

        #[test]
        fn reports_the_first_control_character() {
            assert_eq!(
                ReaderName::new("a\tb\nc"),
                Err(InvalidReaderName::ControlCharacter('\t'))
            );
        }

        #[test]
        fn control_character_error_message_names_the_character() {
            let message = InvalidReaderName::ControlCharacter('\t').to_string();
            assert!(message.contains(r"\t"), "message was: {message}");
        }

        #[test]
        fn accepts_64_characters() {
            let name = "a".repeat(64);
            assert_eq!(accepted(&name).as_str(), name);
        }

        #[test]
        fn rejects_65_characters() {
            assert_eq!(
                ReaderName::new(&"a".repeat(65)),
                Err(InvalidReaderName::TooLong)
            );
        }

        #[test]
        fn counts_characters_not_bytes() {
            let name = "ü".repeat(64);
            assert_eq!(accepted(&name).as_str(), name);
        }

        #[test]
        fn counts_characters_after_trimming() {
            let name = "a".repeat(64);
            assert_eq!(accepted(&format!("  {name}  ")).as_str(), name);
        }

        #[test]
        fn too_long_error_message_names_the_limit() {
            let message = InvalidReaderName::TooLong.to_string();
            assert!(message.contains("64"), "message was: {message}");
        }

        #[test]
        fn error_is_a_std_error() {
            fn assert_error<E: std::error::Error>() {}
            assert_error::<InvalidReaderName>();
        }
    }

    mod reader_id_candidates {
        use super::*;

        fn first(name: &str, n: usize) -> Vec<String> {
            let name = ReaderName::new(name)
                .unwrap_or_else(|e| panic!("{name:?} should be a valid name, got {e:?}"));
            ReaderId::candidates(&name)
                .take(n)
                .map(|id| id.as_str().to_owned())
                .collect()
        }

        fn slug(name: &str) -> String {
            first(name, 1).remove(0)
        }

        #[test]
        fn lowercases_letters() {
            assert_eq!(slug("Desk"), "desk");
        }

        #[test]
        fn keeps_digits() {
            assert_eq!(slug("Desk 2"), "desk-2");
        }

        #[test]
        fn collapses_runs_of_other_characters_into_one_hyphen() {
            assert_eq!(slug("Desk (left)"), "desk-left");
            assert_eq!(slug("a _-- b"), "a-b");
        }

        #[test]
        fn drops_leading_and_trailing_separators() {
            assert_eq!(slug("(Desk)"), "desk");
            assert_eq!(slug("#1 reader!"), "1-reader");
        }

        #[test]
        fn strips_accents() {
            assert_eq!(slug("Büro"), "buro");
            assert_eq!(slug("Café Crème"), "cafe-creme");
            assert_eq!(slug("ÅNGSTRÖM"), "angstrom");
        }

        #[test]
        fn maps_compatibility_forms_to_ascii() {
            assert_eq!(slug("Ｄｅｓｋ"), "desk");
            assert_eq!(slug("Oﬃce"), "office");
        }

        #[test]
        fn drops_letters_without_an_ascii_form() {
            assert_eq!(slug("Straße"), "strae");
        }

        #[test]
        fn falls_back_when_nothing_is_left() {
            assert_eq!(slug("!!!"), "reader");
            assert_eq!(slug("---"), "reader");
            assert_eq!(slug("東京"), "reader");
        }

        #[test]
        fn appends_a_counter_starting_at_two() {
            assert_eq!(first("Desk", 3), ["desk", "desk-2", "desk-3"]);
        }

        #[test]
        fn appends_a_counter_to_the_fallback() {
            assert_eq!(first("!!!", 3), ["reader", "reader-2", "reader-3"]);
        }

        #[test]
        fn appends_the_counter_after_a_trailing_digit() {
            assert_eq!(first("Desk 2", 2), ["desk-2", "desk-2-2"]);
        }

        #[test]
        fn never_ends() {
            assert_eq!(
                first("Desk", 1000).last().map(String::as_str),
                Some("desk-1000")
            );
        }

        #[test]
        fn every_candidate_is_a_valid_id() {
            for name in [
                "Desk",
                " - ",
                "a--b",
                "-a-",
                "ß",
                "Oﬃce",
                "東京",
                "1",
                "Büro (links) #2",
            ] {
                for id in first(name, 3) {
                    assert!(
                        ReaderId::new(&id).is_ok(),
                        "{id:?} from {name:?} is not valid"
                    );
                }
            }
        }
    }
}
