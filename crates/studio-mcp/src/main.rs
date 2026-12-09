//! MCP server độc lập (headless) cho Claude Desktop / Cursor / Antigravity:
//!   studio-mcp --project <thư mục .studio>            (stdio)
//!   studio-mcp --project <thư mục .studio> --http 4777 (Streamable HTTP tại http://127.0.0.1:4777/mcp)
//!   studio-mcp --project <thư mục .studio> hybrid <lệnh> [tùy chọn] (headless hybrid, in MỘT tài liệu JSON;
//!     xem `hybrid help`; không mở Studio nên không ghi lại project.json)
use rmcp::ServiceExt;
use std::sync::Arc;
use studio_mcp::{Host, Mcp};

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let dir = std::path::PathBuf::from(opt("--project").unwrap_or_else(|| "phim.studio".into()));
    if let Some(at) = studio_mcp::hybrid::find_subcommand(&args) {
        // Chặn trước Studio::open: lệnh hybrid chỉ đọc project.json v5.
        let head = &args[..at];
        let project = head.iter().position(|a| a == "--project").and_then(|i| head.get(i + 1)).cloned();
        let dir = std::path::PathBuf::from(project.unwrap_or_else(|| "phim.studio".into()));
        std::process::exit(studio_mcp::hybrid::main(&dir, &args[at + 1..]));
    }
    let host = Arc::new(Host::new(studio_core::Studio::open(&dir)?, dir.join("cache")));
    // stdout dành cho giao thức MCP → log ra stderr
    eprintln!("studio-mcp: dự án {}", dir.display());
    match opt("--http") {
        Some(port) => { let (port, run) = studio_mcp::serve_http(host, port.parse().map_err(|_| "--http cần số cổng")?).await?; eprintln!("studio-mcp: http://127.0.0.1:{port}/mcp"); run.await; }
        None => { Mcp(host).serve(rmcp::transport::stdio()).await.map_err(|e| e.to_string())?.waiting().await.map_err(|e| e.to_string())?; }
    }
    Ok(())
}
