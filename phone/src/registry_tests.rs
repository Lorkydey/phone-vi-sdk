use super::*;
use crate::ev_hook::{joaat_ci, parse_cellphone_event, EV_ACTION, JOAAT_CELLPHONE};
use crate::phone_edits::{build_layout_screen, build_tile_descriptors, CLIENT_ACTIONS};
use crate::rbf::{RbfDoc, RbfNode};
use std::fs;
use std::path::PathBuf;

// Only offline fixtures can restore the old emergency screen for compatibility tests.
const DEFAULT_APP: &str = "purgation";
fn enable_legacy(reg: &mut AppRegistry) {
    let mut home = Layout::parse(include_bytes!("../purgation.json")).unwrap();
    home.emergency_panel = true;
    reg.apps
        .insert(DEFAULT_APP.into(), App::new("Purgation".into(), home));
}
fn legacy() -> AppRegistry {
    let mut reg = AppRegistry::new().unwrap();
    enable_legacy(&mut reg);
    reg
}

const VIEW: &str = "purgation\nBanks\nPolice\nMilitary\nBag\nDowntown\nNight shift\nTravel\n2 km\nFollow the route.\nPin\nAlerts\nPinned";

fn action(tag: &str) -> PhoneEvent {
    parse_cellphone_event(JOAAT_CELLPHONE, EV_ACTION, 0, joaat_ci(tag.as_bytes()), 0).unwrap()
}

// Inspect the parsed bindings, so a button name alone cannot stand in for its event.
fn values<'a>(nodes: &'a [RbfNode], key: &str, out: &mut Vec<&'a str>) {
    for node in nodes {
        if let RbfNode::Element { name, children, .. } = node {
            if name == key {
                if let [RbfNode::Bytes(data)] = children.as_slice() {
                    out.push(std::str::from_utf8(data.strip_suffix(&[0]).unwrap()).unwrap());
                }
            }
            values(children, key, out);
        }
    }
}

// Unlike the round-trip parser, the native reader consumes the first N
// children as string attributes before it reads any property values.
fn check_attribute_headers(nodes: &[RbfNode]) {
    for node in nodes {
        if let RbfNode::Element {
            name,
            hdr,
            children,
        } = node
        {
            let n = usize::from(u16::from_le_bytes([hdr[4], hdr[5]]));
            assert!(n <= children.len(), "invalid attribute count in {name}");
            for (i, child) in children.iter().enumerate() {
                assert_eq!(
                    matches!(child, RbfNode::Attr { atype: 0x60, .. }),
                    i < n,
                    "misordered string attribute in {name} at child {i}",
                );
            }
            check_attribute_headers(children);
        }
    }
}

#[test]
fn purgation_view_roundtrips_real_screen_and_routes_its_actions() {
    let mut reg = legacy();
    assert_eq!(reg.command(1, 0, DEFAULT_APP), 0);
    assert_eq!(reg.command(2, 42, VIEW), 1);
    let (name, layout, fields) = reg.open_client(DEFAULT_APP).unwrap();
    assert_eq!(name, "Purgation");
    assert_eq!(reg.command(1, 0, DEFAULT_APP), 1);
    assert_eq!(fields, VIEW.lines().skip(1).collect::<Vec<_>>());
    let screen = build_layout_screen(1, &name, &layout);
    let bytes = screen.serialize().unwrap();
    let parsed = RbfDoc::parse(&bytes).unwrap();
    assert_eq!(parsed, screen);
    check_attribute_headers(&parsed.children);
    // Keep the original reading/navigation screen under 32 KiB. Reserve
    // a separate 6 KiB for the optional full-screen emergency panel.
    let mut regular = layout.clone();
    regular.emergency_panel = false;
    let regular_size = build_layout_screen(1, &name, &regular)
        .serialize()
        .unwrap()
        .len();
    assert!(regular_size < 32 * 1024, "directory size {regular_size} B");
    assert!(
        bytes.len() - regular_size < 6 * 1024,
        "bulletin size {} B",
        bytes.len()
    );
    // No watermark behind the live fields. The game's Alpha handling can
    // turn a translucent emblem into solid white over the text.
    for name in [
        "PAN_CivicBulletin",
        "RECT_BulletinBody",
        "RECT_BulletinRule",
    ] {
        assert!(
            parsed.find_item_by_text("Name", name).is_some(),
            "missing {name}"
        );
    }
    assert!(parsed
        .find_item_by_text("Name", "PAN_LeonidaSeal")
        .is_none());
    let mut fills = Vec::new();
    let panel = parsed
        .find_item_by_text("Name", "PAN_CivicBulletin")
        .unwrap();
    values(std::slice::from_ref(panel), "Color", &mut fills);
    assert_eq!(
        fills,
        [
            "COLOR_GRAY_XDARK",
            "COLOR_PHONE_OS_BLUE",
            "COLOR_PURE_WHITE",
            "COLOR_PURE_WHITE",
            "COLOR_PURE_WHITE",
            "COLOR_TEXT_LIGHT_EMPHASIS_MEDIUM",
        ],
    );

    let mut texts = Vec::new();
    values(&parsed.children, "RawText", &mut texts);
    for i in 0..fields.len() {
        let marker = format!("IFRUIT_ROW_{i}");
        assert_eq!(
            texts.iter().filter(|&&s| s == marker).count(),
            1,
            "{marker}"
        );
    }
    let mut tags = Vec::new();
    values(&parsed.children, "HashParameter", &mut tags);
    tags.retain(|tag| tag.starts_with("IFRUIT_CLIENT_ACT_"));
    assert_eq!(tags.len(), 11);
    for (i, tag) in CLIENT_ACTIONS[..11].iter().enumerate() {
        assert!(tags.contains(tag));
        reg.push_phone_event(action(tag), Some(DEFAULT_APP.into()));
        assert_eq!(reg.command(6, 42, DEFAULT_APP), i as u32 + 1);
        assert_eq!(reg.command(6, 42, DEFAULT_APP), 0);
    }
}

#[test]
fn full_screen_bulletin_acknowledges_without_activating_hidden_controls() {
    let mut reg = legacy();
    let body = VIEW.replace("Night shift", "Emergency Broadcast System");
    assert_eq!(reg.command(2, 45, &body), 1);
    let (name, mut layout, fields) = reg.open_client(DEFAULT_APP).unwrap();
    let (field, trigger) = layout.indicators()[0];
    assert!(trigger.visible(&fields[field]));
    let marker = format!("PAN_{}", trigger.marker(field));
    let doc = build_layout_screen(1, &name, &layout);
    let panel = doc.find_item_by_text("Name", &marker).unwrap();
    let mut labels = vec![];
    values(std::slice::from_ref(panel), "RawText", &mut labels);
    assert!(labels.contains(&"Emergency Broadcast System"));
    assert!(labels.contains(&"This is not a test."));
    assert!(!labels.iter().any(|label| label.starts_with("IFRUIT_ROW_")));
    let mut tags = vec![];
    values(std::slice::from_ref(panel), "HashParameter", &mut tags);
    assert!(tags.is_empty());
    for tag in &CLIENT_ACTIONS[..11] {
        reg.push_phone_event(action(tag), Some(DEFAULT_APP.into()));
        assert_eq!(reg.command(6, 45, DEFAULT_APP), 10);
    }
    reg.push_phone_event(action(CLIENT_ACTIONS[6]), Some(DEFAULT_APP.into()));
    assert_eq!(reg.command(2, 46, VIEW), 1);
    assert!(!trigger.visible(&reg.take_view_update().unwrap()[field]));
    assert_eq!(reg.command(6, 46, DEFAULT_APP), 0);
    layout.emergency_panel = false;
    assert!(layout.indicators().is_empty());
    assert!(build_layout_screen(2, &name, &layout)
        .find_item_by_text("Name", &marker)
        .is_none());
}

#[test]
fn actions_follow_the_visible_revision_and_expire_on_reset_or_close() {
    let mut reg = legacy();
    let (_, _, initial) = reg.open_client(DEFAULT_APP).unwrap();
    let push = |reg: &mut AppRegistry, i: usize| {
        reg.push_phone_event(action(CLIENT_ACTIONS[i]), Some(DEFAULT_APP.into()));
    };
    reg.push_phone_event(action(CLIENT_ACTIONS[0]), None);
    reg.push_phone_event(action(CLIENT_ACTIONS[0]), Some("wrong".into()));
    push(&mut reg, 11); // Valid SDK action, outside Purgation's eleven controls.
    assert_eq!(reg.command(6, 0, DEFAULT_APP), 0);

    push(&mut reg, 1);
    assert_eq!(reg.command(2, 7, VIEW), 1);
    push(&mut reg, 2); // Still seeing the original screen.
    assert_eq!(reg.take_view_update().unwrap()[4], "Downtown");
    assert_eq!(reg.command(2, 7, VIEW), 1);
    assert!(reg.take_view_update().is_none());
    push(&mut reg, 3);
    assert_eq!(reg.command(6, 7, DEFAULT_APP), 4); // Skip both stale inputs.
    assert_eq!(reg.command(6, 7, DEFAULT_APP), 0);

    for i in 0..18 {
        push(&mut reg, i % 9);
    }
    for i in 0..16 {
        assert_eq!(reg.command(6, 7, DEFAULT_APP), i % 9 + 1);
    }
    assert_eq!(reg.command(6, 7, DEFAULT_APP), 0);
    push(&mut reg, 4);
    assert_eq!(reg.command(5, 0, DEFAULT_APP), 1);
    assert_eq!(reg.take_view_update().unwrap(), initial);
    assert_eq!(reg.command(6, 7, DEFAULT_APP), 0);
    push(&mut reg, 5);
    reg.set_custom_screen_open(false);
    push(&mut reg, 6);
    assert_eq!(reg.command(1, 0, DEFAULT_APP), 0);
    reg.open_client(DEFAULT_APP).unwrap();
    assert_eq!(reg.command(6, 0, DEFAULT_APP), 0);
}

struct Fixture(PathBuf);

impl Fixture {
    fn new(test: &str) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "mango-registry-{test}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn app(&self, slug: &str, name: &str, layout: &str) {
        let folder = self.0.join("apps").join(slug);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("name.txt"), name).unwrap();
        fs::write(folder.join("layout.json"), layout).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn discovers_sorted_extra_apps_and_isolates_the_active_target() {
    const PANEL: &str =
        r#"{"version":2,"rows":["switch","range"],"pages":[["Sound","On","Level","25"]]}"#;
    let dir = Fixture::new("discover");
    for (slug, name) in [
        ("z_last", "Fourth"),
        ("weather", "Weather"),
        ("purgation", "Replacement"),
        ("clock2", "Clock"),
        ("audio_1", "\u{feff}Audio 🎵\r\n"),
        ("bad-name", "Invalid"),
        ("bad_title", "Too many letters"),
        ("bad_duplicate", "PURGATION"),
        ("bad_line", "Two\nlines"),
    ] {
        dir.app(slug, name, PANEL);
    }
    dir.app("broken", "Broken", "{}");
    let mut reg = AppRegistry::new().unwrap();
    reg.discover(&dir.0.join("apps"));
    let tiles = build_tile_descriptors(&reg.tile_source_apps());
    assert_eq!(
        tiles.iter().map(|t| t.slug.as_str()).collect::<Vec<_>>(),
        ["phonesdk", "mango_flight", "app_store", "audio_1"]
    );
    assert_eq!(tiles[3].short_label, "Audio 🎵");
    assert_eq!(reg.command(0, 0, "z_last"), 1);
    assert_eq!(reg.command(0, 0, "audio_1"), 1);
    let (_, _, fields) = reg.open_client("audio_1").unwrap();
    assert_eq!(fields[3], "25%");
    for body in [
        "audio_1\nSound\nYes\nLevel\n50",
        "audio_1\nSound\nOff\nLevel\n101",
    ] {
        assert_eq!(reg.command(2, 1, body), 0);
    }
    assert!(reg.take_view_update().is_none());
    assert_eq!(reg.command(2, 1, "audio_1\nSound\nOff\nLevel\n75"), 1);
    assert_eq!(reg.take_view_update().unwrap()[3], "75%");
    reg.push_phone_event(action(CLIENT_ACTIONS[0]), Some("clock2".into()));
    reg.push_phone_event(action(CLIENT_ACTIONS[2]), Some("audio_1".into()));
    assert_eq!(reg.command(6, 1, "clock2"), 0);
    assert_eq!(reg.command(6, 1, "audio_1"), 3);
    reg.open_client("clock2").unwrap();
    assert_eq!(reg.command(6, 0, "clock2"), 0);
}

#[test]
fn exported_sdk_validates_wire_data_before_mutating_the_view() {
    // Only this test publishes a registry. All other tests use local instances.
    let dir = Fixture::new("wire");
    let host = initialize(&dir.0).unwrap();
    let send = |op, bytes: &[u8]| {
        // SAFETY: the slice remains alive for this synchronous call.
        unsafe { MangoPhone_v1(op, 15, bytes.as_ptr(), bytes.len() as u32) }
    };
    assert_eq!(send(0, b"purgation"), 0);
    assert_eq!(send(0, b"phonesdk"), 1);
    assert_eq!(send(0, b"mango_flight"), 1);
    enable_legacy(&mut host.lock().unwrap());
    assert_eq!(send(0, b"purgation"), 1);
    assert_eq!(send(0, b"purgation\nextra"), 0);
    assert_eq!(send(0, b"unknown"), 0);
    assert_eq!(send(99, b"purgation"), 0);
    assert_eq!(send(2, b""), 0);
    assert_eq!(send(2, &vec![b'x'; 16385]), 0);
    let max = VIEW.replace("Downtown", &format!("{}x", "é".repeat(255)));
    assert_eq!(send(2, max.as_bytes()), 1);
    let (_, _, original) = host.lock().unwrap().open_client(DEFAULT_APP).unwrap();
    assert_eq!(original[4].len(), MAX_TEXT_LEN);
    for field in [
        "",
        " ",
        " IFRUIT_ROW_0",
        "a\rb",
        "a\0b",
        "a\nb",
        &"é".repeat(256),
    ] {
        assert_eq!(send(2, VIEW.replace("Downtown", field).as_bytes()), 0);
    }
    let mut invalid = VIEW.as_bytes().to_vec();
    *invalid.last_mut().unwrap() = 0xff;
    assert_eq!(send(2, &invalid), 0);
    assert_eq!(send(2, b"purgation\nmissing"), 0);
    assert_eq!(send(3, b"purgation\n123456789\nalert"), 0);
    assert_eq!(send(3, b"purgation\n21:00\nalert\nextra"), 0);
    assert_eq!(send(3, b"purgation\n21:00\n"), 0);
    assert_eq!(send(7, b"purgation\n19:00\nMandy\nYou okay?"), 1);
    assert_eq!(send(7, b"purgation\n19:00\nMandy"), 0);
    assert_eq!(send(7, b"purgation\n19:00\n\nHey"), 0);
    assert_eq!(send(7, b"purgation\n19:00\nMandy\nHey\nextra"), 0);
    assert_eq!(
        send(
            7,
            b"purgation\n19:00\n123456789012345678901234567890123\nHey"
        ),
        0
    );
    assert_eq!(send(4, b"purgation"), 1);
    assert!(host.lock().unwrap().take_view_update().is_none());
    host.lock()
        .unwrap()
        .push_phone_event(action(CLIENT_ACTIONS[8]), Some(DEFAULT_APP.into()));
    assert_eq!(send(6, b"purgation"), 9);
    assert_eq!(send(6, b"purgation"), 0);
}

#[test]
fn native_apps_roundtrip_and_bind_every_control() {
    let mut reg = AppRegistry::new().unwrap();
    let tiles = build_tile_descriptors(&reg.tile_source_apps());
    assert_eq!(
        tiles.iter().map(|t| t.slug.as_str()).collect::<Vec<_>>(),
        ["phonesdk", "mango_flight", "app_store", "my_apps"]
    );
    assert_eq!(reg.command(0, 0, "purgation"), 0);
    for (slug, count, visible) in [(SLUG, 8, 14), (GAME, 2, 5), (STORE, 6, 11)] {
        let (title, layout, fields) = reg.open_client(slug).unwrap();
        let screen = build_layout_screen(1, &title, &layout);
        let bytes = screen.serialize().unwrap();
        println!("{slug} {} bytes", bytes.len());
        let parsed = RbfDoc::parse(&bytes).unwrap();
        assert_eq!(parsed, screen);
        check_attribute_headers(&parsed.children);
        let mut labels = Vec::new();
        values(&parsed.children, "RawText", &mut labels);
        assert!(labels.contains(&"by Lorkydey"));
        assert!(!labels.iter().any(|t| t.contains("Purgation")));
        for i in 0..visible {
            assert_eq!(
                labels
                    .iter()
                    .filter(|s| **s == format!("IFRUIT_ROW_{i}"))
                    .count(),
                1
            );
        }
        let indicators = layout.indicators();
        assert_eq!(
            indicators.len(),
            if slug == GAME {
                256
            } else if slug == STORE {
                0
            } else {
                1
            }
        );
        for (f, kind) in indicators {
            assert!(f < fields.len());
            assert_eq!(labels.iter().filter(|s| **s == kind.marker(f)).count(), 1);
        }
        let mut tags = vec![];
        values(&parsed.children, "HashParameter", &mut tags);
        for tag in &CLIENT_ACTIONS[..count] {
            assert!(tags.contains(tag))
        }
        assert!(!tags.contains(&CLIENT_ACTIONS[count]));
        reg.set_custom_screen_open(false);
    }
}
#[test]
fn external_api_routes_messages_calls_and_events_per_owner() {
    let mut reg = AppRegistry::new().unwrap();
    let dir = Fixture::new("owners");
    for id in ["a", "b"] {
        dir.app(
            id,
            id,
            r#"{"version":1,"rows":["button"],"pages":[["Test"]]}"#,
        )
    }
    reg.discover(&dir.0.join("apps"));
    let press = |r: &mut AppRegistry, i: usize| {
        r.push_phone_event(action(CLIENT_ACTIONS[i]), Some(SLUG.into()))
    };
    assert_eq!(
        reg.command(8, 0, "a\n12:30\nLuna\nMeet me at the ferry."),
        1
    );
    assert_eq!(reg.command(8, 0, "b\nNow\nLuna\n"), 0);
    assert_eq!(reg.command(8, 0, "b\nNow\nLuna\nX\nY"), 0);
    assert_eq!(reg.command(9, 0, "a\nNow\nLuna\nReady?\nLet's go!"), 1);
    assert_eq!(reg.command(9, 0, "b\nNow\nLuna\nWait."), 0);
    let (_, _, fields) = reg.open_client(SLUG).unwrap();
    assert_eq!(fields[1], "Luna");
    assert_eq!(fields[6], "Answer");
    press(&mut reg, 0);
    assert_eq!(reg.command(10, 0, "b"), 0);
    assert_eq!(reg.command(10, 0, "a"), 1);
    assert_eq!(reg.take_view_update().unwrap()[2], "Ready?");
    press(&mut reg, 0);
    assert_eq!(reg.command(10, 0, "a"), 4);
    press(&mut reg, 6);
    assert_eq!(reg.take_view_update().unwrap()[2], "Meet me at the ferry.");
    press(&mut reg, 0);
    assert_eq!(reg.command(10, 0, "a"), 5);
    assert_eq!(reg.command(10, 0, "a"), 0);
    assert_eq!(reg.command(4, 0, "b"), 1);
    assert_eq!(reg.com.inbox_len(), 1);
    assert_eq!(reg.command(4, 0, "a"), 1);
    assert_eq!(reg.com.inbox_len(), 0);
    assert_eq!(reg.command(9, 0, "a\nNow\nMandy"), 0);
    assert_eq!(
        reg.command(9, 0, "a\nNow\nMandy\n1\n2\n3\n4\n5\n6\n7\n8\n9"),
        0
    );
}
#[test]
fn no_code_app_launches_actions_and_bad_configuration_is_isolated() {
    let dir = Fixture::new("actions");
    for id in ["bad", "test_app"] {
        dir.app(
            id,
            id,
            r#"{"version":2,"rows":["trio"],"pages":[["Alert","SMS","Call"]]}"#,
        )
    }
    let file = |slug: &str| dir.0.join("apps").join(slug).join("actions.json");
    fs::write(file("bad"), "[]").unwrap();
    fs::write(
        file("test_app"),
        r#"[
    {"kind":"alert","sender":"Jo","time":"Now","message":"Hello!"},
    {"kind":"sms","sender":"Jo","time":"Now","message":"Hello from the beach"},
    {"kind":"call","sender":"Jo","time":"Now","lines":["Sunset?"]}
    ]"#,
    )
    .unwrap();
    let mut reg = AppRegistry::new().unwrap();
    reg.discover(&dir.0.join("apps"));
    assert!(reg.open_client("bad").is_none());
    reg.open_client("test_app").unwrap();
    for tag in &CLIENT_ACTIONS[..3] {
        reg.push_phone_event(action(tag), Some("test_app".into()))
    }
    assert_eq!(reg.com.message(0).unwrap().2, "Hello from the beach");
    assert_eq!(reg.com.active().unwrap().0, "Jo");
    assert_eq!(reg.command(6, 0, "test_app"), 0);
}
#[test]
fn flight_routes_only_active_tile_input_and_pauses_on_reopen() {
    let mut reg = AppRegistry::new().unwrap();
    let (_, _, first) = reg.open_client(GAME).unwrap();
    assert_eq!(first[2], "READY");
    reg.push_phone_event(action(CLIENT_ACTIONS[0]), Some(SLUG.into()));
    assert!(reg.take_view_update().is_none());
    reg.push_phone_event(action(CLIENT_ACTIONS[0]), Some(GAME.into()));
    assert_eq!(reg.take_view_update().unwrap()[2], "GLIDING");
    reg.set_custom_screen_open(false);
    assert_eq!(reg.open_client(GAME).unwrap().2[2], "PAUSED");
}

#[test]
fn studio_configurable_contacts_and_saved_flight_record() {
    let dir = Fixture::new("author");
    fs::write(dir.0.join("studio.json"),r#"{"time":"16:33","contacts":[{"name":"Renée","sms":"On se voit ?","alert":"Salut","call":["Allô ?"]}]}"#).unwrap();
    fs::write(dir.0.join("flight-best.txt"), "123").unwrap();
    let mut reg = AppRegistry::new().unwrap();
    reg.setup(&dir.0);
    assert_eq!(reg.open_client(SLUG).unwrap().2[1], "Renée");
    reg.push_phone_event(action(CLIENT_ACTIONS[4]), Some(SLUG.into()));
    assert_eq!(reg.take_view_update().unwrap()[2], "On se voit ?");
    assert_eq!(reg.open_client(GAME).unwrap().2[1], "123");
    assert_eq!(reg.command(2, 1, "mango_flight\n0\n0\nABC\nX\nY"), 0);
    assert_eq!(reg.command(2, 1, "phonesdk\nNo"), 0);
    reg.set_custom_screen_open(false);
    assert_eq!(
        fs::read_to_string(dir.0.join("flight-best.txt")).unwrap(),
        "123"
    );
}
#[test]
fn malformed_contact_and_markup_do_not_steal_a_binding() {
    for bad in [
        "IFRUIT_ROW_1",
        "  IFRUIT_VIS_1",
        "  ",
        "\u{2028}",
        "Hi\nthere",
        "a\u{0}b",
    ] {
        let v = serde_json::json!({"time":"Now","contacts":[{"name":bad,"sms":"OK","alert":"Hi","call":["Hello"]}]});
        assert!(Studio::from(&v).is_none());
    }
}

fn shop_reg(path: &std::path::Path) -> AppRegistry {
    let mut reg = AppRegistry::new().unwrap();
    reg.discover(&path.join("apps"));
    reg.load_store(path);
    reg.store.tried = true;
    reg.open_client(STORE).unwrap();
    reg
}
fn shop_click(reg: &mut AppRegistry, index: usize) {
    reg.push_phone_event(action(CLIENT_ACTIONS[index]), Some(STORE.into()));
}
#[test]
fn install_pin_reload_remove_and_play_a_branch() {
    let dir = Fixture::new("store");
    let mut reg = shop_reg(&dir.0);
    assert_eq!(reg.tile_source_apps()[2].0, LIBRARY);
    shop_click(&mut reg, 0);
    assert_eq!(reg.take_tile_change().unwrap()[2].0, "pier");
    assert!(reg.take_tile_change().is_none());
    shop_click(&mut reg, 2);
    shop_click(&mut reg, 0);
    assert_eq!(reg.tile_source_apps()[2].0, "night_shift");
    let mut reg = shop_reg(&dir.0);
    assert_eq!(reg.tile_source_apps()[2].0, "night_shift");
    assert_eq!(
        reg.open_client("night_shift").unwrap().2[0],
        "01. Motel desk"
    );
    reg.push_phone_event(action(CLIENT_ACTIONS[0]), Some("night_shift".into()));
    assert_eq!(reg.take_view_update().unwrap()[0], "02. Upstairs");
    reg.open_client(STORE).unwrap();
    shop_click(&mut reg, 0);
    assert_eq!(reg.tile_source_apps()[2].0, "pier");
    shop_click(&mut reg, 5);
    assert_eq!(reg.command(0, 0, "pier"), 1);
    shop_click(&mut reg, 5);
    assert_eq!(reg.command(0, 0, "pier"), 0);
    assert_eq!(shop_reg(&dir.0).tile_source_apps()[2].0, "night_shift");
}
#[test]
fn store_does_not_replace_a_local_app_or_a_changed_library() {
    let dir = Fixture::new("protect");
    dir.app(
        "pier",
        "Custom",
        r#"{"version":1,"rows":["button"],"pages":[["Local"]]}"#,
    );
    let mut reg = shop_reg(&dir.0);
    shop_click(&mut reg, 0);
    shop_click(&mut reg, 5);
    shop_click(&mut reg, 5);
    assert_eq!(reg.apps["pier"].name, "Custom");
    let db = dir.0.join("store-library.json");
    fs::write(&db, "external change").unwrap();
    shop_click(&mut reg, 2);
    shop_click(&mut reg, 0);
    assert_eq!(reg.command(0, 0, "night_shift"), 0);
    assert_eq!(fs::read_to_string(&db).unwrap(), "external change");
    let mut reg = shop_reg(&dir.0);
    shop_click(&mut reg, 2);
    shop_click(&mut reg, 0);
    assert_eq!(fs::read_to_string(&db).unwrap(), "external change");
    assert!(dir.0.join("apps/pier/layout.json").exists());
}
