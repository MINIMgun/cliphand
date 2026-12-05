use super::{ConnectionId, DetectedReader, Location, Reader, ReaderId, Signature};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reconciliation {
    pub connected: BTreeMap<ReaderId, ConnectionId>,
    /// Includes the candidates of suggestions.
    pub missing: BTreeSet<ReaderId>,
    /// In detection order.
    pub suggestions: Vec<Suggestion>,
    pub unknown: BTreeSet<ConnectionId>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub connection: ConnectionId,
    pub location: Location,
    pub candidates: BTreeSet<ReaderId>,
}

/// Matches the configured readers against the detected ones.
///
/// - A detected reader with the signature and location of a configured reader is connected.
/// - The location is not part of the signature. A detected reader with the signature of one or
///   more unmatched configured readers, e.g. a reader moved to another port or one of several
///   identical readers, becomes a [`Suggestion`] that the user has to confirm.
/// - Every other detected reader is unknown.
/// - Configured readers without an exact match are missing, including suggestion candidates.
///
/// # Examples
///
/// ```
/// use cliphand_core::reader::{
///     ConnectionId, DetectedReader, Location, ModelId, Reader, ReaderId, ReaderName, Signature,
///     reconcile,
/// };
///
/// let signature = Signature {
///     model: ModelId { vendor: 0x05e3, product: 0x0764 },
///     firmware: 0x0100,
///     serial: None,
///     slot_count: 2,
/// };
/// let desk = Reader {
///     id: ReaderId::new("desk").unwrap(),
///     name: ReaderName::new("Desk").unwrap(),
///     signature: signature.clone(),
///     location: Location::new("usb-1"),
/// };
/// // The same reader, plugged into another port.
/// let moved = DetectedReader {
///     connection: ConnectionId::new(1),
///     signature,
///     location: Location::new("usb-2"),
/// };
///
/// let result = reconcile(&[desk.clone()], &[moved]);
///
/// assert!(result.connected.is_empty());
/// assert!(result.missing.contains(&desk.id));
/// assert!(result.suggestions[0].candidates.contains(&desk.id));
/// ```
#[must_use]
pub fn reconcile(configured: &[Reader], detected: &[DetectedReader]) -> Reconciliation {
    let ExactMatches {
        connected,
        unmatched_configured,
        unmatched_detected,
    } = match_exactly(configured, detected);

    let missing = unmatched_configured
        .iter()
        .map(|reader| reader.id.clone())
        .collect();

    let mut suggestions = Vec::new();
    let mut unknown = BTreeSet::new();
    for detected_reader in unmatched_detected {
        let candidates = ids_with_signature(&unmatched_configured, &detected_reader.signature);
        if candidates.is_empty() {
            unknown.insert(detected_reader.connection);
        } else {
            suggestions.push(Suggestion {
                connection: detected_reader.connection,
                location: detected_reader.location.clone(),
                candidates,
            });
        }
    }

    Reconciliation {
        connected,
        missing,
        suggestions,
        unknown,
    }
}

struct ExactMatches<'a> {
    connected: BTreeMap<ReaderId, ConnectionId>,
    unmatched_configured: Vec<&'a Reader>,
    unmatched_detected: Vec<&'a DetectedReader>,
}

fn match_exactly<'a>(configured: &'a [Reader], detected: &'a [DetectedReader]) -> ExactMatches<'a> {
    let mut connected = BTreeMap::new();
    let mut unmatched_configured = Vec::new();
    let mut unmatched_detected: Vec<&DetectedReader> = detected.iter().collect();

    for reader in configured {
        match take_exact_match(reader, &mut unmatched_detected) {
            Some(detected_reader) => {
                connected.insert(reader.id.clone(), detected_reader.connection);
            }
            None => unmatched_configured.push(reader),
        }
    }

    ExactMatches {
        connected,
        unmatched_configured,
        unmatched_detected,
    }
}

fn take_exact_match<'a>(
    reader: &Reader,
    detected: &mut Vec<&'a DetectedReader>,
) -> Option<&'a DetectedReader> {
    let position = detected
        .iter()
        .position(|detected_reader| is_exact_match(reader, detected_reader))?;
    Some(detected.remove(position))
}

fn is_exact_match(reader: &Reader, detected_reader: &DetectedReader) -> bool {
    reader.signature == detected_reader.signature && reader.location == detected_reader.location
}

fn ids_with_signature(readers: &[&Reader], signature: &Signature) -> BTreeSet<ReaderId> {
    readers
        .iter()
        .filter(|reader| reader.signature == *signature)
        .map(|reader| reader.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{ModelId, ReaderName, Serial};

    fn id(s: &str) -> ReaderId {
        ReaderId::new(s).expect("test reader ID should be valid")
    }

    fn conn(n: u64) -> ConnectionId {
        ConnectionId::new(n)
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
            model: ModelId {
                vendor: 0x0bda,
                product: 0x0158,
            },
            ..signature()
        }
    }

    fn configured(reader: &str, signature: Signature, location: &str) -> Reader {
        Reader {
            id: id(reader),
            name: ReaderName::new(reader).expect("test reader name should be valid"),
            signature,
            location: loc(location),
        }
    }

    fn detected(connection: u64, signature: Signature, location: &str) -> DetectedReader {
        DetectedReader {
            connection: conn(connection),
            signature,
            location: loc(location),
        }
    }

    #[test]
    fn nothing_configured_and_nothing_detected() {
        assert_eq!(reconcile(&[], &[]), Reconciliation::default());
    }

    #[test]
    fn same_signature_and_location_is_connected() {
        let result = reconcile(
            &[configured("desk", signature(), "usb-1")],
            &[detected(1, signature(), "usb-1")],
        );

        assert_eq!(
            result,
            Reconciliation {
                connected: BTreeMap::from([(id("desk"), conn(1))]),
                ..Reconciliation::default()
            }
        );
    }

    #[test]
    fn configured_reader_without_detected_reader_is_missing() {
        let result = reconcile(&[configured("desk", signature(), "usb-1")], &[]);

        assert_eq!(
            result,
            Reconciliation {
                missing: BTreeSet::from([id("desk")]),
                ..Reconciliation::default()
            }
        );
    }

    #[test]
    fn detected_reader_without_configured_signature_is_unknown() {
        let result = reconcile(&[], &[detected(1, signature(), "usb-1")]);

        assert_eq!(
            result,
            Reconciliation {
                unknown: BTreeSet::from([conn(1)]),
                ..Reconciliation::default()
            }
        );
    }

    #[test]
    fn same_location_with_different_signature_is_unknown() {
        let result = reconcile(
            &[configured("desk", signature(), "usb-1")],
            &[detected(1, other_signature(), "usb-1")],
        );

        assert_eq!(
            result,
            Reconciliation {
                missing: BTreeSet::from([id("desk")]),
                unknown: BTreeSet::from([conn(1)]),
                ..Reconciliation::default()
            }
        );
    }

    #[test]
    fn every_signature_field_must_match() {
        let variants = [
            Signature {
                model: ModelId {
                    vendor: 0x05e3,
                    product: 0x0765,
                },
                ..signature()
            },
            Signature {
                firmware: 0x0200,
                ..signature()
            },
            Signature {
                serial: Serial::new("058F63666485"),
                ..signature()
            },
            Signature {
                serial: None,
                ..signature()
            },
            Signature {
                slot_count: 1,
                ..signature()
            },
        ];

        for variant in variants {
            let result = reconcile(
                &[configured("desk", signature(), "usb-1")],
                &[detected(1, variant.clone(), "usb-1")],
            );

            assert_eq!(
                result.unknown,
                BTreeSet::from([conn(1)]),
                "{variant:?} should not match"
            );
        }
    }

    #[test]
    fn same_signature_at_other_location_is_suggested() {
        let result = reconcile(
            &[configured("desk", signature(), "usb-1")],
            &[detected(1, signature(), "usb-2")],
        );

        assert_eq!(
            result,
            Reconciliation {
                missing: BTreeSet::from([id("desk")]),
                suggestions: vec![Suggestion {
                    connection: conn(1),
                    location: loc("usb-2"),
                    candidates: BTreeSet::from([id("desk")]),
                }],
                ..Reconciliation::default()
            }
        );
    }

    #[test]
    fn several_readers_with_same_signature_are_all_candidates() {
        let result = reconcile(
            &[
                configured("desk-left", signature(), "usb-1"),
                configured("desk-right", signature(), "usb-2"),
            ],
            &[detected(1, signature(), "usb-3")],
        );

        assert_eq!(
            result,
            Reconciliation {
                missing: BTreeSet::from([id("desk-left"), id("desk-right")]),
                suggestions: vec![Suggestion {
                    connection: conn(1),
                    location: loc("usb-3"),
                    candidates: BTreeSet::from([id("desk-left"), id("desk-right")]),
                }],
                ..Reconciliation::default()
            }
        );
    }

    #[test]
    fn connected_reader_is_not_a_candidate_regardless_of_detection_order() {
        let result = reconcile(
            &[
                configured("desk-left", signature(), "usb-1"),
                configured("desk-right", signature(), "usb-2"),
            ],
            &[
                detected(1, signature(), "usb-3"),
                detected(2, signature(), "usb-1"),
            ],
        );

        assert_eq!(
            result,
            Reconciliation {
                connected: BTreeMap::from([(id("desk-left"), conn(2))]),
                missing: BTreeSet::from([id("desk-right")]),
                suggestions: vec![Suggestion {
                    connection: conn(1),
                    location: loc("usb-3"),
                    candidates: BTreeSet::from([id("desk-right")]),
                }],
                ..Reconciliation::default()
            }
        );
    }

    #[test]
    fn a_candidate_can_appear_in_several_suggestions_in_detection_order() {
        let result = reconcile(
            &[configured("desk", signature(), "usb-1")],
            &[
                detected(2, signature(), "usb-3"),
                detected(1, signature(), "usb-2"),
            ],
        );

        assert_eq!(
            result,
            Reconciliation {
                missing: BTreeSet::from([id("desk")]),
                suggestions: vec![
                    Suggestion {
                        connection: conn(2),
                        location: loc("usb-3"),
                        candidates: BTreeSet::from([id("desk")]),
                    },
                    Suggestion {
                        connection: conn(1),
                        location: loc("usb-2"),
                        candidates: BTreeSet::from([id("desk")]),
                    },
                ],
                ..Reconciliation::default()
            }
        );
    }

    #[test]
    fn connected_suggested_missing_and_unknown_together() {
        let result = reconcile(
            &[
                configured("desk", signature(), "usb-1"),
                configured("travel", other_signature(), "usb-2"),
                configured("spare", other_signature(), "usb-4"),
            ],
            &[
                detected(1, signature(), "usb-1"),
                detected(2, other_signature(), "usb-3"),
                detected(
                    3,
                    Signature {
                        slot_count: 4,
                        ..signature()
                    },
                    "usb-5",
                ),
            ],
        );

        assert_eq!(
            result,
            Reconciliation {
                connected: BTreeMap::from([(id("desk"), conn(1))]),
                missing: BTreeSet::from([id("spare"), id("travel")]),
                suggestions: vec![Suggestion {
                    connection: conn(2),
                    location: loc("usb-3"),
                    candidates: BTreeSet::from([id("spare"), id("travel")]),
                }],
                unknown: BTreeSet::from([conn(3)]),
            }
        );
    }

    mod invariants {
        use super::*;

        const LOCATIONS: [&str; 3] = ["usb-1", "usb-2", "usb-3"];

        #[test]
        fn every_reader_ends_up_in_exactly_one_category() {
            for configured in all_configured_setups() {
                for detected in all_detected_setups() {
                    let result = reconcile(&configured, &detected);
                    assert_invariants(&configured, &detected, &result);
                }
            }
        }

        /// Every combination of up to three readers, built from two signatures and three
        /// locations. Signature and location are unique per reader, as in a valid config.
        fn all_configured_setups() -> Vec<Vec<Reader>> {
            let signatures = [signature(), other_signature()];
            let options: Vec<(Signature, &str)> = signatures
                .iter()
                .flat_map(|signature| LOCATIONS.map(|location| (signature.clone(), location)))
                .collect();

            (0..1u32 << options.len())
                .filter(|selection| selection.count_ones() <= 3)
                .map(|selection| {
                    options
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| selection & (1 << index) != 0)
                        .map(|(index, (signature, location))| {
                            configured(&format!("reader-{index}"), signature.clone(), location)
                        })
                        .collect()
                })
                .collect()
        }

        /// Every location is empty or holds a reader with one of two signatures.
        fn all_detected_setups() -> Vec<Vec<DetectedReader>> {
            let slots = [None, Some(signature()), Some(other_signature())];
            let mut setups = vec![Vec::new()];
            for (index, location) in LOCATIONS.iter().enumerate() {
                setups = setups
                    .into_iter()
                    .flat_map(|setup| {
                        slots.iter().map(move |slot| {
                            let mut setup = setup.clone();
                            if let Some(signature) = slot {
                                setup.push(detected(index as u64, signature.clone(), location));
                            }
                            setup
                        })
                    })
                    .collect();
            }
            setups
        }

        fn assert_invariants(
            configured: &[Reader],
            detected: &[DetectedReader],
            result: &Reconciliation,
        ) {
            let context = format!(
                "\nconfigured: {configured:#?}\ndetected: {detected:#?}\nresult: {result:#?}"
            );

            for reader in configured {
                let connected = result.connected.contains_key(&reader.id);
                let missing = result.missing.contains(&reader.id);
                assert!(
                    connected != missing,
                    "{:?} must be either connected or missing{context}",
                    reader.id
                );
            }
            assert_eq!(
                result.connected.len() + result.missing.len(),
                configured.len(),
                "only configured readers can be connected or missing{context}"
            );

            for reader in detected {
                let connected = result
                    .connected
                    .values()
                    .filter(|connection| **connection == reader.connection)
                    .count();
                let suggested = result
                    .suggestions
                    .iter()
                    .filter(|suggestion| suggestion.connection == reader.connection)
                    .count();
                let unknown = usize::from(result.unknown.contains(&reader.connection));
                assert_eq!(
                    connected + suggested + unknown,
                    1,
                    "{:?} must be either connected, suggested or unknown{context}",
                    reader.connection
                );
            }
            assert_eq!(
                result.connected.len() + result.suggestions.len() + result.unknown.len(),
                detected.len(),
                "only detected readers can be connected, suggested or unknown{context}"
            );

            for suggestion in &result.suggestions {
                assert!(
                    !suggestion.candidates.is_empty(),
                    "{:?} must have candidates{context}",
                    suggestion.connection
                );
                assert!(
                    suggestion.candidates.is_subset(&result.missing),
                    "candidates of {:?} must be missing{context}",
                    suggestion.connection
                );
            }
        }
    }
}
