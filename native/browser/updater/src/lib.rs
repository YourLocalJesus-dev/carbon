//! Installation helpers. Background updates are disabled in Carbon Native. See README.md.

pub mod announcement;
pub mod bundle;
pub mod install;
#[cfg(windows)]
pub mod windows;

pub use minisign_verify::PublicKey;
pub use semver::Version;

/// What the program is called, wherever people see it.
pub const NAME: &str = "Carbon";

/// The browser's program in the folder of its version, and the launcher in the one above.
pub const PROGRAM: &str = if cfg!(windows) {
    "carbon-native.exe"
} else {
    "carbon-native"
};

/// The launcher in the folder of a version, from where it is copied to its place.
pub const LAUNCHER: &str = if cfg!(windows) {
    "launcher.exe"
} else {
    "launcher"
};

/// The program that removes Carbon. Only for Windows.
pub const UNINSTALLER: &str = "uninstall.exe";
