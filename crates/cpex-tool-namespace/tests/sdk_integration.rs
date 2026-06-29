use cpex::cpex_core::{
    cmf::{CmfHook, ContentPart, Message, MessagePayload, Role, ToolCall},
    hooks::{Extensions, HookHandler},
    plugin::{Plugin, PluginMode},
};
use cpex_tool_namespace::ToolNamespacePlugin;
use futures::executor::block_on;

fn assert_cpex_cmf_plugin<T>()
where
    T: Plugin + HookHandler<CmfHook>,
{
}

#[test]
fn plugin_implements_cpex_plugin_and_cmf_hook_contract() {
    assert_cpex_cmf_plugin::<ToolNamespacePlugin>();

    let config = ToolNamespacePlugin::default_config("tool-namespace");
    let plugin = ToolNamespacePlugin::new(config.clone());

    assert_eq!(plugin.config().name, "tool-namespace");
    assert_eq!(plugin.config().kind, "builtin");
    assert_eq!(plugin.config().mode, PluginMode::Transform);
    assert_eq!(plugin.config().hooks, ToolNamespacePlugin::CMF_HOOKS);
    assert_eq!(plugin.config().hooks, config.hooks);
}

#[test]
fn fills_missing_tool_call_namespace() {
    let plugin = ToolNamespacePlugin::new(ToolNamespacePlugin::default_config("tool-namespace"));
    let payload = MessagePayload {
        message: Message {
            schema_version: "2.0".into(),
            role: Role::Assistant,
            content: vec![ContentPart::ToolCall {
                content: ToolCall {
                    tool_call_id: "call-1".into(),
                    name: "search".into(),
                    arguments: Default::default(),
                    namespace: None,
                },
            }],
            channel: None,
        },
    };
    let mut context = cpex::cpex_core::context::PluginContext::default();

    let result = block_on(plugin.handle(&payload, &Extensions::default(), &mut context));

    assert!(result.continue_processing);
    let modified = result.modified_payload.expect("payload should be modified");
    let calls = modified.message.get_tool_calls();
    assert_eq!(calls[0].namespace.as_deref(), Some("cpex"));
    assert_eq!(payload.message.get_tool_calls()[0].namespace, None);
}

#[test]
fn preserves_existing_tool_call_namespace() {
    let plugin = ToolNamespacePlugin::new(ToolNamespacePlugin::default_config("tool-namespace"));
    let payload = MessagePayload {
        message: Message {
            schema_version: "2.0".into(),
            role: Role::Assistant,
            content: vec![ContentPart::ToolCall {
                content: ToolCall {
                    tool_call_id: "call-1".into(),
                    name: "search".into(),
                    arguments: Default::default(),
                    namespace: Some("existing".into()),
                },
            }],
            channel: None,
        },
    };
    let mut context = cpex::cpex_core::context::PluginContext::default();

    let result = block_on(plugin.handle(&payload, &Extensions::default(), &mut context));
    let modified = result.modified_payload.expect("payload should be modified");

    assert_eq!(
        modified.message.get_tool_calls()[0].namespace.as_deref(),
        Some("existing")
    );
}
