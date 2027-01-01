/// The ID the operating system gives one audio device.
///
/// A selection is not one of these: "default" can stand for a different device each time it is
/// looked up, and comparing two of these IDs is what shows that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeDeviceId(String);

impl NativeDeviceId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}
