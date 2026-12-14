use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

const PKEY_DEVICE_FRIENDLYNAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

#[derive(Debug, Clone)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct AudioSnapshot {
    pub master_volume: f32, // 0.0..=1.0
    pub master_muted: bool,
    pub mic_available: bool,
    pub mic_muted: bool,
    pub mic_name: String,
    pub outputs: Vec<AudioOutputDevice>,
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            master_volume: 0.5,
            master_muted: false,
            mic_available: false,
            mic_muted: false,
            mic_name: String::new(),
            outputs: Vec::new(),
        }
    }
}

pub enum AudioCommand {
    ToggleMicMute,
    ToggleMasterMute,
    SetMasterVolume(f32),
    StepMasterVolume(f32),
    SetOutputDevice(String),
    Refresh,
}

#[derive(Clone)]
pub struct AudioHandle {
    state: Arc<Mutex<AudioSnapshot>>,
    tx: Sender<AudioCommand>,
}

impl AudioHandle {
    pub fn start(notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let state = Arc::new(Mutex::new(AudioSnapshot::default()));
        let (tx, rx) = mpsc::channel::<AudioCommand>();
        let state_bg = state.clone();

        std::thread::Builder::new()
            .name("audio-worker".into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                run_audio_loop(rx, state_bg, notify_redraw);
            })
            .ok();

        Self { state, tx }
    }

    #[cfg(test)]
    pub fn mock() -> Self {
        let (tx, _rx) = mpsc::channel();
        Self {
            state: Arc::new(Mutex::new(AudioSnapshot {
                master_volume: 0.72,
                master_muted: false,
                mic_available: true,
                mic_muted: false,
                mic_name: "BlackShark V2".into(),
                outputs: vec![
                    AudioOutputDevice {
                        id: "dev1".into(),
                        name: "BlackShark V2 Pro".into(),
                        active: true,
                    },
                    AudioOutputDevice {
                        id: "dev2".into(),
                        name: "Hoparlör".into(),
                        active: false,
                    },
                ],
            })),
            tx,
        }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.tx.send(cmd);
    }
}

fn run_audio_loop(
    rx: Receiver<AudioCommand>,
    state: Arc<Mutex<AudioSnapshot>>,
    notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    let Ok(enumerator) = (unsafe {
        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }) else {
        return;
    };

    let mut last_sig = String::new();
    loop {
        while let Ok(cmd) = rx.try_recv() {
            apply_command(&enumerator, cmd);
        }

        let snap = poll_audio(&enumerator);
        let sig = format!(
            "{:.2}|{}|{}|{}|{}",
            snap.master_volume,
            snap.master_muted,
            snap.mic_muted,
            snap.mic_available,
            snap.outputs
                .iter()
                .map(|o| format!("{}:{}", o.id, o.active))
                .collect::<Vec<_>>()
                .join(",")
        );
        if sig != last_sig {
            last_sig = sig;
            *state.lock().unwrap() = snap;
            if let Some(ref cb) = notify_redraw {
                cb();
            }
        }

        if let Ok(cmd) = rx.recv_timeout(Duration::from_millis(1500)) {
            apply_command(&enumerator, cmd);
            let snap = poll_audio(&enumerator);
            *state.lock().unwrap() = snap;
            last_sig.clear();
            if let Some(ref cb) = notify_redraw {
                cb();
            }
        }
    }
}

fn apply_command(enumerator: &IMMDeviceEnumerator, cmd: AudioCommand) {
    unsafe {
        match cmd {
            AudioCommand::ToggleMicMute => {
                if let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) {
                    if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        if let Ok(muted) = vol.GetMute() {
                            let _ = vol.SetMute(!muted.as_bool(), std::ptr::null());
                        }
                    }
                }
            }
            AudioCommand::ToggleMasterMute => {
                if let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                    if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        if let Ok(muted) = vol.GetMute() {
                            let _ = vol.SetMute(!muted.as_bool(), std::ptr::null());
                        }
                    }
                }
            }
            AudioCommand::SetMasterVolume(vol_val) => {
                if let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                    if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        let next = vol_val.clamp(0.0, 1.0);
                        let _ = vol.SetMasterVolumeLevelScalar(next, std::ptr::null());
                        if next > 0.01 {
                            let _ = vol.SetMute(false, std::ptr::null());
                        }
                    }
                }
            }
            AudioCommand::StepMasterVolume(delta) => {
                if let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                    if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        if let Ok(cur) = vol.GetMasterVolumeLevelScalar() {
                            let next = (cur + delta).clamp(0.0, 1.0);
                            let _ = vol.SetMasterVolumeLevelScalar(next, std::ptr::null());
                            if next > 0.01 {
                                let _ = vol.SetMute(false, std::ptr::null());
                            }
                        }
                    }
                }
            }
            AudioCommand::SetOutputDevice(id) => {
                set_default_output_endpoint(&id);
            }
            AudioCommand::Refresh => {}
        }
    }
}

fn poll_audio(enumerator: &IMMDeviceEnumerator) -> AudioSnapshot {
    let mut snap = AudioSnapshot::default();
    unsafe {
        let mut active_render_id = String::new();
        if let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
            active_render_id = get_device_id(&dev);
            if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                if let Ok(v) = vol.GetMasterVolumeLevelScalar() {
                    snap.master_volume = v.clamp(0.0, 1.0);
                }
                if let Ok(m) = vol.GetMute() {
                    snap.master_muted = m.as_bool();
                }
            }
        }

        if let Ok(mic) = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) {
            snap.mic_available = true;
            snap.mic_name = shorten_device_name(&get_device_friendly_name(&mic));
            if let Ok(vol) = mic.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                if let Ok(m) = vol.GetMute() {
                    snap.mic_muted = m.as_bool();
                }
            }
        }

        if let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
            let count = coll.GetCount().unwrap_or(0).min(6);
            for i in 0..count {
                if let Ok(dev) = coll.Item(i) {
                    let id = get_device_id(&dev);
                    if id.is_empty() {
                        continue;
                    }
                    let name = shorten_device_name(&get_device_friendly_name(&dev));
                    let active = id == active_render_id;
                    snap.outputs.push(AudioOutputDevice { id, name, active });
                }
            }
        }
    }
    snap
}

fn get_device_id(dev: &IMMDevice) -> String {
    unsafe {
        let Ok(pwstr) = dev.GetId() else {
            return String::new();
        };
        let s = pwstr.to_string().unwrap_or_default();
        CoTaskMemFree(Some(pwstr.0 as *const _));
        s
    }
}

fn get_device_friendly_name(dev: &IMMDevice) -> String {
    unsafe {
        let Ok(store) = dev.OpenPropertyStore(STGM_READ) else {
            return "Ses Cihazı".to_string();
        };
        let Ok(mut pv) = store.GetValue(&PKEY_DEVICE_FRIENDLYNAME) else {
            return "Ses Cihazı".to_string();
        };
        let out = pv.to_string();
        let _ = PropVariantClear(&mut pv);
        if out.trim().is_empty() {
            "Ses Cihazı".to_string()
        } else {
            out
        }
    }
}

pub fn shorten_device_name(raw: &str) -> String {
    // e.g. "Headphones (Razer BlackShark V2 Pro)" -> "Razer BlackShark V2 Pro"
    if let (Some(open), Some(close)) = (raw.find('('), raw.rfind(')')) {
        if close > open + 2 {
            let inner = raw[open + 1..close].trim();
            if !inner.is_empty() {
                return inner.chars().take(24).collect();
            }
        }
    }
    raw.trim().chars().take(24).collect()
}

/// Switches Windows default audio playback device via COM IPolicyConfig::SetDefaultEndpoint.
fn set_default_output_endpoint(device_id: &str) {
    unsafe {
        let Ok(unk) = CoCreateInstance::<_, windows::core::IUnknown>(
            &CLSID_POLICY_CONFIG_CLIENT,
            None,
            CLSCTX_ALL,
        ) else {
            return;
        };
        let mut raw_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let hr = (Interface::vtable(&unk).QueryInterface)(
            unk.as_raw(),
            &IID_POLICY_CONFIG,
            &mut raw_ptr,
        );
        if hr.is_err() || raw_ptr.is_null() {
            return;
        }
        // IPolicyConfig vtable: 0..2 IUnknown, 3..12 config methods, 13 = SetDefaultEndpoint(PCWSTR, ERole)
        let vtable = *(raw_ptr as *const *const usize);
        let set_default_fn: unsafe extern "system" fn(
            *mut core::ffi::c_void,
            PCWSTR,
            i32,
        ) -> windows::core::HRESULT = std::mem::transmute(*vtable.add(13));
        let release_fn: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32 =
            std::mem::transmute(*vtable.add(2));

        let wide = HSTRING::from(device_id);
        let _ = set_default_fn(raw_ptr, PCWSTR(wide.as_ptr()), 0); // eConsole
        let _ = set_default_fn(raw_ptr, PCWSTR(wide.as_ptr()), 1); // eMultimedia
        let _ = set_default_fn(raw_ptr, PCWSTR(wide.as_ptr()), 2); // eCommunications
        release_fn(raw_ptr);
    }
}
