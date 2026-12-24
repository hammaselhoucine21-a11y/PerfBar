//! NVIDIA's management library (ships with the driver). Reads nothing on PCs without it.

use std::ffi::c_void;
use windows::core::{s, w, PCSTR};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

#[derive(Default, Clone)]
pub struct NvGpu {
    pub temp: Option<u32>,
    pub fan: Option<u32>,
    pub watts: Option<f64>,
    pub mem_used: Option<u64>,
}

type Device = *mut c_void;

struct Api {
    count: unsafe extern "C" fn(*mut u32) -> i32,
    handle: unsafe extern "C" fn(u32, *mut Device) -> i32,
    temp: unsafe extern "C" fn(Device, i32, *mut u32) -> i32,
    fan: unsafe extern "C" fn(Device, *mut u32) -> i32,
    power: unsafe extern "C" fn(Device, *mut u32) -> i32,
    memory: unsafe extern "C" fn(Device, *mut [u64; 3]) -> i32,
}

impl Api {
    fn load() -> Option<Api> {
        unsafe {
            let lib = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let get = |name: PCSTR| GetProcAddress(lib, name);
            // SAFETY: the signatures below are the ones in nvml.h
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(get(s!("nvmlInit_v2"))?);
            let api = Api {
                count: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(*mut u32) -> i32>(get(s!(
                    "nvmlDeviceGetCount_v2"
                ))?),
                handle: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(u32, *mut Device) -> i32>(get(s!(
                    "nvmlDeviceGetHandleByIndex_v2"
                ))?),
                temp: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(Device, i32, *mut u32) -> i32>(get(s!(
                    "nvmlDeviceGetTemperature"
                ))?),
                fan: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(Device, *mut u32) -> i32>(get(s!(
                    "nvmlDeviceGetFanSpeed"
                ))?),
                power: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(Device, *mut u32) -> i32>(get(s!(
                    "nvmlDeviceGetPowerUsage"
                ))?),
                memory: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(Device, *mut [u64; 3]) -> i32>(get(s!(
                    "nvmlDeviceGetMemoryInfo"
                ))?),
            };
            (init() == 0).then_some(api)
        }
    }
}

/// Loaded on first use, so it costs nothing while no GPU item is on.
#[derive(Default)]
pub struct Nvml {
    api: Option<Option<Api>>,
}

impl Nvml {
    pub fn read(&mut self) -> Vec<NvGpu> {
        let Some(api) = self.api.get_or_insert_with(Api::load) else { return Vec::new() };
        let mut n = 0;
        if unsafe { (api.count)(&mut n) } != 0 {
            return Vec::new();
        }
        (0..n)
            .filter_map(|i| unsafe {
                let mut d: Device = std::ptr::null_mut();
                if (api.handle)(i, &mut d) != 0 {
                    return None;
                }
                let (mut t, mut f, mut p, mut m) = (0, 0, 0, [0u64; 3]); // memory = total, free, used
                Some(NvGpu {
                    temp: ((api.temp)(d, 0, &mut t) == 0).then_some(t),
                    fan: ((api.fan)(d, &mut f) == 0).then_some(f),
                    watts: ((api.power)(d, &mut p) == 0).then_some(f64::from(p) / 1000.0),
                    mem_used: ((api.memory)(d, &mut m) == 0).then_some(m[2]),
                })
            })
            .collect()
    }
}
