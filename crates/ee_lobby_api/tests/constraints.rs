//! The constraints in the derived document (`#[schema(...)]` literals) equal the ones the code checks
//! (`validate::limits`, `validate::patterns`, `relay::MAX_PAYLOAD`).

use ee_lobby_api::relay::MAX_PAYLOAD;
use ee_lobby_api::validate::{limits, patterns};
use serde_json::Value;

fn document() -> Value {
    ee_lobby_api::openapi::document_json()
}

fn schema<'a>(doc: &'a Value, name: &str) -> &'a Value {
    &doc["components"]["schemas"][name]
}

fn property<'a>(doc: &'a Value, name: &str, field: &str) -> &'a Value {
    let found = &schema(doc, name)["properties"][field];
    assert!(found.is_object(), "{name}.{field} is not in the document");
    found
}

fn number(value: &Value, keyword: &str) -> u64 {
    value[keyword].as_u64().unwrap_or_else(|| panic!("no {keyword} in {value}"))
}

/// The operation `id`'s parameter `name`.
fn parameter<'a>(doc: &'a Value, id: &str, name: &str) -> &'a Value {
    for item in doc["paths"].as_object().unwrap().values() {
        for operation in item.as_object().unwrap().values() {
            if operation["operationId"] == id {
                for parameter in operation["parameters"].as_array().unwrap() {
                    if parameter["name"] == name {
                        return &parameter["schema"];
                    }
                }
            }
        }
    }
    panic!("{id} has no parameter {name}")
}

fn lengths(value: &Value) -> (u64, u64) {
    (value["minLength"].as_u64().unwrap_or(0), number(value, "maxLength"))
}

fn length_range(min: usize, max: usize) -> (u64, u64) {
    (min as u64, max as u64)
}

#[test]
fn patterns_match() {
    let doc = document();
    assert_eq!(schema(&doc, "Id")["pattern"], patterns::ID);
    assert_eq!(schema(&doc, "Sha256")["pattern"], patterns::SHA256);
    assert_eq!(property(&doc, "CreateAccount", "name")["pattern"], patterns::ACCOUNT_NAME);
    // the Id pattern's own length bounds
    assert!(patterns::ID.contains(&format!("{{{},{}}}", limits::ID_MIN, limits::ID_MAX)));
}

#[test]
fn account_limits_match() {
    let doc = document();
    let name = property(&doc, "CreateAccount", "name");
    assert_eq!(lengths(name), length_range(limits::ACCOUNT_NAME_MIN, limits::ACCOUNT_NAME_MAX));
    for (schema, field) in [("CreateAccount", "password"), ("UpdateAccount", "newPassword")] {
        let password = property(&doc, schema, field);
        assert_eq!(lengths(password), length_range(limits::PASSWORD_MIN, limits::PASSWORD_MAX), "{schema}.{field}");
        assert_eq!(password["writeOnly"], true);
    }
    for schema in ["CreateAccount", "UpdateAccount"] {
        assert_eq!(number(property(&doc, schema, "email"), "maxLength"), limits::EMAIL_MAX as u64);
    }
}

#[test]
fn lobby_limits_match() {
    let doc = document();
    assert_eq!(lengths(property(&doc, "CreateRoom", "name")), length_range(1, limits::NAME_MAX));
    assert_eq!(number(property(&doc, "CreateRoom", "password"), "maxLength"), limits::ROOM_PASSWORD_MAX as u64);
    for schema in ["ChatText", "GameChatText"] {
        assert_eq!(lengths(property(&doc, schema, "text")), length_range(1, limits::CHAT_TEXT_MAX), "{schema}");
    }
    assert_eq!(number(property(&doc, "Report", "detail"), "maxLength"), limits::REPORT_DETAIL_MAX as u64);
    assert_eq!(lengths(parameter(&doc, "findUsers", "name")), length_range(1, limits::USER_QUERY_MAX));
    assert_eq!(number(parameter(&doc, "listGames", "q"), "maxLength"), limits::GAME_QUERY_MAX as u64);
}

#[test]
fn game_limits_match() {
    let doc = document();
    assert_eq!(lengths(property(&doc, "CreateGame", "name")), length_range(1, limits::NAME_MAX));
    assert_eq!(number(property(&doc, "CreateGame", "password"), "maxLength"), limits::ROOM_PASSWORD_MAX as u64);
    let players = property(&doc, "CreateGame", "maxPlayers");
    assert_eq!(number(players, "minimum"), u64::from(limits::MAX_PLAYERS_MIN));
    assert_eq!(number(players, "maximum"), u64::from(limits::MAX_PLAYERS_MAX));
    let last_slot = u64::from(limits::SLOTS - 1);
    assert_eq!(number(property(&doc, "Slot", "index"), "maximum"), last_slot);
    assert_eq!(number(parameter(&doc, "updateSlot", "slot"), "maximum"), last_slot);
}

#[test]
fn relay_description_matches_the_codec() {
    let doc = document();
    let relay = &doc["paths"]["/v1/games/{gameId}/relay"]["get"]["description"];
    let text = relay.as_str().unwrap();
    assert!(text.contains(&format!("at most {MAX_PAYLOAD} bytes")), "{text}");
    assert!(text.contains("[u8 channel][u16 peer, big-endian][payload]"), "{text}");
}
