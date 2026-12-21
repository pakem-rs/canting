pub mod handlers;
pub mod manifest;
pub mod protocol;
pub mod sandbox;

use crate::mcp::manifest::ManifestCache;
use crate::mcp::protocol::{
    ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_PARSE, JsonRpcRequest, JsonRpcResponse,
    negotiate_protocol_version,
};
use crate::mcp::sandbox::{
    DEFAULT_MAX_OUTPUT_BYTES, MAX_REQUEST_LINE_BYTES, SafeProjectRoot, clamp_max_output_bytes,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

#[derive(Debug, Clone)]
pub struct McpServerConfig {
    pub root: PathBuf,
    pub manifest: String,
    pub max_output_bytes: usize,
}

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            root: PathBuf::from("."),
            manifest: "pakem-manifest.json".to_string(),
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
        }
    }
}

pub struct McpServer {
    root: SafeProjectRoot,
    manifest_rel: String,
    max_output_bytes: usize,
    cache: ManifestCache,
}

impl McpServer {
    pub fn new(cfg: McpServerConfig) -> Result<Self, String> {
        let root = SafeProjectRoot::new(&cfg.root)?;
        Ok(Self {
            root,
            manifest_rel: cfg.manifest,
            max_output_bytes: clamp_max_output_bytes(cfg.max_output_bytes),
            cache: ManifestCache::new(),
        })
    }

    pub async fn check_config(&self) -> Result<String, String> {
        let m = self
            .cache
            .get_or_load(&self.root, &self.manifest_rel)
            .await?;
        Ok(format!(
            "OK: root={} manifest={} kind={} schema_version={} pakem_version={} routes={} requests={} slots={}",
            self.root.root().display(),
            self.manifest_rel,
            m.kind,
            m.schema_version,
            m.pakem_version,
            m.routes.len(),
            m.requests.len(),
            m.slots.len(),
        ))
    }

    pub async fn serve_stdio(&self) -> Result<(), String> {
        let stdin = tokio::io::stdin();
        let stdout = tokio::io::stdout();
        self.serve_streams(stdin, stdout).await
    }

    pub async fn serve_streams<R, W>(&self, reader: R, mut writer: W) -> Result<(), String>
    where
        R: AsyncRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let mut buf_reader = BufReader::new(reader);
        loop {
            match read_bounded_line(&mut buf_reader, MAX_REQUEST_LINE_BYTES).await {
                Ok(None) => break, // EOF
                Ok(Some(BoundedLine::Line(line))) => {
                    if line.trim().is_empty() {
                        continue;
                    }
                    if let Some(resp) = self.handle_json_line(&line).await {
                        let serialized = serde_json::to_string(&resp)
                            .map_err(|e| format!("Gagal serialisasi JSON-RPC response: {e}"))?;
                        writer
                            .write_all(serialized.as_bytes())
                            .await
                            .map_err(|e| format!("Gagal menulis stdout: {e}"))?;
                        writer
                            .write_all(b"\n")
                            .await
                            .map_err(|e| format!("Gagal menulis newline stdout: {e}"))?;
                        writer
                            .flush()
                            .await
                            .map_err(|e| format!("Gagal flush stdout: {e}"))?;
                    }
                }
                Ok(Some(BoundedLine::TooLong)) => {
                    let resp = JsonRpcResponse::err(
                        Value::Null,
                        ERR_INVALID_REQUEST,
                        format!(
                            "Request line melebihi batas maksimum {} bytes",
                            MAX_REQUEST_LINE_BYTES
                        ),
                    );
                    let serialized = serde_json::to_string(&resp)
                        .map_err(|e| format!("Gagal serialisasi error: {e}"))?;
                    writer
                        .write_all(serialized.as_bytes())
                        .await
                        .map_err(|e| format!("Gagal menulis stdout: {e}"))?;
                    writer
                        .write_all(b"\n")
                        .await
                        .map_err(|e| format!("Gagal menulis newline: {e}"))?;
                    writer
                        .flush()
                        .await
                        .map_err(|e| format!("Gagal flush stdout: {e}"))?;
                }
                Err(e) => return Err(format!("Gagal membaca stdin: {e}")),
            }
        }
        Ok(())
    }

    pub async fn handle_json_line(&self, line: &str) -> Option<JsonRpcResponse> {
        let req: JsonRpcRequest = match serde_json::from_str(line) {
            Ok(r) => r,
            Err(e) => {
                return Some(JsonRpcResponse::err(
                    Value::Null,
                    ERR_PARSE,
                    format!("Parse error: {e}"),
                ));
            }
        };

        if req.jsonrpc.as_deref() != Some("2.0") {
            let id = req.id.unwrap_or(Value::Null);
            return Some(JsonRpcResponse::err(
                id,
                ERR_INVALID_REQUEST,
                "Field jsonrpc harus \"2.0\"",
            ));
        }

        // Notifikasi tanpa `id` (seperti `notifications/initialized`) wajib tidak mengeluarkan output
        if req.method == "notifications/initialized" || req.id.is_none() {
            return None;
        }

        let id = req.id.unwrap_or(Value::Null);
        match req.method.as_str() {
            "initialize" => {
                let client_ver = req
                    .params
                    .as_ref()
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(|v| v.as_str());
                let negotiated = negotiate_protocol_version(client_ver);
                Some(JsonRpcResponse::ok(
                    id,
                    json!({
                        "protocolVersion": negotiated,
                        "capabilities": {
                            "tools": {},
                            "resources": {}
                        },
                        "serverInfo": {
                            "name": "canting-mcp",
                            "version": env!("CARGO_PKG_VERSION")
                        }
                    }),
                ))
            }
            "ping" => Some(JsonRpcResponse::ok(id, json!({}))),
            "tools/list" => Some(JsonRpcResponse::ok(
                id,
                json!({ "tools": handlers::list_tools() }),
            )),
            "tools/call" => {
                let name = req
                    .params
                    .as_ref()
                    .and_then(|p| p.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let args = req
                    .params
                    .as_ref()
                    .and_then(|p| p.get("arguments"))
                    .cloned();
                match handlers::call_tool(
                    name,
                    args,
                    &self.root,
                    &self.manifest_rel,
                    &self.cache,
                    self.max_output_bytes,
                )
                .await
                {
                    Ok(res) => {
                        let val =
                            serde_json::to_value(res).unwrap_or_else(|_| json!({"isError": true}));
                        Some(JsonRpcResponse::ok(id, val))
                    }
                    Err((code, msg)) => Some(JsonRpcResponse::err(id, code, msg)),
                }
            }
            "resources/list" => Some(JsonRpcResponse::ok(
                id,
                json!({ "resources": handlers::list_resources() }),
            )),
            "resources/read" => {
                let uri = req
                    .params
                    .as_ref()
                    .and_then(|p| p.get("uri"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                match handlers::read_resource(
                    uri,
                    &self.root,
                    &self.manifest_rel,
                    &self.cache,
                    self.max_output_bytes,
                )
                .await
                {
                    Ok((text, mime)) => Some(JsonRpcResponse::ok(
                        id,
                        json!({
                            "contents": [{
                                "uri": uri,
                                "mimeType": mime,
                                "text": text
                            }]
                        }),
                    )),
                    Err(e) => Some(JsonRpcResponse::err(id, ERR_INVALID_REQUEST, e)),
                }
            }
            other => Some(JsonRpcResponse::err(
                id,
                ERR_METHOD_NOT_FOUND,
                format!("Method tidak dikenal: {other}"),
            )),
        }
    }
}

enum BoundedLine {
    Line(String),
    TooLong,
}

async fn read_bounded_line<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<Option<BoundedLine>> {
    let mut buf = Vec::new();
    let mut total_read = 0usize;
    let mut overflow = false;

    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            if total_read == 0 {
                return Ok(None);
            }
            break;
        }
        if let Some(nl_pos) = available.iter().position(|&b| b == b'\n') {
            let take_len = nl_pos + 1;
            if !overflow {
                if buf.len() + take_len <= max_bytes {
                    buf.extend_from_slice(&available[..take_len]);
                } else {
                    overflow = true;
                }
            }
            reader.consume(take_len);
            break;
        } else {
            let avail_len = available.len();
            if !overflow {
                if buf.len() + avail_len <= max_bytes {
                    buf.extend_from_slice(available);
                } else {
                    overflow = true;
                    buf.clear();
                }
            }
            total_read += avail_len;
            reader.consume(avail_len);
        }
    }

    if overflow {
        return Ok(Some(BoundedLine::TooLong));
    }
    let s = String::from_utf8_lossy(&buf)
        .trim_end_matches(['\r', '\n'])
        .to_string();
    Ok(Some(BoundedLine::Line(s)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[tokio::test]
    async fn bounded_reader_malformed_json_and_protocol_handshake_work() {
        let dir = std::env::temp_dir();
        let server = McpServer::new(McpServerConfig {
            root: dir,
            ..McpServerConfig::default()
        })
        .unwrap();

        let big_line = format!("{{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\",\"pad\":\"{}\"}}\n", "a".repeat(MAX_REQUEST_LINE_BYTES + 128));
        let input = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{{\"protocolVersion\":\"2024-11-05\"}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}}\n\
             not-valid-json\n\
             {big_line}\
             {{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"unknown/op\"}}\n"
        );

        let mut output_bytes = Vec::new();
        server
            .serve_streams(Cursor::new(input.into_bytes()), &mut output_bytes)
            .await
            .unwrap();

        let out_str = String::from_utf8(output_bytes).unwrap();
        let lines: Vec<&str> = out_str.lines().collect();
        // notifications/initialized emits 0 lines -> 5 responses total
        assert_eq!(lines.len(), 5, "got: {out_str}");
        assert!(lines[0].contains("\"protocolVersion\":\"2024-11-05\""));
        assert!(lines[1].contains("-32700"));
        assert!(lines[2].contains("-32600"));
        assert!(lines[3].contains("\"id\":2"));
        assert!(lines[4].contains("-32601"));
    }

    fn make_temp_project(tag: &str, routes_count: usize) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("canting_mcp_e2e_{tag}_{nanos}"));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo-app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join(".env"),
            "APP_KEY=super-secret-value-12345\nDB_PASSWORD=topsecret\nAPP_ENV=local\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("demo.flow"),
            "flow danger {\n  shell(\"rm -rf /\")\n}\n",
        )
        .unwrap();

        let mut routes = Vec::new();
        for i in 0..routes_count {
            routes.push(json!({
                "method": if i % 2 == 0 { "GET" } else { "POST" },
                "path": format!("/items/{i}"),
                "name": format!("items.action_{i}"),
                "controller": "ItemController",
                "handler": format!("handle_{i}"),
                "auth": if i % 3 == 0 { "auth" } else { "public" },
                "middleware": ["csrf"],
                "request_type": "StoreItemRequest"
            }));
        }
        let manifest = json!({
            "kind": "pakem-app-manifest",
            "schema_version": 1,
            "pakem_version": "1.11.0",
            "routes": routes,
            "requests": [
                {
                    "type_name": "StoreItemRequest",
                    "model": "Item",
                    "fields": [
                        { "name": "title", "type": "String", "required": true, "rules": "min:3" }
                    ]
                }
            ],
            "slots": [
                {
                    "id": "card",
                    "kind": "component",
                    "description": "Reusable card",
                    "example": "<x-card />",
                    "inputs": []
                }
            ]
        });
        std::fs::write(
            dir.join("pakem-manifest.json"),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();
        dir
    }

    #[tokio::test]
    async fn e2e_all_seven_tools_and_three_resources() {
        let dir = make_temp_project("all7", 4);
        let server = McpServer::new(McpServerConfig {
            root: dir.clone(),
            ..McpServerConfig::default()
        })
        .unwrap();

        // tools/list & resources/list
        let tlist = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":10,"method":"tools/list"}"#)
            .await
            .unwrap();
        let tools = tlist.result.unwrap()["tools"].as_array().unwrap().len();
        assert_eq!(tools, 7);

        let rlist = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":11,"method":"resources/list"}"#)
            .await
            .unwrap();
        assert_eq!(rlist.result.unwrap()["resources"].as_array().unwrap().len(), 3);

        let tool_calls = [
            (20, r#"{"jsonrpc":"2.0","id":20,"method":"tools/call","params":{"name":"pakem_status","arguments":{}}}"#),
            (21, r#"{"jsonrpc":"2.0","id":21,"method":"tools/call","params":{"name":"pakem_list_routes","arguments":{"method":"GET","limit":10}}}"#),
            (22, r#"{"jsonrpc":"2.0","id":22,"method":"tools/call","params":{"name":"pakem_describe_route","arguments":{"name":"items.action_0"}}}"#),
            (23, r#"{"jsonrpc":"2.0","id":23,"method":"tools/call","params":{"name":"pakem_list_requests","arguments":{"limit":10}}}"#),
            (24, r#"{"jsonrpc":"2.0","id":24,"method":"tools/call","params":{"name":"pakem_describe_request","arguments":{"name":"StoreItemRequest"}}}"#),
            (25, r#"{"jsonrpc":"2.0","id":25,"method":"tools/call","params":{"name":"pakem_list_slots","arguments":{"kind":"component"}}}"#),
            (26, r#"{"jsonrpc":"2.0","id":26,"method":"tools/call","params":{"name":"pakem_doctor","arguments":{"skip":"cargo,blade"}}}"#),
        ];
        for (expected_id, req) in tool_calls {
            let resp = server.handle_json_line(req).await.unwrap();
            assert_eq!(resp.id, json!(expected_id));
            assert!(resp.error.is_none(), "unexpected error: {:?}", resp.error);
            let res = resp.result.unwrap();
            assert_ne!(res.get("isError").and_then(|v| v.as_bool()), Some(true), "tool failed: {res}");
        }

        // Invalid params -> -32602
        let bad_params = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":27,"method":"tools/call","params":{"name":"pakem_list_routes","arguments":{"limit":"not_int"}}}"#)
            .await
            .unwrap();
        assert_eq!(bad_params.error.as_ref().unwrap().code, -32602);

        // 3 resources
        for uri in [
            "pakem://manifest/summary",
            "pakem://manifest/json",
            "pakem://doctor/latest",
        ] {
            let req = format!(
                r#"{{"jsonrpc":"2.0","id":30,"method":"resources/read","params":{{"uri":"{uri}"}}}}"#
            );
            let resp = server.handle_json_line(&req).await.unwrap();
            assert!(resp.error.is_none(), "resource {uri} failed: {:?}", resp.error);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn e2e_missing_and_wrong_kind_manifest_return_is_error() {
        let dir = make_temp_project("badkind", 1);
        std::fs::write(
            dir.join("pakem-manifest.json"),
            r#"{"kind":"wrong-kind","schema_version":1,"pakem_version":"1.11.0","routes":[]}"#,
        )
        .unwrap();
        let server = McpServer::new(McpServerConfig {
            root: dir.clone(),
            ..McpServerConfig::default()
        })
        .unwrap();

        let resp = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"pakem_list_routes","arguments":{}}}"#)
            .await
            .unwrap();
        assert_eq!(resp.result.unwrap()["isError"], json!(true));

        let resp_status = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"pakem_status","arguments":{}}}"#)
            .await
            .unwrap();
        let status_txt = resp_status.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        assert!(status_txt.contains("unavailable"));

        std::fs::remove_file(dir.join("pakem-manifest.json")).unwrap();
        let resp2 = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"pakem_list_routes","arguments":{}}}"#)
            .await
            .unwrap();
        assert_eq!(resp2.result.unwrap()["isError"], json!(true));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn e2e_live_manifest_refresh_and_doctor_parity() {
        let dir = make_temp_project("refresh", 2);
        let server = McpServer::new(McpServerConfig {
            root: dir.clone(),
            ..McpServerConfig::default()
        })
        .unwrap();

        let r1 = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"pakem_status","arguments":{}}}"#)
            .await
            .unwrap();
        let t1 = r1.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        let j1: serde_json::Value = serde_json::from_str(&t1).unwrap();
        assert_eq!(j1["counts"]["routes"], json!(2));

        // Update manifest on disk with 5 routes (ensure mtime/len changes)
        let dir2_manifest = json!({
            "kind": "pakem-app-manifest",
            "schema_version": 1,
            "pakem_version": "1.11.0",
            "routes": [
                {"method":"GET","path":"/a","controller":"C","handler":"a"},
                {"method":"GET","path":"/b","controller":"C","handler":"b"},
                {"method":"GET","path":"/c","controller":"C","handler":"c"},
                {"method":"GET","path":"/d","controller":"C","handler":"d"},
                {"method":"GET","path":"/e","controller":"C","handler":"e"}
            ],
            "requests": [],
            "slots": []
        });
        std::fs::write(
            dir.join("pakem-manifest.json"),
            serde_json::to_string_pretty(&dir2_manifest).unwrap(),
        )
        .unwrap();

        let r2 = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"pakem_status","arguments":{}}}"#)
            .await
            .unwrap();
        let t2 = r2.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        let j2: serde_json::Value = serde_json::from_str(&t2).unwrap();
        assert_eq!(j2["counts"]["routes"], json!(5));

        // Doctor parity & secret redaction
        let doc_opts = crate::doctor::DoctorOptions {
            path: dir.clone(),
            format: crate::doctor::OutputFormat::Json,
            strict: false,
            skip: vec!["cargo".into(), "blade".into()],
            manifest: "pakem-manifest.json".into(),
        };
        let direct = crate::doctor::run_doctor(&doc_opts).unwrap();
        let doc_resp = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"pakem_doctor","arguments":{"skip":"cargo,blade"}}}"#)
            .await
            .unwrap();
        let doc_text = doc_resp.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        assert!(!doc_text.contains("super-secret-value-12345"));
        assert!(!doc_text.contains("topsecret"));
        let doc_json: serde_json::Value = serde_json::from_str(&doc_text).unwrap();
        assert_eq!(doc_json["summary"]["errors"], json!(direct.summary.errors));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn e2e_security_and_zero_mutation_gate() {
        let forbidden = [
            "write", "edit", "delete", "create", "exec", "run", "eval", "shell", "sql", "reload",
            "flow",
        ];
        let tools = handlers::registered_tools();
        assert_eq!(tools.len(), 7);
        for t in &tools {
            assert!(t.annotations.read_only_hint, "tool {} not read_only", t.name);
            assert!(!t.annotations.destructive_hint, "tool {} destructive", t.name);
            let name_lower = t.name.to_lowercase();
            let desc_lower = t.description.to_lowercase();
            for kw in forbidden {
                assert!(
                    !name_lower.contains(kw) && !desc_lower.contains(kw),
                    "tool {} contains forbidden keyword '{}'",
                    t.name,
                    kw
                );
            }
        }
    }

    #[tokio::test]
    async fn e2e_pagination_and_max_output_bytes_cap() {
        let dir = make_temp_project("page120", 120);
        // 1. Default max_output_bytes: limit=25 returns exact next_offset=25
        let server_page = McpServer::new(McpServerConfig {
            root: dir.clone(),
            ..McpServerConfig::default()
        })
        .unwrap();
        let resp_page = server_page
            .handle_json_line(r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"pakem_list_routes","arguments":{"limit":25,"offset":0}}}"#)
            .await
            .unwrap();
        let text_page = resp_page.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        let vp: serde_json::Value = serde_json::from_str(&text_page).unwrap();
        assert_eq!(vp["pagination"]["truncated"], json!(true));
        assert_eq!(vp["pagination"]["next_offset"], json!(25));
        assert_eq!(vp["pagination"]["total_items"], json!(120));

        // 2. Small max_output_bytes=4096 trims payload to <= 4096 bytes
        let server = McpServer::new(McpServerConfig {
            root: dir.clone(),
            manifest: "pakem-manifest.json".to_string(),
            max_output_bytes: 4096,
        })
        .unwrap();

        let resp = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"pakem_list_routes","arguments":{"limit":100,"offset":0}}}"#)
            .await
            .unwrap();
        let text = resp.result.unwrap()["content"][0]["text"].as_str().unwrap().to_string();
        assert!(text.len() <= 4096, "payload exceeded 4096: {}", text.len());
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["pagination"]["truncated"], json!(true));
        assert_eq!(v["pagination"]["total_items"], json!(120));

        let res_resp = server
            .handle_json_line(r#"{"jsonrpc":"2.0","id":2,"method":"resources/read","params":{"uri":"pakem://manifest/json"}}"#)
            .await
            .unwrap();
        let res_text = res_resp.result.unwrap()["contents"][0]["text"].as_str().unwrap().to_string();
        assert!(res_text.len() <= 4096, "resource exceeded 4096: {}", res_text.len());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn e2e_concurrent_burst_safety() {
        let dir = make_temp_project("burst", 15);
        let server = std::sync::Arc::new(
            McpServer::new(McpServerConfig {
                root: dir.clone(),
                ..McpServerConfig::default()
            })
            .unwrap(),
        );

        let futs = (0..16).map(|i| {
            let srv = server.clone();
            async move {
                let req = if i % 2 == 0 {
                    format!(r#"{{"jsonrpc":"2.0","id":{i},"method":"tools/call","params":{{"name":"pakem_list_routes","arguments":{{"limit":5,"offset":0}}}}}}"#)
                } else {
                    format!(r#"{{"jsonrpc":"2.0","id":{i},"method":"resources/read","params":{{"uri":"pakem://manifest/summary"}}}}"#)
                };
                let resp = srv.handle_json_line(&req).await.unwrap();
                assert!(resp.error.is_none());
            }
        });
        futures_util_join_16(futs).await;

        let _ = std::fs::remove_dir_all(&dir);
    }

    async fn futures_util_join_16<F, I>(futs: I)
    where
        I: IntoIterator<Item = F>,
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let mut handles = Vec::new();
        for f in futs {
            handles.push(tokio::spawn(f));
        }
        for h in handles {
            h.await.unwrap();
        }
    }
}
