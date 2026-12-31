//! (stage 19) The app's run-time permissions and storage volumes in Kotlin's syntax, over a test's permissions and
//! volumes: a permission's state (Accompanist's rememberPermissionState) asked, denied, asked again and denied for
//! good, then granted in the settings as the app comes back; several at once (rememberMultiplePermissionsState) with
//! their result; all files access through its settings page; the volumes listed with their sizes and their changes
//! told (remember_storage_volumes, StorageVolumeChangeHandler).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::storage_volumes::{FakeStorageVolumes, set_storage_volumes_backend};
use kompoz::test::KompozTestRule;
use kompoz::ui::permissions::{FakePermissions, set_permissions_backend};
use std::sync::Arc;

kompoz! {
    @Kompozable
    fun CameraScreen() {
        var told by remember { mutableStateOf("") }
        val camera = rememberPermissionState(Manifest.permission.CAMERA) { granted -> told = "yanıt $granted" }
        val permissions = LocalPermissions.current
        Column {
            Text("kamera: ${camera.status.isGranted} · gerekçe: ${camera.status.shouldShowRationale} · kalıcı: ${camera.status.isPermanentlyDenied}")
            Text("söylenen: $told")
            if (camera.status.canRequest) {
                Button(onClick = { camera.launchPermissionRequest() }) { Text("İzin iste") }
            } else if (!camera.status.isGranted) {
                Button(onClick = { permissions.openAppSettings() }) { Text("Ayarları aç") }
            }
        }
    }

    @Kompozable
    fun RecorderScreen() {
        var told by remember { mutableStateOf("") }
        val state = rememberMultiplePermissionsState(listOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.ACCESS_FINE_LOCATION)) { result ->
            told = result.entries.joinToString(" ") { "${it.key.substringAfterLast('.')}=${it.value}" }
        }
        Column {
            Text("hepsi: ${state.allPermissionsGranted} · eksik: ${state.revokedPermissions.size}")
            Text("sonuç: $told")
            Button(onClick = { state.launchMultiplePermissionRequest() }) { Text("Hepsini iste") }
        }
    }

    @Kompozable
    fun FilesScreen() {
        val permissions = LocalPermissions.current
        val scope = rememberCoroutineScope()
        var all by remember { mutableStateOf(permissions.isExternalStorageManager()) }
        Column {
            Text("tüm dosyalar: $all")
            Button(onClick = { scope.launch { all = permissions.requestAllFilesAccess() } }) { Text("Erişim iste") }
        }
    }

    @Kompozable
    fun VolumesScreen() {
        val volumes by rememberStorageVolumes()
        var last by remember { mutableStateOf("") }
        StorageVolumeChangeHandler { change ->
            last = when (change) {
                is StorageVolumeChange.Mounted -> "takıldı ${change.volume.description}"
                is StorageVolumeChange.Unmounted -> "çıkarıldı ${change.volume.description}"
                is StorageVolumeChange.Changed -> "değişti ${change.volume.description}"
            }
        }
        Column {
            for (volume in volumes) {
                Text("${volume.description}: ${volume.freeBytes / 1000} / ${volume.totalBytes / 1000} kB · ${volume.kind} · çıkarılabilir ${volume.isRemovable} · birincil ${volume.isPrimary}")
            }
            Text("son: $last")
            Text("birincil: ${LocalStorageManager.current.primaryStorageVolume?.directory}")
        }
    }
}

fn click(rule: &KompozTestRule, text: &str) {
    rule.on_node_with_text(text).perform_click();
    rule.wait_for_idle();
}

/// The app leaves for the settings and comes back: its states read their statuses again.
fn come_back(rule: &KompozTestRule) {
    rule.host().set_lifecycle_state(LifecycleState::Started);
    rule.host().set_lifecycle_state(LifecycleState::Resumed);
    rule.wait_for_idle();
}

fn a_permission_is_asked_denied_and_granted_in_the_settings() {
    let fake = Arc::new(FakePermissions::new());
    set_permissions_backend(Some(fake.clone()));
    fake.answer(ManifestPermission::CAMERA, false);
    let rule = KompozTestRule::new(kompozable_lambda!(|| CameraScreen()));
    rule.on_node_with_text("kamera: false · gerekçe: false · kalıcı: false").assert_exists();
    click(&rule, "İzin iste");
    rule.on_node_with_text("kamera: false · gerekçe: true · kalıcı: false").assert_exists();
    rule.on_node_with_text("söylenen: yanıt false").assert_exists();
    click(&rule, "İzin iste");
    rule.on_node_with_text("kamera: false · gerekçe: false · kalıcı: true").assert_exists();
    click(&rule, "Ayarları aç");
    assert_eq!(fake.settings_opened(), 1);
    fake.set_status(ManifestPermission::CAMERA, PermissionStatus::Granted);
    come_back(&rule);
    rule.on_node_with_text("kamera: true · gerekçe: false · kalıcı: false").assert_exists();
    assert_eq!(fake.take_log(), ["request android.permission.CAMERA", "request android.permission.CAMERA", "settings"]);
    set_permissions_backend(None);
}

fn several_are_asked_together() {
    let fake = Arc::new(FakePermissions::new());
    set_permissions_backend(Some(fake.clone()));
    fake.answer(ManifestPermission::ACCESS_FINE_LOCATION, false);
    let rule = KompozTestRule::new(kompozable_lambda!(|| RecorderScreen()));
    rule.on_node_with_text("hepsi: false · eksik: 2").assert_exists();
    click(&rule, "Hepsini iste");
    rule.on_node_with_text("hepsi: false · eksik: 1").assert_exists();
    rule.on_node_with_text("sonuç: RECORD_AUDIO=true ACCESS_FINE_LOCATION=false").assert_exists();
    // (only what isn't granted is asked again)
    fake.answer(ManifestPermission::ACCESS_FINE_LOCATION, true);
    click(&rule, "Hepsini iste");
    rule.on_node_with_text("hepsi: true · eksik: 0").assert_exists();
    let log = fake.take_log();
    assert_eq!(
        log,
        [
            "request android.permission.RECORD_AUDIO android.permission.ACCESS_FINE_LOCATION",
            "request android.permission.ACCESS_FINE_LOCATION"
        ]
    );
    set_permissions_backend(None);
}

fn all_files_access_goes_through_its_settings_page() {
    let fake = Arc::new(FakePermissions::new());
    set_permissions_backend(Some(fake.clone()));
    fake.answer(ManifestPermission::MANAGE_EXTERNAL_STORAGE, false);
    let rule = KompozTestRule::new(kompozable_lambda!(|| FilesScreen()));
    rule.on_node_with_text("tüm dosyalar: false").assert_exists();
    click(&rule, "Erişim iste");
    rule.on_node_with_text("tüm dosyalar: false").assert_exists();
    fake.answer(ManifestPermission::MANAGE_EXTERNAL_STORAGE, true);
    click(&rule, "Erişim iste");
    rule.on_node_with_text("tüm dosyalar: true").assert_exists();
    set_permissions_backend(None);
    // Without a backend (a desktop): the user's own rights.
    let rule = KompozTestRule::new(kompozable_lambda!(|| FilesScreen()));
    rule.on_node_with_text("tüm dosyalar: true").assert_exists();
}

fn volume(id: &str, description: &str, primary: bool, removable: bool) -> StorageVolume {
    StorageVolume {
        id: id.into(),
        uuid: (!primary).then(|| id.to_uppercase()),
        description: description.into(),
        directory: Some(format!("/storage/{id}")),
        is_primary: primary,
        is_removable: removable,
        is_emulated: primary,
        state: StorageVolumeState::Mounted,
        kind: if removable { StorageVolumeKind::SdCard } else { StorageVolumeKind::Internal },
        file_system: "vfat".into(),
        total_bytes: 64_000,
        free_bytes: 16_000,
        actions: Vec::new(),
    }
}

fn volumes_are_listed_and_their_changes_told() {
    let fake = Arc::new(FakeStorageVolumes::new(vec![volume("emulated", "Dahili depolama", true, false)]));
    set_storage_volumes_backend(Some(fake.clone()));
    let rule = KompozTestRule::new(kompozable_lambda!(|| VolumesScreen()));
    rule.on_node_with_text("Dahili depolama: 16 / 64 kB · Internal · çıkarılabilir false · birincil true")
        .assert_exists();
    rule.on_node_with_text("birincil: /storage/emulated").assert_exists();
    assert_eq!(fake.watching(), 1);
    fake.set(vec![volume("emulated", "Dahili depolama", true, false), volume("1a2b", "SD kart", false, true)]);
    rule.wait_for_idle();
    rule.on_node_with_text("SD kart: 16 / 64 kB · SdCard · çıkarılabilir true · birincil false").assert_exists();
    rule.on_node_with_text("son: takıldı SD kart").assert_exists();
    fake.set(vec![volume("emulated", "Dahili depolama", true, false)]);
    rule.wait_for_idle();
    rule.on_node_with_text("son: çıkarıldı SD kart").assert_exists();
    drop(rule);
    assert_eq!(fake.watching(), 0, "no one composed: not watched");
    set_storage_volumes_backend(None);
}

fn main() {
    common::run(&[
        (
            "a_permission_is_asked_denied_and_granted_in_the_settings",
            a_permission_is_asked_denied_and_granted_in_the_settings,
        ),
        ("several_are_asked_together", several_are_asked_together),
        ("all_files_access_goes_through_its_settings_page", all_files_access_goes_through_its_settings_page),
        ("volumes_are_listed_and_their_changes_told", volumes_are_listed_and_their_changes_told),
    ]);
}
