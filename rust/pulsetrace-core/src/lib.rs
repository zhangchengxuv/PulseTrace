//! Platform independent collection algorithms. The desktop adapter owns the
//! buffers; Rust borrows them only for the duration of each synchronous call.
mod ffi;
pub mod keyboard;
pub mod mouse;
pub mod packet;
