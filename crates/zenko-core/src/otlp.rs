//! Zero-Dependency OpenTelemetry OTLP/HTTP JSON Trace Collector & W3C `traceparent` Generator.
//!
//! Emits Proto3-JSON compliant `resourceSpans[].scopeSpans[].spans[]` payloads directly
//! accepted by Jaeger, Grafana Tempo, OpenTelemetry Collector, Phoenix, and Langfuse with
//! zero external `opentelemetry-*` crates and zero `.unwrap()` in production.

use crate::constants::{
    OTLP_DEFAULT_SERVICE_NAME, OTLP_MAX_BUFFERED_SPANS, OTLP_SCOPE_NAME,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OtelAttrValue {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

impl OtelAttrValue {
    fn to_otlp_any_value(&self) -> Value {
        match self {
            Self::Str(s) => json!({ "stringValue": s }),
            Self::Int(i) => json!({ "intValue": i.to_string() }),
            Self::Float(f) => json!({ "doubleValue": f }),
            Self::Bool(b) => json!({ "boolValue": b }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum OtelStatusCode {
    Unset = 0,
    Ok = 1,
    Error = 2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OtelSpan {
    pub trace_id: String,
    pub span_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_span_id: Option<String>,
    pub name: String,
    pub start_time_unix_nano: u64,
    pub end_time_unix_nano: u64,
    #[serde(default)]
    pub attributes: BTreeMap<String, OtelAttrValue>,
    pub status_code: OtelStatusCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
}

impl OtelSpan {
    pub fn to_otlp_json(&self) -> Value {
        let attrs: Vec<Value> = self
            .attributes
            .iter()
            .map(|(k, v)| json!({ "key": k, "value": v.to_otlp_any_value() }))
            .collect();
        let mut status = serde_json::Map::new();
        status.insert("code".into(), json!(self.status_code as u8));
        if let Some(ref msg) = self.status_message
            && !msg.is_empty()
        {
            status.insert("message".into(), json!(msg));
        }
        let mut obj = serde_json::Map::new();
        obj.insert("traceId".into(), json!(self.trace_id));
        obj.insert("spanId".into(), json!(self.span_id));
        if let Some(ref parent) = self.parent_span_id
            && !parent.is_empty()
        {
            obj.insert("parentSpanId".into(), json!(parent));
        }
        obj.insert("name".into(), json!(self.name));
        obj.insert("kind".into(), json!(1)); // SPAN_KIND_INTERNAL
        obj.insert(
            "startTimeUnixNano".into(),
            json!(self.start_time_unix_nano.to_string()),
        );
        obj.insert(
            "endTimeUnixNano".into(),
            json!(self.end_time_unix_nano.to_string()),
        );
        obj.insert("attributes".into(), Value::Array(attrs));
        obj.insert("status".into(), Value::Object(status));
        Value::Object(obj)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtlpCollectorStats {
    pub service_name: String,
    pub trace_id: String,
    pub buffered_spans: usize,
    pub total_recorded: u64,
    pub total_exported: u64,
    pub endpoint_configured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtlpFlushReport {
    pub ok: bool,
    pub exported_spans: usize,
    pub endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Formats a W3C Trace Context `traceparent` header (`00-<32hex-trace-id>-<16hex-span-id>-01`).
pub fn format_w3c_traceparent(trace_id: &str, span_id: &str) -> String {
    format!("00-{trace_id}-{span_id}-01")
}

#[inline]
pub fn now_unix_nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn derive_hex_id(seed: &str, hex_len: usize) -> String {
    let full = hex::encode(Sha256::digest(seed.as_bytes()));
    full[..hex_len.min(full.len())].to_string()
}

pub struct OtlpTraceCollector {
    service_name: String,
    service_version: String,
    session_trace_id: String,
    span_seq: AtomicU64,
    total_recorded: AtomicU64,
    total_exported: AtomicU64,
    spans: Mutex<VecDeque<OtelSpan>>,
}

impl OtlpTraceCollector {
    pub fn new(service_name: &str, service_version: &str) -> Self {
        let svc = match service_name.trim().is_empty() {
            true => OTLP_DEFAULT_SERVICE_NAME.to_string(),
            false => service_name.trim().to_string(),
        };
        let nanos = now_unix_nanos();
        let trace_id = derive_hex_id(&format!("zenko-trace|{svc}|{nanos}|{}", std::process::id()), 32);
        Self {
            service_name: svc,
            service_version: service_version.to_string(),
            session_trace_id: trace_id,
            span_seq: AtomicU64::new(0),
            total_recorded: AtomicU64::new(0),
            total_exported: AtomicU64::new(0),
            spans: Mutex::new(VecDeque::with_capacity(64)),
        }
    }

    pub fn trace_id(&self) -> &str {
        &self.session_trace_id
    }

    pub fn next_span_id(&self, span_name: &str) -> String {
        let seq = self.span_seq.fetch_add(1, Ordering::AcqRel).saturating_add(1);
        derive_hex_id(
            &format!("{}|{seq}|{span_name}", self.session_trace_id),
            16,
        )
    }

    pub fn w3c_traceparent_for(&self, span_name: &str) -> String {
        let span_id = self.next_span_id(span_name);
        format_w3c_traceparent(&self.session_trace_id, &span_id)
    }

    /// Records a completed span with deterministic duration clamping and bounded memory ring.
    pub fn record_span(
        &self,
        name: &str,
        duration_ms: u64,
        parent_span_id: Option<String>,
        attributes: BTreeMap<String, OtelAttrValue>,
        status_code: OtelStatusCode,
        status_message: Option<String>,
    ) -> OtelSpan {
        let end_ns = now_unix_nanos();
        let start_ns = end_ns.saturating_sub(duration_ms.saturating_mul(1_000_000));
        let span = OtelSpan {
            trace_id: self.session_trace_id.clone(),
            span_id: self.next_span_id(name),
            parent_span_id,
            name: name.to_string(),
            start_time_unix_nano: start_ns,
            end_time_unix_nano: end_ns,
            attributes,
            status_code,
            status_message,
        };
        if let Ok(mut guard) = self.spans.lock() {
            if guard.len() >= OTLP_MAX_BUFFERED_SPANS {
                guard.pop_front();
            }
            guard.push_back(span.clone());
        }
        self.total_recorded.fetch_add(1, Ordering::Relaxed);
        span
    }

    pub fn buffered_len(&self) -> usize {
        self.spans.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn stats(&self, endpoint_configured: bool) -> OtlpCollectorStats {
        OtlpCollectorStats {
            service_name: self.service_name.clone(),
            trace_id: self.session_trace_id.clone(),
            buffered_spans: self.buffered_len(),
            total_recorded: self.total_recorded.load(Ordering::Relaxed),
            total_exported: self.total_exported.load(Ordering::Relaxed),
            endpoint_configured,
        }
    }

    /// Serializes all currently buffered spans into Proto3-JSON OTLP `ExportTraceServiceRequest`.
    pub fn to_otlp_json(&self) -> Value {
        let list: Vec<Value> = self
            .spans
            .lock()
            .map(|g| g.iter().map(OtelSpan::to_otlp_json).collect())
            .unwrap_or_default();
        self.wrap_spans_json(list)
    }

    /// Snapshots buffered spans as OTLP JSON without draining yet (caller invokes `ack_exported` on HTTP 2xx).
    pub fn snapshot_export_batch(&self) -> Option<(usize, Value)> {
        let list: Vec<Value> = self
            .spans
            .lock()
            .map(|g| g.iter().map(OtelSpan::to_otlp_json).collect())
            .unwrap_or_default();
        match list.is_empty() {
            true => None,
            false => {
                let n = list.len();
                Some((n, self.wrap_spans_json(list)))
            }
        }
    }

    /// Drains the first `count` successfully exported spans and increments `total_exported`.
    pub fn ack_exported(&self, count: usize) {
        if let Ok(mut guard) = self.spans.lock() {
            let drain_n = count.min(guard.len());
            for _ in 0..drain_n {
                guard.pop_front();
            }
        }
        self.total_exported
            .fetch_add(count as u64, Ordering::Relaxed);
    }

    fn wrap_spans_json(&self, spans: Vec<Value>) -> Value {
        json!({
            "resourceSpans": [{
                "resource": {
                    "attributes": [
                        { "key": "service.name", "value": { "stringValue": &self.service_name } },
                        { "key": "service.version", "value": { "stringValue": &self.service_version } }
                    ]
                },
                "scopeSpans": [{
                    "scope": {
                        "name": OTLP_SCOPE_NAME,
                        "version": &self.service_version
                    },
                    "spans": spans
                }]
            }]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otlp_collector_emits_proto3_json_and_valid_w3c_traceparent() {
        let collector = OtlpTraceCollector::new("zenko-test", "0.1.310");
        assert_eq!(collector.trace_id().len(), 32);

        let tp = collector.w3c_traceparent_for("mcp.call");
        let parts: Vec<&str> = tp.split('-').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], "00");
        assert_eq!(parts[1].len(), 32);
        assert_eq!(parts[2].len(), 16);
        assert_eq!(parts[3], "01");

        let mut attrs = BTreeMap::new();
        attrs.insert("gen_ai.tool.name".into(), OtelAttrValue::Str("read_file".into()));
        attrs.insert("zenko.duration_ms".into(), OtelAttrValue::Int(14));
        attrs.insert("zenko.cached".into(), OtelAttrValue::Bool(true));

        collector.record_span("zenko.tool_exec", 14, None, attrs, OtelStatusCode::Ok, None);
        let (n, payload) = collector.snapshot_export_batch().expect("must have 1 span");
        assert_eq!(n, 1);

        let span = &payload["resourceSpans"][0]["scopeSpans"][0]["spans"][0];
        assert_eq!(span["name"], "zenko.tool_exec");
        assert_eq!(span["kind"], 1);
        assert_eq!(span["status"]["code"], 1);
        assert!(span["startTimeUnixNano"].is_string());
        assert!(span["endTimeUnixNano"].is_string());

        collector.ack_exported(n);
        assert_eq!(collector.buffered_len(), 0);
        assert_eq!(collector.stats(true).total_exported, 1);
    }
}
