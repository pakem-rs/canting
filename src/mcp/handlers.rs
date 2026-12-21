use crate::doctor::{DoctorOptions, VALID_CHECKS, run_doctor};
use crate::mcp::manifest::{
    AppManifest, AppManifestInput, AppManifestRequest, AppManifestRoute, AppManifestSlot,
    ManifestCache,
};
use crate::mcp::protocol::{
    ERR_INTERNAL, ERR_INVALID_PARAMS, McpResourceDescriptor, McpToolCallResult, McpToolDescriptor,
    ToolAnnotations,
};
use crate::mcp::sandbox::{
    MAX_MANIFEST_BYTES, PageMeta, SafeProjectRoot, paginate_slice, truncate_payload,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::sync::Arc;

pub fn registered_tools() -> Vec<McpToolDescriptor> {
    vec![
        McpToolDescriptor {
            name: "pakem_status",
            description: "Ringkasan versi Pakem, status/kesegaran pakem-manifest.json, serta jumlah routes, requests, dan slots.",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            annotations: ToolAnnotations::read_only(),
        },
        McpToolDescriptor {
            name: "pakem_list_routes",
            description: "Daftar route terpaginasi dari pakem-manifest.json dengan filter opsional.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "method": { "type": "string" },
                    "path_prefix": { "type": "string" },
                    "auth": { "type": "string" },
                    "middleware": { "type": "string" },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                },
                "additionalProperties": false
            }),
            annotations: ToolAnnotations::read_only(),
        },
        McpToolDescriptor {
            name: "pakem_describe_route",
            description: "Detail lengkap satu route beserta definisi field request terkait.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "method": { "type": "string" },
                    "path": { "type": "string" },
                    "name": { "type": "string" }
                },
                "additionalProperties": false
            }),
            annotations: ToolAnnotations::read_only(),
        },
        McpToolDescriptor {
            name: "pakem_list_requests",
            description: "Daftar DTO #[request] terpaginasi dari pakem-manifest.json.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "model": { "type": "string" },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                },
                "additionalProperties": false
            }),
            annotations: ToolAnnotations::read_only(),
        },
        McpToolDescriptor {
            name: "pakem_describe_request",
            description: "Detail field, tipe, rules validasi, dan label dari satu #[request].",
            input_schema: json!({
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string" }
                },
                "additionalProperties": false
            }),
            annotations: ToolAnnotations::read_only(),
        },
        McpToolDescriptor {
            name: "pakem_list_slots",
            description: "Katalog metadata SlotMeta read-only (component, view_composer, action).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["component", "view_composer", "action"] },
                    "q": { "type": "string" },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                },
                "additionalProperties": false
            }),
            annotations: ToolAnnotations::read_only(),
        },
        McpToolDescriptor {
            name: "pakem_doctor",
            description: "Jalankan pemeriksaan diagnostik proyek read-only (canting doctor) secara terpaginasi.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "checks": { "type": "string" },
                    "strict": { "type": "boolean" },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                },
                "additionalProperties": false
            }),
            annotations: ToolAnnotations::read_only(),
        },
    ]
}

pub fn list_tools() -> Vec<McpToolDescriptor> {
    registered_tools()
}

pub fn list_resources() -> Vec<McpResourceDescriptor> {
    vec![
        McpResourceDescriptor {
            uri: "pakem://manifest/summary",
            name: "Pakem Manifest Summary",
            description: "Ringkasan Markdown ultra-kompak route, request, dan slot.",
            mime_type: "text/markdown",
        },
        McpResourceDescriptor {
            uri: "pakem://manifest/json",
            name: "Pakem Manifest JSON",
            description: "Dokumen pakem-app-manifest JSON tervalidasi.",
            mime_type: "application/json",
        },
        McpResourceDescriptor {
            uri: "pakem://doctor/latest",
            name: "Pakem Doctor Report",
            description: "Laporan diagnostik read-only pakem-doctor-report JSON.",
            mime_type: "application/json",
        },
    ]
}

pub async fn call_tool(
    name: &str,
    args: Option<Value>,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    cache: &ManifestCache,
    max_output_bytes: usize,
) -> Result<McpToolCallResult, (i64, String)> {
    let args_obj = match args {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(m)) => m,
        Some(_) => {
            return Err((
                ERR_INVALID_PARAMS,
                "Parameter `arguments` harus berupa objek JSON".to_string(),
            ));
        }
    };

    match name {
        "pakem_status" => handle_status(&args_obj, root, manifest_rel, cache, max_output_bytes).await,
        "pakem_list_routes" => {
            handle_list_routes(&args_obj, root, manifest_rel, cache, max_output_bytes).await
        }
        "pakem_describe_route" => {
            handle_describe_route(&args_obj, root, manifest_rel, cache, max_output_bytes).await
        }
        "pakem_list_requests" => {
            handle_list_requests(&args_obj, root, manifest_rel, cache, max_output_bytes).await
        }
        "pakem_describe_request" => {
            handle_describe_request(&args_obj, root, manifest_rel, cache, max_output_bytes).await
        }
        "pakem_list_slots" => {
            handle_list_slots(&args_obj, root, manifest_rel, cache, max_output_bytes).await
        }
        "pakem_doctor" => handle_doctor(&args_obj, root, manifest_rel, max_output_bytes).await,
        other => Err((
            ERR_INVALID_PARAMS,
            format!("Tool tidak dikenal: '{other}'"),
        )),
    }
}

pub async fn read_resource(
    uri: &str,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    cache: &ManifestCache,
    max_output_bytes: usize,
) -> Result<(String, &'static str), String> {
    match uri {
        "pakem://manifest/summary" => {
            let manifest = cache.get_or_load(root, manifest_rel).await?;
            let md = render_manifest_summary_md(&manifest);
            Ok((truncate_payload(md, max_output_bytes), "text/markdown"))
        }
        "pakem://manifest/json" => {
            let manifest = cache.get_or_load(root, manifest_rel).await?;
            let json = fit_manifest_json(&manifest, max_output_bytes)?;
            Ok((json, "application/json"))
        }
        "pakem://doctor/latest" => {
            let opts = DoctorOptions {
                path: root.root().to_path_buf(),
                manifest: manifest_rel.to_string(),
                ..DoctorOptions::default()
            };
            let report = tokio::task::spawn_blocking(move || run_doctor(&opts))
                .await
                .map_err(|e| format!("Task doctor gagal: {e}"))?
                .map_err(|e| e.to_string())?;
            let json = serde_json::to_string(&report)
                .map_err(|e| format!("Gagal serialisasi doctor JSON: {e}"))?;
            Ok((truncate_payload(json, max_output_bytes), "application/json"))
        }
        other => Err(format!("Resource URI tidak dikenal: '{other}'")),
    }
}

fn opt_str<'a>(
    map: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<&'a str>, (i64, String)> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err((
            ERR_INVALID_PARAMS,
            format!("Parameter '{key}' harus bertipe string"),
        )),
    }
}

fn opt_bool(
    map: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<bool>, (i64, String)> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err((
            ERR_INVALID_PARAMS,
            format!("Parameter '{key}' harus bertipe boolean"),
        )),
    }
}

fn opt_usize(
    map: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<usize>, (i64, String)> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_u64()
            .map(|v| Some(v as usize))
            .ok_or_else(|| (ERR_INVALID_PARAMS, format!("Parameter '{key}' harus bilangan bulat >= 0"))),
        Some(_) => Err((
            ERR_INVALID_PARAMS,
            format!("Parameter '{key}' harus bertipe integer >= 0"),
        )),
    }
}

fn serialize_paginated_fit<T: Serialize>(
    mut items: Vec<T>,
    mut meta: PageMeta,
    max_output_bytes: usize,
) -> Result<String, (i64, String)> {
    loop {
        let payload = json!({
            "items": items,
            "pagination": meta,
        });
        let s = serde_json::to_string(&payload)
            .map_err(|e| (ERR_INTERNAL, format!("Serialisasi gagal: {e}")))?;
        if s.len() <= max_output_bytes || items.len() <= 1 {
            return Ok(if s.len() <= max_output_bytes {
                s
            } else {
                truncate_payload(s, max_output_bytes)
            });
        }
        items.pop();
        meta.returned_items = items.len();
        meta.truncated = true;
        meta.next_offset = Some(meta.offset + items.len());
    }
}

async fn handle_status(
    _args: &serde_json::Map<String, Value>,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    cache: &ManifestCache,
    max_output_bytes: usize,
) -> Result<McpToolCallResult, (i64, String)> {
    let payload = match cache.get_or_load(root, manifest_rel).await {
        Ok(m) => {
            let stale = root
                .resolve_rel(manifest_rel, MAX_MANIFEST_BYTES)
                .ok()
                .and_then(|p| fs::metadata(p).ok())
                .and_then(|meta| meta.modified().ok())
                .is_some_and(|mtime| has_newer_src_file(root.root(), mtime));
            json!({
                "canting_version": env!("CARGO_PKG_VERSION"),
                "manifest_status": "ok",
                "kind": m.kind,
                "schema_version": m.schema_version,
                "pakem_version": m.pakem_version,
                "stale": stale,
                "counts": {
                    "routes": m.routes.len(),
                    "requests": m.requests.len(),
                    "slots": m.slots.len()
                }
            })
        }
        Err(err) => json!({
            "canting_version": env!("CARGO_PKG_VERSION"),
            "manifest_status": "unavailable",
            "error": err
        }),
    };
    let s = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    Ok(McpToolCallResult::ok_text(truncate_payload(s, max_output_bytes)))
}

fn has_newer_src_file(root: &std::path::Path, mtime: std::time::SystemTime) -> bool {
    let src = root.join("src");
    if !src.is_dir() {
        return false;
    }
    let mut stack = vec![src];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for ent in entries.flatten() {
            visited += 1;
            if visited > 4096 {
                return false;
            }
            let p = ent.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                if let Ok(m) = fs::metadata(&p) {
                    if let Ok(t) = m.modified() {
                        if t > mtime {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

#[derive(Debug, Clone, Serialize)]
struct RouteCompact<'a> {
    method: &'a str,
    path: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    name: &'a str,
    controller: &'a str,
    handler: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    auth: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    request_type: Option<&'a str>,
}

async fn handle_list_routes(
    args: &serde_json::Map<String, Value>,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    cache: &ManifestCache,
    max_output_bytes: usize,
) -> Result<McpToolCallResult, (i64, String)> {
    let method_f = opt_str(args, "method")?.map(|s| s.to_ascii_uppercase());
    let prefix_f = opt_str(args, "path_prefix")?;
    let auth_f = opt_str(args, "auth")?;
    let mw_f = opt_str(args, "middleware")?;
    let offset = opt_usize(args, "offset")?;
    let limit = opt_usize(args, "limit")?;

    let manifest = match cache.get_or_load(root, manifest_rel).await {
        Ok(m) => m,
        Err(e) => return Ok(McpToolCallResult::err_text(e)),
    };

    let mut filtered: Vec<&AppManifestRoute> = manifest
        .routes
        .iter()
        .filter(|r| {
            method_f
                .as_ref()
                .is_none_or(|m| r.method.eq_ignore_ascii_case(m))
                && prefix_f.is_none_or(|p| r.path.starts_with(p))
                && auth_f.is_none_or(|a| r.auth.contains(a))
                && mw_f.is_none_or(|mw| r.middleware.iter().any(|x| x == mw))
        })
        .collect();
    filtered.sort_by(|a, b| (&a.path, &a.method).cmp(&(&b.path, &b.method)));

    let (page, meta) = paginate_slice(&filtered, offset, limit);
    let compact: Vec<RouteCompact<'_>> = page
        .into_iter()
        .map(|r| RouteCompact {
            method: &r.method,
            path: &r.path,
            name: &r.name,
            controller: &r.controller,
            handler: &r.handler,
            auth: &r.auth,
            request_type: r.request_type.as_deref(),
        })
        .collect();
    let json = serialize_paginated_fit(compact, meta, max_output_bytes)?;
    Ok(McpToolCallResult::ok_text(json))
}

async fn handle_describe_route(
    args: &serde_json::Map<String, Value>,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    cache: &ManifestCache,
    max_output_bytes: usize,
) -> Result<McpToolCallResult, (i64, String)> {
    let method = opt_str(args, "method")?;
    let path = opt_str(args, "path")?;
    let name = opt_str(args, "name")?;
    if name.is_none() && (method.is_none() || path.is_none()) {
        return Err((
            ERR_INVALID_PARAMS,
            "Sertakan `name` atau kombinasi `method` + `path`".to_string(),
        ));
    }

    let manifest = match cache.get_or_load(root, manifest_rel).await {
        Ok(m) => m,
        Err(e) => return Ok(McpToolCallResult::err_text(e)),
    };

    let found = manifest.routes.iter().find(|r| {
        if let Some(n) = name {
            r.name == n
        } else {
            method.is_some_and(|m| r.method.eq_ignore_ascii_case(m))
                && path.is_some_and(|p| r.path == p)
        }
    });

    let Some(route) = found else {
        return Ok(McpToolCallResult::err_text("Route tidak ditemukan di manifest"));
    };

    let linked_req = route
        .request_type
        .as_deref()
        .and_then(|rt| manifest.requests.iter().find(|req| req.type_name == rt));

    let payload = json!({
        "route": route,
        "request": linked_req,
    });
    let s = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    Ok(McpToolCallResult::ok_text(truncate_payload(s, max_output_bytes)))
}

#[derive(Debug, Clone, Serialize)]
struct RequestCompact<'a> {
    type_name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<&'a str>,
    field_count: usize,
}

async fn handle_list_requests(
    args: &serde_json::Map<String, Value>,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    cache: &ManifestCache,
    max_output_bytes: usize,
) -> Result<McpToolCallResult, (i64, String)> {
    let name_f = opt_str(args, "name")?;
    let model_f = opt_str(args, "model")?;
    let offset = opt_usize(args, "offset")?;
    let limit = opt_usize(args, "limit")?;

    let manifest = match cache.get_or_load(root, manifest_rel).await {
        Ok(m) => m,
        Err(e) => return Ok(McpToolCallResult::err_text(e)),
    };

    let mut filtered: Vec<&AppManifestRequest> = manifest
        .requests
        .iter()
        .filter(|r| {
            name_f.is_none_or(|n| r.type_name.contains(n))
                && model_f.is_none_or(|m| r.model.as_deref() == Some(m))
        })
        .collect();
    filtered.sort_by(|a, b| a.type_name.cmp(&b.type_name));

    let (page, meta) = paginate_slice(&filtered, offset, limit);
    let compact: Vec<RequestCompact<'_>> = page
        .into_iter()
        .map(|r| RequestCompact {
            type_name: &r.type_name,
            model: r.model.as_deref(),
            field_count: r.fields.len(),
        })
        .collect();
    let json = serialize_paginated_fit(compact, meta, max_output_bytes)?;
    Ok(McpToolCallResult::ok_text(json))
}

async fn handle_describe_request(
    args: &serde_json::Map<String, Value>,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    cache: &ManifestCache,
    max_output_bytes: usize,
) -> Result<McpToolCallResult, (i64, String)> {
    let Some(name) = opt_str(args, "name")? else {
        return Err((
            ERR_INVALID_PARAMS,
            "Parameter wajib `name` harus diisi".to_string(),
        ));
    };

    let manifest = match cache.get_or_load(root, manifest_rel).await {
        Ok(m) => m,
        Err(e) => return Ok(McpToolCallResult::err_text(e)),
    };

    let Some(req) = manifest.requests.iter().find(|r| r.type_name == name) else {
        return Ok(McpToolCallResult::err_text(format!(
            "Request '{name}' tidak ditemukan di manifest"
        )));
    };

    let fields: Vec<FieldCompact<'_>> = req
        .fields
        .iter()
        .map(|f| FieldCompact {
            name: &f.name,
            ty: &f.ty,
            required: f.required,
            rules: &f.rules,
            label: &f.label,
            description: &f.description,
        })
        .collect();
    let payload = json!({
        "type_name": req.type_name,
        "model": req.model,
        "fields": fields,
    });
    let s = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    Ok(McpToolCallResult::ok_text(truncate_payload(s, max_output_bytes)))
}

#[derive(Debug, Clone, Serialize)]
struct FieldCompact<'a> {
    name: &'a str,
    ty: &'a str,
    required: bool,
    #[serde(skip_serializing_if = "str::is_empty")]
    rules: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    label: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    description: &'a str,
}

#[derive(Debug, Clone, Serialize)]
struct SlotCompact<'a> {
    id: &'a str,
    kind: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    description: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    example: &'a str,
    #[serde(skip_serializing_if = "<[AppManifestInput]>::is_empty")]
    inputs: &'a [AppManifestInput],
}

async fn handle_list_slots(
    args: &serde_json::Map<String, Value>,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    cache: &ManifestCache,
    max_output_bytes: usize,
) -> Result<McpToolCallResult, (i64, String)> {
    let kind_f = opt_str(args, "kind")?;
    if let Some(k) = kind_f {
        if !matches!(k, "component" | "view_composer" | "action") {
            return Err((
                ERR_INVALID_PARAMS,
                format!("Parameter `kind` tidak valid: '{k}'"),
            ));
        }
    }
    let q_f = opt_str(args, "q")?.map(|s| s.to_ascii_lowercase());
    let offset = opt_usize(args, "offset")?;
    let limit = opt_usize(args, "limit")?;

    let manifest = match cache.get_or_load(root, manifest_rel).await {
        Ok(m) => m,
        Err(e) => return Ok(McpToolCallResult::err_text(e)),
    };

    let mut filtered: Vec<&AppManifestSlot> = manifest
        .slots
        .iter()
        .filter(|s| {
            kind_f.is_none_or(|k| s.kind == k)
                && q_f.as_ref().is_none_or(|q| {
                    s.id.to_ascii_lowercase().contains(q)
                        || s.description.to_ascii_lowercase().contains(q)
                })
        })
        .collect();
    filtered.sort_by(|a, b| (&a.kind, &a.id).cmp(&(&b.kind, &b.id)));

    let (page, meta) = paginate_slice(&filtered, offset, limit);
    let compact: Vec<SlotCompact<'_>> = page
        .into_iter()
        .map(|s| SlotCompact {
            id: &s.id,
            kind: &s.kind,
            description: &s.description,
            example: &s.example,
            inputs: &s.inputs,
        })
        .collect();
    let json = serialize_paginated_fit(compact, meta, max_output_bytes)?;
    Ok(McpToolCallResult::ok_text(json))
}

async fn handle_doctor(
    args: &serde_json::Map<String, Value>,
    root: &SafeProjectRoot,
    manifest_rel: &str,
    max_output_bytes: usize,
) -> Result<McpToolCallResult, (i64, String)> {
    let checks_csv = opt_str(args, "checks")?;
    let strict = opt_bool(args, "strict")?.unwrap_or(false);
    let offset = opt_usize(args, "offset")?;
    let limit = opt_usize(args, "limit")?;

    let skip = if let Some(csv) = checks_csv {
        let wanted: HashSet<String> = csv
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        for w in &wanted {
            if !VALID_CHECKS.contains(&w.as_str()) {
                return Err((
                    ERR_INVALID_PARAMS,
                    format!("Check '{w}' tidak valid; pilihan: {}", VALID_CHECKS.join(", ")),
                ));
            }
        }
        VALID_CHECKS
            .iter()
            .filter(|c| !wanted.contains(**c))
            .map(|c| (*c).to_string())
            .collect()
    } else {
        Vec::new()
    };

    let opts = DoctorOptions {
        path: root.root().to_path_buf(),
        strict,
        skip,
        manifest: manifest_rel.to_string(),
        ..DoctorOptions::default()
    };
    let report = tokio::task::spawn_blocking(move || run_doctor(&opts))
        .await
        .map_err(|e| (-32603, format!("Task doctor gagal: {e}")))?
        .map_err(|e| (-32603, e.to_string()))?;

    let (page, meta) = paginate_slice(&report.diagnostics, offset, limit);
    let mut current_items = page;
    let mut current_meta = meta;
    loop {
        let payload = json!({
            "kind": report.kind,
            "schema_version": report.schema_version,
            "summary": report.summary,
            "strict": strict,
            "diagnostics": current_items,
            "pagination": current_meta,
        });
        let s = serde_json::to_string(&payload)
            .map_err(|e| (-32603, format!("Serialisasi doctor gagal: {e}")))?;
        if s.len() <= max_output_bytes || current_items.len() <= 1 {
            return Ok(McpToolCallResult::ok_text(if s.len() <= max_output_bytes {
                s
            } else {
                truncate_payload(s, max_output_bytes)
            }));
        }
        current_items.pop();
        current_meta.returned_items = current_items.len();
        current_meta.truncated = true;
        current_meta.next_offset = Some(current_meta.offset + current_items.len());
    }
}

fn render_manifest_summary_md(m: &AppManifest) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Pakem Manifest Summary (v{}, pakem {})",
        m.schema_version, m.pakem_version
    );
    let _ = writeln!(out, "\n## Routes ({})", m.routes.len());
    for r in &m.routes {
        let auth = if r.auth.is_empty() { "-" } else { &r.auth };
        let req = r.request_type.as_deref().unwrap_or("-");
        let _ = writeln!(
            out,
            "- {} `{}` -> `{}::{}` [auth: `{}`, req: `{}`]",
            r.method, r.path, r.controller, r.handler, auth, req
        );
    }
    let _ = writeln!(out, "\n## Requests ({})", m.requests.len());
    for req in &m.requests {
        let fields: Vec<String> = req
            .fields
            .iter()
            .map(|f| format!("{}{}:{}", f.name, if f.required { "*" } else { "" }, f.ty))
            .collect();
        let _ = writeln!(out, "- `{}`: {}", req.type_name, fields.join(", "));
    }
    let _ = writeln!(out, "\n## Slots ({})", m.slots.len());
    for s in &m.slots {
        let _ = writeln!(out, "- `[{}]` `{}`: {}", s.kind, s.id, s.description);
    }
    out
}

fn fit_manifest_json(m: &Arc<AppManifest>, max_output_bytes: usize) -> Result<String, String> {
    let full = serde_json::to_string(m.as_ref())
        .map_err(|e| format!("Gagal serialisasi manifest JSON: {e}"))?;
    if full.len() <= max_output_bytes {
        return Ok(full);
    }
    let mut trimmed = (**m).clone();
    while serde_json::to_string(&trimmed)
        .map(|s| s.len() > max_output_bytes)
        .unwrap_or(false)
    {
        if !trimmed.slots.is_empty() {
            trimmed.slots.pop();
        } else if !trimmed.requests.is_empty() {
            trimmed.requests.pop();
        } else if !trimmed.routes.is_empty() {
            trimmed.routes.pop();
        } else {
            break;
        }
    }
    serde_json::to_string(&trimmed).map_err(|e| format!("Gagal serialisasi manifest JSON: {e}"))
}
