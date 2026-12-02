//! `cargo run -p mockllm -- [--port 4320]`
//!
//! OpenAI-compatible: base URL `http://127.0.0.1:4320/v1`, key `sk-mock`.
//! Azure: endpoint `http://127.0.0.1:4320`, key `azure-mock`, deployments named
//! like the models.

#[tokio::main]
async fn main() {
    let mut port = 4320u16;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--port" {
            port = args
                .next()
                .and_then(|p| p.parse().ok())
                .expect("--port <number>");
        }
    }
    let server = mockllm::MockServer::start(port).await.expect("bind");
    println!("mockllm listening on http://{}", server.addr);
    println!(
        "  OpenAI-compatible: base URL http://{}/v1 · key {}",
        server.addr,
        mockllm::OPENAI_KEY
    );
    println!(
        "  Azure: endpoint http://{} · key {}",
        server.addr,
        mockllm::AZURE_KEY
    );
    println!("  models: {}", mockllm::MODELS.join(", "));
    std::future::pending::<()>().await;
}
