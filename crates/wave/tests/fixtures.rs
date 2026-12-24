//! Tests against real waveforms written by nvc, in tests/fixtures/waves/
//! (regenerate with `bash scripts/capture-nvc-fixtures.sh`). Each check
//! runs on both the FST and the VCD version of the same simulation.

use std::path::PathBuf;
use std::time::Duration;

use studio_core::{CancelToken, Logic, Radix, SimTime, Value, format_value, parse_logic_vector};
use wave::{PortDirection, ScopeKind, SignalKind, Waveform, open_in_background};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/waves").join(name)
}

fn open(name: &str) -> Waveform {
    Waveform::open(&fixture(name)).unwrap_or_else(|error| panic!("{error}"))
}

fn ns(value: u64) -> SimTime {
    SimTime::from_femtoseconds(value * 1_000_000)
}

/// Opens a fixture and loads every signal in it.
fn open_and_load_all(name: &str) -> Waveform {
    let mut wave = open(name);
    let all = wave.all_signals();
    wave.load(&all, &CancelToken::new());
    wave
}

fn value(wave: &Waveform, path: &str, time: SimTime) -> Value {
    let id = wave.find_signal(path).unwrap_or_else(|| panic!("no signal {path}"));
    wave.value_at(id, time).unwrap_or_else(|| panic!("{path} has no value at {time}"))
}

fn logic(text: &str) -> Value {
    Value::Logic(parse_logic_vector(text).unwrap())
}

fn text(text: &str) -> Value {
    Value::Text(text.to_string())
}

/// The resolution table from IEEE 1164 (std_logic_1164 package body),
/// copied from the standard: row = one driver, column = the other, both in
/// the order U X 0 1 Z W L H -.
const IEEE_RESOLUTION_TABLE: [&str; 9] = [
    "UUUUUUUUU", // U
    "UXXXXXXXX", // X
    "UX0X0000X", // 0
    "UXX11111X", // 1
    "UX01ZWLHX", // Z
    "UX01WWWWX", // W
    "UX01LWLWX", // L
    "UX01HWWHX", // H
    "UXXXXXXXX", // -
];

#[test]
fn std_logic_resolution_matches_the_ieee_table() {
    let order = parse_logic_vector("UX01ZWLH-").unwrap();
    for file in ["resolution_tb.fst", "resolution_tb.vcd"] {
        let wave = open_and_load_all(file);
        for (a, row) in IEEE_RESOLUTION_TABLE.iter().enumerate() {
            let expected_row = parse_logic_vector(row).unwrap();
            for b in 0..9 {
                // Step n runs from n*10 ns; look half-way through it.
                let time = ns((a * 9 + b) as u64 * 10 + 5);
                let context = format!("{file}: {} with {} at {time}", order[a], order[b]);
                assert_eq!(value(&wave, "resolution_tb.driver_a", time), Value::Logic(vec![order[a]]), "{context}");
                assert_eq!(value(&wave, "resolution_tb.driver_b", time), Value::Logic(vec![order[b]]), "{context}");
                assert_eq!(
                    value(&wave, "resolution_tb.resolved", time),
                    Value::Logic(vec![expected_row[b]]),
                    "{context}"
                );
            }
        }
    }
}

#[test]
fn tree_of_scopes_and_signals() {
    for file in ["types_tb.fst", "types_tb.vcd"] {
        let wave = open(file);
        let top = wave.top_scopes();
        assert_eq!(top.len(), 1, "{file}");
        let tb = wave.scope(top[0]);
        assert_eq!((tb.name.as_str(), tb.kind), ("types_tb", ScopeKind::Instance), "{file}");

        let names: Vec<String> = tb.signals.iter().map(|&id| wave.signal(id).name).collect();
        assert_eq!(names, ["sl", "bus8", "snum", "state", "count", "flag", "b", "r", "t"], "{file}");

        let children: Vec<(String, ScopeKind)> =
            tb.scopes.iter().map(|&id| wave.scope(id)).map(|s| (s.name, s.kind)).collect();
        assert_eq!(
            children,
            [("rec".to_string(), ScopeKind::Record), ("nested".to_string(), ScopeKind::Block)],
            "{file}"
        );
        let rec = wave.scope(tb.scopes[0]);
        assert_eq!(rec.path, "types_tb.rec");
        let fields: Vec<String> = rec.signals.iter().map(|&id| wave.signal(id).path).collect();
        assert_eq!(fields, ["types_tb.rec.valid", "types_tb.rec.count"], "{file}");
    }
}

#[test]
fn signal_types_and_kinds() {
    for file in ["types_tb.fst", "types_tb.vcd"] {
        let wave = open(file);
        let info = |path: &str| wave.signal(wave.find_signal(path).unwrap());
        let check = |path: &str, vhdl_type: &str, kind: SignalKind| {
            let signal = info(path);
            assert_eq!(signal.vhdl_type.as_deref(), Some(vhdl_type), "{file} {path}");
            assert_eq!(signal.kind, kind, "{file} {path}");
        };
        check("types_tb.sl", "STD_LOGIC", SignalKind::Logic { width: 1 });
        check("types_tb.bus8", "STD_LOGIC_VECTOR", SignalKind::Logic { width: 8 });
        check("types_tb.snum", "SIGNED", SignalKind::Logic { width: 8 });
        check("types_tb.count", "INTEGER", SignalKind::Logic { width: 32 });
        check("types_tb.state", "STATE_T", SignalKind::Text);
        check("types_tb.flag", "BOOLEAN", SignalKind::Text);
        check("types_tb.r", "REAL", SignalKind::Real);
        check("types_tb.t", "TIME", SignalKind::Text);
        // Names are found regardless of case, like VHDL.
        assert!(wave.find_signal("TYPES_TB.REC.VALID").is_some());
        assert!(wave.find_signal("types_tb.no_such").is_none());
    }
}

#[test]
fn values_of_every_type_over_time() {
    for file in ["types_tb.fst", "types_tb.vcd"] {
        let wave = open_and_load_all(file);
        let at = |path: &str, time: u64| value(&wave, &format!("types_tb.{path}"), ns(time));

        // std_logic through its values: U at start, then X Z W - L H.
        let sl: Vec<Value> = [5, 15, 25, 35, 45, 55, 65].iter().map(|&t| at("sl", t)).collect();
        assert_eq!(sl, ["U", "X", "Z", "W", "-", "L", "H"].map(logic), "{file}");

        assert_eq!(at("bus8", 5), logic("UUUUUUUU"), "{file}");
        assert_eq!(at("bus8", 15), logic("01XZWLH-"), "{file}");
        assert_eq!(format_value(&at("bus8", 25), Radix::Hex), "A5", "{file}");
        assert_eq!(format_value(&at("snum", 25), Radix::Signed), "-3", "{file}");
        assert_eq!(format_value(&at("count", 35), Radix::Signed), "42", "{file}");
        assert_eq!(format_value(&at("count", 55), Radix::Signed), "1000", "{file}");

        // Enumerations show their names (nvc writes them in lower case).
        let states: Vec<Value> = [5, 25, 35, 45].iter().map(|&t| at("state", t)).collect();
        assert_eq!(states, ["idle", "start", "data", "stop_bit"].map(text), "{file}");
        assert_eq!(at("flag", 5), text("false"), "{file}");
        assert_eq!(at("flag", 35), text("true"), "{file}");

        assert_eq!(at("r", 55), Value::Real(3.25), "{file}");
        // nvc writes time zero as "0 HR"; it's tidied to "0 fs".
        assert_eq!(at("t", 5), text("0 fs"), "{file}");
        assert_eq!(at("t", 55), text("7 ns"), "{file}");

        assert_eq!(at("rec.count", 45), logic("1010"), "{file}");
        assert_eq!(at("nested.inner", 8), Value::Logic(vec![Logic::One]), "{file}");
    }
}

#[test]
fn values_exactly_at_a_change_and_between_changes() {
    let wave = open_and_load_all("types_tb.fst");
    let sl = wave.find_signal("types_tb.sl").unwrap();
    // The change at 10 ns is visible from exactly 10 ns, not before.
    assert_eq!(wave.value_at(sl, SimTime::from_femtoseconds(9_999_999)), Some(logic("U")));
    assert_eq!(wave.value_at(sl, ns(10)), Some(logic("X")));
    // After the last change the value holds.
    assert_eq!(wave.value_at(sl, ns(1_000_000)), Some(logic("H")));
    assert_eq!(wave.end_time(), ns(60));
}

#[test]
fn signals_load_only_when_asked() {
    let mut wave = open("types_tb.fst");
    let sl = wave.find_signal("types_tb.sl").unwrap();
    let bus = wave.find_signal("types_tb.bus8").unwrap();
    assert!(!wave.is_loaded(sl));
    assert_eq!(wave.value_at(sl, ns(15)), None, "not loaded yet");

    wave.load(&[sl], &CancelToken::new());
    assert!(wave.is_loaded(sl));
    assert!(!wave.is_loaded(bus), "only what was asked for");
}

#[test]
fn stop_before_loading_loads_nothing() {
    let mut wave = open("types_tb.fst");
    let all = wave.all_signals();
    let cancel = CancelToken::new();
    cancel.cancel();
    wave.load(&all, &cancel);
    assert!(all.iter().all(|&id| !wave.is_loaded(id)));
}

#[test]
fn opening_and_loading_in_the_background() {
    let (wake_sender, woken) = std::sync::mpsc::channel();
    let wake_sender_2 = wake_sender.clone();
    let opening = open_in_background(&fixture("types_tb.vcd"), move || {
        let _ = wake_sender.send(());
    });
    let mut wave = loop {
        woken.recv_timeout(Duration::from_secs(30)).expect("open took too long");
        if let Some(result) = opening.poll() {
            break result.unwrap();
        }
    };

    let ids = [wave.find_signal("types_tb.sl").unwrap(), wave.find_signal("types_tb.state").unwrap()];
    let mut loading = wave.load_in_background(&ids, move || {
        let _ = wake_sender_2.send(());
    });
    while !loading.is_finished() {
        woken.recv_timeout(Duration::from_secs(30)).expect("load took too long");
        loading.receive_into(&mut wave);
    }
    assert_eq!(loading.progress(), (2, 2));
    assert_eq!(wave.value_at(ids[1], ns(25)), Some(text("start")));
}

#[test]
fn missing_or_bad_files_give_errors() {
    let missing = Waveform::open(&fixture("no_such.fst")).err().unwrap();
    assert!(missing.to_string().contains("file not found"), "{missing}");

    // nvc's VCD from a source folder with a space in its path.
    let spaced = Waveform::open(&fixture("space_in_source_path.vcd")).err().unwrap();
    assert!(spaced.to_string().contains("path contains a space"), "{spaced}");

    // A file that isn't a waveform (one of our VHDL sources).
    let not_a_wave = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/vhdl/counter.vhd");
    assert!(Waveform::open(&not_a_wave).is_err());
}

#[test]
fn a_bus_can_be_split_into_bits() {
    for file in ["types_tb.fst", "types_tb.vcd"] {
        let wave = open_and_load_all(file);
        let bus = wave.find_signal("types_tb.bus8").unwrap();
        let bits = wave.bits(bus);
        assert_eq!(bits.len(), 8, "{file}");
        // Leftmost first, named by their VHDL index (7 downto 0).
        let names: Vec<String> = bits.iter().map(|&bit| wave.signal(bit).name).collect();
        assert_eq!(names[0], "bus8(7)", "{file}");
        assert_eq!(names[7], "bus8(0)", "{file}");
        assert_eq!(wave.signal(bits[0]).path, "types_tb.bus8(7)", "{file}");
        assert_eq!(wave.signal(bits[0]).kind, SignalKind::Logic { width: 1 }, "{file}");
        assert_eq!(wave.bus_of(bits[3]), Some(bus), "{file}");
        assert!(wave.is_loaded(bits[3]), "{file}");

        // Every bit agrees with the bus, at every time the bus changes.
        let bus_changes = wave.changes(bus, SimTime::ZERO..ns(100)).unwrap();
        for change in &bus_changes.changes {
            let Value::Logic(vector) = &change.value else { panic!("{file}") };
            for (position, &bit) in bits.iter().enumerate() {
                assert_eq!(wave.value_at(bit, change.time), Some(Value::Logic(vec![vector[position]])), "{file}");
            }
        }
        // bus8(7): U, then 0, then 1. bus8(5): U, X, 1. Each bit only
        // changes when it changes, not whenever the bus does.
        let times = |bit| wave.changes(bit, SimTime::ZERO..ns(100)).unwrap().changes.into_iter().map(|c| c.value).collect::<Vec<_>>();
        assert_eq!(times(bits[0]), [logic("U"), logic("0"), logic("1")], "{file}");
        assert_eq!(times(bits[2]), [logic("U"), logic("X"), logic("1")], "{file}");
        assert_eq!(wave.next_change(bits[0], ns(16)), wave.next_change(bus, ns(16)), "{file}");

        // A bit's path finds it again (as when a layout is restored).
        assert_eq!(wave.find_signal("TYPES_TB.BUS8(0)"), Some(bits[7]), "{file}");
        assert_eq!(wave.find_signal("types_tb.bus8(8)"), None, "{file}");
        // Single bits and non-vectors have no bits.
        assert!(wave.bits(wave.find_signal("types_tb.sl").unwrap()).is_empty(), "{file}");
        assert!(wave.bits(bits[0]).is_empty(), "{file}");
    }
}

#[test]
fn arrays_have_vhdl_names_and_the_right_values() {
    let wave = open_and_load_all("arrays_tb.fst");
    let top = wave.scope(wave.top_scopes()[0]);
    let scopes = top.scopes.iter().map(|&id| wave.scope(id));
    let arrays: Vec<_> = scopes.filter(|scope| scope.kind == ScopeKind::Array).collect();
    let names: Vec<&str> = arrays.iter().map(|scope| scope.name.as_str()).collect();
    assert_eq!(names, ["mem", "counts", "banks"]);
    let banks = wave.signals_inside(arrays[2].id);
    assert_eq!(banks.len(), 16);
    let last = wave.signal(banks[15]);
    assert_eq!((last.name.as_str(), last.path.as_str()), ("banks(1)(7)", "arrays_tb.banks(1)(7)"));
    assert!(wave.is_array_element(banks[0]));
    assert!(!wave.is_array_element(wave.find_signal("arrays_tb.mem_we").unwrap()));

    // Word i is written at (i + 1) * 10 ns.
    let show = |path: &str, time: u64, radix: Radix| format_value(&value(&wave, path, ns(time)), radix);
    for i in 0..8 {
        let (before, after) = (i * 10 + 9, i * 10 + 10);
        for (path, new) in [
            (format!("arrays_tb.mem({i})"), 16 + i),
            (format!("arrays_tb.banks(1)({i})"), 160 + i),
            (format!("arrays_tb.cache.lines({i})"), 200 + i),
        ] {
            assert_eq!(show(&path, before, Radix::Unsigned), "0", "{path}");
            assert_eq!(show(&path, after, Radix::Unsigned), new.to_string(), "{path}");
        }
        assert_eq!(show(&format!("arrays_tb.banks(0)({i})"), 80, Radix::Hex), "00");
        assert_eq!(show(&format!("arrays_tb.counts({})", i % 4), after, Radix::Signed), format!("{}", -(i as i64)));
        assert_eq!(show(&format!("arrays_tb.entries({}).data", i % 2), after, Radix::Unsigned), i.to_string());
    }
    // One bit of one word: mem(5) becomes 21 = 00010101.
    assert_eq!(value(&wave, "arrays_tb.mem(5)(4)", ns(60)), logic("1"));
    assert_eq!(value(&wave, "arrays_tb.mem(5)(3)", ns(60)), logic("0"));
}

#[test]
fn record_fields_have_full_names_in_declared_order() {
    let wave = open_and_load_all("records_tb.fst");
    let signal = |path: &str| wave.signal(wave.find_signal(path).unwrap_or_else(|| panic!("no {path}")));
    let names = |path: &str| {
        let info = signal(path);
        (info.name, info.full_name)
    };
    let pair = |name: &str, full_name: &str| (name.to_string(), full_name.to_string());
    assert_eq!(names("records_tb.clk"), pair("clk", "clk"));
    assert_eq!(names("records_tb.sent.valid"), pair("valid", "sent.valid"));
    assert_eq!(names("records_tb.dut.packet.header.id"), pair("id", "packet.header.id"));
    assert_eq!(names("records_tb.dut.packet.header.id(3)"), pair("id(3)", "packet.header.id(3)"));
    assert_eq!(names("records_tb.queue(1).header.id"), pair("id", "queue(1).header.id"));
    assert_eq!(names("records_tb.sent.store(1)"), pair("store(1)", "sent.store(1)"));
    // nvc marks ordinary ports with their direction, but not the fields of
    // record ports. If this fails after an nvc upgrade, that's good news.
    assert_eq!(signal("records_tb.dut.clk").direction, PortDirection::In);
    assert_eq!(signal("records_tb.dut.packet.valid").direction, PortDirection::Signal);
    assert_eq!(signal("records_tb.dut.result.data").direction, PortDirection::Signal);

    let top = wave.top_scopes().into_iter().find(|&id| wave.scope(id).name == "records_tb").unwrap();
    let records: Vec<String> = wave.records_in(top).into_iter().map(|id| wave.scope(id).name).collect();
    assert_eq!(records, ["sent", "got"], "not the elements of `queue`");
    let inside = wave.signals_inside(wave.records_in(top)[0]);
    let inside: Vec<String> = inside.into_iter().map(|id| wave.signal(id).full_name).collect();
    assert_eq!(inside, ["sent.valid", "sent.header.id", "sent.header.last", "sent.data", "sent.store(0)", "sent.store(1)"]);

    let show = |path: &str, time: u64| format_value(&value(&wave, path, ns(time)), Radix::Hex);
    assert_eq!((show("records_tb.sent.header.id", 9), show("records_tb.sent.header.id", 10)), ("0".into(), "7".into()));
    assert_eq!((show("records_tb.got.header.id", 19), show("records_tb.got.header.id", 20)), ("0".into(), "8".into()));
}
