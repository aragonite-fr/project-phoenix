use std::collections::VecDeque;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

pub const ENV: &str = "PHX_QA_CAPTURE_NODE";
pub const QA_CONTEXT_ENVS: [&str; 2] = ["PHX_QA_REAL", "PHX_AUTOMATION"];
pub const NULL_SINK_FACTORY: &str = "support.null-audio-sink";
pub const VIRTUAL_SOURCE_CLASS: &str = "Audio/Source/Virtual";
pub const PACTL_TIMEOUT: Duration = Duration::from_secs(1);
pub const RATE: u32 = 48_000;
const WATCH_PERIOD: Duration = Duration::from_millis(250);
const MAX_PENDING: usize = 512;

const HARDWARE_KEYS: [&str; 6] = ["device.api", "api.alsa.path", "api.alsa.card", "alsa.card", "api.bluez5.address", "device.bus"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Missing(String),
    Hardware(String),
    NotVirtual(String),
    Replaced(String),
    NoOutput(u32),
    Moved { expected: u32, found: u32 },
    Timeout(String),
    Unavailable(String),
    Unsupported,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Missing(n) => write!(f, "no PipeWire/Pulse node named exactly {n:?}"),
            Refusal::Hardware(n) => write!(f, "{n:?} is a hardware device"),
            Refusal::NotVirtual(n) => write!(f, "{n:?} is neither a null sink nor an {VIRTUAL_SOURCE_CLASS} node"),
            Refusal::Replaced(n) => write!(f, "{n:?} now has another index than the one the stream was opened on"),
            Refusal::NoOutput(pid) => write!(f, "no source output of process {pid} is listed"),
            Refusal::Moved { expected, found } => write!(f, "our source output reads source {found}, not {expected}"),
            Refusal::Timeout(what) => write!(f, "{what} did not answer within {PACTL_TIMEOUT:?}"),
            Refusal::Unavailable(why) => write!(f, "node check unavailable: {why}"),
            Refusal::Unsupported => write!(f, "{ENV} is only supported on Linux with PipeWire"),
        }
    }
}

pub fn in_qa_context(present: impl Fn(&str) -> bool) -> bool {
    QA_CONTEXT_ENVS.iter().any(|k| present(k))
}

pub fn requested() -> Option<String> {
    let wanted = std::env::var_os(ENV)?.to_string_lossy().into_owned();
    if !in_qa_context(|k| std::env::var_os(k).is_some()) {
        tracing::warn!("{ENV} is ignored outside a QA run ({} or {} unset), the mic stays closed", QA_CONTEXT_ENVS[0], QA_CONTEXT_ENVS[1]);
        return Some(String::new());
    }
    Some(wanted)
}

fn prop<'a>(d: &'a Value, k: &str) -> Option<&'a str> {
    d.get("properties")?.get(k)?.as_str()
}

fn is_hardware(d: &Value) -> bool {
    HARDWARE_KEYS.iter().any(|k| prop(d, k).is_some()) || d.get("ports").and_then(Value::as_array).is_some_and(|p| !p.is_empty())
}

pub(crate) fn named<'a>(list: &'a Value, wanted: &str) -> Option<&'a Value> {
    list.as_array()?.iter().find(|d| d.get("name").and_then(Value::as_str) == Some(wanted))
}

pub(crate) fn monitored_sink(source: &Value) -> Option<&str> {
    ["monitor_source", "monitor_of_sink"].iter().find_map(|k| source.get(*k)?.as_str().filter(|m| !m.is_empty() && *m != "n/a"))
}

pub fn check(wanted: &str, sinks: &Value, sources: &Value) -> Result<(), Refusal> {
    let refuse = |r: fn(String) -> Refusal| Err(r(wanted.to_owned()));
    let Some(src) = named(sources, wanted).filter(|_| !wanted.is_empty()) else {
        return refuse(Refusal::Missing);
    };
    if is_hardware(src) {
        return refuse(Refusal::Hardware);
    }
    match monitored_sink(src) {
        Some(sink_name) => {
            let Some(sink) = named(sinks, sink_name) else {
                return refuse(Refusal::Missing);
            };
            if is_hardware(sink) {
                return refuse(Refusal::Hardware);
            }
            let null = |d: &Value| prop(d, "factory.name") == Some(NULL_SINK_FACTORY);
            if wanted == format!("{sink_name}.monitor") && null(sink) && null(src) { Ok(()) } else { refuse(Refusal::NotVirtual) }
        }
        None if prop(src, "media.class") == Some(VIRTUAL_SOURCE_CLASS) => Ok(()),
        None => refuse(Refusal::NotVirtual),
    }
}

fn index_of(d: &Value) -> Option<u32> {
    d.get("index")?.as_u64().and_then(|i| u32::try_from(i).ok())
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())
}

pub fn check_outputs(outputs: &Value, pid: u32, source_index: u32) -> Result<(), Refusal> {
    let ours: Vec<&Value> = outputs
        .as_array()
        .map(|a| a.iter().filter(|o| o.get("properties").and_then(|p| p.get("application.process.id")).and_then(number) == Some(u64::from(pid))).collect())
        .unwrap_or_default();
    if ours.is_empty() {
        return Err(Refusal::NoOutput(pid));
    }
    for o in ours {
        let found = o.get("source").and_then(number).and_then(|i| u32::try_from(i).ok()).unwrap_or(u32::MAX);
        if found != source_index {
            return Err(Refusal::Moved { expected: source_index, found });
        }
    }
    Ok(())
}

pub fn validate(wanted: &str, source_index: u32, pid: u32, sinks: &Value, sources: &Value, outputs: &Value) -> Result<(), Refusal> {
    check(wanted, sinks, sources)?;
    if named(sources, wanted).and_then(index_of) != Some(source_index) {
        return Err(Refusal::Replaced(wanted.to_owned()));
    }
    check_outputs(outputs, pid, source_index)
}

pub fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<Vec<u8>, Refusal> {
    let what = format!("{:?}", cmd.get_program());
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| Refusal::Unavailable(e.to_string()))?;
    let mut stdout = child.stdout.take().ok_or_else(|| Refusal::Unavailable("no stdout".into()))?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = tx.send(stdout.read_to_end(&mut buf).map(|_| buf));
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Refusal::Timeout(what));
            }
        }
    };
    let out = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).map_err(|_| Refusal::Timeout(what.clone()))?.map_err(|e| Refusal::Unavailable(e.to_string()))?;
    if !status.success() {
        return Err(Refusal::Unavailable(format!("{what} failed")));
    }
    Ok(out)
}

pub(crate) fn pactl_list(kind: &str) -> Result<Value, Refusal> {
    let mut cmd = Command::new("pactl");
    cmd.env("LC_ALL", "C").args(["-f", "json", "list", kind]);
    let out = run_with_timeout(cmd, PACTL_TIMEOUT)?;
    serde_json::from_slice(&out).map_err(|e| Refusal::Unavailable(e.to_string()))
}

pub fn probe_live(wanted: &str, source_index: u32) -> Result<(), Refusal> {
    let sinks = pactl_list("sinks")?;
    let sources = pactl_list("sources")?;
    let outputs = pactl_list("source-outputs")?;
    validate(wanted, source_index, std::process::id(), &sinks, &sources, &outputs)
}

pub struct Gate {
    epoch: Instant,
    cut: AtomicBool,
    pending: Mutex<VecDeque<(Duration, Vec<f32>)>>,
    tx: Mutex<Sender<Vec<f32>>>,
}

impl Gate {
    pub fn new(tx: Sender<Vec<f32>>) -> Arc<Self> {
        Arc::new(Self { epoch: Instant::now(), cut: AtomicBool::new(false), pending: Mutex::new(VecDeque::new()), tx: Mutex::new(tx) })
    }

    pub fn now(&self) -> Duration {
        self.epoch.elapsed()
    }

    pub fn is_cut(&self) -> bool {
        self.cut.load(Ordering::SeqCst)
    }

    pub fn push(&self, samples: Vec<f32>) {
        self.push_at(self.now(), samples);
    }

    pub fn push_at(&self, at: Duration, samples: Vec<f32>) {
        let mut p = super::lock(&self.pending);
        if self.is_cut() {
            p.clear();
            return;
        }
        if p.len() >= MAX_PENDING {
            p.pop_front();
        }
        p.push_back((at, samples));
    }

    pub fn confirm(&self, checked_from: Duration) {
        let mut p = super::lock(&self.pending);
        if self.is_cut() {
            p.clear();
            return;
        }
        let tx = super::lock(&self.tx);
        while p.front().is_some_and(|(at, _)| *at < checked_from) {
            if let Some((_, s)) = p.pop_front() {
                let _ = tx.send(s);
            }
        }
    }

    pub fn cut(&self) {
        self.cut.store(true, Ordering::SeqCst);
        super::lock(&self.pending).clear();
    }

    pub fn pending(&self) -> usize {
        super::lock(&self.pending).len()
    }
}

pub fn watch_step(gate: &Gate, probe: impl FnOnce() -> Result<(), Refusal>) -> Result<(), Refusal> {
    let checked_from = gate.now();
    match probe() {
        Ok(()) => {
            gate.confirm(checked_from);
            Ok(())
        }
        Err(e) => {
            gate.cut();
            Err(e)
        }
    }
}

pub fn watch(gate: Arc<Gate>, mut probe: impl FnMut() -> Result<(), Refusal> + Send + 'static, on_cut: impl FnOnce(&Refusal) + Send + 'static) {
    let g = gate.clone();
    let spawned = std::thread::Builder::new().name("qa-capture-watch".into()).spawn(move || {
        while Arc::strong_count(&g) > 1 && !g.is_cut() {
            if let Err(e) = watch_step(&g, &mut probe) {
                on_cut(&e);
                return;
            }
            std::thread::sleep(WATCH_PERIOD);
        }
        g.cut();
    });
    if spawned.is_err() {
        gate.cut();
    }
}

pub struct QaStream {
    gate: Arc<Gate>,
    #[cfg(target_os = "linux")]
    stream: Option<(pulseaudio::Client, pulseaudio::RecordStream)>,
}

impl Drop for QaStream {
    fn drop(&mut self) {
        self.gate.cut();
        #[cfg(target_os = "linux")]
        if let Some((client, stream)) = self.stream.take() {
            let _ = std::thread::Builder::new().name("qa-capture-close".into()).spawn(move || {
                let _ = futures_executor::block_on(stream.delete());
                drop(client);
            });
        }
    }
}

#[cfg(target_os = "linux")]
pub fn open(wanted: &str, tx: Sender<Vec<f32>>) -> Result<QaStream, Refusal> {
    use pulseaudio::protocol;
    use std::ffi::CString;
    let unavailable = |e: &dyn std::fmt::Display| Refusal::Unavailable(e.to_string());
    check(wanted, &pactl_list("sinks")?, &pactl_list("sources")?)?;
    let name = CString::new(wanted).map_err(|e| unavailable(&e))?;
    let client = pulseaudio::Client::from_env(c"phoenix-qa-capture").map_err(|e| unavailable(&e))?;
    let info = futures_executor::block_on(client.source_info_by_name(name.clone())).map_err(|_| Refusal::Missing(wanted.to_owned()))?;
    if info.name != name {
        return Err(Refusal::Missing(wanted.to_owned()));
    }
    let index = info.index;
    let mut props = protocol::Props::new();
    props.set(protocol::Prop::MediaName, c"phoenix-qa-capture");
    let params = protocol::RecordStreamParams {
        sample_spec: protocol::SampleSpec { format: protocol::SampleFormat::Float32Le, channels: 1, sample_rate: RATE },
        channel_map: protocol::ChannelMap::mono(),
        source_index: Some(index),
        source_name: None,
        flags: protocol::stream::StreamFlags { no_move: true, ..Default::default() },
        props,
        ..Default::default()
    };
    let gate = Gate::new(tx);
    let feed = gate.clone();
    let mut carry: Vec<u8> = Vec::new();
    let sink = move |buf: &[u8]| {
        if feed.is_cut() {
            return;
        }
        carry.extend_from_slice(buf);
        let whole = carry.len() / 4 * 4;
        let samples: Vec<f32> = carry[..whole].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        carry.drain(..whole);
        if !samples.is_empty() {
            feed.push(samples);
        }
    };
    let stream = futures_executor::block_on(client.create_record_stream(params, sink)).map_err(|e| unavailable(&e))?;
    let owned = wanted.to_owned();
    let killer = stream.clone();
    watch(gate.clone(), move || probe_live(&owned, index), {
        let node = wanted.to_owned();
        move |e: &Refusal| {
            tracing::warn!(node = %node, reason = %e, "QA capture stream changed, moved or unconfirmed, capture cut for good");
            let _ = futures_executor::block_on(killer.delete());
        }
    });
    Ok(QaStream { gate, stream: Some((client, stream)) })
}

#[cfg(not(target_os = "linux"))]
pub fn open(_wanted: &str, _tx: Sender<Vec<f32>>) -> Result<QaStream, Refusal> {
    Err(Refusal::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn alsa_source(name: &str, class: &str) -> Value {
        json!({ "name": name, "monitor_of_sink": null, "ports": [{ "name": "analog-input-mic" }], "properties": { "device.api": "alsa", "api.alsa.path": "front:1", "factory.name": "api.alsa.pcm.source", "media.class": class } })
    }

    fn lists() -> (Value, Value) {
        let sinks = json!([
            { "name": "phoenix-qa-src", "ports": [], "properties": { "factory.name": NULL_SINK_FACTORY, "media.class": "Audio/Sink" } },
            { "name": "alsa_output.pci-0000_00_1f.3.analog-stereo", "ports": [{ "name": "speaker" }], "properties": { "device.api": "alsa", "media.class": "Audio/Sink" } },
            { "name": "other-null", "ports": [], "properties": { "factory.name": "support.node.driver", "media.class": "Audio/Sink" } }
        ]);
        let sources = json!([
            alsa_source("alsa_input.pci-0000_00_1f.3.analog-stereo", "Audio/Source"),
            { "name": "phoenix-qa-src.monitor", "monitor_of_sink": "phoenix-qa-src", "ports": [], "properties": { "factory.name": NULL_SINK_FACTORY, "media.class": "Audio/Sink", "device.class": "monitor" } },
            { "name": "alsa_output.pci-0000_00_1f.3.analog-stereo.monitor", "monitor_of_sink": "alsa_output.pci-0000_00_1f.3.analog-stereo", "ports": [], "properties": { "media.class": "Audio/Sink", "device.class": "monitor" } },
            { "name": "other-null.monitor", "monitor_of_sink": "other-null", "ports": [], "properties": { "factory.name": "support.node.driver", "media.class": "Audio/Sink" } },
            { "name": "qa-virtual-mic", "monitor_of_sink": null, "ports": [], "properties": { "media.class": VIRTUAL_SOURCE_CLASS } }
        ]);
        (sinks, sources)
    }

    #[test]
    fn the_qa_null_sink_monitor_and_a_virtual_source_are_accepted() {
        let (sinks, sources) = lists();
        assert_eq!(check("phoenix-qa-src.monitor", &sinks, &sources), Ok(()));
        assert_eq!(check("qa-virtual-mic", &sinks, &sources), Ok(()));
    }

    #[test]
    fn the_monitor_key_of_pactl_16_is_understood() {
        let (sinks, _) = lists();
        let sources = json!([{ "name": "phoenix-qa-src.monitor", "monitor_source": "phoenix-qa-src", "ports": [], "properties": { "factory.name": NULL_SINK_FACTORY, "media.class": "Audio/Sink" } }]);
        assert_eq!(check("phoenix-qa-src.monitor", &sinks, &sources), Ok(()));
    }

    #[test]
    fn a_missing_node_is_refused() {
        let (sinks, sources) = lists();
        assert_eq!(check("phoenix-qa-other.monitor", &sinks, &sources), Err(Refusal::Missing("phoenix-qa-other.monitor".into())));
        assert_eq!(check("", &sinks, &sources), Err(Refusal::Missing(String::new())));
        assert_eq!(check("input_default", &sinks, &sources), Err(Refusal::Missing("input_default".into())));
        assert_eq!(check("@DEFAULT_SOURCE@", &sinks, &sources), Err(Refusal::Missing("@DEFAULT_SOURCE@".into())));
        assert_eq!(check("phoenix-qa-src", &sinks, &sources), Err(Refusal::Missing("phoenix-qa-src".into())));
        assert_eq!(check("phoenix-qa-src.monitor", &json!([]), &json!([])), Err(Refusal::Missing("phoenix-qa-src.monitor".into())));
        let orphan = json!([{ "name": "gone.monitor", "monitor_of_sink": "gone", "ports": [], "properties": { "factory.name": NULL_SINK_FACTORY } }]);
        assert_eq!(check("gone.monitor", &json!([]), &orphan), Err(Refusal::Missing("gone.monitor".into())));
    }

    #[test]
    fn a_name_that_only_looks_like_the_node_is_refused() {
        let (sinks, sources) = lists();
        for near in ["phoenix-qa-src.monito", "Phoenix-QA-src.monitor", "phoenix-qa-src.monitor ", " phoenix-qa-src.monitor", "phoenix-qa-src.monitor2", "phoenix_qa_src.monitor", "phoenix-qa", "alsa_input.pci-0000_00_1f.3", "qa-virtual"] {
            assert_eq!(check(near, &sinks, &sources), Err(Refusal::Missing(near.into())), "{near:?}");
        }
    }

    #[test]
    fn hardware_devices_are_refused_even_when_named_exactly() {
        let (sinks, sources) = lists();
        let mic = "alsa_input.pci-0000_00_1f.3.analog-stereo";
        assert_eq!(check(mic, &sinks, &sources), Err(Refusal::Hardware(mic.into())));
        let speaker_monitor = "alsa_output.pci-0000_00_1f.3.analog-stereo.monitor";
        assert_eq!(check(speaker_monitor, &sinks, &sources), Err(Refusal::Hardware(speaker_monitor.into())));
        let disguised = json!([alsa_source("fake-virtual", VIRTUAL_SOURCE_CLASS)]);
        assert_eq!(check("fake-virtual", &json!([]), &disguised), Err(Refusal::Hardware("fake-virtual".into())));
        let ported = json!([{ "name": "ported", "ports": [{ "name": "mic" }], "properties": { "media.class": VIRTUAL_SOURCE_CLASS } }]);
        assert_eq!(check("ported", &json!([]), &ported), Err(Refusal::Hardware("ported".into())));
        let usb = json!([{ "name": "usb-mic", "ports": [], "properties": { "device.bus": "usb", "media.class": VIRTUAL_SOURCE_CLASS } }]);
        assert_eq!(check("usb-mic", &json!([]), &usb), Err(Refusal::Hardware("usb-mic".into())));
    }

    #[test]
    fn nodes_that_are_neither_null_sinks_nor_virtual_sources_are_refused() {
        let (sinks, sources) = lists();
        assert_eq!(check("other-null.monitor", &sinks, &sources), Err(Refusal::NotVirtual("other-null.monitor".into())));
        let plain = json!([{ "name": "plain", "ports": [], "properties": { "media.class": "Audio/Source" } }]);
        assert_eq!(check("plain", &json!([]), &plain), Err(Refusal::NotVirtual("plain".into())));
        let renamed = json!([{ "name": "trick", "monitor_of_sink": "phoenix-qa-src", "ports": [], "properties": { "factory.name": NULL_SINK_FACTORY } }]);
        assert_eq!(check("trick", &sinks, &renamed), Err(Refusal::NotVirtual("trick".into())));
    }

    fn with_indexes() -> (Value, Value) {
        let (sinks, mut sources) = lists();
        for (i, s) in sources.as_array_mut().into_iter().flatten().enumerate() {
            s["index"] = json!(40 + i);
        }
        (sinks, sources)
    }

    const PID: u32 = 4242;
    const QA: &str = "phoenix-qa-src.monitor";
    const QA_INDEX: u32 = 41;
    const MIC_INDEX: u32 = 40;

    fn output(pid: Value, source: u32) -> Value {
        json!({ "index": 7, "source": source, "properties": { "application.process.id": pid, "media.name": "phoenix-qa-capture" } })
    }

    #[test]
    fn our_output_on_the_wanted_node_is_confirmed() {
        let (sinks, sources) = with_indexes();
        let outs = json!([output(json!("4242"), QA_INDEX), output(json!("99"), MIC_INDEX)]);
        assert_eq!(validate(QA, QA_INDEX, PID, &sinks, &sources, &outs), Ok(()));
        let numeric = json!([output(json!(4242), QA_INDEX)]);
        assert_eq!(validate(QA, QA_INDEX, PID, &sinks, &sources, &numeric), Ok(()));
    }

    #[test]
    fn a_stream_moved_to_the_real_mic_is_cut_while_the_node_still_exists() {
        let (sinks, sources) = with_indexes();
        let outs = json!([output(json!("4242"), MIC_INDEX)]);
        assert_eq!(check(QA, &sinks, &sources), Ok(()));
        assert_eq!(validate(QA, QA_INDEX, PID, &sinks, &sources, &outs), Err(Refusal::Moved { expected: QA_INDEX, found: MIC_INDEX }));
        let split = json!([output(json!("4242"), QA_INDEX), output(json!("4242"), MIC_INDEX)]);
        assert_eq!(validate(QA, QA_INDEX, PID, &sinks, &sources, &split), Err(Refusal::Moved { expected: QA_INDEX, found: MIC_INDEX }));
        let no_source = json!([{ "index": 7, "properties": { "application.process.id": "4242" } }]);
        assert_eq!(validate(QA, QA_INDEX, PID, &sinks, &sources, &no_source), Err(Refusal::Moved { expected: QA_INDEX, found: u32::MAX }));
    }

    #[test]
    fn a_missing_output_of_our_process_is_cut() {
        let (sinks, sources) = with_indexes();
        for outs in [json!([]), json!([output(json!("99"), QA_INDEX)]), json!([{ "index": 7, "source": QA_INDEX, "properties": {} }]), json!({})] {
            assert_eq!(validate(QA, QA_INDEX, PID, &sinks, &sources, &outs), Err(Refusal::NoOutput(PID)), "{outs}");
        }
    }

    #[test]
    fn a_node_recreated_under_the_same_name_is_cut() {
        let (sinks, sources) = with_indexes();
        let outs = json!([output(json!("4242"), 77)]);
        assert_eq!(validate(QA, 77, PID, &sinks, &sources, &outs), Err(Refusal::Replaced(QA.into())));
    }

    #[test]
    fn a_command_that_does_not_answer_in_time_is_a_timeout() {
        let mut cmd = Command::new("sleep");
        cmd.arg("5");
        let start = Instant::now();
        assert!(matches!(run_with_timeout(cmd, PACTL_TIMEOUT), Err(Refusal::Timeout(_))));
        assert!(start.elapsed() < Duration::from_secs(3));
        let mut ok = Command::new("echo");
        ok.arg("[]");
        assert_eq!(run_with_timeout(ok, PACTL_TIMEOUT).ok().as_deref(), Some(&b"[]\n"[..]));
        assert!(matches!(run_with_timeout(Command::new("false"), PACTL_TIMEOUT), Err(Refusal::Unavailable(_))));
    }

    #[test]
    fn a_probe_timeout_cuts_the_gate() {
        let (tx, rx) = std::sync::mpsc::channel();
        let gate = Gate::new(tx);
        gate.push(vec![0.5; 4]);
        let r = watch_step(&gate, || {
            let mut cmd = Command::new("sleep");
            cmd.arg("5");
            run_with_timeout(cmd, PACTL_TIMEOUT).map(|_| ())
        });
        assert!(matches!(r, Err(Refusal::Timeout(_))));
        assert!(gate.is_cut());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn nothing_leaves_before_a_check_that_started_after_the_capture() {
        let (tx, rx) = std::sync::mpsc::channel();
        let gate = Gate::new(tx);
        gate.push_at(Duration::from_millis(10), vec![1.0]);
        gate.push_at(Duration::from_millis(30), vec![2.0]);
        assert!(rx.try_recv().is_err());
        gate.confirm(Duration::from_millis(10));
        assert!(rx.try_recv().is_err());
        gate.confirm(Duration::from_millis(20));
        assert_eq!(rx.try_recv().ok(), Some(vec![1.0]));
        assert!(rx.try_recv().is_err());
        assert_eq!(gate.pending(), 1);
    }

    #[test]
    fn a_cut_destroys_the_buffer_without_sending_anything() {
        let (tx, rx) = std::sync::mpsc::channel();
        let gate = Gate::new(tx);
        gate.push_at(Duration::from_millis(1), vec![1.0; 480]);
        gate.push_at(Duration::from_millis(2), vec![1.0; 480]);
        let r = watch_step(&gate, || Err(Refusal::Moved { expected: QA_INDEX, found: MIC_INDEX }));
        assert!(r.is_err());
        assert_eq!(gate.pending(), 0);
        gate.confirm(Duration::from_secs(60));
        gate.push(vec![1.0; 480]);
        gate.confirm(Duration::from_secs(60));
        assert_eq!(gate.pending(), 0);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_watcher_cuts_for_good_on_the_first_failed_probe() {
        let (tx, rx) = std::sync::mpsc::channel();
        let gate = Gate::new(tx);
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let mut calls = 0;
        gate.push(vec![1.0]);
        watch(
            gate.clone(),
            move || {
                calls += 1;
                if calls == 1 { Ok(()) } else { Err(Refusal::NoOutput(PID)) }
            },
            move |e: &Refusal| {
                let _ = done_tx.send(e.clone());
            },
        );
        std::thread::sleep(Duration::from_millis(20));
        gate.push(vec![9.0]);
        assert_eq!(done_rx.recv_timeout(Duration::from_secs(2)).ok(), Some(Refusal::NoOutput(PID)));
        assert!(gate.is_cut());
        assert_eq!(rx.try_recv().ok(), Some(vec![1.0]));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_node_is_only_honoured_in_a_qa_context() {
        assert!(!in_qa_context(|_| false));
        assert!(in_qa_context(|k| k == "PHX_QA_REAL"));
        assert!(in_qa_context(|k| k == "PHX_AUTOMATION"));
        assert!(!in_qa_context(|k| k == "PHX_AGENT"));
    }
}
