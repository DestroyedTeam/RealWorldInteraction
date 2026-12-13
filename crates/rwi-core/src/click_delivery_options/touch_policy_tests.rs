use super::*;
use serde_json::json;

const PLAIN: &str = r#"{"delivery":"background_public_appkit_experimental"}"#;
const TOUCH: &str =
    r#"{"delivery":"background_public_appkit_experimental","mouse_subtype":"touch"}"#;

#[test]
fn f188_touch_click_is_explicit_and_preserves_legacy_default_encoding() {
    let plain = ClickDeliveryOptions::parse(Some(PLAIN)).unwrap().unwrap();
    assert_eq!(serde_json::to_string(&plain).unwrap(), PLAIN);
    let explicit_mouse = ClickDeliveryOptions::parse(Some(
        r#"{"delivery":"background_public_appkit_experimental","mouse_subtype":"mouse"}"#,
    ))
    .unwrap()
    .unwrap();
    assert_eq!(plain, explicit_mouse);
    let touch = ClickDeliveryOptions::parse(Some(TOUCH)).unwrap().unwrap();
    assert_ne!(plain, touch);
    assert_eq!(serde_json::to_string(&touch).unwrap(), TOUCH);
    assert_eq!(touch.event_pair(), plain.event_pair());
    for subtype in [json!(3), json!(null), json!("auto"), json!(false)] {
        let value =
            json!({"delivery":"background_public_appkit_experimental","mouse_subtype":subtype})
                .to_string();
        assert!(ClickDeliveryOptions::parse(Some(&value)).is_err());
    }
    assert!(
        ClickDeliveryOptions::parse(Some(
            r#"{"delivery":"background_skylight_appkit_experimental","mouse_subtype":"touch"}"#
        ))
        .is_err()
    );
}

#[test]
fn f188_touch_click_requires_both_route_and_exact_subtype_capability() {
    let plain = ClickDeliveryOptions::parse(Some(PLAIN)).unwrap().unwrap();
    let touch = ClickDeliveryOptions::parse(Some(TOUCH)).unwrap().unwrap();
    let mut cap = json!({"pointer_click":{"background_public_appkit_experimental":{"implemented":true,"available":true}}});
    assert!(plain.require_capability(&cap).is_ok());
    assert!(touch.require_capability(&cap).is_err());
    for (implemented, available) in [
        (json!(true), json!(false)),
        (json!(false), json!(true)),
        (json!("true"), json!(true)),
        (json!(true), json!(true)),
    ] {
        cap["pointer_click"]["background_public_appkit_experimental"]["mouse_subtypes"]["touch"] =
            json!({"implemented":implemented,"available":available});
        assert_eq!(
            touch.require_capability(&cap).is_ok(),
            implemented == true && available == true
        );
    }
    cap["pointer_click"]["background_public_appkit_experimental"]["available"] = json!(false);
    assert!(touch.require_capability(&cap).is_err());
    for name in ["modifiers", "fallback", "activate", "subtype"] {
        let mut value: serde_json::Value = serde_json::from_str(TOUCH).unwrap();
        value[name] = json!(true);
        assert!(ClickDeliveryOptions::parse(Some(&value.to_string())).is_err());
    }
}
