/// aria2 JSON-RPC types and async client.
///
/// All download logic lives here.  The UI layer only reads `JobStatus` values
/// and sends commands through `Aria2Client`.
pub mod ai;
pub mod client;
pub mod types;
pub mod ytdlp;

pub use client::Aria2Client;
pub use types::ProgressSnapshot;
