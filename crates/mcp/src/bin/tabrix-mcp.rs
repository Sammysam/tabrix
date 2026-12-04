//! `tabrix-mcp.exe`: Tabrix's MCP server for Claude (see the `mcp` library), D90. The same program
//! is also built as `tallycheck-mcp.exe` and `cenango-mcp.exe` for connections set up before.

#[tokio::main(flavor = "current_thread")]
async fn main() {
    mcp::run().await;
}
