#[cfg(all(target_os = "linux", target_arch = "arm"))]
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
#[path = "../../os/src/storage_service/auxv.rs"]
mod auxv;
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
#[path = "../../os/src/storage_service/backend.rs"]
#[cfg_attr(not(all(target_os = "linux", target_arch = "arm")), allow(dead_code))]
mod backend;
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
#[path = "../../os/src/storage_service/keymanager.rs"]
#[cfg_attr(not(all(target_os = "linux", target_arch = "arm")), allow(dead_code))]
mod keymanager;
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
#[path = "../../os/src/storage_service/runtime.rs"]
#[cfg_attr(not(all(target_os = "linux", target_arch = "arm")), allow(dead_code))]
mod runtime;
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
#[path = "../../os/src/storage/state.rs"]
#[allow(dead_code)] // Shared engine also exposes adapter APIs unused by this executable.
mod state;
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
#[path = "../../os/src/storage_service/wire.rs"]
#[cfg_attr(not(all(target_os = "linux", target_arch = "arm")), allow(dead_code))]
mod wire;

#[cfg(all(target_os = "linux", target_arch = "arm"))]
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
#[path = "../../os/src/storage_service/service.rs"]
mod service;

fn main() {
    #[cfg(all(target_os = "linux", target_arch = "arm"))]
    if service::run().is_err() {
        std::process::exit(1);
    }
    #[cfg(not(all(target_os = "linux", target_arch = "arm")))]
    {
        eprintln!("nuvio-storage requires the webOS Linux service runtime");
        std::process::exit(1);
    }
}
