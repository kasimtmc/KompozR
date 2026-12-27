//! The typed path's wire against serde_json's: an app that moves from serde to `#[derive(Serializable)]` (Konrul)
//! talks to its older builds, so for the shapes it uses the text must be byte for byte what serde_json writes
//! (`to_string`, `to_vec_pretty` with a two-space indent), and what serde_json wrote must read back.
//!
//! Each type below is declared once with both derives: serde's attributes (what the app had) beside kotlinx's
//! (what it has now), so the two are the same Rust value written two ways. The format is the app's:
//! `Json { encodeDefaults = true; ignoreUnknownKeys = true }` — serde writes a defaulted field always and skips
//! unknown keys.

use kompoz_json::{Json, JsonDecoder, JsonElement, JsonEncoder, Serializable, SerializationException};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::PathBuf;

fn konrul() -> Json {
    Json::new(|j| {
        j.encode_defaults = true;
        j.ignore_unknown_keys = true;
    })
}

/// `value` written by both: the same text; each text read back by the other: the same value.
#[track_caller]
fn same_wire<T>(value: &T)
where
    T: Serializable + Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
{
    let json = konrul();
    let theirs = serde_json::to_string(value).expect("serde_json writes it");
    let ours = json.encode_to_string(value);
    assert_eq!(ours, theirs, "the text of {value:?}");
    assert_eq!(&json.decode_from_string::<T>(&theirs), value, "serde_json's text read back: {theirs}");
    assert_eq!(&serde_json::from_str::<T>(&ours).expect("serde_json reads ours"), value, "ours read by serde_json");
}

/// What serde_json wrote of `value` read as `T` (a shape only serde reads, or a text older builds wrote).
#[track_caller]
fn reads<T: Serializable + PartialEq + std::fmt::Debug>(text: &str, value: T) {
    assert_eq!(konrul().decode_from_string::<T>(text), value, "{text}");
}

// ---- airlink-core's protocol: the wire messages ----

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq, Eq)]
struct DeviceInfo {
    id: String,
    name: String,
    platform: String,
    version: String,
    port: u16,
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq, Eq)]
struct FileMeta {
    path: String,
    size: u64,
}

/// An app message's opaque body: serde's `serde_json::Value`, kompoz-json's `JsonElement` (here a wrapper that is
/// both, written by hand through each other's text).
#[derive(Debug, Clone, PartialEq)]
struct Body(serde_json::Value);

impl Serialize for Body {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Body {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Body, D::Error> {
        serde_json::Value::deserialize(d).map(Body)
    }
}

impl Serializable for Body {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        let element = Json.parse_to_json_element(&self.0.to_string());
        encoder.encode(&element)
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<Body, SerializationException> {
        let element: JsonElement = decoder.decode(element)?;
        serde_json::from_str(&element.to_string()).map(Body).map_err(|e| decoder.error(e.to_string()))
    }
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
#[serial_names("snake_case")]
// (Konrul's names, `AppMessage` among them)
#[allow(clippy::enum_variant_names)]
enum Message {
    Hello {
        device: DeviceInfo,
    },
    PairRequest,
    PairCommit {
        commitment: String,
    },
    PairNonce {
        nonce: String,
    },
    PairReveal {
        nonce: String,
    },
    PairConfirm {
        accepted: bool,
    },
    FileOffer {
        transfer_id: String,
        files: Vec<FileMeta>,
    },
    FileOfferResponse {
        accepted: bool,
    },
    FileDone {
        sha256: Vec<String>,
    },
    FileAck {
        ok: bool,
        error: Option<String>,
    },
    Clipboard {
        text: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[default_value]
        #[encode_default(never)]
        sensitive: bool,
    },
    Media {
        name: String,
    },
    AppMessage {
        kind: String,
        body: Body,
    },
    Ack,
    Error {
        message: String,
    },
    #[serde(other)]
    #[default_deserializer]
    Unknown,
}

fn device() -> DeviceInfo {
    DeviceInfo {
        id: "8f3a…c1".into(),
        name: "Kasım's \"laptop\"\tş".into(),
        platform: "linux".into(),
        version: "0.9.1".into(),
        port: 47321,
    }
}

#[test]
fn the_protocols_messages_are_serde_jsons_text() {
    let body = serde_json::json!({"title": "Hi", "n": 3, "f": 1.5, "big": 1e20, "list": [true, null, "x"], "o": {}});
    for m in [
        Message::Hello { device: device() },
        Message::PairRequest,
        Message::PairCommit { commitment: "abc".into() },
        Message::PairNonce { nonce: "n".into() },
        Message::PairReveal { nonce: "".into() },
        Message::PairConfirm { accepted: true },
        Message::FileOffer {
            transfer_id: "t-1".into(),
            files: vec![
                FileMeta { path: "a/b c.txt".into(), size: 0 },
                FileMeta { path: "ğüşiöç/😀.png".into(), size: u64::MAX },
            ],
        },
        Message::FileOffer { transfer_id: "t-2".into(), files: vec![] },
        Message::FileOfferResponse { accepted: false },
        Message::FileDone { sha256: vec!["00ff".into(), "ee".into()] },
        Message::FileAck { ok: true, error: None },
        Message::FileAck { ok: false, error: Some("disk full\n".into()) },
        Message::Clipboard { text: "hunter2".into(), sensitive: true },
        Message::Clipboard { text: "plain".into(), sensitive: false },
        Message::Media { name: "screen".into() },
        Message::AppMessage { kind: "notification.posted".into(), body: Body(body.clone()) },
        Message::AppMessage { kind: "sms.send".into(), body: Body(serde_json::Value::Null) },
        Message::Ack,
        Message::Error { message: "</script> \u{7f} \u{1} \u{1f}".into() },
        Message::Unknown,
    ] {
        same_wire(&m);
    }
}

#[test]
fn an_older_or_newer_peers_message_reads_as_serde_read_it() {
    // (an older peer's clipboard without `sensitive`; a newer one's unknown type and keys)
    reads(r#"{"type":"clipboard","text":"x"}"#, Message::Clipboard { text: "x".into(), sensitive: false });
    reads(r#"{"type":"sms.send","to":"x"}"#, Message::Unknown);
    reads(r#"{"type":"ack","added_later":[1,2]}"#, Message::Ack);
    reads(r#"{"nonce":"n","type":"pair_nonce"}"#, Message::PairNonce { nonce: "n".into() });
    // (what serde refuses, kompoz-json refuses)
    for bad in
        [r#"{"type":"pair_nonce"}"#, r#"{"type":"file_ack","ok":1,"error":null}"#, r#"{"type":"media","name":null}"#]
    {
        assert!(serde_json::from_str::<Message>(bad).is_err(), "{bad}");
        assert!(konrul().try_decode_from_string::<Message>(bad).is_err(), "{bad}");
    }
}

// ---- airlink-desktop's input: read only ----

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[serial_names("lowercase")]
enum Button {
    #[default]
    Left,
    Right,
    Middle,
}

fn one() -> u32 {
    1
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
#[serial_names("lowercase")]
enum Input {
    Move {
        x: f64,
        y: f64,
    },
    Button {
        #[serde(default)]
        #[default_value]
        button: Button,
        down: bool,
        x: f64,
        y: f64,
    },
    Click {
        #[serde(default)]
        #[default_value]
        button: Button,
        x: f64,
        y: f64,
        #[serde(default = "one")]
        #[default_value(one())]
        count: u32,
    },
    Scroll {
        x: f64,
        y: f64,
        #[serde(default)]
        #[default_value]
        dx: f64,
        #[serde(default)]
        #[default_value]
        dy: f64,
    },
    Key {
        key: String,
        #[serde(default)]
        #[default_value]
        down: Option<bool>,
        #[serde(default)]
        #[default_value]
        modifiers: Vec<String>,
    },
    Text {
        text: String,
    },
}

#[test]
fn the_viewers_input_reads_as_serde_read_it() {
    for text in [
        r#"{"type":"move","x":0.5,"y":0.25}"#,
        r#"{"type":"button","down":true,"x":0,"y":1}"#,
        r#"{"type":"button","button":"middle","down":false,"x":0.1,"y":0.9}"#,
        r#"{"type":"click","x":0.3,"y":0.3}"#,
        r#"{"type":"click","button":"right","x":0.3,"y":0.3,"count":2}"#,
        r#"{"type":"scroll","x":0.5,"y":0.5,"dy":-3}"#,
        r#"{"type":"key","key":"Enter"}"#,
        r#"{"type":"key","key":"a","down":true,"modifiers":["ctrl","shift"]}"#,
        r#"{"type":"key","key":"a","down":null}"#,
        r#"{"type":"text","text":"merhaba dünya"}"#,
        r#"{"x":1e-3,"type":"move","y":12.5e1}"#,
    ] {
        let theirs: Input = serde_json::from_str(text).expect("serde reads it");
        reads(text, theirs.clone());
        same_wire(&theirs);
    }
    assert!(serde_json::from_str::<Input>(r#"{"type":"click","button":"left"}"#).is_err());
    assert!(konrul().try_decode_from_string::<Input>(r#"{"type":"click","button":"left"}"#).is_err());
}

// ---- airlink-core's trust store and node events ----

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq, Eq)]
struct TrustedPeer {
    id: String,
    name: String,
    platform: String,
    last_addr: Option<SocketAddr>,
    paired_at: u64,
    #[serde(default)]
    #[default_value]
    auto_accept: bool,
}

#[test]
fn the_trust_store_is_serde_jsons_text_and_its_pretty_file() {
    let peers = vec![
        TrustedPeer {
            id: "a".into(),
            name: "Phone".into(),
            platform: "android".into(),
            last_addr: Some("192.168.1.20:47321".parse().unwrap()),
            paired_at: 1_766_000_000,
            auto_accept: true,
        },
        TrustedPeer {
            id: "b".into(),
            name: "PC".into(),
            platform: "windows".into(),
            last_addr: Some("[fe80::1]:9".parse().unwrap()),
            paired_at: 0,
            auto_accept: false,
        },
        TrustedPeer {
            id: "c".into(),
            name: "".into(),
            platform: "macos".into(),
            last_addr: None,
            paired_at: 5,
            auto_accept: false,
        },
    ];
    same_wire(&peers);
    // (the file: `to_vec_pretty`, two spaces a level)
    let pretty = Json::with_base(&konrul(), |j| {
        j.pretty_print = true;
        j.pretty_print_indent = "  ".into();
    });
    let theirs = String::from_utf8(serde_json::to_vec_pretty(&peers).unwrap()).unwrap();
    assert_eq!(pretty.encode_to_string(&peers), theirs);
    assert_eq!(
        pretty.encode_to_string(&Vec::<TrustedPeer>::new()),
        serde_json::to_string_pretty(&Vec::<TrustedPeer>::new()).unwrap()
    );
    // (an older file without `auto_accept`)
    reads(
        r#"[{"id":"x","name":"n","platform":"p","last_addr":null,"paired_at":1}]"#,
        vec![TrustedPeer {
            id: "x".into(),
            name: "n".into(),
            platform: "p".into(),
            last_addr: None,
            paired_at: 1,
            auto_accept: false,
        }],
    );
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[serial_names("snake_case")]
enum Direction {
    Outgoing,
    Incoming,
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq, Eq)]
struct DiscoveredPeer {
    id: String,
    name: String,
    platform: String,
    addrs: Vec<SocketAddr>,
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq)]
#[serde(tag = "event", rename_all = "snake_case")]
#[serial_names("snake_case")]
#[json_class_discriminator("event")]
enum Event {
    PeerDiscovered { peer: DiscoveredPeer },
    PeerLost { id: String },
    PairingRequest { request_id: u64, peer: DeviceInfo, code: String },
    PairingCompleted { peer: DeviceInfo, success: bool },
    FileOffer { request_id: u64, transfer_id: String, peer: DeviceInfo, files: Vec<FileMeta>, total_size: u64 },
    RequestCancelled { request_id: u64 },
    TransferPending { transfer_id: String, peer_id: String, file_count: usize, bytes_total: u64 },
    TransferProgress { transfer_id: String, peer_id: String, direction: Direction, bytes_done: u64, bytes_total: u64 },
    TransferCompleted { transfer_id: String, peer_id: String, direction: Direction, files: Vec<PathBuf> },
    TransferFailed { transfer_id: String, peer_id: String, direction: Direction, error: String },
    ClipboardReceived { peer: DeviceInfo, text: String, sensitive: bool },
}

#[test]
fn the_nodes_events_are_serde_jsons_text() {
    for e in [
        Event::PeerDiscovered {
            peer: DiscoveredPeer {
                id: "p".into(),
                name: "n".into(),
                platform: "ios".into(),
                addrs: vec!["10.0.0.2:1".parse().unwrap(), "[::1]:65535".parse().unwrap()],
            },
        },
        Event::PeerLost { id: "p".into() },
        Event::PairingRequest { request_id: 7, peer: device(), code: "123456".into() },
        Event::PairingCompleted { peer: device(), success: true },
        Event::FileOffer {
            request_id: u64::MAX,
            transfer_id: "t".into(),
            peer: device(),
            files: vec![FileMeta { path: "x".into(), size: 1 << 40 }],
            total_size: 1 << 40,
        },
        Event::RequestCancelled { request_id: 0 },
        Event::TransferPending { transfer_id: "t".into(), peer_id: "p".into(), file_count: 3, bytes_total: 9 },
        Event::TransferProgress {
            transfer_id: "t".into(),
            peer_id: "p".into(),
            direction: Direction::Incoming,
            bytes_done: 1,
            bytes_total: 9,
        },
        Event::TransferCompleted {
            transfer_id: "t".into(),
            peer_id: "p".into(),
            direction: Direction::Outgoing,
            files: vec![PathBuf::from("/home/k/İndirilenler/a b.txt"), PathBuf::from("C:\\x\\y")],
        },
        Event::TransferFailed {
            transfer_id: "t".into(),
            peer_id: "p".into(),
            direction: Direction::Incoming,
            error: "timed out".into(),
        },
        Event::ClipboardReceived { peer: device(), text: "t".into(), sensitive: false },
    ] {
        same_wire(&e);
    }
}

// ---- airlink-cloud's accounts, entries, quotas and its clients file ----

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
#[serial_names("lowercase")]
enum Provider {
    Onedrive,
    Dropbox,
    Gdrive,
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq, Eq)]
struct Account {
    id: String,
    provider: Provider,
    name: String,
    email: String,
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, Default, PartialEq, Eq)]
struct Entry {
    id: String,
    name: String,
    folder: bool,
    size: u64,
    #[serde(default)]
    #[default_value]
    modified: String,
    #[serde(default)]
    #[default_value]
    kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[default_value]
    #[encode_default(never)]
    thumb: String,
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Quota {
    used: u64,
    total: u64,
}

#[derive(Serialize, Deserialize, Serializable, Debug, PartialEq, Eq)]
struct GoogleFile {
    id: String,
    secret: String,
}

/// serde reads a missing `Option` as `None`; kotlinx's nullable property is required unless it has a default: the
/// port gives each `#[default_value]` (its `= null`).
#[derive(Serialize, Deserialize, Serializable, Debug, Default, PartialEq, Eq)]
struct ClientsFile {
    #[default_value]
    onedrive: Option<String>,
    #[default_value]
    dropbox: Option<String>,
    #[default_value]
    gdrive: Option<GoogleFile>,
}

#[test]
fn the_clouds_values_are_serde_jsons_text() {
    same_wire(&vec![
        Account { id: "gdrive:1".into(), provider: Provider::Gdrive, name: "K".into(), email: "k@example.com".into() },
        Account { id: "onedrive:2".into(), provider: Provider::Onedrive, name: "".into(), email: "".into() },
    ]);
    same_wire(&vec![
        Entry { id: "1".into(), name: "a".into(), folder: true, size: 0, ..Entry::default() },
        Entry {
            id: "2".into(),
            name: "b.pdf".into(),
            folder: false,
            size: 1234,
            modified: "2026-12-28T10:00:00Z".into(),
            kind: "application/vnd.google-apps.document".into(),
            thumb: "https://example.com/t?a=1&b=2".into(),
        },
    ]);
    same_wire(&Quota { used: 15 << 30, total: 0 });
    reads(
        r#"{"id":"1","name":"a","folder":false,"size":3}"#,
        Entry { id: "1".into(), name: "a".into(), folder: false, size: 3, ..Entry::default() },
    );
    reads(r#"{"dropbox":"key"}"#, ClientsFile { dropbox: Some("key".into()), ..ClientsFile::default() });
    reads(
        r#"{"gdrive":{"id":"i","secret":"s"},"other":1}"#,
        ClientsFile { gdrive: Some(GoogleFile { id: "i".into(), secret: "s".into() }), ..ClientsFile::default() },
    );
    same_wire(&ClientsFile { onedrive: Some("o".into()), dropbox: None, gdrive: None });
    // (a map of one entry, and a sorted one: HashMap's order is its own in both)
    let mut tokens = HashMap::new();
    tokens.insert("gdrive:1".to_string(), Quota { used: 1, total: 2 });
    same_wire(&tokens);
    let by_provider: BTreeMap<Provider, Vec<String>> =
        [(Provider::Dropbox, vec!["a".into()]), (Provider::Onedrive, vec![])].into_iter().collect();
    same_wire(&by_provider);
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq, Eq)]
struct StartConfig {
    #[serde(default)]
    #[default_value]
    data_dir: Option<PathBuf>,
    #[serde(default)]
    #[default_value]
    download_dir: Option<PathBuf>,
    #[serde(default)]
    #[default_value]
    device_name: Option<String>,
    #[serde(default)]
    #[default_value]
    fallback_name: Option<String>,
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq, Eq)]
struct Asset {
    name: String,
    url: String,
    size: u64,
}

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq, Eq)]
struct Release {
    version: String,
    tag: String,
    notes: String,
    page: String,
    assets: Vec<Asset>,
}

#[test]
fn the_c_apis_config_and_the_updaters_release_are_serde_jsons_text() {
    reads("{}", StartConfig { data_dir: None, download_dir: None, device_name: None, fallback_name: None });
    same_wire(&StartConfig {
        data_dir: Some("/data/user/0/x".into()),
        download_dir: None,
        device_name: Some("Pixel".into()),
        fallback_name: None,
    });
    same_wire(&Release {
        version: "1.2.3".into(),
        tag: "v1.2.3".into(),
        notes: "## What's new\r\n- a\n- \"b\"".into(),
        page: "https://github.com/x/y/releases/tag/v1.2.3".into(),
        assets: vec![Asset { name: "k.deb".into(), url: "https://x/k.deb".into(), size: 12_345_678 }],
    });
}

// ---- numbers and strings: every one as serde_json writes it ----

#[derive(Serialize, Deserialize, Serializable, Debug, Clone, PartialEq)]
struct Numbers {
    i: i64,
    u: u64,
    d: f64,
    f: f32,
    small: i8,
    word: u16,
}

/// A small deterministic generator (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

#[test]
fn every_number_is_serde_jsons_text() {
    let json = konrul();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut doubles = vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.1,
        0.2,
        0.3,
        1.5,
        100.0,
        1e7,
        1e15,
        1e16,
        1e17,
        1e20,
        1e21,
        1e22,
        1e100,
        1e300,
        1e-5,
        1e-6,
        1e-7,
        1.5e-7,
        123456.789,
        9007199254740993.0,
        5e-324,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::MIN,
        f64::EPSILON,
        std::f64::consts::PI,
        2.0_f64.powi(53),
        2.0_f64.powi(64),
        0.000123,
        1234567890123456.7,
        12345678901234567.0,
    ];
    let mut floats =
        vec![0.0_f32, 0.1, 1.0, 1e12, 1e13, 1e-6, 1e-7, f32::MAX, f32::MIN_POSITIVE, 16777217.0, 3.4e-45, 0.3];
    for _ in 0..20_000 {
        let bits = rng.next();
        let d = f64::from_bits(bits);
        if d.is_finite() {
            doubles.push(d);
        }
        // (and numbers people write: a few digits at some scale)
        let scale = 10f64.powi((rng.next() % 40) as i32 - 20);
        doubles.push((rng.next() % 100_000) as f64 * scale);
        let f = f32::from_bits(bits as u32);
        if f.is_finite() {
            floats.push(f);
        }
    }
    for d in doubles {
        assert_eq!(json.encode_to_string(&d), serde_json::to_string(&d).unwrap(), "{d:e}");
        let back: f64 = json.decode_from_string(&serde_json::to_string(&d).unwrap());
        assert_eq!(back.to_bits(), d.to_bits(), "{d:e} read back");
    }
    for f in floats {
        assert_eq!(json.encode_to_string(&f), serde_json::to_string(&f).unwrap(), "{f:e}");
        let back: f32 = json.decode_from_string(&serde_json::to_string(&f).unwrap());
        assert_eq!(back.to_bits(), f.to_bits(), "{f:e} read back");
    }
    for _ in 0..2_000 {
        let n = Numbers {
            i: rng.next() as i64,
            u: rng.next(),
            d: (rng.next() % 1_000_000) as f64 / 1000.0,
            f: (rng.next() % 10_000) as f32 / 100.0,
            small: rng.next() as i8,
            word: rng.next() as u16,
        };
        same_wire(&n);
    }
    same_wire(&Numbers { i: i64::MIN, u: u64::MAX, d: -0.0, f: -0.0, small: i8::MIN, word: u16::MAX });
}

#[test]
fn every_character_is_escaped_as_serde_json_escapes_it() {
    let all: String = (0..0x800u32).chain([0xFFFD, 0x1F600, 0x10FFFF]).filter_map(char::from_u32).collect();
    let texts = vec![all, String::new(), "\"\\/\u{8}\u{c}\n\r\t".into(), "\u{2028}\u{2029}<>&'".into()];
    same_wire(&texts);
    // (serde_json's escapes read back, `\/` and `\u` of any case included)
    reads(r#"["\/","\u00E9","\u00e9","\ud83d\ude00"]"#, vec!["/".to_string(), "é".into(), "é".into(), "😀".into()]);
}
