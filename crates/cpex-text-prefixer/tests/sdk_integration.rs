use cpex::cpex_core::{
    cmf::{CmfHook, ContentPart, Message, MessagePayload, Role},
    hooks::{Extensions, HookHandler},
    plugin::{Plugin, PluginMode},
};
use cpex_text_prefixer::TextPrefixerPlugin;
use futures::executor::block_on;

fn assert_cpex_cmf_plugin<T>()
where
    T: Plugin + HookHandler<CmfHook>,
{
}

#[test]
fn plugin_implements_cpex_plugin_and_cmf_hook_contract() {
    assert_cpex_cmf_plugin::<TextPrefixerPlugin>();

    let config = TextPrefixerPlugin::default_config("text-prefixer");
    let plugin = TextPrefixerPlugin::new(config.clone());

    assert_eq!(plugin.config().name, "text-prefixer");
    assert_eq!(plugin.config().kind, "builtin");
    assert_eq!(plugin.config().mode, PluginMode::Transform);
    assert_eq!(plugin.config().hooks, TextPrefixerPlugin::CMF_HOOKS);
    assert_eq!(plugin.config().hooks, config.hooks);
}

#[test]
fn prefixes_text_content_parts() {
    let plugin = TextPrefixerPlugin::new(TextPrefixerPlugin::default_config("text-prefixer"));
    let payload = MessagePayload {
        message: Message::text(Role::User, "hello"),
    };
    let mut context = cpex::cpex_core::context::PluginContext::default();

    let result = block_on(plugin.handle(&payload, &Extensions::default(), &mut context));

    assert!(result.continue_processing);
    let modified = result.modified_payload.expect("payload should be modified");
    assert_eq!(modified.message.get_text_content(), "[cpex] hello");
    assert_eq!(payload.message.get_text_content(), "hello");
}

#[test]
fn leaves_non_text_parts_unchanged() {
    let plugin = TextPrefixerPlugin::new(TextPrefixerPlugin::default_config("text-prefixer"));
    let payload = MessagePayload {
        message: Message {
            schema_version: "2.0".into(),
            role: Role::Assistant,
            content: vec![ContentPart::Thinking {
                text: "reasoning".into(),
            }],
            channel: None,
        },
    };
    let mut context = cpex::cpex_core::context::PluginContext::default();

    let result = block_on(plugin.handle(&payload, &Extensions::default(), &mut context));
    let modified = result.modified_payload.expect("payload should be modified");

    assert!(matches!(
        modified.message.content[0],
        ContentPart::Thinking { ref text } if text == "reasoning"
    ));
}
