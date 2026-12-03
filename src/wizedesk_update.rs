use hbb_common::{bail, config::LocalConfig, log, sodiumoxide::crypto::sign, ResultType};
use reqwest::{blocking::Client, redirect::Policy, StatusCode, Url};
use serde_derive::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{self, Command},
    ptr,
    sync::Mutex,
    time::Duration,
};
use winapi::{
    shared::winerror::ERROR_INVALID_PARAMETER,
    um::{
        dpapi::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN},
        handleapi::CloseHandle,
        processthreadsapi::OpenProcess,
        synchapi::WaitForSingleObject,
        winbase::{LocalFree, CREATE_NO_WINDOW, WAIT_OBJECT_0},
        wincrypt::DATA_BLOB,
        winnt::SYNCHRONIZE,
    },
};

pub const VERSION: &str = "0.5.2";
const KEY: Option<&str> = option_env!("WIZEDESK_UPDATE_PUBLIC_KEY");
const INVITE_OPTION: &str = "wizedesk-update-invite";
const LAUNCHER_ENV: &str = "WIZEDESK_PORTABLE_EXE";
const APPLY_ARG: &str = "--wizedesk-apply-update";
const MAX_SIZE: u64 = 250 * 1024 * 1024;
static STATE: Mutex<UpdateState> = Mutex::new(UpdateState {
    phase: "idle",
    percent: 0,
});

#[derive(Serialize)]
struct UpdateState {
    phase: &'static str,
    percent: u64,
}

#[derive(Deserialize)]
struct SignedManifest {
    manifest: String,
    signature: String,
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    sha256: String,
    size: u64,
}

pub fn status() -> String {
    serde_json::to_string(&*STATE.lock().unwrap()).unwrap_or_default()
}

fn set_state(phase: &'static str, percent: u64) {
    *STATE.lock().unwrap() = UpdateState { phase, percent };
}

pub fn download(new_invite: String) {
    let mut state = STATE.lock().unwrap();
    if matches!(
        state.phase,
        "checking" | "downloading" | "applying" | "restarting"
    ) {
        return;
    }
    state.phase = "checking";
    state.percent = 0;
    drop(state);
    std::thread::spawn(move || match download_inner(new_invite) {
        Ok(phase) => set_state(phase, if phase == "ready" { 100 } else { 0 }),
        Err(err) => {
            log::warn!("WizeDesk update check failed: {err}");
            set_state("error", 0);
        }
    });
}

fn version_parts(value: &str) -> Option<[u32; 3]> {
    let mut parts = value.split('.');
    let version = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    (parts.next().is_none()).then_some(version)
}

fn verified_manifest(bytes: &[u8]) -> ResultType<Manifest> {
    hbb_common::sodiumoxide::init()
        .map_err(|_| hbb_common::anyhow::anyhow!("Failed to initialize signature verification"))?;
    let key = KEY.ok_or_else(|| hbb_common::anyhow::anyhow!("Missing update verification key"))?;
    let key = sign::PublicKey::from_slice(&hex::decode(key)?)
        .ok_or_else(|| hbb_common::anyhow::anyhow!("Invalid update verification key"))?;
    let signed: SignedManifest = serde_json::from_slice(bytes)?;
    let signature = sign::Signature::from_bytes(&hex::decode(&signed.signature)?)
        .map_err(|_| hbb_common::anyhow::anyhow!("Invalid update signature format"))?;
    if !sign::verify_detached(&signature, signed.manifest.as_bytes(), &key) {
        bail!("Invalid update manifest signature");
    }
    let manifest: Manifest = serde_json::from_str(&signed.manifest)?;
    if version_parts(&manifest.version).is_none()
        || !(1..=MAX_SIZE).contains(&manifest.size)
        || hex::decode(&manifest.sha256)?.len() != 32
    {
        bail!("Invalid update manifest fields");
    }
    Ok(manifest)
}

fn update_dir() -> ResultType<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| hbb_common::anyhow::anyhow!("Local application data is unavailable"))?,
    )
    .join("WizeDeskUpdates"))
}

fn portable_launcher() -> ResultType<PathBuf> {
    let path = std::env::var_os(LAUNCHER_ENV)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file())
        .ok_or_else(|| hbb_common::anyhow::anyhow!("Portable launcher path is unavailable"))?;
    Ok(path)
}

fn protect(bytes: &[u8], encrypt: bool) -> ResultType<Vec<u8>> {
    let mut input = DATA_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = DATA_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let ok = unsafe {
        if encrypt {
            CryptProtectData(
                &mut input,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &mut input,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if ok == 0 {
        return Err(io::Error::last_os_error().into());
    }
    if output.pbData.is_null() {
        bail!("Empty Windows credential");
    }
    let result = unsafe {
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        bytes
    };
    Ok(result)
}

fn invite_parts(invite: &str) -> Option<(Url, String)> {
    let mut endpoint = Url::parse(invite).ok()?;
    let token = endpoint.fragment()?.to_owned();
    if endpoint.scheme() != "https"
        || endpoint.host().is_none()
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.path() != "/"
        || endpoint.query().is_some()
        || !(32..=128).contains(&token.len())
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    endpoint.set_fragment(None);
    Some((endpoint, token))
}

fn download_inner(new_invite: String) -> ResultType<&'static str> {
    if KEY.is_none() || portable_launcher().is_err() {
        return Ok("unavailable");
    }
    let invite = if new_invite.is_empty() {
        let encrypted = LocalConfig::get_option(INVITE_OPTION);
        if encrypted.is_empty() {
            return Ok("invite");
        }
        match hex::decode(encrypted)
            .ok()
            .and_then(|bytes| protect(&bytes, false).ok())
            .and_then(|bytes| String::from_utf8(bytes).ok())
        {
            Some(invite) => invite,
            None => return Ok("invite"),
        }
    } else {
        new_invite.trim().to_owned()
    };
    let Some((endpoint, token)) = invite_parts(&invite) else {
        return Ok("invalid-invite");
    };
    let client = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(600))
        .connect_timeout(Duration::from_secs(15))
        .build()?;
    let response = client
        .get(endpoint.join("manifest")?)
        .bearer_auth(&token)
        .send()?;
    if matches!(
        response.status(),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
    ) {
        LocalConfig::set_option(INVITE_OPTION.to_owned(), String::new());
        return Ok("denied");
    }
    let mut bytes = Vec::new();
    response
        .error_for_status()?
        .take(16_385)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 16_384 {
        bail!("Update manifest is too large");
    }
    let manifest = verified_manifest(&bytes)?;
    if !new_invite.is_empty() {
        LocalConfig::set_option(
            INVITE_OPTION.to_owned(),
            hex::encode(protect(invite.as_bytes(), true)?),
        );
    }
    if version_parts(&manifest.version) <= version_parts(VERSION) {
        return Ok("current");
    }
    let dir = update_dir()?;
    fs::create_dir_all(&dir)?;
    let mut response = client
        .get(endpoint.join(&format!("download/{}", manifest.version))?)
        .bearer_auth(&token)
        .send()?
        .error_for_status()?;
    let temporary = dir.join("package.part");
    let mut file = File::create(&temporary)?;
    let result = copy_verified(&mut response, &mut file, &manifest, true)
        .and_then(|()| Ok(file.sync_all()?));
    drop(file);
    if let Err(err) = result {
        if let Err(cleanup_err) = fs::remove_file(&temporary) {
            log::warn!("Failed to remove partial WizeDesk update: {cleanup_err}");
        }
        return Err(err);
    }
    fs::rename(&temporary, dir.join("package.exe"))?;
    fs::write(dir.join("manifest.json"), bytes)?;
    Ok("ready")
}

fn copy_verified(
    reader: &mut impl Read,
    writer: &mut impl Write,
    manifest: &Manifest,
    show_progress: bool,
) -> ResultType<()> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut read = 0;
    let mut percent = 0;
    if show_progress {
        set_state("downloading", 0);
    }
    loop {
        let len = reader.read(&mut buffer)?;
        if len == 0 {
            break;
        }
        read += len as u64;
        if read > manifest.size {
            bail!("Downloaded file exceeds the signed size");
        }
        let chunk = &buffer[..len];
        hash.update(chunk);
        writer.write_all(chunk)?;
        let next = (100 * read / manifest.size).min(99);
        if show_progress && next != percent {
            set_state("downloading", next);
            percent = next;
        }
    }
    if read != manifest.size || !hex::encode(hash.finalize()).eq_ignore_ascii_case(&manifest.sha256)
    {
        bail!("Downloaded file does not match the signed update");
    }
    Ok(())
}

pub fn restart() {
    let mut state = STATE.lock().unwrap();
    if !matches!(state.phase, "ready" | "active-session" | "restart-error") {
        return;
    }
    if !crate::updater::has_no_active_conns() {
        state.phase = "active-session";
        return;
    }
    state.phase = "applying";
    drop(state);
    match start_helper() {
        Ok(()) => set_state("restarting", 100),
        Err(err) => {
            log::warn!("Failed to start WizeDesk update: {err}");
            set_state("restart-error", 100);
        }
    }
}

fn start_helper() -> ResultType<()> {
    let current = std::env::current_exe()?;
    let parent = current
        .parent()
        .ok_or_else(|| hbb_common::anyhow::anyhow!("Current executable has no directory"))?;
    let helper = update_dir()?.join("helper");
    fs::create_dir_all(&helper)?;
    let app = helper.join("WizeDesk.exe");
    fs::copy(&current, &app)?;
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && entry
                .path()
                .extension()
                .and_then(OsStr::to_str)
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
        {
            fs::copy(entry.path(), helper.join(entry.file_name()))?;
        }
    }
    Command::new(app)
        .args([APPLY_ARG, &process::id().to_string()])
        .current_dir(&helper)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

pub fn handle_helper() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(APPLY_ARG) {
        return false;
    }
    let result = args
        .next()
        .and_then(|arg| arg.parse::<u32>().ok())
        .filter(|pid| *pid != 0 && *pid != process::id())
        .ok_or_else(|| hbb_common::anyhow::anyhow!("Invalid WizeDesk updater parent"))
        .and_then(apply);
    if let Err(err) = result {
        crate::platform::message_box(&format!("WizeDesk update failed.\n{err}"));
    }
    true
}

fn wait_for_exit(pid: u32) -> ResultType<()> {
    let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            return Ok(());
        }
        return Err(err.into());
    }
    let waited = unsafe { WaitForSingleObject(handle, 30_000) };
    unsafe { CloseHandle(handle) };
    if waited != WAIT_OBJECT_0 {
        bail!("WizeDesk did not close before the update timeout");
    }
    Ok(())
}

fn wide(path: &OsStr) -> Vec<u16> {
    path.encode_wide().chain(std::iter::once(0)).collect()
}

fn replace_file(target: &Path, replacement: &Path, backup: Option<&Path>) -> ResultType<()> {
    use windows::{
        core::PCWSTR,
        Win32::Storage::FileSystem::{ReplaceFileW, REPLACE_FILE_FLAGS},
    };
    let target = wide(target.as_os_str());
    let replacement = wide(replacement.as_os_str());
    let backup = backup.map(|path| wide(path.as_os_str()));
    unsafe {
        ReplaceFileW(
            PCWSTR(target.as_ptr()),
            PCWSTR(replacement.as_ptr()),
            PCWSTR(backup.as_ref().map_or(ptr::null(), |path| path.as_ptr())),
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )?;
    }
    Ok(())
}

fn apply(pid: u32) -> ResultType<()> {
    wait_for_exit(pid)?;
    let launcher = portable_launcher()?;
    let dir = update_dir()?;
    let manifest = verified_manifest(&fs::read(dir.join("manifest.json"))?)?;
    if version_parts(&manifest.version) <= version_parts(VERSION) {
        bail!("The update version must be newer");
    }
    let suffix = uuid::Uuid::new_v4();
    let replacement = launcher.with_extension(format!("{suffix}.new"));
    let backup = launcher.with_extension(format!("{suffix}.previous"));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&replacement)?;
    let staged = copy_verified(
        &mut File::open(dir.join("package.exe"))?,
        &mut file,
        &manifest,
        false,
    );
    drop(file);
    let replace_result = staged.and_then(|()| replace_file(&launcher, &replacement, Some(&backup)));
    if let Err(err) = replace_result {
        let _ = fs::remove_file(&replacement);
        if !launcher.exists() && backup.exists() {
            fs::rename(&backup, &launcher)?;
        }
        if launcher.is_file() {
            Command::new(&launcher).spawn()?;
        }
        return Err(err);
    }
    if let Err(err) = Command::new(&launcher).spawn() {
        replace_file(&launcher, &backup, None)?;
        Command::new(&launcher).spawn()?;
        return Err(err.into());
    }
    let saved_backup = dir.join("previous.exe");
    if fs::copy(&backup, &saved_backup).is_ok() {
        let _ = fs::remove_file(backup);
    }
    Ok(())
}
