use opentelemetry::global;
use opentelemetry_otlp::{SpanExporter, WithExportConfig};
use opentelemetry_sdk::{
    Resource,
    propagation::TraceContextPropagator,
    trace::{Sampler, SdkTracerProvider},
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

pub fn init_tracing() -> SdkTracerProvider {
    // 1. Set up propagator first
    global::set_text_map_propagator(TraceContextPropagator::new());

    // 2. Create the OTLP gRPC exporter pointing to your dashboard
    let exporter = SpanExporter::builder()
        .with_tonic()
        .with_endpoint("http://localhost:4317")
        .build()
        .expect("Failed to create OTLP exporter");

    // 3. Build the TracerProvider with your service name and always-on sampling
    let provider = SdkTracerProvider::builder()
        .with_batch_exporter(exporter)
        .with_resource(Resource::builder().with_service_name("workers").build())
        .with_sampler(Sampler::AlwaysOn) // Ensure all spans are captured
        .build();

    // 4. Set the global tracer provider so OtelAxumLayer can use it
    global::set_tracer_provider(provider.clone());

    // 5. Create the tracing -> OpenTelemetry bridge layer using the global provider
    let tracer = global::tracer("workers");
    let otel_layer = tracing_opentelemetry::layer().with_tracer(tracer);

    // 6. Combine console output + OpenTelemetry export
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                "apalis=info,apalis_core=info,agentic_pipeline=debug,rig=debug,worker=debug".into()
            }),
        )
        .with(otel_layer)
        .init();

    provider
}
