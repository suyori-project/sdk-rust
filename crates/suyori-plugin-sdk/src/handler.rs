//! Ergonomic adapter implementing the mandatory `suyori.plugin.v1.PluginService`.

use std::collections::HashMap;
use std::future::Future;
use std::time::{SystemTime, UNIX_EPOCH};

use suyori_contracts::buffa::{EnumValue, MessageField};
use suyori_contracts::buffa_types::google::protobuf::{Struct, Timestamp};
use suyori_contracts::connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};
use suyori_contracts::suyori::common::v1::HealthState;
use suyori_contracts::suyori::plugin::v1::{
    GetManifestRequest, GetManifestResponse, GetRateLimitStatusRequest, GetRateLimitStatusResponse,
    HealthCheckRequest, HealthCheckResponse, PluginManifest, PluginService, RateLimitBucket,
    ValidateConfigRequest, ValidateConfigResponse,
};

/// Result returned by [`PluginLifecycle::health_check`].
#[derive(Debug, Clone)]
pub struct HealthReport {
    /// Current health state.
    pub state: HealthState,
    /// Concise human-readable status message.
    pub message: String,
    /// Optional non-secret diagnostic key/value pairs.
    pub details: HashMap<String, String>,
}

impl HealthReport {
    /// Construct a healthy report.
    pub fn healthy(message: impl Into<String>) -> Self {
        Self {
            state: HealthState::HEALTH_STATE_HEALTHY,
            message: message.into(),
            details: HashMap::new(),
        }
    }

    /// Construct a degraded report.
    pub fn degraded(message: impl Into<String>) -> Self {
        Self {
            state: HealthState::HEALTH_STATE_DEGRADED,
            message: message.into(),
            details: HashMap::new(),
        }
    }

    /// Construct an unhealthy report.
    pub fn unhealthy(message: impl Into<String>) -> Self {
        Self {
            state: HealthState::HEALTH_STATE_UNHEALTHY,
            message: message.into(),
            details: HashMap::new(),
        }
    }

    /// Attach a non-secret diagnostic detail entry.
    pub fn with_detail(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.details.insert(key.into(), value.into());
        self
    }
}

/// Result returned by [`PluginLifecycle::validate_config`].
#[derive(Debug, Clone, Default)]
pub struct ConfigValidation {
    /// Validation errors (empty means valid).
    pub errors: Vec<String>,
    /// Non-fatal warnings surfaced in startup diagnostics.
    pub warnings: Vec<String>,
}

impl ConfigValidation {
    /// Return a valid configuration result with no warnings.
    pub fn ok() -> Self {
        Self::default()
    }

    /// Add a validation error.
    pub fn with_error(mut self, error: impl Into<String>) -> Self {
        self.errors.push(error.into());
        self
    }

    /// Add a non-fatal warning.
    pub fn with_warning(mut self, warning: impl Into<String>) -> Self {
        self.warnings.push(warning.into());
        self
    }
}

/// Simplified lifecycle trait implemented by plugin authors.
///
/// Wrap your implementation with [`LifecycleService::new`] and register it via
/// [`crate::PluginServer`] or `PluginServiceExt::register`.
pub trait PluginLifecycle: Send + Sync + 'static {
    /// Return the static validated plugin manifest.
    fn manifest(&self) -> &PluginManifest;

    /// Check live upstream reachability and plugin health.
    fn health_check(&self) -> impl Future<Output = HealthReport> + Send;

    /// Validate plugin-specific declarative configuration passed from core.
    fn validate_config(
        &self,
        _config: Option<&Struct>,
    ) -> impl Future<Output = ConfigValidation> + Send {
        async { ConfigValidation::ok() }
    }

    /// Report current provider rate-limit budgets.
    fn rate_limits(&self) -> impl Future<Output = Vec<RateLimitBucket>> + Send {
        async { Vec::new() }
    }
}

/// ConnectRPC `PluginService` implementation delegating to a [`PluginLifecycle`].
#[derive(Debug)]
pub struct LifecycleService<H> {
    handler: H,
}

impl<H: PluginLifecycle> LifecycleService<H> {
    /// Wrap a [`PluginLifecycle`] handler as a ConnectRPC `PluginService`.
    pub fn new(handler: H) -> Self {
        Self { handler }
    }

    /// Access the wrapped lifecycle handler.
    pub fn inner(&self) -> &H {
        &self.handler
    }
}

impl<H: PluginLifecycle> PluginService for LifecycleService<H> {
    fn get_manifest<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, GetManifestRequest>,
    ) -> impl Future<
        Output = ServiceResult<
            impl suyori_contracts::connectrpc::Encodable<GetManifestResponse> + Send + use<'a, H>,
        >,
    > + Send {
        let manifest = self.handler.manifest().clone();
        async move {
            Ok(Response::new(GetManifestResponse {
                manifest: MessageField::some(manifest),
                ..Default::default()
            }))
        }
    }

    async fn health_check<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, HealthCheckRequest>,
    ) -> ServiceResult<
        impl suyori_contracts::connectrpc::Encodable<HealthCheckResponse> + Send + use<'a, H>,
    > {
        let report = self.handler.health_check().await;
        Ok(Response::new(HealthCheckResponse {
            state: EnumValue::from(report.state),
            message: report.message,
            checked_at: MessageField::some(now_timestamp()),
            details: report.details.into_iter().collect(),
            ..Default::default()
        }))
    }

    fn validate_config<'a>(
        &'a self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, ValidateConfigRequest>,
    ) -> impl Future<
        Output = ServiceResult<
            impl suyori_contracts::connectrpc::Encodable<ValidateConfigResponse> + Send + use<'a, H>,
        >,
    > + Send {
        let owned = request.to_owned_message();
        async move {
            let validation = self.handler.validate_config(owned.config.as_option()).await;
            Ok(Response::new(ValidateConfigResponse {
                valid: validation.errors.is_empty(),
                errors: validation.errors,
                warnings: validation.warnings,
                ..Default::default()
            }))
        }
    }

    async fn get_rate_limit_status<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, GetRateLimitStatusRequest>,
    ) -> ServiceResult<
        impl suyori_contracts::connectrpc::Encodable<GetRateLimitStatusResponse> + Send + use<'a, H>,
    > {
        let buckets = self.handler.rate_limits().await;
        Ok(Response::new(GetRateLimitStatusResponse {
            buckets,
            ..Default::default()
        }))
    }
}

/// Current UTC time encoded as a Protobuf `Timestamp`.
pub fn now_timestamp() -> Timestamp {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Timestamp {
        seconds: i64::try_from(dur.as_secs()).unwrap_or(i64::MAX),
        nanos: i32::try_from(dur.subsec_nanos()).unwrap_or(0),
        ..Default::default()
    }
}
