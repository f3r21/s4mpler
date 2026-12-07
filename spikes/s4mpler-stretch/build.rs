//! PROTOTYPE (M0-06): compiles the vendored, header-only Signalsmith Stretch
//! and a C ABI shim with the `cc` crate, using Accelerate for the FFT.

fn main() {
    println!("cargo:rerun-if-changed=shim/stretch_shim.cpp");
    println!("cargo:rerun-if-changed=vendor");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include("vendor")
        .define("SIGNALSMITH_USE_ACCELERATE", None)
        .file("shim/stretch_shim.cpp")
        .compile("s4_stretch_shim");
    println!("cargo:rustc-link-lib=framework=Accelerate");
}
