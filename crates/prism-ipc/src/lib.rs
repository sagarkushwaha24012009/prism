//! Versioned JSON Named Pipe IPC protocol and Windows pipe transport.

pub mod protocol;
pub mod transport;

pub use protocol::{
    IpcCommand, IpcMediaAction, IpcRequest, IpcResponse, IpcStatusSnapshot, PROTOCOL_VERSION,
};
pub use transport::{default_pipe_name, NamedPipeClient, NamedPipeServer};
