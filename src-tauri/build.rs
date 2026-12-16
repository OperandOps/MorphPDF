fn main() {
    use_the_right_wait_functions();
    tauri_build::build()
}

/// Tauri 1 pulls in old `windows` crates (0.37 and 0.39) whose import library
/// says WaitOnAddress lives in vertdll.dll. That DLL is only for secure
/// enclaves, and calling it from a normal program crashes with 0xc0000005 as
/// soon as one thread waits for another. Which library wins depends on link
/// order, so an unrelated change can bring the crash back.
///
/// Asking for the functions up front makes the linker take them from the first
/// library that has them, which is Synchronization.lib.
fn use_the_right_wait_functions() {
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-lib=dylib=synchronization");
        for name in ["WaitOnAddress", "WakeByAddressSingle", "WakeByAddressAll"] {
            println!("cargo:rustc-link-arg=/INCLUDE:{name}");
        }
    }
}
