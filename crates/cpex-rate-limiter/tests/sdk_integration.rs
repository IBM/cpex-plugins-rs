use std::{sync::Arc, time::Duration};

use cpex::{
    PolicyEngine,
    praxis_policy::prelude::{
        CmfHook, ContentPart, Extensions, HookHandler, Message, MessagePayload, PluginConfig,
        PluginContext, PluginResult, Role, ToolCall,
    },
    praxis_policy_core::cmf::constants::HOOK_CMF_TOOL_PRE_INVOKE,
    praxis_policy_core::{config::PolicyConfig, plugin::OnError},
};
use cpex_rate_limiter::{
    KIND, RateLimiterFactory, RateLimiterPlugin,
    rate::{EvaluationError, Limit, MemoryCounter, RateCounter},
};
use serde_json::{Value, json};

fn plugin() -> RateLimiterPlugin {
    binding(
        "rate-limit",
        json!({"per_tool": 1, "window_secs": 60}),
        Arc::new(MemoryCounter::default()),
    )
}

fn binding(name: &str, config: Value, counter: Arc<dyn RateCounter>) -> RateLimiterPlugin {
    RateLimiterPlugin::new(plugin_config(name, config), counter).unwrap()
}

fn plugin_config(name: &str, config: Value) -> PluginConfig {
    PluginConfig {
        name: name.into(),
        kind: KIND.into(),
        hooks: vec![HOOK_CMF_TOOL_PRE_INVOKE.into()],
        config: Some(config),
        ..PluginConfig::default()
    }
}

fn payload(names: &[&str]) -> MessagePayload {
    MessagePayload {
        message: Message::with_content(
            Role::Assistant,
            names
                .iter()
                .enumerate()
                .map(|(index, name)| ContentPart::ToolCall {
                    content: ToolCall {
                        tool_call_id: index.to_string(),
                        name: (*name).into(),
                        arguments: Default::default(),
                        namespace: None,
                    },
                })
                .collect(),
        ),
    }
}

fn extensions(tenant: &str, user: &str, policy_tool_name: &str) -> Extensions {
    serde_json::from_value(json!({
        "security": {"subject": {"id": user, "claims": {"tenant": tenant}}},
        "custom": {"policy_tool_name": policy_tool_name}
    }))
    .unwrap()
}

async fn call(
    plugin: &RateLimiterPlugin,
    tenant: &str,
    user: &str,
    tool: &str,
) -> PluginResult<MessagePayload> {
    plugin
        .handle(
            &payload(&[tool]),
            &extensions(tenant, user, ""),
            &mut PluginContext::default(),
        )
        .await
}

#[tokio::test(start_paused = true)]
async fn rate_limits_reset_and_isolate_tenants_users_and_tools() {
    let plugin = binding(
        "rate-limit",
        json!({"per_user": 1, "per_tool": 2, "per_tenant": 3, "window_secs": 10}),
        Arc::new(MemoryCounter::default()),
    );
    assert!(call(&plugin, "t", "u", "f").await.continue_processing);
    assert!(call(&plugin, "t", "u", "g").await.is_denied());
    assert!(call(&plugin, "t", "v", "f").await.continue_processing);
    assert!(call(&plugin, "t", "w", "f").await.is_denied());
    assert!(call(&plugin, "t", "w", "g").await.continue_processing);
    assert!(call(&plugin, "t", "x", "h").await.is_denied());
    assert!(call(&plugin, "other", "u", "f").await.continue_processing);
    tokio::time::advance(Duration::from_secs(10)).await;
    assert!(call(&plugin, "t", "u", "f").await.continue_processing);
}

#[tokio::test]
async fn rate_limits_are_isolated_by_binding_id() {
    let counter = Arc::new(MemoryCounter::default());
    let config = json!({"per_tenant": 1, "window_secs": 60});
    let first = binding("binding-a", config.clone(), counter.clone());
    let second = binding("binding-b", config, counter);
    for plugin in [&first, &second] {
        assert!(call(plugin, "t", "u", "f").await.continue_processing);
        assert!(call(plugin, "t", "u", "f").await.is_denied());
    }
}

#[tokio::test]
async fn tool_calls_require_a_tenant() {
    let result = plugin()
        .handle(
            &payload(&["search"]),
            &Extensions::default(),
            &mut PluginContext::default(),
        )
        .await;
    let violation = result.violation.unwrap();
    assert_eq!(violation.code, "TENANT_REQUIRED");
    assert_eq!(violation.proto_error_code, Some(-32000));
}

#[tokio::test]
async fn rejects_batches_before_consuming_quota() {
    let plugin = plugin();
    let extensions = extensions("tenant-1", "user-1", "");
    let mut context = PluginContext::default();
    let batch = plugin
        .handle(&payload(&["search", "list"]), &extensions, &mut context)
        .await;
    assert_eq!(
        batch.violation.and_then(|v| v.proto_error_code),
        Some(-32602)
    );
    let single = plugin
        .handle(&payload(&["search"]), &extensions, &mut context)
        .await;
    assert!(single.continue_processing);
}

#[tokio::test]
async fn prefers_the_policy_tool_name_and_falls_back_to_the_raw_name() {
    let plugin = plugin();
    let payload = payload(&["search"]);
    let mut context = PluginContext::default();
    for policy_name in ["docs-search", "files-search", ""] {
        let extensions = extensions("tenant-1", "user-1", policy_name);
        let first = plugin.handle(&payload, &extensions, &mut context).await;
        assert!(first.continue_processing, "policy name: {policy_name:?}");
        let second = plugin.handle(&payload, &extensions, &mut context).await;
        assert_eq!(second.violation.unwrap().proto_error_code, Some(-32000));
    }
}

struct BrokenCounter;

#[async_trait::async_trait]
impl RateCounter for BrokenCounter {
    async fn consume(&self, _: &[Limit]) -> Result<bool, EvaluationError> {
        Err(EvaluationError)
    }
}

#[tokio::test]
async fn rate_counter_error_is_separate_from_limit_denial() {
    let plugin = binding(
        "rate-limit",
        json!({"per_tenant": 1, "window_secs": 60}),
        Arc::new(BrokenCounter),
    );
    let unavailable = call(&plugin, "t", "u", "f").await.violation.unwrap();
    assert_eq!(unavailable.code, "RATE_LIMIT_UNAVAILABLE");
    assert_eq!(unavailable.proto_error_code, Some(-32603));
}

#[tokio::test]
async fn an_optional_limiter_can_ignore_evaluation_errors() {
    let mut config = plugin_config("rate-limit", json!({"per_tool": 1, "window_secs": 60}));
    config.on_error = OnError::Ignore;
    let unavailable = RateLimiterPlugin::new(config.clone(), Arc::new(BrokenCounter)).unwrap();
    assert!(call(&unavailable, "t", "u", "f").await.continue_processing);

    let available = RateLimiterPlugin::new(config, Arc::new(MemoryCounter::default())).unwrap();
    assert!(call(&available, "t", "u", "f").await.continue_processing);
    assert!(call(&available, "t", "u", "f").await.is_denied());
}

#[tokio::test]
async fn rate_counter_error_can_fail_open_without_hiding_other_controls() {
    let hook = HOOK_CMF_TOOL_PRE_INVOKE;
    let engine = PolicyEngine::default();
    engine.register_factory(
        KIND,
        Box::new(RateLimiterFactory::with_failure_mode(
            Arc::new(BrokenCounter),
            true,
        )),
    );
    engine.register_factory(
        "validator/second-limiter",
        Box::new(RateLimiterFactory::new(Arc::new(MemoryCounter::default()))),
    );
    let config: PolicyConfig = serde_json::from_value(json!({
        "engine_settings": {"dispatch": "hooks"},
        "plugins": [
            {"name": "first", "kind": KIND, "hooks": [hook], "priority": 0,
             "capabilities": ["read_claims"], "config": {"per_tool": 1, "window_secs": 60}},
            {"name": "second", "kind": "validator/second-limiter", "hooks": [hook],
             "priority": 1, "capabilities": ["read_claims"],
             "config": {"per_tool": 1, "window_secs": 60}}
        ]
    }))
    .unwrap();
    engine.load_config(config).unwrap();
    engine.initialize().await.unwrap();

    let (first, _) = engine
        .invoke_named::<CmfHook>(hook, payload(&["search"]), extensions("t", "u", ""), None)
        .await;
    assert!(first.continue_processing, "{:?}", first.violation);
    assert_eq!(
        first.context_table.global_state.get("policy_bypassed"),
        Some(&Value::Bool(true))
    );
    let (second, _) = engine
        .invoke_named::<CmfHook>(hook, payload(&["search"]), extensions("t", "u", ""), None)
        .await;
    let denied = second.violation.unwrap();
    assert_eq!(denied.code, "RATE_LIMITED");
    assert_eq!(denied.plugin_name.as_deref(), Some("second"));
}
