#[cfg(all(feature = "dial9", target_os = "linux"))]
#[global_allocator]
static GLOBAL: dial9::memory::Dial9Allocator = dial9::memory::Dial9Allocator::system();
