//! `tallycheck-mcp.exe`: Tabrix's MCP server for Claude (see the `mcp` library), kept for Claude
//! connections set up before D90; new ones use `tabrix-mcp.exe`.

#[tokio::main(flavor = "current_thread")]
async fn main() {
    mcp::run().await;
}
