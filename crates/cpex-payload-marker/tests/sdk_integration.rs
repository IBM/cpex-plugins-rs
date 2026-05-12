use cpex_payload_marker::PayloadMarkerPlugin;
use cpex_sdk::{
    CmfHook, ContentPart, Extensions, HookHandler, Message, MessagePayload, Plugin, PluginMode,
    Role,
};

fn assert_sdk_cmf_plugin<T>()
where
    T: Plugin + HookHandler<CmfHook>,
{
}

#[test]
fn plugin_implements_sdk_plugin_and_cmf_hook_contract() {
    assert_sdk_cmf_plugin::<PayloadMarkerPlugin>();

    let config = PayloadMarkerPlugin::default_config("payload-marker");
    let plugin = PayloadMarkerPlugin::new(config.clone());

    assert_eq!(plugin.config().name, "payload-marker");
    assert_eq!(plugin.config().kind, "builtin");
    assert_eq!(plugin.config().mode, PluginMode::Transform);
    assert_eq!(plugin.config().hooks, PayloadMarkerPlugin::CMF_HOOKS);
    assert_eq!(plugin.config().hooks, config.hooks);
}

#[test]
fn plugin_marks_cmf_message_payload_through_cpex_sdk_hook() {
    let plugin = PayloadMarkerPlugin::new(PayloadMarkerPlugin::default_config("payload-marker"));
    let payload = MessagePayload {
        message: Message::text(Role::User, "hello"),
    };
    let mut context = cpex_sdk::PluginContext::default();

    let result = plugin.handle(&payload, &Extensions::default(), &mut context);

    assert!(result.continue_processing);
    let modified = result.modified_payload.expect("payload should be modified");
    assert_eq!(
        modified.message.get_text_content(),
        "hello[cpex:payload-marker]"
    );
}

#[test]
fn plugin_preserves_existing_message_parts() {
    let plugin = PayloadMarkerPlugin::new(PayloadMarkerPlugin::default_config("payload-marker"));
    let payload = MessagePayload {
        message: Message {
            schema_version: "2.0".into(),
            role: Role::Assistant,
            content: vec![ContentPart::Text {
                text: "existing".into(),
            }],
            channel: None,
        },
    };
    let mut context = cpex_sdk::PluginContext::default();

    let result = plugin.handle(&payload, &Extensions::default(), &mut context);
    let modified = result.modified_payload.expect("payload should be modified");

    assert_eq!(payload.message.get_text_content(), "existing");
    assert_eq!(modified.message.content.len(), 2);
    assert!(matches!(
        modified.message.content[0],
        ContentPart::Text { ref text } if text == "existing"
    ));
    assert!(matches!(
        modified.message.content[1],
        ContentPart::Text { ref text } if text == "[cpex:payload-marker]"
    ));
}
