use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;
use std::fs;

#[test]
fn cancelled_file_read_stops_before_fetching_another_chunk() {
    struct CancelOnRead<'a> {
        imports: &'a CaptureImports,
        id: Uuid,
        calls: usize,
    }
    impl Read for CancelOnRead<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.calls += 1;
            self.imports.cancel(self.id);
            buffer[0] = b'{';
            Ok(1)
        }
    }

    let imports = CaptureImports::default();
    let id = imports.begin();
    let mut reader = CancelOnRead {
        imports: &imports,
        id,
        calls: 0,
    };
    assert_eq!(
        read_body(&mut reader, 100, || imports.ensure_pending(id)).unwrap_err(),
        EXPIRED
    );
    assert_eq!(reader.calls, 1);
    assert!(imports
        .preview(
            id,
            "测试配置".into(),
            login("100000000001").to_string().into_bytes()
        )
        .is_err());
}

#[test]
fn file_read_limit_covers_encoding_expansion_and_detects_one_extra_byte() {
    let json = login("100000000001").to_string();
    let encoded = STANDARD.encode(json.as_bytes());
    let escaped = encoded.bytes().fold(String::new(), |mut output, byte| {
        use std::fmt::Write;
        write!(&mut output, "%{byte:02X}").unwrap();
        output
    });
    let limit = 12 * json.len().div_ceil(3);
    assert_eq!(escaped.len(), limit);
    for raw in [json, encoded, escaped] {
        let bytes = read_body(raw.as_bytes(), limit, || Ok(())).unwrap();
        assert_eq!(ImportedBody::parse(bytes).unwrap().body, raw);
    }

    let mut oversized = io::repeat(b'a').take((limit + 128) as u64);
    assert_eq!(
        read_body(&mut oversized, limit, || Ok(())).unwrap_err(),
        FILE_TOO_LARGE
    );
    assert_eq!(oversized.limit(), 127);
}

#[test]
fn a_large_file_is_rejected_before_it_is_read() {
    let imports = CaptureImports::default();
    let file = tempfile::NamedTempFile::new().unwrap();
    file.as_file().set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
    assert_eq!(
        imports.read_file(imports.begin(), file.path()).unwrap_err(),
        FILE_TOO_LARGE
    );
}

#[test]
fn rejects_compressed_and_binary_files_during_reading() {
    for (prefix, error) in [
        (b"\x1f\x8b".as_slice(), COMPRESSED_BODY),
        (b"aa\0", INVALID_BODY),
    ] {
        let mut reader = prefix.chain(io::repeat(b'a'));
        assert_eq!(read_body(&mut reader, 100, || Ok(())).unwrap_err(), error);
        let mut unread = [0];
        reader.read_exact(&mut unread).unwrap();
        assert_eq!(unread, [b'a']);
    }
}

// Match the login markers, time, and friend-code shapes observed in CN and JP
// captures, with synthetic account data.
fn login(friend_code: &str) -> Value {
    json!({
        "response": [{"nid":"login","resCode":"00","success":{}}],
        "cache": {"serverTime": 1760000000, "replaced": {
            "userGame": [{"friendCode":friend_code,"costMax":114}],
            "userItem": [{"itemId":2,"num":83}]
        }}
    })
}

#[test]
fn accepts_all_text_encodings_for_either_server_and_preserves_input() {
    for (server, code) in [(Server::Cn, "100000000001"), (Server::Jp, "000000002")] {
        let json = format!("{}\n", login(code));
        let encoded = STANDARD.encode(json.as_bytes());
        let url_encoded = format!("%{:02X}{}", encoded.as_bytes()[0], &encoded[1..])
            .replace('+', "%2B")
            .replace('/', "%2F")
            .replace('=', "%3D");
        let unpadded = encoded.trim_end_matches('=').to_owned();
        for raw in [json, encoded, url_encoded, unpadded] {
            let parsed = ImportedBody::parse(raw.as_bytes().to_vec()).unwrap();
            assert_eq!(parsed.server, Some(server));
            assert_eq!(parsed.login_at, Some(1_760_000_000_000));
            assert_eq!(parsed.body, raw);
            assert_eq!(parsed.items[0].quantity, 83);
        }
    }
}

#[test]
fn new_source_or_window_invalidates_an_older_preview() {
    let imports = CaptureImports::default();
    let other_window = CaptureImports::default();
    let path = tempfile::tempdir().unwrap();
    let history = HistoryStore::new(path.path().into());
    let raw = login("100000000001").to_string().into_bytes();
    let old = imports.begin();
    let current = imports.begin();
    assert!(imports
        .preview(old, "测试配置".into(), raw.clone())
        .is_err());
    imports.cancel(old);
    let preview = imports.preview(current, "测试配置".into(), raw).unwrap();
    assert_eq!(preview.profile_name, "测试配置");
    assert!(other_window.confirm(current, None, &history).is_err());
    imports.cancel(current);
    assert!(imports.confirm(current, None, &history).is_err());
    assert!(!path.path().join("index.json").exists());
}

#[test]
fn confirmation_uses_the_previewed_file_snapshot_and_can_retry_a_failed_save() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("history");
    let source = temp.path().join("response.txt");
    let imports = CaptureImports::default();
    let raw = format!("{}\r\n", login("100000000001"));
    fs::write(&source, &raw).unwrap();
    let id = imports.begin();
    imports
        .preview(id, "测试配置".into(), fs::read(&source).unwrap())
        .unwrap();
    fs::write(source, "changed after preview").unwrap();
    fs::create_dir(&root).unwrap();
    let history = HistoryStore::new(root.clone());
    history.sync(&Default::default()).unwrap();
    let index = root.join("index.json");
    fs::remove_file(&index).unwrap();
    fs::create_dir(&index).unwrap();
    assert!(imports.confirm(id, Some(Server::Jp), &history).is_err());
    assert!(imports.confirm(id, None, &history).is_err());
    assert!(!root.join(format!("{id}.json")).exists());
    assert!(history.body(&id.to_string()).is_err());
    fs::remove_dir(&index).unwrap();
    assert_eq!(imports.confirm(id, None, &history).unwrap().record_id, id);
    assert!(imports.confirm(id, None, &history).is_err());
    assert_eq!(history.body(&id.to_string()).unwrap(), raw);

    let reopened = HistoryStore::new(root);
    assert_eq!(reopened.autofill_sources(Server::Cn).unwrap().len(), 1);
    assert_eq!(
        reopened
            .account_inventory(&id.to_string(), Server::Cn)
            .unwrap()
            .cost_max,
        Some(114)
    );
}

#[test]
fn partial_login_requires_explicit_supported_server() {
    let imports = CaptureImports::default();
    let root = tempfile::tempdir().unwrap();
    let history = HistoryStore::new(root.path().into());
    let id = imports.begin();
    imports
        .preview(
            id,
            "测试配置".into(),
            br#"{"response":[{"nid":"login","resCode":"00","success":{}}]}"#.to_vec(),
        )
        .unwrap();
    assert!(imports.confirm(id, None, &history).is_err());
    assert!(imports.confirm(id, Some(Server::Tw), &history).is_err());
    assert!(imports.confirm(id, Some(Server::Cn), &history).is_ok());
}

#[test]
fn accepts_partial_login_and_uses_positive_region_and_time_hints_only() {
    let response = json!({"response":[{"nid":"login","resCode":"0","success":{}}]});
    let imported = ImportedBody::parse(response.to_string().into_bytes()).unwrap();
    assert_eq!(imported.server, None);
    assert_eq!(imported.login_at, None);
    assert!(imported.items.is_empty());

    let mut conflicting = login("100000000001");
    conflicting["response"][0]["success"]["cache"] = login("000000002")["cache"].clone();
    let imported = ImportedBody::parse(conflicting.to_string().into_bytes()).unwrap();
    assert_eq!(imported.server, None);
}

#[test]
fn rejects_empty_non_login_failed_and_compressed_inputs() {
    for (raw, message) in [
        (b"  \r\n".as_slice(), "登录响应为空"),
        (b"abc%3X", "JSON 或 Base64"),
        (br#"{"cache":{"replaced":{}}}"#, "未找到成功"),
        (
            br#"{"response":[{"nid":"login","resCode":"01"}]}"#,
            "未找到成功",
        ),
        (&[0x1f, 0x8b, 8], "解压后的"),
        (&[0x8b, 0xae, 0x05, 0x00], "JSON 或 Base64"),
    ] {
        assert!(ImportedBody::parse(raw.to_vec())
            .unwrap_err()
            .contains(message));
    }
    let mut tw = login("100000000001");
    tw["cache"]["replaced"]["userGame"][0]["rkchannel"] = json!("1000");
    assert!(ImportedBody::parse(tw.to_string().into_bytes())
        .unwrap_err()
        .contains("国服和日服"));
}
