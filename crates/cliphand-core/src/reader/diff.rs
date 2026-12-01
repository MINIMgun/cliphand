use std::collections::BTreeMap;

use super::{ConnectionId, ReaderId, Reconciliation};

/// A configured reader changed its status between two reconciliations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderEvent {
    pub reader: ReaderId,
    pub status: ReaderStatus,
}

/// Whether a configured reader is currently connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderStatus {
    Connected(ConnectionId),
    Missing,
}

/// Returns an event for every configured reader whose status differs from `previous`.
///
/// - Events are ordered by reader ID.
/// - A reader that only appears in `current` gets an event, so diffing against
///   [`Reconciliation::default`] reports the status of every configured reader.
/// - A reader that only appears in `previous`, e.g. one removed from the configuration, gets none.
/// - Unknown readers and suggestions are not compared.
///
/// # Examples
///
/// ```
/// use cliphand_core::reader::{
///     ConnectionId, ReaderEvent, ReaderId, ReaderStatus, Reconciliation, diff,
/// };
/// use std::collections::{BTreeMap, BTreeSet};
///
/// let desk = ReaderId::new("desk").unwrap();
/// let plugged_in = Reconciliation {
///     connected: BTreeMap::from([(desk.clone(), ConnectionId::new(1))]),
///     ..Reconciliation::default()
/// };
/// let unplugged = Reconciliation {
///     missing: BTreeSet::from([desk.clone()]),
///     ..Reconciliation::default()
/// };
///
/// // At startup, every configured reader is reported.
/// assert_eq!(
///     diff(&Reconciliation::default(), &plugged_in),
///     [ReaderEvent {
///         reader: desk.clone(),
///         status: ReaderStatus::Connected(ConnectionId::new(1)),
///     }]
/// );
///
/// // Afterwards, only changes are reported.
/// assert!(diff(&plugged_in, &plugged_in).is_empty());
/// assert_eq!(
///     diff(&plugged_in, &unplugged),
///     [ReaderEvent {
///         reader: desk,
///         status: ReaderStatus::Missing,
///     }]
/// );
/// ```
#[must_use]
pub fn diff(previous: &Reconciliation, current: &Reconciliation) -> Vec<ReaderEvent> {
    let previous = statuses(previous);
    let current = statuses(current);
    current
        .into_iter()
        .filter(|(id, status)| previous.get(*id) != Some(status))
        .map(|(id, status)| ReaderEvent {
            reader: id.clone(),
            status,
        })
        .collect()
}

fn statuses(
    Reconciliation {
        missing, connected, ..
    }: &Reconciliation,
) -> BTreeMap<&ReaderId, ReaderStatus> {
    missing
        .iter()
        .map(|id| (id, ReaderStatus::Missing))
        .chain(
            connected
                .iter()
                .map(|(id, &connection)| (id, ReaderStatus::Connected(connection))),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{Location, Suggestion};
    use std::collections::{BTreeMap, BTreeSet};

    fn id(s: &str) -> ReaderId {
        ReaderId::new(s).expect("test reader ID should be valid")
    }

    fn conn(n: u64) -> ConnectionId {
        ConnectionId::new(n)
    }

    fn with_connected(readers: &[(&str, u64)]) -> Reconciliation {
        Reconciliation {
            connected: readers.iter().map(|&(r, c)| (id(r), conn(c))).collect(),
            ..Reconciliation::default()
        }
    }

    fn with_missing(readers: &[&str]) -> Reconciliation {
        Reconciliation {
            missing: readers.iter().map(|&r| id(r)).collect(),
            ..Reconciliation::default()
        }
    }

    fn connected(reader: &str, connection: u64) -> ReaderEvent {
        ReaderEvent {
            reader: id(reader),
            status: ReaderStatus::Connected(conn(connection)),
        }
    }

    fn missing(reader: &str) -> ReaderEvent {
        ReaderEvent {
            reader: id(reader),
            status: ReaderStatus::Missing,
        }
    }

    #[test]
    fn nothing_configured_yields_no_events() {
        let none = Reconciliation::default();
        assert_eq!(diff(&none, &none), vec![]);
    }

    #[test]
    fn unchanged_status_yields_no_events() {
        let state = Reconciliation {
            connected: BTreeMap::from([(id("desk"), conn(1))]),
            missing: BTreeSet::from([id("cam")]),
            ..Reconciliation::default()
        };

        assert_eq!(diff(&state, &state), vec![]);
    }

    #[test]
    fn first_reconciliation_reports_a_connected_reader() {
        let result = diff(&Reconciliation::default(), &with_connected(&[("desk", 1)]));
        assert_eq!(result, vec![connected("desk", 1)]);
    }

    #[test]
    fn first_reconciliation_reports_a_missing_reader() {
        let result = diff(&Reconciliation::default(), &with_missing(&["desk"]));
        assert_eq!(result, vec![missing("desk")]);
    }

    #[test]
    fn missing_reader_that_connects_is_reported() {
        let result = diff(&with_missing(&["desk"]), &with_connected(&[("desk", 1)]));
        assert_eq!(result, vec![connected("desk", 1)]);
    }

    #[test]
    fn connected_reader_that_disconnects_is_reported_missing() {
        let result = diff(&with_connected(&[("desk", 1)]), &with_missing(&["desk"]));
        assert_eq!(result, vec![missing("desk")]);
    }

    #[test]
    fn reconnected_reader_reports_only_its_new_connection() {
        let result = diff(
            &with_connected(&[("desk", 1)]),
            &with_connected(&[("desk", 2)]),
        );

        assert_eq!(result, vec![connected("desk", 2)]);
    }

    #[test]
    fn reader_no_longer_configured_yields_no_event() {
        let result = diff(&with_connected(&[("desk", 1)]), &Reconciliation::default());
        assert_eq!(result, vec![]);
    }

    #[test]
    fn events_are_ordered_by_reader_id_across_statuses() {
        let previous = Reconciliation {
            connected: BTreeMap::from([(id("b"), conn(1))]),
            missing: BTreeSet::from([id("a"), id("c")]),
            ..Reconciliation::default()
        };
        let current = Reconciliation {
            connected: BTreeMap::from([(id("a"), conn(2)), (id("c"), conn(3))]),
            missing: BTreeSet::from([id("b")]),
            ..Reconciliation::default()
        };

        assert_eq!(
            diff(&previous, &current),
            vec![connected("a", 2), missing("b"), connected("c", 3)]
        );
    }

    #[test]
    fn unknown_readers_and_suggestions_yield_no_events() {
        let previous = with_missing(&["desk"]);
        let current = Reconciliation {
            suggestions: vec![Suggestion {
                connection: conn(1),
                location: Location::new("usb-2"),
                candidates: BTreeSet::from([id("desk")]),
            }],
            unknown: BTreeSet::from([conn(2)]),
            ..with_missing(&["desk"])
        };

        assert_eq!(diff(&previous, &current), vec![]);
    }
}
