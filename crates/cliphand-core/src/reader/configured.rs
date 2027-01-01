use super::{Location, Reader, ReaderId, ReaderName, Signature};
use std::{error, fmt};

/// The readers the user has added to the configuration.
///
/// No two readers share an ID, a name, or both signature and location. Names are compared
/// case-insensitively.
///
/// # Examples
///
/// ```
/// use cliphand_core::reader::{
///     ConfiguredReaders, Location, ModelId, ReaderConflict, ReaderName, Signature,
/// };
///
/// let signature = Signature {
///     model: ModelId { vendor: 0x05e3, product: 0x0764 },
///     firmware: 0x0100,
///     serial: None,
///     slot_count: 2,
/// };
/// let desk = ReaderName::new("Desk").unwrap();
/// let mut configured = ConfiguredReaders::default();
///
/// let added = configured.add(desk.clone(), signature.clone(), Location::new("usb-1")).unwrap();
/// assert_eq!(added.id.as_str(), "desk");
///
/// let same_name = ReaderName::new("DESK").unwrap();
/// assert_eq!(
///     configured.add(same_name, signature, Location::new("usb-2")),
///     Err(ReaderConflict::Name(desk))
/// );
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfiguredReaders(Vec<Reader>);

impl ConfiguredReaders {
    /// Takes over readers that already have an ID, e.g. from the configuration file.
    ///
    /// # Errors
    ///
    /// Returns the first [`ReaderConflict`] between two of the readers.
    pub fn new(readers: Vec<Reader>) -> Result<Self, ReaderConflict> {
        let mut configured = Self::default();
        for reader in readers {
            if configured.has_id(&reader.id) {
                return Err(ReaderConflict::Id(reader.id));
            }
            configured.check_conflict(&reader.name, &reader.signature, &reader.location)?;
            configured.0.push(reader);
        }
        Ok(configured)
    }

    /// Adds a reader under the first free ID derived from `name` and returns it.
    ///
    /// # Errors
    ///
    /// Returns a [`ReaderConflict`] if the reader is already configured or its name is taken.
    /// If both apply, the already configured reader is reported.
    #[expect(clippy::missing_panics_doc, reason = "the candidates never end")]
    pub fn add(
        &mut self,
        name: ReaderName,
        signature: Signature,
        location: Location,
    ) -> Result<&Reader, ReaderConflict> {
        self.check_conflict(&name, &signature, &location)?;
        let id = ReaderId::candidates(&name)
            .find(|id| !self.has_id(id))
            .expect("the candidates never end");

        Ok(self.0.push_mut(Reader {
            id,
            name,
            signature,
            location,
        }))
    }

    /// The readers in the order they were added.
    #[must_use]
    pub fn as_slice(&self) -> &[Reader] {
        &self.0
    }

    fn has_id(&self, id: &ReaderId) -> bool {
        self.0.iter().any(|reader| reader.id == *id)
    }

    fn check_conflict(
        &self,
        name: &ReaderName,
        signature: &Signature,
        location: &Location,
    ) -> Result<(), ReaderConflict> {
        if let Some(existing) = self
            .0
            .iter()
            .find(|reader| reader.signature == *signature && reader.location == *location)
        {
            return Err(ReaderConflict::AlreadyConfigured(existing.name.clone()));
        }

        let lowercase_name = name.as_str().to_lowercase();
        if let Some(existing) = self
            .0
            .iter()
            .find(|reader| reader.name.as_str().to_lowercase() == lowercase_name)
        {
            return Err(ReaderConflict::Name(existing.name.clone()));
        }

        Ok(())
    }
}

/// The reason a reader cannot be part of the [`ConfiguredReaders`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReaderConflict {
    /// The ID is already used. Never returned by [`ConfiguredReaders::add`].
    Id(ReaderId),
    /// The name is already used, spelled as in the existing reader.
    Name(ReaderName),
    /// Signature and location already belong to the reader with this name.
    AlreadyConfigured(ReaderName),
}

impl fmt::Display for ReaderConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(id) => write!(f, "the reader ID {:?} is already used", id.as_str()),
            Self::Name(name) => write!(f, "the reader name {:?} is already used", name.as_str()),
            Self::AlreadyConfigured(name) => {
                write!(f, "the reader is already configured as {:?}", name.as_str())
            }
        }
    }
}

impl error::Error for ReaderConflict {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{ModelId, Serial};

    fn id(s: &str) -> ReaderId {
        ReaderId::new(s).expect("test reader ID should be valid")
    }

    fn name(s: &str) -> ReaderName {
        ReaderName::new(s).expect("test reader name should be valid")
    }

    fn loc(s: &str) -> Location {
        Location::new(s)
    }

    fn signature() -> Signature {
        Signature {
            model: ModelId {
                vendor: 0x05e3,
                product: 0x0764,
            },
            firmware: 0x0100,
            serial: Serial::new("000000002960"),
            slot_count: 2,
        }
    }

    fn other_signature() -> Signature {
        Signature {
            serial: Serial::new("058F63666485"),
            ..signature()
        }
    }

    fn reader(reader_id: &str, reader_name: &str, location: &str) -> Reader {
        Reader {
            id: id(reader_id),
            name: name(reader_name),
            signature: signature(),
            location: loc(location),
        }
    }

    fn loaded(readers: &[Reader]) -> ConfiguredReaders {
        ConfiguredReaders::new(readers.to_vec()).expect("test readers should not conflict")
    }

    mod new {
        use super::*;

        #[test]
        fn accepts_no_readers() {
            assert_eq!(
                ConfiguredReaders::new(vec![]),
                Ok(ConfiguredReaders::default())
            );
        }

        #[test]
        fn keeps_readers_and_their_order() {
            // The ID of a renamed reader no longer matches its name.
            let readers = [
                reader("studio", "Studio", "usb-1"),
                reader("desk", "Camera bag", "usb-2"),
            ];

            assert_eq!(loaded(&readers).as_slice(), readers);
        }

        #[test]
        fn rejects_a_duplicate_id() {
            let result = ConfiguredReaders::new(vec![
                reader("desk", "Desk", "usb-1"),
                reader("desk", "Studio", "usb-2"),
            ]);

            assert_eq!(result, Err(ReaderConflict::Id(id("desk"))));
        }

        #[test]
        fn rejects_names_differing_only_in_case() {
            let result = ConfiguredReaders::new(vec![
                reader("desk", "Desk", "usb-1"),
                reader("desk-2", "DESK", "usb-2"),
            ]);

            assert_eq!(result, Err(ReaderConflict::Name(name("Desk"))));
        }

        #[test]
        fn rejects_the_same_signature_and_location() {
            let result = ConfiguredReaders::new(vec![
                reader("desk", "Desk", "usb-1"),
                reader("studio", "Studio", "usb-1"),
            ]);

            assert_eq!(result, Err(ReaderConflict::AlreadyConfigured(name("Desk"))));
        }
    }

    mod add {
        use super::*;

        #[test]
        fn returns_and_stores_the_reader() {
            let mut configured = ConfiguredReaders::default();
            let expected = reader("desk-left", "Desk (left)", "usb-1");

            let added = configured.add(name("Desk (left)"), signature(), loc("usb-1"));

            assert_eq!(added, Ok(&expected));
            assert_eq!(configured.as_slice(), [expected]);
        }

        #[test]
        fn appends_after_existing_readers() {
            let studio = reader("studio", "Studio", "usb-1");
            let mut configured = loaded(std::slice::from_ref(&studio));

            configured
                .add(name("Desk"), signature(), loc("usb-2"))
                .expect("reader should be added");

            assert_eq!(
                configured.as_slice(),
                [studio, reader("desk", "Desk", "usb-2")]
            );
        }

        #[test]
        fn skips_an_id_kept_by_a_renamed_reader() {
            let mut configured = loaded(&[reader("desk", "Studio", "usb-1")]);

            let added = configured.add(name("Desk"), signature(), loc("usb-2"));

            assert_eq!(added, Ok(&reader("desk-2", "Desk", "usb-2")));
        }

        #[test]
        fn uses_the_first_free_id() {
            let mut configured = loaded(&[
                reader("desk", "Studio", "usb-1"),
                reader("desk-3", "Camera bag", "usb-3"),
            ]);

            let added = configured.add(name("Desk"), signature(), loc("usb-2"));

            assert_eq!(added, Ok(&reader("desk-2", "Desk", "usb-2")));
        }

        #[test]
        fn rejects_a_taken_name_ignoring_case() {
            let mut configured = loaded(&[reader("buro", "Büro", "usb-1")]);

            let result = configured.add(name("BÜRO"), signature(), loc("usb-2"));

            assert_eq!(result, Err(ReaderConflict::Name(name("Büro"))));
        }

        #[test]
        fn rejects_an_already_configured_reader() {
            let mut configured = loaded(&[reader("desk", "Desk", "usb-1")]);

            let result = configured.add(name("Studio"), signature(), loc("usb-1"));

            assert_eq!(result, Err(ReaderConflict::AlreadyConfigured(name("Desk"))));
        }

        #[test]
        fn reports_the_configured_reader_before_a_taken_name() {
            let mut configured = loaded(&[
                reader("desk", "Desk", "usb-1"),
                reader("studio", "Studio", "usb-2"),
            ]);

            // The name belongs to the first reader, signature and location to the second.
            let result = configured.add(name("Desk"), signature(), loc("usb-2"));

            assert_eq!(
                result,
                Err(ReaderConflict::AlreadyConfigured(name("Studio")))
            );
        }

        #[test]
        fn accepts_an_identical_reader_at_another_location() {
            let mut configured = loaded(&[reader("desk", "Desk", "usb-1")]);

            let added = configured.add(name("Studio"), signature(), loc("usb-2"));

            assert_eq!(added, Ok(&reader("studio", "Studio", "usb-2")));
        }

        #[test]
        fn accepts_a_different_reader_at_the_same_location() {
            let mut configured = loaded(&[reader("desk", "Desk", "usb-1")]);

            let added = configured.add(name("Studio"), other_signature(), loc("usb-1"));

            assert_eq!(
                added,
                Ok(&Reader {
                    signature: other_signature(),
                    ..reader("studio", "Studio", "usb-1")
                })
            );
        }

        #[test]
        fn leaves_the_readers_unchanged_on_conflict() {
            let mut configured = loaded(&[reader("desk", "Desk", "usb-1")]);
            let before = configured.clone();

            let result = configured.add(name("desk"), signature(), loc("usb-2"));

            assert!(result.is_err());
            assert_eq!(configured, before);
        }
    }
}
