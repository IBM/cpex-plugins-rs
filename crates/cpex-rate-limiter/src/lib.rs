use std::sync::Arc;

use cpex::{
    PluginFactory, PluginInstance,
    praxis_policy::prelude::{
        CmfHook, ContentPart, Extensions, HookHandler, MessagePayload, Plugin, PluginConfig,
        PluginContext, PluginError, PluginResult, PluginViolation, TypedHandlerAdapter,
    },
    praxis_policy_core::{cmf::constants::HOOK_CMF_TOOL_PRE_INVOKE, plugin::OnError},
};

pub mod rate;
use rate::{Context, Decision, RateCounter, RateLimiter};

const TENANT_CLAIM: &str = "tenant";
const POLICY_TOOL_NAME: &str = "policy_tool_name";

pub const KIND: &str = "validator/rate-limiter";

/// Boolean in a sequential pipeline's global context when enforcement fails open.
pub const POLICY_BYPASSED_KEY: &str = "policy_bypassed";

/// Rate limiter for a single tool invocation. The host supplies the resolved
/// tenant in the subject's `tenant` claim, visible with `read_claims`.
/// It can also supply `policy_tool_name` in the custom extensions.
pub struct RateLimiterFactory {
    counter: Arc<dyn RateCounter>,
    fail_open: bool,
}

impl RateLimiterFactory {
    /// Uses the supplied in-memory or Redis counter for all created instances.
    pub fn new(counter: Arc<dyn RateCounter>) -> Self {
        Self::with_failure_mode(counter, false)
    }

    /// Selects whether a counter error allows the call to continue.
    pub fn with_failure_mode(counter: Arc<dyn RateCounter>, fail_open: bool) -> Self {
        Self { counter, fail_open }
    }
}

impl PluginFactory for RateLimiterFactory {
    fn create(&self, config: &PluginConfig) -> Result<PluginInstance, Box<PluginError>> {
        let plugin = Arc::new(RateLimiterPlugin::with_failure_mode(
            config.clone(),
            self.counter.clone(),
            self.fail_open,
        )?);
        let handler = Arc::new(TypedHandlerAdapter::<CmfHook, _>::new(plugin.clone()));
        Ok(PluginInstance {
            plugin,
            handlers: vec![(HOOK_CMF_TOOL_PRE_INVOKE, handler)],
        })
    }
}

pub struct RateLimiterPlugin {
    config: PluginConfig,
    limiter: RateLimiter,
}

impl RateLimiterPlugin {
    pub fn new(
        config: PluginConfig,
        counter: Arc<dyn RateCounter>,
    ) -> Result<Self, Box<PluginError>> {
        Self::with_failure_mode(config, counter, false)
    }

    fn with_failure_mode(
        config: PluginConfig,
        counter: Arc<dyn RateCounter>,
        fail_open: bool,
    ) -> Result<Self, Box<PluginError>> {
        if config.hooks != [HOOK_CMF_TOOL_PRE_INVOKE] {
            return Err(Box::new(PluginError::Config {
                message: format!(
                    "rate limiter requires exactly one hook: {HOOK_CMF_TOOL_PRE_INVOKE}"
                ),
            }));
        }
        let settings = config.config.as_ref().ok_or_else(|| {
            Box::new(PluginError::Config {
                message: "rate limiter requires a config block".into(),
            })
        })?;
        let limiter = RateLimiter::new(settings, counter, config.name.clone(), fail_open)
            .map_err(|message| Box::new(PluginError::Config { message }))?;
        Ok(Self { config, limiter })
    }
}

impl Plugin for RateLimiterPlugin {
    fn config(&self) -> &PluginConfig {
        &self.config
    }
}

impl HookHandler<CmfHook> for RateLimiterPlugin {
    async fn handle(
        &self,
        payload: &MessagePayload,
        extensions: &Extensions,
        ctx: &mut PluginContext,
    ) -> PluginResult<MessagePayload> {
        let subject = extensions
            .security
            .as_ref()
            .and_then(|security| security.subject.as_ref());
        let Some(tenant) = subject
            .and_then(|subject| subject.claims.get(TENANT_CLAIM))
            .and_then(serde_json::Value::as_str)
            .filter(|tenant| !tenant.is_empty() && tenant.len() <= 256)
        else {
            return PluginResult::deny(
                PluginViolation::new("TENANT_REQUIRED", "Unauthorized")
                    .with_proto_error_code(-32000),
            );
        };
        let user = subject
            .and_then(|s| s.id.as_deref())
            .filter(|user| user.len() <= 256)
            .unwrap_or("");

        let mut calls = payload
            .message
            .content
            .iter()
            .filter_map(|part| match part {
                ContentPart::ToolCall { content } => Some(content),
                _ => None,
            });
        let call = match (calls.next(), calls.next()) {
            (Some(call), None) if !call.name.is_empty() => call,
            _ => {
                return PluginResult::deny(
                    PluginViolation::new("INVALID_TOOL_CALL", "Expected one named tool call")
                        .with_proto_error_code(-32602),
                );
            }
        };

        let tool = extensions
            .custom
            .as_ref()
            .and_then(|custom| custom.get(POLICY_TOOL_NAME))
            .and_then(serde_json::Value::as_str)
            .filter(|name| !name.is_empty())
            .unwrap_or(&call.name);
        let context = Context {
            tenant,
            user,
            tool,
            caller_auth: None,
            context_headers: None,
            post_response: None,
        };
        match self.limiter.evaluate(&context).await {
            Ok(Decision::Deny) => PluginResult::deny(
                PluginViolation::new("RATE_LIMITED", "Blocked by tool controls")
                    .with_proto_error_code(-32000),
            ),
            Ok(Decision::Bypass) => {
                ctx.set_global(POLICY_BYPASSED_KEY, true.into());
                PluginResult::allow()
            }
            Ok(_) => PluginResult::allow(),
            Err(_) if self.config.on_error == OnError::Ignore => PluginResult::allow(),
            Err(_) => PluginResult::deny(
                PluginViolation::new(
                    "RATE_LIMIT_UNAVAILABLE",
                    "Required tool control could not complete",
                )
                .with_proto_error_code(-32603),
            ),
        }
    }
}
