//! A target names a CPU and a system independently of the compiler host.
//! A system may provide more than one ABI as new ports are brought up.
use crate::{Result, error};
use alloc::format;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Architecture {
    X86_64,
    Aarch64,
    Riscv64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatingSystem {
    Linux,
    RustLinux,
    MacOS,
    Windows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub(crate) arch: Architecture,
    pub(crate) os: OperatingSystem,
}
impl Target {
    /// First byte of the unmapped guard below the RustLinux user stack.
    pub const RUSTLINUX_HEAP_END: usize = 0x4000_0000 + (2 << 20) - (192 << 10) - 4096;
    pub const AARCH64_WINDOWS: Self = Self {
        arch: Architecture::Aarch64,
        os: OperatingSystem::Windows,
    };
    pub const X86_64_WINDOWS: Self = Self {
        arch: Architecture::X86_64,
        os: OperatingSystem::Windows,
    };
    pub const X86_64_MACOS: Self = Self {
        arch: Architecture::X86_64,
        os: OperatingSystem::MacOS,
    };
    pub const AARCH64_MACOS: Self = Self {
        arch: Architecture::Aarch64,
        os: OperatingSystem::MacOS,
    };
    pub const X86_64_LINUX: Self = Self::linux(Architecture::X86_64);
    pub const RISCV64_LINUX: Self = Self::linux(Architecture::Riscv64);
    pub const AARCH64_LINUX: Self = Self::linux(Architecture::Aarch64);
    #[allow(non_upper_case_globals)]
    pub const RustLinux: Self = Self {
        os: OperatingSystem::RustLinux,
        arch: Architecture::X86_64,
    };
    #[allow(non_upper_case_globals)]
    pub const Linux: Self = if cfg!(target_arch = "aarch64") {
        Self::AARCH64_LINUX
    } else if cfg!(target_arch = "riscv64") {
        Self::RISCV64_LINUX
    } else {
        Self::X86_64_LINUX
    };
    pub const NATIVE: Option<Self> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some(Self::AARCH64_MACOS)
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some(Self::X86_64_MACOS)
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some(Self::X86_64_WINDOWS)
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        Some(Self::AARCH64_WINDOWS)
    } else if cfg!(all(target_os = "none", target_arch = "x86_64")) {
        Some(Self::RustLinux)
    } else if cfg!(all(
        target_os = "linux",
        any(
            target_arch = "riscv64",
            target_arch = "aarch64",
            target_arch = "x86_64"
        )
    )) {
        Some(Self::Linux)
    } else {
        None
    };
    pub const DEFAULT: Self = match Self::NATIVE {
        Some(target) => target,
        None => Self::Linux,
    };
    pub const ALL: &'static [Self] = &[
        Self::X86_64_LINUX,
        Self::AARCH64_LINUX,
        Self::RISCV64_LINUX,
        Self::RustLinux,
        Self::AARCH64_MACOS,
        Self::X86_64_MACOS,
        Self::X86_64_WINDOWS,
        Self::AARCH64_WINDOWS,
    ];
    pub const fn linux(arch: Architecture) -> Self {
        Self {
            arch,
            os: OperatingSystem::Linux,
        }
    }
    pub const fn architecture(self) -> Architecture {
        self.arch
    }
    pub const fn operating_system(self) -> OperatingSystem {
        self.os
    }
    pub const fn name(self) -> &'static str {
        match (self.arch, self.os) {
            (Architecture::X86_64, OperatingSystem::Linux) => "x86_64-linux",
            (Architecture::Aarch64, OperatingSystem::Linux) => "aarch64-linux",
            (Architecture::Aarch64, OperatingSystem::Windows) => "aarch64-windows",
            (Architecture::X86_64, OperatingSystem::Windows) => "x86_64-windows",
            (Architecture::X86_64, OperatingSystem::MacOS) => "x86_64-macos",
            (Architecture::Aarch64, OperatingSystem::MacOS) => "aarch64-macos",
            (Architecture::Riscv64, OperatingSystem::Linux) => "riscv64-linux",
            (Architecture::X86_64, OperatingSystem::RustLinux) => "x86_64-rustlinux",
            _ => unreachable!(),
        }
    }
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "native" => Self::NATIVE
                .ok_or_else(|| error(0, "no native backend for this host, use --list-targets")),
            "linux" => Ok(Self::Linux),
            "rustlinux" => Ok(Self::RustLinux),
            "x86_64-apple-darwin" => Ok(Self::X86_64_MACOS),
            "macos" if cfg!(all(target_os = "macos", target_arch = "x86_64")) => {
                Ok(Self::X86_64_MACOS)
            }
            "arm64-macos" | "aarch64-apple-darwin" | "arm64-apple-darwin" | "macos" => {
                Ok(Self::AARCH64_MACOS)
            }
            "arm64-windows" | "aarch64-pc-windows" | "aarch64-pc-windows-msvc" => {
                Ok(Self::AARCH64_WINDOWS)
            }
            "windows" | "win64" if cfg!(all(target_os = "windows", target_arch = "aarch64")) => {
                Ok(Self::AARCH64_WINDOWS)
            }
            "windows" | "win64" | "x86_64-pc-windows" | "x86_64-pc-windows-msvc" => {
                Ok(Self::X86_64_WINDOWS)
            }
            "riscv64gc-linux" | "riscv64-unknown-linux-gnu" | "riscv64gc-unknown-linux-musl" => {
                Ok(Self::RISCV64_LINUX)
            }
            "arm64-linux" => Ok(Self::AARCH64_LINUX),
            _ => Self::ALL
                .iter()
                .copied()
                .find(|t| t.name() == name)
                .ok_or_else(|| {
                    error(
                        0,
                        format!("unsupported target '{name}', use --list-targets"),
                    )
                }),
        }
    }
    pub(crate) const fn is_windows(self) -> bool {
        matches!(self.os, OperatingSystem::Windows)
    }
    pub const fn executable_name(self) -> &'static str {
        if self.is_windows() { "a.exe" } else { "a.out" }
    }
    pub(crate) const fn is_macos(self) -> bool {
        matches!(self.os, OperatingSystem::MacOS)
    }
    pub(crate) const fn is_linux(self) -> bool {
        matches!(self.os, OperatingSystem::Linux)
    }
    pub(crate) const fn machine(self) -> u8 {
        match self.arch {
            Architecture::X86_64 => 62,
            Architecture::Aarch64 => 183,
            Architecture::Riscv64 => 243,
        }
    }
    pub(crate) const fn elf_flags(self) -> u8 {
        if matches!(self.arch, Architecture::Riscv64) {
            4
        } else {
            0
        }
    }
    pub(crate) const fn page(self) -> usize {
        match self.arch {
            Architecture::Aarch64 => 65536, // works with 4, 16, and 64 KiB kernels
            Architecture::X86_64 | Architecture::Riscv64 => 4096,
        }
    }
}
