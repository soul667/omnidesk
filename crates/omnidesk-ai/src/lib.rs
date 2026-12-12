pub mod ai_plugins;
pub mod mcp;
pub mod shm_ring;

pub use ai_plugins::{
    encode_frame_jpeg_base64, encode_frame_jpeg_bytes, encode_frame_png_bytes,
    AiActivityDigestPlugin, AiBridgeClient, AiMonitorDigest,
};
pub use mcp::{mcp_tool_schemas, run_mcp_stdio, JsonRpcRequest, JsonRpcResponse, McpServiceContext};
pub use shm_ring::{shm_path_for_monitor, ShmFrameTapPlugin, SHM_HEADER_LEN, SHM_MAGIC};
