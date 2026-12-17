// The launch contract stays testable without registering a real shell or
// opening installed profiles. Remove this inclusion after main uses launch.
#[path = "../src/launch.rs"]
pub mod launch;
