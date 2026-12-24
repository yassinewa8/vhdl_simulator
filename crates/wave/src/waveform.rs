//! An open waveform file: its tree of scopes and signals, and the values
//! of the signals loaded so far.
//!
//! Opening reads only the tree and the list of change times. A signal's
//! values are read from the file when it's first needed (`load`), because
//! a big dump can hold far more data than ever gets displayed.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use studio_core::Logic;

use studio_core::{CancelToken, SimTime, Value};
use wellen::{Hierarchy, ItemRef, LoadOptions, ScopeRef, Signal, SignalEncoding, SignalRef, SignalSource, SignalValueRef, VarRef, viewers};

use crate::convert::{ScopeKind, TickScale, femtoseconds_per_tick, to_value, value_matches};

/// A scope (instance, block, process, record...) in the waveform tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScopeId(pub(crate) usize);

/// A signal in the waveform tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SignalId(pub(crate) usize);

impl SignalId {
    /// An id from its number. Ids are only meaningful for the waveform
    /// they came from; this is for tests that need ids without a file.
    pub fn from_index(index: usize) -> SignalId {
        SignalId(index)
    }

    /// One bit of a bus, as its own signal. Its data is worked out from
    /// the bus's when first needed. `position` counts from the leftmost
    /// bit (0). The id packs both numbers, with a high bit marking it as
    /// a bit, so it never clashes with a signal from the file.
    fn bit(bus: SignalId, position: u32) -> SignalId {
        SignalId(BIT_MARK | (bus.0 << POSITION_BITS) | position as usize)
    }

    /// For a bit of a bus: the bus and the bit's position.
    fn as_bit(self) -> Option<(SignalId, u32)> {
        (self.0 & BIT_MARK != 0).then(|| {
            let bus = (self.0 & !BIT_MARK) >> POSITION_BITS;
            (SignalId(bus), (self.0 & ((1 << POSITION_BITS) - 1)) as u32)
        })
    }

    /// The signal in the file this one's data comes from: itself, or the
    /// bus for a bit.
    fn in_file(self) -> SignalId {
        self.as_bit().map_or(self, |(bus, _)| bus)
    }
}

/// Marks a [`SignalId`] as a bit of a bus.
const BIT_MARK: usize = 1 << (usize::BITS - 1);
/// Room for the bit position in a bit's [`SignalId`] (up to a million bits).
const POSITION_BITS: u32 = 20;

/// One bit's changes, worked out from its bus: only the times the bit
/// itself changes.
struct BitChanges {
    /// Positions in the waveform's time table, like a file signal's.
    times: Vec<u32>,
    values: Vec<Logic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeInfo {
    pub id: ScopeId,
    pub name: String,
    /// The name with the record it's in, if any: `packet.header`.
    pub full_name: String,
    /// Dotted path from the top, e.g. `types_tb.nested`.
    pub path: String,
    pub kind: ScopeKind,
    pub scopes: Vec<ScopeId>,
    pub signals: Vec<SignalId>,
}

/// How a signal's values are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalKind {
    /// std_logic-style bits: [`Value::Logic`].
    Logic { width: u32 },
    /// Enumerations, booleans, time: [`Value::Text`].
    Text,
    /// [`Value::Real`].
    Real,
}

/// Whether a signal is a port of its instance, and which way it points.
/// nvc records this in the waveform file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortDirection {
    /// An internal signal (or anything not marked as a port).
    Signal,
    In,
    Out,
    /// `inout`, `buffer` or `linkage`.
    InOut,
}

impl PortDirection {
    fn from_wellen(direction: wellen::VarDirection) -> PortDirection {
        match direction {
            wellen::VarDirection::Input => PortDirection::In,
            wellen::VarDirection::Output => PortDirection::Out,
            wellen::VarDirection::InOut | wellen::VarDirection::Buffer | wellen::VarDirection::Linkage => {
                PortDirection::InOut
            }
            wellen::VarDirection::Unknown | wellen::VarDirection::Implicit => PortDirection::Signal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalInfo {
    pub id: SignalId,
    /// The name inside its scope: `valid` for a field of a record.
    pub name: String,
    /// The name with the record it's in, if any: `packet.header.valid`.
    pub full_name: String,
    /// Dotted path from the top, e.g. `types_tb.rec.valid`.
    pub path: String,
    /// The VHDL type name as nvc recorded it, e.g. `SIGNED`, `STATE_T`.
    pub vhdl_type: Option<String>,
    pub kind: SignalKind,
    pub direction: PortDirection,
}

/// Why a waveform couldn't be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaveError {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for WaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for WaveError {}

/// The parts shared with background loaders.
///
/// The file reader (`source`) sits behind a mutex so only one load reads
/// the file at a time. Everything else never changes after opening.
#[derive(Clone)]
pub(crate) struct Shared {
    pub hierarchy: Arc<Hierarchy>,
    pub source: Arc<Mutex<SignalSource>>,
}

/// An open waveform.
pub struct Waveform {
    path: PathBuf,
    shared: Shared,
    /// Every time at which something changes, in file ticks, ascending.
    time_table: Arc<Vec<u64>>,
    scale: TickScale,
    /// Signals read from the file so far. Several tree entries can share
    /// one signal (e.g. a port and the signal connected to it).
    loaded: HashMap<SignalRef, Signal>,
    /// Bits of buses worked out so far (see [`Waveform::bits`]). Behind a
    /// lock so drawing (which only reads the waveform) can fill it in.
    bits: Mutex<HashMap<SignalId, Arc<BitChanges>>>,
    composites: Composites,
}

/// Where the names of records and arrays, and of everything inside them,
/// start in their paths as written in the file. nvc records these signals
/// as scopes, so a field's own name is only the end of what VHDL calls it:
/// in `tb.dut.packet.header.id` the full name starts at `packet`.
#[derive(Default)]
struct Composites {
    scopes: HashMap<ScopeId, usize>,
    signals: HashMap<SignalId, usize>,
}

impl Composites {
    fn find(hierarchy: &Hierarchy) -> Composites {
        let mut found = Composites::default();
        for scope in hierarchy.scopes() {
            found.visit(hierarchy, scope, None);
        }
        found
    }

    /// Notes `scope` and what's inside it. `start` is known when it is
    /// itself inside a record or array.
    fn visit(&mut self, hierarchy: &Hierarchy, scope: ScopeRef, start: Option<usize>) {
        let info = &hierarchy[scope];
        let is_composite = matches!(ScopeKind::from_wellen(info.scope_type()), ScopeKind::Record | ScopeKind::Array);
        let start = start
            .or_else(|| is_composite.then(|| info.full_name(hierarchy).len() - info.name(hierarchy).len()));
        if let Some(start) = start {
            self.scopes.insert(ScopeId(scope.index()), start);
            self.signals.extend(info.vars(hierarchy).map(|var| (SignalId(var.index()), start)));
        }
        for inner in info.scopes(hierarchy) {
            self.visit(hierarchy, inner, start);
        }
    }
}

impl Waveform {
    /// Opens an FST, VCD or GHW file, reading its tree and change times.
    pub fn open(path: &Path) -> Result<Waveform, WaveError> {
        Waveform::open_with_progress(path, None)
    }

    /// Like [`Waveform::open`], updating `progress` as a VCD is read (FST
    /// files open almost instantly and report nothing).
    pub(crate) fn open_with_progress(path: &Path, progress: Option<&crate::background::OpenProgress>) -> Result<Waveform, WaveError> {
        let error = |message: String| WaveError {
            path: path.to_path_buf(),
            message,
        };
        if !path.is_file() {
            return Err(error("file not found".to_string()));
        }
        let header = viewers::read_header_from_file(path, &LoadOptions::default())
            .map_err(|e| error(explain_load_error(&e.to_string())))?;
        let hierarchy = header.hierarchy;
        if let Some(progress) = progress {
            progress.set_total(header.body_len);
        }
        let body = viewers::read_body(header.body, &hierarchy, progress.map(|p| p.counter()))
            .map_err(|e| error(e.to_string()))?;

        Ok(Waveform {
            path: path.to_path_buf(),
            scale: TickScale {
                femtoseconds_per_tick: femtoseconds_per_tick(hierarchy.timescale()),
            },
            composites: Composites::find(&hierarchy),
            shared: Shared {
                hierarchy: Arc::new(hierarchy),
                source: Arc::new(Mutex::new(body.source)),
            },
            time_table: Arc::new(body.time_table),
            loaded: HashMap::new(),
            bits: Mutex::new(HashMap::new()),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn shared(&self) -> &Shared {
        &self.shared
    }

    fn hierarchy(&self) -> &Hierarchy {
        &self.shared.hierarchy
    }

    /// The last time anything changes.
    pub fn end_time(&self) -> SimTime {
        self.scale.to_time(self.time_table.last().copied().unwrap_or(0))
    }

    /// The scopes at the top of the tree (usually just the testbench).
    pub fn top_scopes(&self) -> Vec<ScopeId> {
        self.hierarchy().scopes().map(|scope| ScopeId(scope.index())).collect()
    }

    pub fn scope(&self, id: ScopeId) -> ScopeInfo {
        let hierarchy = self.hierarchy();
        let scope = &hierarchy[scope_ref(id)];
        let file_path = scope.full_name(hierarchy);
        let path = vhdl_path(&file_path);
        let name = last_part(scope.name(hierarchy), &path);
        ScopeInfo {
            id,
            full_name: full_name(&name, &file_path, self.composites.scopes.get(&id)),
            name,
            path,
            kind: ScopeKind::from_wellen(scope.scope_type()),
            scopes: scope.scopes(hierarchy).map(|s| ScopeId(s.index())).collect(),
            signals: scope.vars(hierarchy).map(|v| SignalId(v.index())).collect(),
        }
    }

    pub fn signal(&self, id: SignalId) -> SignalInfo {
        if let Some((bus, position)) = id.as_bit() {
            let bus_info = self.signal(bus);
            let label = self.bit_label(bus, position);
            return SignalInfo {
                id,
                name: format!("{}({label})", bus_info.name),
                full_name: format!("{}({label})", bus_info.full_name),
                path: format!("{}({label})", bus_info.path),
                vhdl_type: None,
                kind: SignalKind::Logic { width: 1 },
                direction: bus_info.direction,
            };
        }
        let hierarchy = self.hierarchy();
        let var = &hierarchy[var_ref(id)];
        let kind = match var.signal_encoding(hierarchy) {
            SignalEncoding::BitVector(width) => SignalKind::Logic { width },
            SignalEncoding::Real => SignalKind::Real,
            SignalEncoding::String => SignalKind::Text,
        };
        let file_path = var.full_name(hierarchy);
        let path = vhdl_path(&file_path);
        let name = last_part(var.name(hierarchy), &path);
        SignalInfo {
            id,
            full_name: full_name(&name, &file_path, self.composites.signals.get(&id)),
            name,
            path,
            vhdl_type: var.vhdl_type_name(hierarchy).map(str::to_string),
            kind,
            direction: self.direction(id),
        }
    }

    /// Port or signal, without building the rest of [`SignalInfo`] (cheap
    /// enough to call for every row on every frame).
    pub fn direction(&self, id: SignalId) -> PortDirection {
        let hierarchy = self.hierarchy();
        PortDirection::from_wellen(hierarchy[var_ref(id.in_file())].direction())
    }

    /// The bits of a bus, leftmost first, as signals of their own (e.g.
    /// `data(7)` ... `data(0)` for `data(7 downto 0)`). Empty for anything
    /// that isn't a vector of bits.
    pub fn bits(&self, bus: SignalId) -> Vec<SignalId> {
        if bus.as_bit().is_some() {
            return Vec::new();
        }
        match self.signal(bus).kind {
            SignalKind::Logic { width } if width > 1 && (width as usize) < (1 << POSITION_BITS) => {
                (0..width).map(|position| SignalId::bit(bus, position)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The bus a bit belongs to (`None` for anything else).
    pub fn bus_of(&self, id: SignalId) -> Option<SignalId> {
        id.as_bit().map(|(bus, _)| bus)
    }

    /// The VHDL index of the bit at `position` (from the left): with
    /// `data(7 downto 0)`, position 0 is bit 7. Without a recorded range,
    /// `width-1 downto 0` is assumed.
    fn bit_label(&self, bus: SignalId, position: u32) -> i64 {
        let hierarchy = self.hierarchy();
        let var = &hierarchy[var_ref(bus)];
        match var.index() {
            Some(index) if index.msb() >= index.lsb() => index.msb() - i64::from(position),
            Some(index) => index.msb() + i64::from(position),
            None => {
                let width = match var.signal_encoding(hierarchy) {
                    SignalEncoding::BitVector(width) => i64::from(width),
                    _ => 1,
                };
                width - 1 - i64::from(position)
            }
        }
    }

    /// Finds a signal by its dotted path, e.g. `types_tb.rec.valid`.
    /// Case-insensitive, like VHDL names. (A plain search through every
    /// signal; fine for occasional use such as restoring a saved layout.)
    pub fn find_signal(&self, path: &str) -> Option<SignalId> {
        let hierarchy = self.hierarchy();
        let found = hierarchy
            .all_vars()
            .find(|&var| vhdl_path(&hierarchy[var].full_name(hierarchy)).eq_ignore_ascii_case(path))
            .map(|var| SignalId(var.index()));
        // A bit of a bus, e.g. `top_tb.data(3)` (as saved in a layout).
        found.or_else(|| {
            let (bus_path, index) = path.strip_suffix(')')?.rsplit_once('(')?;
            let index: i64 = index.trim().parse().ok()?;
            let bus = self.find_signal(bus_path)?;
            self.bits(bus)
                .into_iter()
                .find(|&bit| bit.as_bit().is_some_and(|(_, position)| self.bit_label(bus, position) == index))
        })
    }

    /// Every signal inside a record or array, however deeply nested, in
    /// the order they are declared.
    pub fn signals_inside(&self, composite: ScopeId) -> Vec<SignalId> {
        let hierarchy = self.hierarchy();
        hierarchy[scope_ref(composite)]
            .items(hierarchy)
            .flat_map(|item| match item {
                ItemRef::Var(var) => vec![SignalId(var.index())],
                ItemRef::Scope(inner) => self.signals_inside(ScopeId(inner.index())),
            })
            .collect()
    }

    /// The record signals and ports declared directly in a scope. Not the
    /// elements of an array of records: there can be very many.
    pub fn records_in(&self, scope: ScopeId) -> Vec<ScopeId> {
        let hierarchy = self.hierarchy();
        hierarchy[scope_ref(scope)]
            .scopes(hierarchy)
            .filter(|&inner| {
                let inner = &hierarchy[inner];
                ScopeKind::from_wellen(inner.scope_type()) == ScopeKind::Record && !is_element(inner.name(hierarchy))
            })
            .map(|inner| ScopeId(inner.index()))
            .collect()
    }

    /// True for one element of an array, such as `mem(3)`.
    pub fn is_array_element(&self, id: SignalId) -> bool {
        let hierarchy = self.hierarchy();
        hierarchy[var_ref(id.in_file())].name(hierarchy).starts_with('[')
    }

    /// Every signal in the file, for "add all" style features and tests.
    pub fn all_signals(&self) -> Vec<SignalId> {
        self.hierarchy().all_vars().map(|var| SignalId(var.index())).collect()
    }

    /// For a bit, whether its bus is loaded.
    pub fn is_loaded(&self, id: SignalId) -> bool {
        self.loaded.contains_key(&self.signal_ref(id))
    }

    /// Reads signals from the file, on this thread. Signals already
    /// loaded are skipped. Stops between signals if `cancel` is set.
    /// For big files use [`Waveform::load_in_background`] instead.
    pub fn load(&mut self, ids: &[SignalId], cancel: &CancelToken) {
        let wanted = self.not_yet_loaded(ids);
        // A copy of the shared handles (cheap: they're reference-counted),
        // so `self` can be updated as each signal arrives.
        let shared = self.shared.clone();
        crate::background::load_signals(&shared, &wanted, cancel, &mut |signal| self.insert(signal));
    }

    /// The signals among `ids` that still need reading, without repeats.
    pub(crate) fn not_yet_loaded(&self, ids: &[SignalId]) -> Vec<SignalRef> {
        let mut wanted: Vec<SignalRef> = Vec::new();
        for &id in ids {
            let signal = self.signal_ref(id);
            if !self.loaded.contains_key(&signal) && !wanted.contains(&signal) {
                wanted.push(signal);
            }
        }
        wanted
    }

    pub(crate) fn insert(&mut self, signal: Signal) {
        self.loaded.insert(signal.signal_ref(), signal);
    }

    /// The value at `time`: the last change at or before it, after any
    /// delta cycles at that time have settled. `None` if the signal isn't
    /// loaded or hasn't got a value yet.
    pub fn value_at(&self, id: SignalId, time: SimTime) -> Option<Value> {
        let view = self.view(id)?;
        // The last change at or before `time`.
        let change = view.count_up_to(time).checked_sub(1)?;
        Some(view.value(change))
    }

    /// A loaded signal's changes, for the queries in `query.rs`.
    pub(crate) fn view(&self, id: SignalId) -> Option<SignalView<'_>> {
        let file_signal = self.loaded.get(&self.signal_ref(id))?;
        let source = match id.as_bit() {
            None => Source::File(file_signal),
            Some((bus, position)) => Source::Bit(self.bit_changes(id, bus, position)?),
        };
        Some(SignalView {
            source,
            time_table: &self.time_table,
            scale: self.scale,
            is_vhdl_time: id.as_bit().is_none() && self.is_vhdl_time(id),
        })
    }

    /// A bit's changes, worked out from its (loaded) bus the first time.
    fn bit_changes(&self, id: SignalId, bus: SignalId, position: u32) -> Option<Arc<BitChanges>> {
        let mut bits = self.bits.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(found) = bits.get(&id) {
            return Some(Arc::clone(found));
        }
        let bus_view = self.view(bus)?;
        let mut changes = BitChanges {
            times: Vec::new(),
            values: Vec::new(),
        };
        for change in 0..bus_view.len() {
            let Value::Logic(vector) = bus_view.value(change) else { return None };
            let bit = vector.get(position as usize).copied().unwrap_or(Logic::U);
            // Only the times this bit itself changes.
            if changes.values.last() != Some(&bit) {
                changes.times.push(bus_view.time_indices()[change]);
                changes.values.push(bit);
            }
        }
        let changes = Arc::new(changes);
        bits.insert(id, Arc::clone(&changes));
        Some(changes)
    }

    /// The file's handle for a signal's data (a bit uses its bus's).
    fn signal_ref(&self, id: SignalId) -> SignalRef {
        self.hierarchy()[var_ref(id.in_file())].signal_ref()
    }

    fn is_vhdl_time(&self, id: SignalId) -> bool {
        let hierarchy = self.hierarchy();
        hierarchy[var_ref(id.in_file())].vhdl_type_name(hierarchy) == Some("TIME")
    }
}

/// A path from the file as VHDL writes it. nvc records element 3 of `mem`
/// as `[3]` inside a scope `mem`; this turns `tb.mem.[3]` into `tb.mem(3)`.
fn vhdl_path(path: &str) -> String {
    // An extended identifier (`\a[0]\`) may really contain brackets.
    if !path.contains('[') || path.contains('\\') {
        return path.to_string();
    }
    path.replace(".[", "(").replace('[', "(").replace(']', ")")
}

/// Whether a name from the file is one element of an array: `[3]`, or
/// `queue[3]` for an array of records.
fn is_element(name: &str) -> bool {
    name.ends_with(']')
}

/// The name of a signal or scope with the record it's in. `start` is
/// where that begins in the file's path; without one it's just `name`.
fn full_name(name: &str, file_path: &str, start: Option<&usize>) -> String {
    start.map_or_else(|| name.to_string(), |&start| vhdl_path(&file_path[start..]))
}

/// A scope's or signal's name to go with its path. For an array element
/// that's the array's name too: `mem(3)`, not just `(3)`.
fn last_part(name: &str, path: &str) -> String {
    if name.starts_with('[') {
        path.rsplit('.').next().unwrap_or(path).to_string()
    } else {
        vhdl_path(name)
    }
}

/// One loaded signal's list of changes. Change number `k` is the k-th
/// time the signal changes (several delta-cycle changes at the same time
/// count as one change, to the value they settle on).
pub(crate) struct SignalView<'a> {
    source: Source<'a>,
    time_table: &'a [u64],
    scale: TickScale,
    is_vhdl_time: bool,
}

/// Where a view's changes come from.
enum Source<'a> {
    /// A signal read from the file.
    File(&'a Signal),
    /// One bit of a bus.
    Bit(Arc<BitChanges>),
}

impl SignalView<'_> {
    /// How many changes there are.
    pub fn len(&self) -> usize {
        self.time_indices().len()
    }

    /// Each change's position in the waveform's time table.
    fn time_indices(&self) -> &[u32] {
        match &self.source {
            Source::File(signal) => signal.time_indices(),
            Source::Bit(bit) => &bit.times,
        }
    }

    pub fn time(&self, change: usize) -> SimTime {
        let index = self.time_indices()[change];
        self.scale.to_time(self.time_table[index as usize])
    }

    /// The value the signal settles on at change number `change`.
    pub fn value(&self, change: usize) -> Value {
        match &self.source {
            Source::File(signal) => to_value(raw_value(signal, change), self.is_vhdl_time),
            Source::Bit(bit) => Value::Logic(vec![bit.values[change]]),
        }
    }

    /// True if the value at change number `change` is `target` (checked
    /// in place, which is much faster than `value(change) == *target`).
    pub fn value_is(&self, change: usize, target: &Value) -> bool {
        match &self.source {
            Source::File(signal) => value_matches(raw_value(signal, change), target, self.is_vhdl_time),
            Source::Bit(bit) => matches!(target, Value::Logic(bits) if bits[..] == [bit.values[change]]),
        }
    }

    /// How many changes happen strictly before `time` (binary search).
    pub fn count_before(&self, time: SimTime) -> usize {
        self.count_where(|change_time| change_time < time)
    }

    /// How many changes happen at or before `time` (binary search).
    pub fn count_up_to(&self, time: SimTime) -> usize {
        self.count_where(|change_time| change_time <= time)
    }

    fn count_where(&self, is_early: impl Fn(SimTime) -> bool) -> usize {
        self.time_indices()
            .partition_point(|&index| is_early(self.scale.to_time(self.time_table[index as usize])))
    }
}

/// The value a file signal settles on at change number `change`.
fn raw_value(signal: &Signal, change: usize) -> SignalValueRef<'_> {
    let index = signal.time_indices()[change];
    let offset = signal.get_offset(index).expect("a change has data");
    // Several changes at the same time are delta cycles; the last one is
    // the value the signal settles on.
    let settled = offset.elements - 1;
    signal.get_value_at(&offset, settled)
}

/// Adds an explanation to `wellen` errors we know the cause of.
fn explain_load_error(message: &str) -> String {
    // nvc writes the VHDL source path into a VCD unquoted; a space in it
    // splits it into extra words, which the VCD reader rejects.
    if message.contains("command attribute: misc") {
        format!(
            "{message}\nThis VCD was written by nvc from a source folder whose path contains a \
             space, which VCD readers can't handle. Use FST waveforms (the default), or move \
             the project to a folder without spaces."
        )
    } else {
        message.to_string()
    }
}

fn scope_ref(id: ScopeId) -> ScopeRef {
    ScopeRef::from_index(id.0).expect("ScopeIds only come from this waveform")
}

fn var_ref(id: SignalId) -> VarRef {
    VarRef::from_index(id.0).expect("SignalIds only come from this waveform")
}
