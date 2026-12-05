use std::hint::black_box;

use cliphand_core::reader::reconcile;
use cliphand_core::reader::{
    ConnectionId, DetectedReader, Location, ModelId, Reader, ReaderId, ReaderName, Serial,
    Signature,
};
use divan::{AllocProfiler, Bencher};

#[global_allocator]
static ALLOC: AllocProfiler = AllocProfiler::system();

const SIZES: &[usize] = &[1, 10, 100, 1000];

fn main() {
    divan::main();
}

/// Three readers, all on their confirmed ports.
#[divan::bench]
fn typical_setup(bencher: Bencher) {
    let configured = configured_readers(3);
    let detected = detected_readers(3, "usb");

    bencher.bench_local(|| reconcile(black_box(&configured), black_box(&detected)));
}

/// Every reader is on its confirmed port.
#[divan::bench(args = SIZES)]
fn all_connected(bencher: Bencher, n: usize) {
    let configured = configured_readers(n);
    // Reversed, so every exact match is found at the end of the remaining list.
    let detected: Vec<_> = detected_readers(n, "usb").into_iter().rev().collect();

    bencher.bench_local(|| reconcile(black_box(&configured), black_box(&detected)));
}

/// Identical readers, all on other ports: every suggestion lists every configured reader.
#[divan::bench(args = SIZES)]
fn all_moved(bencher: Bencher, n: usize) {
    let configured = configured_readers(n);
    let detected = detected_readers(n, "moved");

    bencher.bench_local(|| reconcile(black_box(&configured), black_box(&detected)));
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

fn configured_readers(n: usize) -> Vec<Reader> {
    (0..n)
        .map(|i| Reader {
            id: ReaderId::new(&format!("reader-{i}")).expect("generated reader ID should be valid"),
            name: ReaderName::new(&format!("Reader {i}"))
                .expect("generated reader name should be valid"),
            signature: signature(),
            location: Location::new(&format!("usb-{i}")),
        })
        .collect()
}

fn detected_readers(n: usize, port_prefix: &str) -> Vec<DetectedReader> {
    (0..n)
        .map(|i| DetectedReader {
            connection: ConnectionId::new(i as u64),
            signature: signature(),
            location: Location::new(&format!("{port_prefix}-{i}")),
        })
        .collect()
}
