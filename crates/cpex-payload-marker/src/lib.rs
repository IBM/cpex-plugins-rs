use cpex::cpex_core::{
    cmf::{CmfHook, ContentPart, MessagePayload},
    context::PluginContext,
    hooks::{Extensions, HookHandler, PluginResult},
    plugin::{Plugin, PluginConfig, PluginMode},
};

pub struct PayloadMarkerPlugin {
    config: PluginConfig,
}

impl PayloadMarkerPlugin {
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

impl Plugin for PayloadMarkerPlugin {
    fn config(&self) -> &PluginConfig {
        &self.config
    }
}

impl HookHandler<CmfHook> for PayloadMarkerPlugin {
    async fn handle(
        &self,
        payload: &MessagePayload,
        _extensions: &Extensions,
        _ctx: &mut PluginContext,
    ) -> PluginResult<MessagePayload> {
        let mut modified = payload.clone();
        modified.message.content.push(ContentPart::Text {
            text: format!("[cpex:{}]", self.config.name),
        });

        PluginResult::modify_payload(modified)
    }
}
