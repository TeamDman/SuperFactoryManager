use mimalloc::MiMalloc;
use std::process::ExitCode;

// Only this executable opts into allocation profiling. Libraries and
// integration-test binaries must not inherit a process-global diagnostic.
#[cfg(feature = "tracy_memory")]
#[global_allocator]
static TRACY_ALLOCATOR: tracy_client::ProfiledAllocator<MiMalloc> =
    tracy_client::ProfiledAllocator::new(MiMalloc, 100);

#[cfg(not(feature = "tracy_memory"))]
#[global_allocator]
static GLOBAL_ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> eyre::Result<ExitCode> {
    sfm_propagate_changes::main()
}
