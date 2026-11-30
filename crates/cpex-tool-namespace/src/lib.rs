use std::sync::Arc;

use cpex::{
    PluginFactory, PluginInstance,
    praxis_policy::prelude::{
        AnyHookHandler, CmfHook, ContentPart, Extensions, HookHandler, MessagePayload, Plugin,
        PluginConfig, PluginContext, PluginError, PluginMode, PluginResult, TypedHandlerAdapter,
    },
};

pub struct ToolNamespacePlugin {
    config: PluginConfig,
}

impl ToolNamespacePlugin {
    pub const CMF_HOOKS: [&'static str; 8] = [
        "cmf.tool_pre_invoke",
        "cmf.tool_post_invoke",
        "cmf.llm_input",
        "cmf.llm_output",
        "cmf.prompt_pre_fetch",
        "cmf.prompt_post_fetch",
        "cmf.resource_pre_fetch",
        "cmf.resource_post_fetch",
    ];

    pub fn default_config(name: impl Into<String>) -> PluginConfig {
        PluginConfig {
            name: name.into(),
            kind: "builtin".into(),
            hooks: Self::CMF_HOOKS
                .iter()
                .map(|hook| hook.to_string())
                .collect(),
            mode: PluginMode::Transform,
            ..Default::default()
        }
    }

    pub fn new(config: PluginConfig) -> Self {
        Self { config }
    }
}

impl Plugin for ToolNamespacePlugin {
    fn config(&self) -> &PluginConfig {
        &self.config
    }
}

impl HookHandler<CmfHook> for ToolNamespacePlugin {
    async fn handle(
        &self,
        payload: &MessagePayload,
        _extensions: &Extensions,
        _ctx: &mut PluginContext,
    ) -> PluginResult<MessagePayload> {
        let mut modified = payload.clone();
        for part in &mut modified.message.content {
            if let ContentPart::ToolCall { content } = part {
                content.namespace.get_or_insert_with(|| "cpex".into());
            }
        }

        PluginResult::modify_payload(modified)
    }
}

pub const KIND: &str = "contextforge/tool-namespace";

pub struct ToolNamespaceFactory;

impl PluginFactory for ToolNamespaceFactory {
    fn create(&self, config: &PluginConfig) -> Result<PluginInstance, Box<PluginError>> {
        let core = Arc::new(ToolNamespacePlugin::new(config.clone()));
        let handlers = config
            .hooks
            .iter()
            .filter_map(|hook| handler_for_hook(hook, Arc::clone(&core)))
            .collect();

        Ok(PluginInstance {
            plugin: core,
            handlers,
        })
    }
}

fn handler_for_hook(
    hook: &str,
    core: Arc<ToolNamespacePlugin>,
) -> Option<(&'static str, Arc<dyn AnyHookHandler>)> {
    let hook_name: &'static str = Box::leak(hook.to_owned().into_boxed_str());
    let adapter: Arc<dyn AnyHookHandler> = Arc::new(TypedHandlerAdapter::<CmfHook, _>::new(core));
    Some((hook_name, adapter))
}
