use super::*;
use std::{net::TcpListener, thread};

fn text(b: &mut Vec<u8>, s: &str) {
    b.extend((s.len() as u16 + 1).to_le_bytes());
    b.extend(s.as_bytes());
    b.push(0)
}
fn fixture(kind: u32, slot: &str, mode: &str, flags: u32) -> Vec<u8> {
    let mut b = vec![0; 4];
    b.extend(kind.to_le_bytes());
    for s in ["RAM", "Brand", "", "v1", "", slot] {
        text(&mut b, s)
    }
    b.extend([1, 0, 0, 0, 0, 0]);
    text(&mut b, mode);
    for n in [7, flags, 0, 0, 0, 0, 0, 0, 1] {
        b.extend(n.to_le_bytes());
    }
    b.extend([0, 0, 1, 0]);
    text(&mut b, "Module");
    for n in [1u32, 2, 2, 2] {
        b.extend(n.to_le_bytes());
    }
    b.extend([0, 0, 2, 0]);
    for n in 0u32..2 {
        text(&mut b, "LED");
        b.extend(n.to_le_bytes());
    }
    b.extend([2, 0]);
    b.extend([0; 8]);
    let size = b.len() as u32;
    b[..4].copy_from_slice(&size.to_le_bytes());
    b
}
fn ram(slot: &str) -> Vec<u8> {
    fixture(1, slot, "Direct", 32)
}
fn packet(index: u32, id: u32, data: &[u8]) -> Vec<u8> {
    let mut b = b"ORGB".to_vec();
    for n in [index, id, data.len() as u32] {
        b.extend(n.to_le_bytes());
    }
    b.extend(data);
    b
}
fn fake<T>(
    server: impl FnOnce(&mut TcpStream) + Send + 'static,
    run: impl FnOnce(SocketAddr) -> T,
) -> T {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let task = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        expect(&mut s, packet(0, 40, &[2, 0, 0, 0]));
        server(&mut s);
        let mut rest = Vec::new();
        s.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty(), "unexpected output {rest:?}");
    });
    let result = run(addr);
    task.join().unwrap();
    result
}
fn expect(s: &mut TcpStream, b: Vec<u8>) {
    let mut got = vec![0; b.len()];
    s.read_exact(&mut got).unwrap();
    assert_eq!(got, b)
}
fn inventory(s: &mut TcpStream, items: &[Vec<u8>], order: &[usize]) {
    s.write_all(&packet(0, 40, &[5, 0, 0, 0])).unwrap();
    expect(s, packet(0, 0, &[]));
    s.write_all(&packet(0, 0, &(items.len() as u32).to_le_bytes()))
        .unwrap();
    for &i in order {
        expect(s, packet(i as u32, 1, &[2, 0, 0, 0]));
        s.write_all(&packet(i as u32, 1, &items[i])).unwrap()
    }
}
fn scan(items: Vec<Vec<u8>>) -> Vec<Device> {
    fake(
        move |s| inventory(s, &items, &(0..items.len()).collect::<Vec<_>>()),
        |a| Client::connect(a).unwrap().scan(None),
    )
    .unwrap()
}
#[test]
fn only_active_direct_unique_dram() {
    let mut inactive = ram("F");
    let pos = inactive.windows(6).position(|s| s == b"Direct").unwrap();
    inactive[pos - 6] = 1;
    let devices = scan(vec![
        fixture(0, "A", "Direct", 32),
        fixture(2, "B", "Direct", 32),
        fixture(1, "C", "Static", 32),
        fixture(1, "D", "Direct", 0),
        ram(""),
        ram("E"),
        ram("e"),
        inactive,
        ram("G"),
    ]);
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "RAM (g)");
}
#[test]
fn one_solid_update_for_selected_index_only() {
    let d = scan(vec![ram("A"), ram("B"), ram("C")])[1].clone();
    fake(
        |s| {
            let mut b = ram("B");
            *b.last_mut().unwrap() = 55;
            inventory(s, &[ram("A"), b, ram("C")], &[0, 2, 1]);
            expect(
                s,
                packet(1, 1050, &[14, 0, 0, 0, 2, 0, 10, 20, 30, 0, 10, 20, 30, 0]),
            );
        },
        |a| Client::connect(a).unwrap().set(&d, [10, 20, 30]),
    )
    .unwrap();
}
#[test]
fn stale_or_ambiguous_target_never_written() {
    let d = scan(vec![ram("A"), ram("B")]).remove(0);
    let mut replaced = ram("A");
    replaced[10] = b'X';
    for pair in [
        [ram("B"), ram("A")],
        [ram("A"), ram("A")],
        [replaced, ram("B")],
        [fixture(0, "A", "Direct", 32), ram("B")],
    ] {
        assert!(fake(
            move |s| inventory(s, &pair, &[1, 0]),
            |a| Client::connect(a).unwrap().set(&d, [1; 3])
        )
        .is_err());
    }
    assert!(fake(
        |s| inventory(s, &[ram("A")], &[]),
        |a| Client::connect(a).unwrap().set(&d, [1; 3])
    )
    .is_err());
}
#[test]
fn rejects_truncation_trailing_bytes_and_bad_lengths() {
    let good = ram("A");
    let bad = |b: &[u8]| {
        assert!(!matches!(
            descriptor::parse(0, 1, b, &mut vec![]),
            Ok(Some(_))
        ))
    };
    for n in 4..good.len() {
        let mut b = good[..n].to_vec();
        b[..4].copy_from_slice(&(n as u32).to_le_bytes());
        bad(&b)
    }
    let mut b = good.clone();
    b.push(1);
    let n = b.len() as u32;
    b[..4].copy_from_slice(&n.to_le_bytes());
    bad(&b);
    let mut b = good;
    b[8..10].fill(255);
    bad(&b);
}
#[test]
fn rejects_bad_headers_and_protocol() {
    // Send only the invalid header: unread payloads cause TCP reset on Windows.
    let mut magic = packet(0, 40, &[2; 4])[..16].to_vec();
    magic[0] = 0;
    let mut huge = packet(0, 40, &[]);
    huge[12..].fill(255);
    for b in [
        magic,
        huge,
        packet(1, 40, &[2; 4])[..16].to_vec(),
        packet(0, 100, &[]),
        packet(0, 40, &[1, 0, 0, 0]),
    ] {
        assert!(fake(
            move |s| s.write_all(&b).unwrap(),
            |a| Client::connect(a).is_err()
        ));
    }
    assert!(fake(
        |s| inventory(s, &vec![vec![]; 65], &[]),
        |a| Client::connect(a).unwrap().scan(None)
    )
    .is_err());
}
#[test]
fn silent_server_times_out() {
    let start = Instant::now();
    assert!(fake(|_| {}, |a| Client::connect(a).is_err()));
    assert!(start.elapsed() < Duration::from_secs(3));
}
