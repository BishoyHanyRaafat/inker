use axum::Router;
use axum::http;

use opentelemetry::KeyValue;
use opentelemetry::trace::TraceContextExt;
use regex::Regex;
use reqwest::header::CONTENT_TYPE;
use std::collections::HashMap;
use tower_http::trace::OnResponse;
use tracing::info;
use tracing_opentelemetry::OpenTelemetrySpanExt;

pub fn print_routes(app: &Router) {
    let debug_str = format!("{:?}", app);

    let method_re =
        Regex::new(r#"RouteId\((\d+)\): MethodRouter\(MethodRouter \{ ([^}]+) \}\)"#).unwrap();

    let path_re = Regex::new(r#"RouteId\((\d+)\): "([^"]+)""#).unwrap();

    let mut route_methods: HashMap<String, Vec<String>> = HashMap::new();
    for cap in method_re.captures_iter(&debug_str) {
        let id = &cap[1];
        let methods_str = &cap[2];
        let methods = methods_str
            .split(',')
            .filter_map(|s| {
                let s = s.trim();
                if s.ends_with(": None") {
                    None
                } else if s.ends_with(": Route") || s.ends_with(": BoxedHandler") {
                    Some(s.split(':').next().unwrap().to_uppercase())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        route_methods.insert(id.to_string(), methods);
    }

    // Determine max path length for alignment
    let max_path_len = path_re
        .captures_iter(&debug_str)
        .map(|cap| cap[2].len())
        .max()
        .unwrap_or(0);

    // Print routes
    for cap in path_re.captures_iter(&debug_str) {
        let route_id = &cap[1];
        let path = &cap[2];

        if path.contains("/{*__private__axum_fallback}") {
            continue;
        }

        let padded_path = format!("{:<width$}", path, width = max_path_len);

        // Build the methods string
        let methods_display = if let Some(methods) = route_methods.get(route_id) {
            if methods.is_empty() {
                "FALLBACK".to_string()
            } else {
                methods.join(", ")
            }
        } else {
            "UNKNOWN".to_string()
        };

        info!(target: "http::Route", "{} [{}]", padded_path, methods_display);
    }
}

#[derive(Clone)]
pub struct OnResponseLogger;

impl<B> OnResponse<B> for OnResponseLogger
where
    B: Send + 'static,
{
    fn on_response(
        self,
        response: &http::Response<B>,
        latency: std::time::Duration,
        span: &tracing::Span,
    ) {
        let context = span.context();
        let otel_span = context.span();

        let headers = response.headers();

        // Skip body collection for SSE
        let is_sse = headers
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"));

        let status = response.status().as_u16();

        // Record response headers
        otel_span.set_attribute(KeyValue::new(
            "http.response.headers",
            format!("{:?}", headers),
        ));

        span.record("http.response.status_code", i64::from(status));
        span.record("otel.status_code", "OK");

        if is_sse {
            tracing::debug!("Skipping response body tracing for SSE");
        }

        tracing::info!(
            latency = %latency.as_millis(),
            status = %status,
            "response"
        );
    }
}
