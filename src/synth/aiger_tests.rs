//! The AIGER format, and the conversion of modules to and from it.

// The numbers are small, so the arithmetic on them cannot overflow.
#![allow(clippy::arithmetic_side_effects)]

use super::*;

fn lit(code: u32) -> AigLit {
    AigLit::new(code / 2).unwrap().invert_if(code % 2 == 1)
}

fn output(code: u32) -> AigOutput {
    AigOutput {
        lit: lit(code),
        name: None,
    }
}

/// Every kind of latch, constants, names, and a difference that takes more
/// than one byte.
fn example() -> Aig {
    let latch = |next, init, name: Option<&str>| Latch {
        next: lit(next),
        init,
        name: name.map(str::to_string),
    };
    let mut inputs = vec![None; 100];
    inputs[1] = Some("a[3] or so".to_string());
    Aig {
        inputs,
        latches: vec![
            latch(208, LatchInit::Zero, None),
            latch(209, LatchInit::One, Some("q")),
            latch(1, LatchInit::Unknown, None),
        ],
        ands: vec![[lit(3), lit(2)], [lit(208), lit(1)]],
        outputs: vec![output(0), output(211)],
    }
}

/// The half adder of the format's specification.
#[test]
fn the_bytes_are_those_of_the_specification() {
    let aig = Aig {
        inputs: vec![Some("x".into()), Some("y".into())],
        latches: vec![],
        ands: vec![[lit(4), lit(2)], [lit(5), lit(3)], [lit(9), lit(7)]],
        outputs: vec![output(10), output(6)],
    };
    let bytes = aig.write().unwrap();
    assert_eq!(
        bytes,
        b"aig 5 2 0 2 3\n10\n6\n\x02\x02\x03\x02\x01\x02i0 x\ni1 y\n"
    );
    assert_eq!(Aig::read(&bytes).unwrap(), aig);
}

#[test]
fn a_file_keeps_the_whole_graph() {
    let aig = example();
    let mut bytes = aig.write().unwrap();
    assert_eq!(Aig::read(&bytes).unwrap(), aig);
    bytes.extend(b"c\nany \xff bytes");
    assert_eq!(Aig::read(&bytes).unwrap(), aig);
    let empty = Aig::default();
    assert_eq!(Aig::read(&empty.write().unwrap()).unwrap(), empty);
}

/// A damaged file gives an error or another valid graph, and never a panic.
#[test]
fn damaged_files_do_not_panic() {
    let bytes = example().write().unwrap();
    let table = bytes.windows(3).position(|w| w == b"i1 ").unwrap();
    for end in 0..bytes.len() {
        let read = Aig::read(&bytes[..end]);
        assert!(end >= table || read.is_err(), "cut at {end}");
    }
    for at in 0..bytes.len() {
        for value in [0, 1, b' ', b'\n', b'0', b'9', 0x7f, 0x80, 0xff] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            if let Ok(aig) = Aig::read(&damaged) {
                aig.check().unwrap();
            }
        }
    }
}

#[test]
fn malformed_files_are_rejected() {
    for (file, part) in [
        (&b""[..], "middle of a line"),
        (b"aag 0 0 0 0 0\n", "ASCII"),
        (b"abc 0 0 0 0 0\n", "must start with"),
        (b"aig 0 0 0 0\n", "five numbers"),
        (b"aig 0 0 0 +0 0\n", "malformed number"),
        (b"aig 2 1 0 0 0\n", "M = I + L + A"),
        (b"aig 4294967295 4294967295 1 0 0\n0\n", "M = I + L + A"),
        (b"aig 4294967295 4294967295 0 0 0\n", "inputs"),
        (b"aig 0 0 0 0 0 1\n0\n", "bad states"),
        (b"aig 1 0 1 0 0\n0 3\n", "initial value"),
        (b"aig 1 0 1 0 0\n0 1 1\n", "initial value"),
        (b"aig 0 0 0 1 0\n2\n", "does not exist"),
        (b"aig 1 0 0 0 1\n\x00\x00", "invalid graph"),
        (b"aig 1 0 0 0 1\n\x03\x00", "AND is malformed"),
        (b"aig 1 0 0 0 1\n\xff\xff\xff\xff\xff\x00", "malformed"),
        (b"aig 1 1 0 0 0\ni1 a\n", "valid symbol"),
        (b"aig 1 1 0 0 0\ni0 a\ni0 b\n", "valid symbol"),
        (b"aig 0 0 0 0 0\n\n", "valid symbol"),
    ] {
        let error = Aig::read(file).unwrap_err().to_string();
        assert!(error.contains(part), "expected '{part}' in: {error}");
    }
}

#[test]
fn invalid_graphs_are_not_written() {
    let with = |f: fn(&mut Aig)| {
        let mut aig = example();
        f(&mut aig);
        aig.write().unwrap_err().to_string()
    };
    assert!(with(|a| a.ands[0] = [lit(2), lit(3)]).contains("operands"));
    assert!(with(|a| a.ands[0] = [lit(208), lit(2)]).contains("operands"));
    assert!(with(|a| a.outputs[0].lit = lit(212)).contains("does not exist"));
    assert!(with(|a| a.latches[0].next = lit(212)).contains("does not exist"));
    assert!(with(|a| a.inputs[0] = Some("a\nb".into())).contains("name"));
}
