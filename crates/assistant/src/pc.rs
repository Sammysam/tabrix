//! Does this PC suit the AI? Processor threads, AVX2, memory and free disk, compared with the
//! minimum and recommended specs shown to the person before they turn the assistant on.

use serde::Serialize;
use std::path::Path;

use crate::catalog::{self, Model};

/// The standard model's specs, shown as the general minimum and recommended specs.
pub const MINIMUM: &str = catalog::TRAINED.minimum.text;
pub const RECOMMENDED: &str = catalog::TRAINED.recommended.text;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PcCheck {
    /// Logical processors (threads).
    pub threads: usize,
    /// The processor can run the AI's fast maths (AVX2); `None` when it cannot be told.
    pub avx2: Option<bool>,
    pub memory_gb: Option<f64>,
    pub free_disk_gb: Option<f64>,
    /// For the standard model: "recommended", "minimum" or "below".
    pub fits: &'static str,
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

pub fn check(data_dir: &Path) -> PcCheck {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let avx2 = avx2();
    let memory_gb = sys::memory_bytes().map(|b| round1(b as f64 / 1_073_741_824.0));
    let free_disk_gb = sys::free_bytes(data_dir).map(|b| round1(b as f64 / 1_073_741_824.0));
    let fits = grade(&catalog::TRAINED, threads, avx2, memory_gb, free_disk_gb);
    PcCheck { threads, avx2, memory_gb, free_disk_gb, fits }
}

/// How this PC suits `model`: "recommended", "minimum" or "below".
pub fn fits_model(pc: &PcCheck, model: &Model) -> &'static str {
    grade(model, pc.threads, pc.avx2, pc.memory_gb, pc.free_disk_gb)
}

/// Unknown values never make a PC "below"; unknown memory is never "recommended" (so the larger
/// model is not recommended to a PC whose memory could not be read).
fn grade(
    model: &Model,
    threads: usize,
    avx2: Option<bool>,
    memory_gb: Option<f64>,
    free_disk_gb: Option<f64>,
) -> &'static str {
    let (min, rec) = (&model.minimum, &model.recommended);
    if avx2 == Some(false)
        || threads < min.threads
        || memory_gb.is_some_and(|m| m < min.memory_gb)
        || free_disk_gb.is_some_and(|d| d < min.disk_gb)
    {
        "below"
    } else if threads >= rec.threads
        && memory_gb.is_some_and(|m| m >= rec.memory_gb)
        && free_disk_gb.is_none_or(|d| d >= rec.disk_gb)
    {
        "recommended"
    } else {
        "minimum"
    }
}

/// D94: the model for this PC — the precise one where it runs smoothly (8 or more threads, 16 GB
/// of memory, room on the disk), otherwise the standard one.
pub fn recommended_model(pc: &PcCheck) -> &'static str {
    if fits_model(pc, &catalog::PRECISE) == "recommended" {
        catalog::PRECISE.id
    } else {
        catalog::TRAINED.id
    }
}

#[cfg(target_arch = "x86_64")]
fn avx2() -> Option<bool> {
    Some(std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma"))
}

/// Apple silicon and other ARM processors use NEON, which the model runner always has.
#[cfg(not(target_arch = "x86_64"))]
fn avx2() -> Option<bool> {
    None
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod sys {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub fn memory_bytes() -> Option<u64> {
        // SAFETY: MEMORYSTATUSEX is plain data; dwLength must be set before the call.
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: a valid pointer to an initialised struct of the right size.
        let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
        (ok != 0).then_some(status.ullTotalPhys)
    }

    pub fn free_bytes(dir: &Path) -> Option<u64> {
        // The data folder may not exist yet; its drive is what matters.
        let existing = dir.ancestors().find(|p| p.exists())?;
        let wide: Vec<u16> = existing.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut free: u64 = 0;
        // SAFETY: a NUL-terminated path and a valid out pointer; the other outputs may be null.
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(free)
    }
}

#[cfg(not(windows))]
mod sys {
    use std::path::Path;
    pub fn memory_bytes() -> Option<u64> {
        None
    }
    pub fn free_bytes(_dir: &Path) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(threads: usize, avx2: Option<bool>, memory_gb: Option<f64>, free_disk_gb: Option<f64>) -> &'static str {
        grade(&catalog::TRAINED, threads, avx2, memory_gb, free_disk_gb)
    }

    #[test]
    fn grades_the_pc() {
        assert_eq!(fits(16, Some(true), Some(15.3), Some(377.0)), "recommended");
        assert_eq!(fits(4, Some(true), Some(7.8), Some(20.0)), "minimum");
        assert_eq!(fits(8, Some(false), Some(32.0), Some(100.0)), "below", "no AVX2");
        assert_eq!(fits(2, Some(true), Some(16.0), Some(100.0)), "below", "too few cores");
        assert_eq!(fits(8, Some(true), Some(4.0), Some(100.0)), "below", "too little memory");
        assert_eq!(fits(8, Some(true), Some(16.0), Some(1.0)), "below", "no room for the model");
        assert_eq!(fits(8, None, None, None), "minimum", "unknowns get the benefit of the doubt");
    }

    #[test]
    fn recommends_a_size_for_the_pc() {
        let pc = |threads, mem: Option<f64>, disk: f64| {
            let mut c = PcCheck { threads, avx2: Some(true), memory_gb: mem, free_disk_gb: Some(disk), fits: "" };
            c.fits = fits_model(&c, &catalog::TRAINED);
            c
        };
        let standard = catalog::TRAINED.id;
        let precise = catalog::PRECISE.id;
        assert_eq!(recommended_model(&pc(4, Some(7.8), 100.0)), standard);
        assert_eq!(recommended_model(&pc(8, Some(11.8), 100.0)), standard, "12 GB: precise runs, not smoothly");
        assert_eq!(recommended_model(&pc(6, Some(15.3), 100.0)), standard, "too few threads for precise");
        assert_eq!(recommended_model(&pc(16, Some(15.3), 565.0)), precise, "16 threads, 16 GB");
        assert_eq!(recommended_model(&pc(16, Some(31.8), 7.0)), standard, "too little disk for precise");
        assert_eq!(recommended_model(&pc(16, None, 100.0)), standard, "memory unknown");
        assert_eq!(fits_model(&pc(4, Some(7.8), 100.0), &catalog::PRECISE), "below");
        assert_eq!(fits_model(&pc(8, Some(11.8), 100.0), &catalog::PRECISE), "minimum");
        assert_eq!(
            fits_model(&pc(16, None, 100.0), &catalog::PRECISE),
            "minimum",
            "unknown memory may still choose it"
        );
    }

    #[test]
    fn reads_this_pc() {
        let c = check(Path::new("."));
        assert!(c.threads >= 1);
        if cfg!(windows) {
            assert!(c.memory_gb.is_some_and(|m| m > 0.5) && c.free_disk_gb.is_some());
        }
    }
}
