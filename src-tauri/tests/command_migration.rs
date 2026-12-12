use rm_studio_tauri::commands::{AssetRequest, ExportRequest};
use rm_studio_tauri::core::job::{JobEvent, JobStatus};
use rm_studio_tauri::core::model::{
    AssetDescriptor, AssetEntry, AssetSource, AssetType, KeyDetectResult, MvmzHeaderConfig,
};
use rm_studio_tauri::core::mvmz::decrypter::{MvmzDecrypter, PNG_MAGIC_16};
use rm_studio_tauri::events::{ASSET_DATA_EVENT, EXPORT_EVENT, INDEX_EVENT};
use rm_studio_tauri::state::{AssetDataEvent, AssetDataStatus, IndexEvent, IndexStatus};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{Listener, WebviewWindow};

fn decode_hex(value: &str) -> Vec<u8> {
    (0..value.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&value[index..index + 2], 16).unwrap())
        .collect()
}

fn file_asset(path: &Path, name: &str) -> AssetEntry {
    AssetEntry {
        id: name.into(),
        name: name.into(),
        container: ".".into(),
        asset_type: if name.ends_with("rpgmvp") {
            AssetType::Texture
        } else {
            AssetType::Other
        },
        ext: path.extension().unwrap().to_string_lossy().into_owned(),
        size: path.metadata().unwrap().len(),
        encrypted: name.ends_with("rpgmvp"),
        source: AssetSource::Fs {
            abs_path: path.to_string_lossy().into_owned(),
        },
    }
}

fn asset_request(asset: &AssetEntry, key: Option<&str>) -> Value {
    json!({
        "request": {
            "asset": asset,
            "encryptionKey": key,
            "headerConfig": null,
            "forceIgnoreHeader": false,
            "maxBytes": null
        }
    })
}

fn test_window() -> (
    tauri::App<tauri::test::MockRuntime>,
    WebviewWindow<tauri::test::MockRuntime>,
) {
    let app = rm_studio_tauri::configure(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    (app, window)
}

fn request(command: &str, body: Value) -> InvokeRequest {
    InvokeRequest {
        cmd: command.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "http://tauri.localhost".parse().unwrap(),
        body: InvokeBody::Json(body),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    }
}

fn invoke_json<T: DeserializeOwned>(
    window: &WebviewWindow<tauri::test::MockRuntime>,
    command: &str,
    body: Value,
) -> Result<T, Value> {
    get_ipc_response(window, request(command, body))
        .map(|response| response.deserialize::<T>().unwrap())
}

fn invoke_raw(
    window: &WebviewWindow<tauri::test::MockRuntime>,
    command: &str,
    body: Value,
) -> Result<Vec<u8>, Value> {
    get_ipc_response(window, request(command, body)).map(|response| match response {
        InvokeResponseBody::Raw(bytes) => bytes,
        other => panic!("expected a raw IPC response, got {other:?}"),
    })
}

fn receive_index(
    receiver: &Receiver<Value>,
    job_id: &str,
) -> rm_studio_tauri::state::IndexSnapshot {
    loop {
        let event: IndexEvent =
            serde_json::from_value(receiver.recv_timeout(Duration::from_secs(10)).unwrap())
                .unwrap();
        match event {
            IndexEvent::State(snapshot)
                if snapshot.job_id == job_id && snapshot.status != IndexStatus::Running =>
            {
                return snapshot;
            }
            IndexEvent::Progress(_) | IndexEvent::State(_) => {}
        }
    }
}

fn receive_exports(
    receiver: &Receiver<Value>,
    job_ids: &[String],
) -> std::collections::HashMap<String, rm_studio_tauri::core::job::JobSnapshot> {
    let mut terminals = std::collections::HashMap::new();
    while terminals.len() < job_ids.len() {
        let raw = receiver
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|error| panic!("waiting for {job_ids:?}: {error}"));
        let event: JobEvent = serde_json::from_value(raw).unwrap();
        match event {
            JobEvent::State(snapshot) if snapshot.status.is_terminal() => {
                assert!(job_ids.contains(&snapshot.job_id));
                assert!(terminals
                    .insert(snapshot.job_id.clone(), snapshot)
                    .is_none());
            }
            JobEvent::Progress(progress) => {
                assert!(job_ids.contains(&progress.job_id));
                assert!(progress.total > 0);
            }
            JobEvent::State(snapshot) => assert!(job_ids.contains(&snapshot.job_id)),
        }
    }
    terminals
}

fn receive_data(
    receiver: &Receiver<Value>,
    job_id: &str,
) -> rm_studio_tauri::state::AssetDataSnapshot {
    loop {
        let event: AssetDataEvent =
            serde_json::from_value(receiver.recv_timeout(Duration::from_secs(10)).unwrap())
                .unwrap();
        let AssetDataEvent::State(snapshot) = event;
        if snapshot.job_id == job_id && snapshot.status != AssetDataStatus::Loading {
            return snapshot;
        }
    }
}

#[test]
fn typescript_contract_matches_request_and_event_dtos() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../src/shared/contract-fixtures/tauri-commands.json"
    ))
    .unwrap();
    let asset: AssetRequest = serde_json::from_value(fixture["assetRequest"].clone()).unwrap();
    assert_eq!(asset.asset.asset_type, AssetType::Texture);
    assert_eq!(asset.header_config.unwrap().header_len, Some(16));
    let export: ExportRequest = serde_json::from_value(fixture["exportRequest"].clone()).unwrap();
    assert_eq!(export.target_dir, "C:/exports/demo");
    let index: IndexEvent = serde_json::from_value(fixture["events"]["index"].clone()).unwrap();
    let export: JobEvent = serde_json::from_value(fixture["events"]["export"].clone()).unwrap();
    let data: AssetDataEvent =
        serde_json::from_value(fixture["events"]["assetData"].clone()).unwrap();
    assert!(matches!(index, IndexEvent::State(_)));
    assert!(matches!(export, JobEvent::Progress(_)));
    assert!(matches!(data, AssetDataEvent::State(_)));
}

#[test]
fn index_ipc_emits_scoped_results_and_cooperative_cancellation() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("readme.txt"), b"hello").unwrap();
    let (app, window) = test_window();
    let (sender, receiver) = std::sync::mpsc::channel();
    app.listen_any(INDEX_EVENT, move |event| {
        sender
            .send(serde_json::from_str(event.payload()).unwrap())
            .unwrap();
    });
    let job_id: String = invoke_json(
        &window,
        "index_game",
        json!({"request": {"path": directory.path()}}),
    )
    .unwrap();
    let completed = receive_index(&receiver, &job_id);
    assert_eq!(completed.status, IndexStatus::Completed);
    let result = completed.result.unwrap();
    assert_eq!(result.assets.len(), 1);
    assert_eq!(result.assets[0].name, "readme.txt");
    assert_eq!(result.assets[0].asset_type, AssetType::Data);
    assert!(!invoke_json::<bool>(&window, "cancel_index", json!({"jobId": job_id})).unwrap());

    let busy = directory.path().join("busy");
    std::fs::create_dir(&busy).unwrap();
    for index in 0..2048 {
        std::fs::write(busy.join(format!("asset-{index}.txt")), b"x").unwrap();
    }
    let cancelled_id: String =
        invoke_json(&window, "index_game", json!({"request": {"path": busy}})).unwrap();
    loop {
        let event: IndexEvent =
            serde_json::from_value(receiver.recv_timeout(Duration::from_secs(10)).unwrap())
                .unwrap();
        if matches!(event, IndexEvent::Progress(_)) {
            break;
        }
    }
    assert!(invoke_json::<bool>(&window, "cancel_index", json!({"jobId": cancelled_id})).unwrap());
    let cancelled = receive_index(&receiver, &cancelled_id);
    assert_eq!(cancelled.status, IndexStatus::Cancelled);
    assert!(cancelled.result.is_none());
    assert!(cancelled.error.is_none());
    assert!(!invoke_json::<bool>(&window, "cancel_index", json!({"jobId": cancelled_id})).unwrap());
    std::thread::sleep(Duration::from_millis(50));
    for event in receiver.try_iter() {
        let event: IndexEvent = serde_json::from_value(event).unwrap();
        assert!(!matches!(
            event,
            IndexEvent::State(snapshot) if snapshot.job_id == cancelled_id
        ));
    }
}

#[test]
fn binary_descriptor_and_path_key_detection_use_real_ipc() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../src/shared/contract-fixtures/core-vectors.json"
    ))
    .unwrap();
    let encrypted = decode_hex(fixture["mvmz"]["encryptedPng"].as_str().unwrap());
    let expected = decode_hex(fixture["mvmz"]["plainPng"].as_str().unwrap());
    let key = fixture["mvmz"]["key"].as_str().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Title.rpgmvp");
    std::fs::write(&path, &encrypted).unwrap();
    let asset = file_asset(&path, "Title.rpgmvp");
    let (_app, window) = test_window();
    assert_eq!(
        invoke_raw(&window, "get_asset_bytes", asset_request(&asset, Some(key))).unwrap(),
        expected
    );
    let descriptor: AssetDescriptor = invoke_json(
        &window,
        "get_asset_descriptor",
        asset_request(&asset, Some(key)),
    )
    .unwrap();
    assert_eq!(descriptor.mime, "image/png");
    assert_eq!(descriptor.real_ext, "png");
    assert_eq!(descriptor.original_size, encrypted.len() as u64);
    assert_eq!(descriptor.loaded_size, expected.len() as u64);
    assert!(!descriptor.truncated);
    let detected: KeyDetectResult =
        invoke_json(&window, "detect_key_from_file", json!({"path": path})).unwrap();
    assert_eq!(detected.key.as_deref(), Some(key));
    assert_eq!(detected.source.as_deref(), Some("png_header"));
    assert!(detected.error.is_none());

    let mut unsafe_number = asset.clone();
    unsafe_number.size = (1u64 << 53) + 1;
    let error = invoke_raw(
        &window,
        "get_asset_bytes",
        asset_request(&unsafe_number, Some(key)),
    )
    .unwrap_err();
    assert_eq!(error["code"], "invalid_argument");
    let missing = invoke_json::<Value>(
        &window,
        "detect_key_from_file",
        json!({"path": directory.path().join("missing.json")}),
    )
    .unwrap_err();
    assert_eq!(missing["code"], "io_error");
}

#[test]
fn asset_data_returns_raw_chunks_and_releases_sessions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("data.bin");
    std::fs::write(&path, b"0123456789").unwrap();
    let asset = file_asset(&path, "data.bin");
    let (app, window) = test_window();
    let (sender, receiver) = std::sync::mpsc::channel();
    app.listen_any(ASSET_DATA_EVENT, move |event| {
        sender
            .send(serde_json::from_str(event.payload()).unwrap())
            .unwrap();
    });
    let job_id: String =
        invoke_json(&window, "start_asset_data", asset_request(&asset, None)).unwrap();
    assert_eq!(
        invoke_raw(
            &window,
            "read_asset_data",
            json!({"request": {"jobId": job_id, "offset": 0, "length": 4}})
        )
        .unwrap(),
        b"0123"
    );
    let ready = receive_data(&receiver, &job_id);
    assert_eq!(ready.status, AssetDataStatus::Ready);
    assert_eq!(ready.descriptor.unwrap().loaded_size, 10);
    assert_eq!(
        invoke_raw(
            &window,
            "read_asset_data",
            json!({"request": {"jobId": job_id, "offset": 4, "length": 1024}})
        )
        .unwrap(),
        b"456789"
    );
    assert!(!invoke_json::<bool>(&window, "cancel_asset_data", json!({"jobId": job_id})).unwrap());

    let cancelled_id: String =
        invoke_json(&window, "start_asset_data", asset_request(&asset, None)).unwrap();
    assert!(
        invoke_json::<bool>(&window, "cancel_asset_data", json!({"jobId": cancelled_id})).unwrap()
    );
    let cancelled = loop {
        let snapshot = receive_data(&receiver, &cancelled_id);
        if snapshot.status == AssetDataStatus::Cancelled {
            break snapshot;
        }
    };
    assert!(cancelled.error.is_none());
    let error = invoke_raw(
        &window,
        "read_asset_data",
        json!({"request": {"jobId": cancelled_id, "offset": 0, "length": 1}}),
    )
    .unwrap_err();
    assert_eq!(error["code"], "invalid_argument");
}

#[test]
fn large_encrypted_data_streams_multiple_ipc_chunks_and_cancels() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("large.rpgmvp");
    let key = "00112233445566778899aabbccddeeff";
    let mut expected = PNG_MAGIC_16.to_vec();
    expected.extend((0..2 * 1024 * 1024 + 317).map(|index| (index % 251) as u8));
    let encrypted = MvmzDecrypter::new(Some(key), MvmzHeaderConfig::default())
        .unwrap()
        .encrypt(&expected)
        .unwrap();
    std::fs::write(&path, encrypted).unwrap();
    let asset = file_asset(&path, "large.rpgmvp");
    let (app, window) = test_window();
    let (sender, receiver) = std::sync::mpsc::channel();
    app.listen_any(ASSET_DATA_EVENT, move |event| {
        sender
            .send(serde_json::from_str(event.payload()).unwrap())
            .unwrap();
    });

    let job_id: String = invoke_json(
        &window,
        "start_asset_data",
        asset_request(&asset, Some(key)),
    )
    .unwrap();
    let ready = receive_data(&receiver, &job_id);
    assert_eq!(ready.status, AssetDataStatus::Ready);
    assert_eq!(ready.descriptor.unwrap().loaded_size, expected.len() as u64);
    let mut actual = Vec::new();
    for (offset, length) in [(0, 1024 * 1024), (1024 * 1024, 777_777)] {
        let chunk = invoke_raw(
            &window,
            "read_asset_data",
            json!({"request": {"jobId": job_id, "offset": offset, "length": length}}),
        )
        .unwrap();
        assert_eq!(chunk.len(), length);
        actual.extend(chunk);
    }
    let chunk = invoke_raw(
        &window,
        "read_asset_data",
        json!({"request": {"jobId": job_id, "offset": actual.len(), "length": 1024 * 1024}}),
    )
    .unwrap();
    assert_eq!(chunk.len(), expected.len() - actual.len());
    actual.extend(chunk);
    assert_eq!(actual, expected);
    assert!(!invoke_json::<bool>(&window, "cancel_asset_data", json!({"jobId": job_id})).unwrap());
    let error = invoke_raw(
        &window,
        "read_asset_data",
        json!({"request": {"jobId": job_id, "offset": actual.len(), "length": 1}}),
    )
    .unwrap_err();
    assert_eq!(error["code"], "invalid_argument");

    let cancelled_id: String = invoke_json(
        &window,
        "start_asset_data",
        asset_request(&asset, Some(key)),
    )
    .unwrap();
    assert_eq!(
        receive_data(&receiver, &cancelled_id).status,
        AssetDataStatus::Ready
    );
    let prefix = invoke_raw(
        &window,
        "read_asset_data",
        json!({"request": {"jobId": cancelled_id, "offset": 0, "length": 65_537}}),
    )
    .unwrap();
    assert_eq!(prefix, expected[..65_537]);
    assert!(
        invoke_json::<bool>(&window, "cancel_asset_data", json!({"jobId": cancelled_id})).unwrap()
    );
    let cancelled = receive_data(&receiver, &cancelled_id);
    assert_eq!(cancelled.status, AssetDataStatus::Cancelled);
    assert!(cancelled.error.is_none());
    assert!(
        !invoke_json::<bool>(&window, "cancel_asset_data", json!({"jobId": cancelled_id})).unwrap()
    );
    let error = invoke_raw(
        &window,
        "read_asset_data",
        json!({"request": {"jobId": cancelled_id, "offset": prefix.len(), "length": 1}}),
    )
    .unwrap_err();
    assert_eq!(error["code"], "invalid_argument");
}

#[test]
fn export_ipc_returns_job_ids_and_isolated_terminal_events() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("first.txt");
    let second = directory.path().join("second.txt");
    std::fs::write(&first, b"first").unwrap();
    std::fs::write(&second, b"second").unwrap();
    let (app, window) = test_window();
    let (sender, receiver) = std::sync::mpsc::channel();
    app.listen_any(EXPORT_EVENT, move |event| {
        sender
            .send(serde_json::from_str(event.payload()).unwrap())
            .unwrap();
    });
    let mut jobs = Vec::new();
    for (index, asset) in [first, second].iter().enumerate() {
        let path = directory.path().join(format!("out-{index}"));
        let id: String = invoke_json(
            &window,
            "export_assets",
            json!({"request": {
                "assets": [file_asset(asset, asset.file_name().unwrap().to_str().unwrap())],
                "targetDir": path,
                "encryptionKey": null,
                "headerConfig": null,
                "forceIgnoreHeader": false
            }}),
        )
        .unwrap();
        jobs.push((id, path, index));
    }
    assert_ne!(jobs[0].0, jobs[1].0);
    let job_ids = jobs
        .iter()
        .map(|(job_id, _, _)| job_id.clone())
        .collect::<Vec<_>>();
    let mut terminals = receive_exports(&receiver, &job_ids);
    for (job_id, output, index) in jobs {
        let completed = terminals.remove(&job_id).unwrap();
        assert_eq!(completed.status, JobStatus::Completed);
        assert_eq!(completed.result.unwrap().ok, 1);
        let name = if index == 0 {
            "first.txt"
        } else {
            "second.txt"
        };
        let expected: &[u8] = if index == 0 { b"first" } else { b"second" };
        assert_eq!(std::fs::read(output.join(name)).unwrap(), expected);
        assert!(!invoke_json::<bool>(&window, "cancel_export", json!({"jobId": job_id})).unwrap());
    }
    assert!(
        !invoke_json::<bool>(&window, "cancel_export", json!({"jobId": "export-unknown"})).unwrap()
    );
}

#[test]
fn concurrent_commands_keep_cancelled_index_and_data_isolated_from_exports() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source");
    std::fs::create_dir(&source).unwrap();
    let mut batches: [Vec<AssetEntry>; 2] = std::array::from_fn(|_| Vec::new());
    let mut expected: [Vec<(String, Vec<u8>)>; 2] = std::array::from_fn(|_| Vec::new());
    for index in 0..32usize {
        let name = format!("asset-{index:02}.bin");
        let bytes = (0..128 * 1024)
            .map(|position| ((index * 31 + position) % 251) as u8)
            .collect::<Vec<_>>();
        let path = source.join(&name);
        std::fs::write(&path, &bytes).unwrap();
        batches[index % 2].push(file_asset(&path, &name));
        expected[index % 2].push((name, bytes));
    }
    let busy = directory.path().join("busy");
    std::fs::create_dir(&busy).unwrap();
    for index in 0..2048 {
        std::fs::write(busy.join(format!("index-{index:04}.txt")), b"x").unwrap();
    }
    let preview_path = source.join("preview.bin");
    let preview = (0..2 * 1024 * 1024 + 17)
        .map(|index| (index % 251) as u8)
        .collect::<Vec<_>>();
    std::fs::write(&preview_path, &preview).unwrap();
    let preview_asset = file_asset(&preview_path, "preview.bin");

    let (app, window) = test_window();
    let (index_sender, index_receiver) = std::sync::mpsc::channel();
    app.listen_any(INDEX_EVENT, move |event| {
        index_sender
            .send(serde_json::from_str(event.payload()).unwrap())
            .unwrap();
    });
    let (export_sender, export_receiver) = std::sync::mpsc::channel();
    app.listen_any(EXPORT_EVENT, move |event| {
        export_sender
            .send(serde_json::from_str(event.payload()).unwrap())
            .unwrap();
    });
    let (data_sender, data_receiver) = std::sync::mpsc::channel();
    app.listen_any(ASSET_DATA_EVENT, move |event| {
        data_sender
            .send(serde_json::from_str(event.payload()).unwrap())
            .unwrap();
    });

    let mut jobs = Vec::new();
    for (batch_index, assets) in batches.into_iter().enumerate() {
        let output = directory.path().join(format!("out-{batch_index}"));
        let job_id: String = invoke_json(
            &window,
            "export_assets",
            json!({"request": {
                "assets": assets,
                "targetDir": output,
                "encryptionKey": null,
                "headerConfig": null,
                "forceIgnoreHeader": false
            }}),
        )
        .unwrap();
        jobs.push((job_id, output, batch_index));
    }
    assert_ne!(jobs[0].0, jobs[1].0);

    let index_id: String =
        invoke_json(&window, "index_game", json!({"request": {"path": busy}})).unwrap();
    let data_id: String = invoke_json(
        &window,
        "start_asset_data",
        asset_request(&preview_asset, None),
    )
    .unwrap();
    loop {
        let event: IndexEvent = serde_json::from_value(
            index_receiver
                .recv_timeout(Duration::from_secs(10))
                .unwrap(),
        )
        .unwrap();
        if matches!(event, IndexEvent::Progress(progress) if progress.job_id == index_id) {
            break;
        }
    }
    assert!(invoke_json::<bool>(&window, "cancel_index", json!({"jobId": index_id})).unwrap());
    let cancelled_index = receive_index(&index_receiver, &index_id);
    assert_eq!(cancelled_index.status, IndexStatus::Cancelled);
    assert!(cancelled_index.result.is_none());

    let ready = receive_data(&data_receiver, &data_id);
    assert_eq!(ready.status, AssetDataStatus::Ready);
    assert_eq!(ready.descriptor.unwrap().loaded_size, preview.len() as u64);
    let prefix = invoke_raw(
        &window,
        "read_asset_data",
        json!({"request": {"jobId": data_id, "offset": 0, "length": 65_537}}),
    )
    .unwrap();
    assert_eq!(prefix, preview[..65_537]);
    assert!(invoke_json::<bool>(&window, "cancel_asset_data", json!({"jobId": data_id})).unwrap());
    let cancelled_data = receive_data(&data_receiver, &data_id);
    assert_eq!(cancelled_data.status, AssetDataStatus::Cancelled);
    assert!(cancelled_data.descriptor.is_none());

    let job_ids = jobs
        .iter()
        .map(|(job_id, _, _)| job_id.clone())
        .collect::<Vec<_>>();
    let mut terminals = receive_exports(&export_receiver, &job_ids);
    for (job_id, output, batch_index) in jobs {
        let completed = terminals.remove(&job_id).unwrap();
        assert_eq!(completed.status, JobStatus::Completed);
        let result = completed.result.unwrap();
        assert_eq!(result.ok, 16);
        assert!(result.failed.is_empty());
        assert!(!result.cancelled);
        for (name, bytes) in &expected[batch_index] {
            assert_eq!(std::fs::read(output.join(name)).unwrap(), *bytes);
        }
        assert_eq!(std::fs::read_dir(&output).unwrap().count(), 16);
        assert!(!invoke_json::<bool>(&window, "cancel_export", json!({"jobId": job_id})).unwrap());
    }
    assert!(!invoke_json::<bool>(&window, "cancel_index", json!({"jobId": index_id})).unwrap());
    assert!(!invoke_json::<bool>(&window, "cancel_asset_data", json!({"jobId": data_id})).unwrap());
    let error = invoke_raw(
        &window,
        "read_asset_data",
        json!({"request": {"jobId": data_id, "offset": prefix.len(), "length": 1}}),
    )
    .unwrap_err();
    assert_eq!(error["code"], "invalid_argument");

    std::thread::sleep(Duration::from_millis(50));
    for raw in export_receiver.try_iter() {
        let event: JobEvent = serde_json::from_value(raw).unwrap();
        assert!(!matches!(event, JobEvent::State(snapshot) if snapshot.status.is_terminal()));
    }
    assert!(index_receiver.try_iter().next().is_none());
    assert!(data_receiver.try_iter().next().is_none());
}
