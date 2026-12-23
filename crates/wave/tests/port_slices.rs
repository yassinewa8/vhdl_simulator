//! What nvc records for ports connected to parts of a bus, checked by
//! running nvc with the options the app uses. Skipped without nvc unless
//! `NVC_REQUIRED` is set.

use std::path::{Path, PathBuf};

use nvc::{Library, Nvc, NvcOptions, RunOptions, VhdlStandard, locate_nvc};
use studio_core::{CancelToken, Radix, SimTime, format_value};
use wave::Waveform;

#[test]
fn ports_connected_to_part_of_a_bus_show_only_that_part() {
    let install = match locate_nvc(None) {
        Ok(install) => install,
        Err(error) if std::env::var_os("NVC_REQUIRED").is_some() => panic!("{error}"),
        Err(error) => {
            eprintln!("skipping: {error}");
            return;
        }
    };
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("port_slices");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let work = Library {
        name: "work".to_string(),
        dir: PathBuf::from("work"),
    };
    let nvc = Nvc::new(&install, NvcOptions::new(VhdlStandard::Vhdl2008, work), &dir);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/vhdl/waves/port_slices_tb.vhd");
    let wave_file = dir.join("port_slices_tb.fst");
    let options = RunOptions {
        stop_time: None,
        wave_file: Some(wave_file.clone()),
        array_limit: 0,
    };
    let cancel = CancelToken::new();
    assert!(nvc.analyse(&[source], &cancel, &mut |_| {}).unwrap().succeeded());
    assert!(nvc.elaborate("port_slices_tb", &[], &cancel, &mut |_| {}).unwrap().succeeded());
    assert!(nvc.run("port_slices_tb", &options, &cancel, &mut |_| {}).unwrap().succeeded());

    let mut wave = Waveform::open(&wave_file).unwrap();
    let all = wave.all_signals();
    wave.load(&all, &cancel);

    // Path, then the value before and after 10 ns: x"12A5", x"3C7E".
    let expected = [
        ("port_slices_tb.data", "0001001010100101", "0011110001111110"),
        ("port_slices_tb.high.whole", "00010010", "00111100"),
        ("port_slices_tb.low.whole", "10100101", "01111110"),
        ("port_slices_tb.high.one", "1", "0"),
        ("port_slices_tb.low.one", "0", "1"),
        ("port_slices_tb.high.inner.part", "0010", "1100"),
        ("port_slices_tb.low.inner.part", "0101", "1110"),
        ("port_slices_tb.low.low", "0101", "1110"),
        ("port_slices_tb.result", "00100101", "11001110"),
    ];
    for (path, before, after) in expected {
        let id = wave.find_signal(path).unwrap_or_else(|| panic!("no signal {path}"));
        for (nanoseconds, value) in [(5, before), (15, after)] {
            let time = SimTime::from_femtoseconds(nanoseconds * 1_000_000);
            let shown = format_value(&wave.value_at(id, time).unwrap(), Radix::Binary);
            assert_eq!(shown, value, "{path} at {nanoseconds} ns");
        }
    }
}
