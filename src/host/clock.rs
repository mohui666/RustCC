//! Process CPU time for --run, in RustCC clock_t ticks (microseconds).
//! The compiler library receives a safe callback; only the host driver
//! deals with OS-specific clock IDs and foreign data layouts.
#[cfg(all(
    target_pointer_width = "64",
    any(target_os = "linux", target_os = "macos")
))]
pub(super) fn process_time() -> i64 {
    use std::ffi::{c_int, c_long};
    #[repr(C)]
    struct Timespec {
        seconds: c_long,
        nanos: c_long,
    }
    unsafe extern "C" {
        fn clock_gettime(id: c_int, tp: *mut Timespec) -> c_int;
    }
    #[cfg(target_os = "linux")]
    const PROCESS: c_int = 2;
    #[cfg(target_os = "macos")]
    const PROCESS: c_int = 12;
    let mut t = Timespec {
        seconds: 0,
        nanos: 0,
    };
    // SAFETY: the synchronous call writes one aligned, writable
    // timespec. Both supported ABIs use long for each member.
    if unsafe { clock_gettime(PROCESS, &mut t) } != 0 {
        return -1;
    }
    t.seconds * 1_000_000 + t.nanos / 1000
}

#[cfg(windows)]
pub(super) fn process_time() -> i64 {
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    impl FileTime {
        fn ticks(self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessTimes(
            process: isize,
            created: *mut FileTime,
            exited: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }
    let [mut created, mut exited, mut kernel, mut user] =
        std::array::from_fn(|_| FileTime::default());
    // SAFETY: -1 is the current-process pseudo-handle. All four
    // FILETIME outputs are distinct and valid for this call.
    if unsafe { GetProcessTimes(-1, &mut created, &mut exited, &mut kernel, &mut user) } == 0 {
        return -1;
    }
    ((kernel.ticks() + user.ticks()) / 10) as i64
}

#[cfg(not(any(
    all(
        target_pointer_width = "64",
        any(target_os = "linux", target_os = "macos")
    ),
    windows
)))]
pub(super) fn process_time() -> i64 {
    -1
}
