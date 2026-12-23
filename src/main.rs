mod config;

#[cfg(unix)]
mod linux;

#[cfg(windows)]
mod windows;

fn main() {
    #[cfg(unix)]
    linux::run();

    #[cfg(windows)]
    windows::run();
}
